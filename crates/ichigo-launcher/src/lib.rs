use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use std::time::{Duration, Instant};
use tracing::{debug, error, info, warn};

use ichigo_games::catalog::GameCatalogEntry;
use ichigo_games::library::GameSettings;
use ichigo_runners::{RunnerProvider, RunnerService};

mod codecs;
mod env;
mod fps_unlock;
pub use fps_unlock::refresh_hz;
mod gamescope;
mod handoff;
mod location;
mod mangohud;
mod prefix;
mod report;
mod sync;
mod ticket;
mod wayland;

pub use location::{LocationCheck, Purpose};
pub use wayland::WaylandPlan;

/// Turns `value` into a single safe path component: anything outside `[A-Za-z0-9._-]` becomes
/// `_`, and a result made only of dots (`.`, `..`) is replaced so it can never climb out of the
/// directory it is joined to.
fn sanitize_component(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.chars().all(|c| c == '.') {
        "_".to_owned()
    } else {
        cleaned
    }
}

pub struct GameLauncher;

/// What the launcher knows about a game it started and that is still running.
struct RunningGame {
    /// Launch order: a larger number is a later launch (see [`GameLauncher::last_launched`]).
    order: u64,
}

/// Games started by this launcher that are still running.
static RUNNING_GAMES: OnceLock<Mutex<HashMap<String, RunningGame>>> = OnceLock::new();

fn running_games() -> &'static Mutex<HashMap<String, RunningGame>> {
    RUNNING_GAMES.get_or_init(|| Mutex::new(HashMap::new()))
}

impl GameLauncher {
    /// Name of the prefix folder `runner` uses (see [`ichigo_runners::prefix_name`]): the
    /// runner's own name, one prefix per version, or, in the *updatable runners* mode of the
    /// launcher preferences, a version-less name shared by every version of its provider. Pass
    /// the result to [`proton_prefix`](Self::proton_prefix) and [`compat_dir`](Self::compat_dir).
    pub fn prefix_name(service: &RunnerService, runner: &str) -> String {
        ichigo_runners::prefix_name(
            runner,
            service.provider_for(runner),
            ichigo_core::settings::load_preferences().rolling_runners,
        )
    }

    pub fn proton_prefix(game_id: &str, prefix_name: &str) -> PathBuf {
        ichigo_core::settings::prefixes_dir()
            .join(game_id)
            .join(sanitize_component(prefix_name))
            .join("pfx")
    }

    pub fn compat_dir(game_id: &str, prefix_name: &str) -> PathBuf {
        ichigo_core::settings::prefixes_dir()
            .join(game_id)
            .join(sanitize_component(prefix_name))
    }

    pub fn log_path(game: &GameCatalogEntry) -> PathBuf {
        ichigo_core::settings::logs_dir().join(format!("{}.log", game.id))
    }

    // One file per game, recreated on every launch: a diagnostic header (see `report`), then the
    // game's stdout and stderr in launch order. Falls back to the console if it cannot be created.
    fn game_log_stdio(path: &Path, header: &str) -> (Stdio, Stdio) {
        let opened = std::fs::create_dir_all(ichigo_core::settings::logs_dir())
            .and_then(|_| std::fs::File::create(path))
            .and_then(|mut file| {
                file.write_all(header.as_bytes())?;
                let stderr = file.try_clone()?;
                Ok((file, stderr))
            });
        match opened {
            Ok((stdout, stderr)) => (stdout.into(), stderr.into()),
            Err(error) => {
                warn!(
                    "[launch] could not create game log {}: {error}",
                    path.display()
                );
                (Stdio::inherit(), Stdio::inherit())
            }
        }
    }

    pub fn is_running(game_id: &str) -> bool {
        running_games()
            .lock()
            .map(|games| games.contains_key(game_id))
            .unwrap_or(false)
    }

    /// The id of the running game that was launched last, if any. A screenshot belongs to it when
    /// several games run at once (`ichigo_core::screenshot::latest_launched`).
    pub fn last_launched() -> Option<String> {
        let games = running_games().lock().ok()?;
        ichigo_core::screenshot::latest_launched(
            games.iter().map(|(id, game)| (id.as_str(), game.order)),
        )
        .map(str::to_string)
    }

    /// Whether any game is running. Flatpak tears the whole sandbox down when its main process
    /// exits, so the launcher has to stay alive (without a window) until the games end.
    pub fn any_game_running() -> bool {
        running_games()
            .lock()
            .map(|games| !games.is_empty())
            .unwrap_or(false)
    }

    pub fn launch<F>(
        service: &RunnerService,
        game: &GameCatalogEntry,
        settings: &GameSettings,
        display_hz: Option<u32>,
        on_exit: F,
    ) -> Result<u32>
    where
        F: FnOnce() + Send + 'static,
    {
        // Everything below (command line, registry, logs, report) sees the resolved target.
        let settings = &fps_unlock::resolve_for_display(game, settings, display_hz);
        let runner = settings
            .runner
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("No runner is selected for {}", game.title))?;
        Self::validate(settings)?;
        let proton = service
            .proton_path(runner)
            .ok_or_else(|| anyhow::anyhow!("Installed runner '{runner}' was not found"))?;
        let runner_root = proton
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| anyhow::anyhow!("invalid runner path {}", proton.display()))?;
        let executable = game.find_executable(&settings.path).ok_or_else(|| {
            anyhow::anyhow!(
                "{} is not installed (executable not found in {})",
                game.title,
                settings.path.display(),
            )
        })?;
        let cwd = executable.parent().unwrap_or(&settings.path).to_path_buf();
        // The prefix is created here the first time a runner (or, with updatable runners, a
        // runner provider) launches this game; later launches and runner updates reuse it.
        let prefix_name = Self::prefix_name(service, runner);
        let prefix = Self::proton_prefix(game.id, &prefix_name);
        let prefix_existed = prefix.is_dir();
        info!(
            "[launch] prefix '{prefix_name}' for runner {runner}{}",
            if prefix_existed { "" } else { " (new)" }
        );
        std::fs::create_dir_all(&prefix)
            .with_context(|| format!("creating prefix {}", prefix.display()))?;

        // The user's command prefix (see `prefix`): its `mangohud` / `gamemoderun` scripts are
        // replaced by the safe equivalents, its leading `NAME=value` words become environment and
        // what is left goes in front of everything else. MangoHud only exists where the game
        // runs (see `mangohud`), so the launch is refused, with a message that says what to
        // install, when it is missing.
        let command_prefix = prefix::CommandPrefix::parse(&settings.wrapper);
        let mangohud_binary = if command_prefix.mangohud {
            match Self::mangohud_extension_binary() {
                Some(binary) => {
                    info!("[launch] mangohud: {}", mangohud::describe(&binary));
                    Some(binary)
                }
                None => {
                    let message = Self::mangohud_missing_message();
                    error!(
                        "[launch] the command prefix asks for mangohud but it is not available (extension: {})",
                        mangohud::EXTENSION_ID,
                    );
                    bail!("{message}");
                }
            }
        } else {
            None
        };
        if let Some(program) = command_prefix.first_program() {
            let name = program.to_string_lossy();
            if !Self::program_available(&name) {
                error!("[launch] the command prefix starts with '{name}', which was not found");
                bail!(
                    "{}",
                    ichigo_locale::fl!("launch-prefix-program-missing", program = name.to_string())
                );
            }
        }
        let wrapper: Vec<OsString> = command_prefix.program.clone();

        // gamescope comes from the Flatpak extension (see `gamescope`).
        let gamescope_source = if settings.gamescope.enabled {
            let source = Self::gamescope_extension_binary().map(gamescope::GamescopeSource);
            match &source {
                Some(source) => info!("[launch] gamescope: {}", source.describe(&settings.environment)),
                None => warn!(
                    "[launch] gamescope is enabled but the {} extension is not installed; starting without it",
                    gamescope::EXTENSION_ID,
                ),
            }
            source
        } else {
            None
        };
        // Native Wayland (see `wayland`). Decided before the environment is built, so a
        // `PROTON_ENABLE_WAYLAND` typed by the user in the game's environment still wins.
        let gamescope_args = gamescope_source
            .is_some()
            .then(|| settings.gamescope.args());
        let wayland_plan = WaylandPlan::decide(
            settings.wayland,
            service
                .provider_for(runner)
                .is_some_and(RunnerProvider::wayland_by_default),
            gamescope_args.as_deref(),
            Self::wayland_socket_available,
        );
        match wayland_plan {
            WaylandPlan::NoSocket => warn!(
                "[launch] Wayland was requested but no Wayland socket was found where the game runs; using XWayland"
            ),
            WaylandPlan::GamescopeWithoutWayland => warn!(
                "[launch] Wayland was requested but gamescope runs without --expose-wayland; using XWayland"
            ),
            _ => info!("[launch] wayland: {}", wayland_plan.describe()),
        }

        // Movies inside the game (character demos, cutscenes) need the complete FFmpeg in the
        // sandbox (see `codecs`). Not fatal: the game runs, only its videos would not play.
        if let codecs::CodecSupport::Missing = Self::codec_support() {
            warn!(
                "[launch] the sandbox has no H.264 decoder, so in-game videos will not play. Install {} with: {}",
                codecs::EXTENSION_ID,
                codecs::CodecSupport::install_command(),
            );
        }

        let mut base_env =
            Self::proton_env(game, &prefix_name, &runner_root, settings, wayland_plan);
        // Wine only sees the sandbox's libav decoders when told where they are (see `codecs`).
        // A `GST_PLUGIN_PATH_1_0` typed by the user in the game's environment wins.
        if !base_env.iter().any(|(key, _)| key == "GST_PLUGIN_PATH_1_0") {
            base_env.extend(Self::gstreamer_plugin_env());
        }
        let mut env = base_env.clone();
        // A manifest option can make the HUD unavailable (DXVK only draws it under DirectX 11).
        let dxvk_hud_supported =
            ichigo_games::options::disabled_by(game, settings, "dxvk_hud").is_none();
        if dxvk_hud_supported && settings.dxvk_hud != ichigo_games::library::DxvkHud::None {
            env.push(("DXVK_HUD".into(), settings.dxvk_hud.as_str().into()));
        }

        // Assignments typed in front of the command prefix (`FOO=1 taskset ...`). Only the game
        // gets them: the FPS unlocker's helper processes are built from `base_env`.
        for (key, value) in &command_prefix.env {
            if Self::is_reserved_launch_environment(key) {
                warn!(
                    "[launch] ignoring reserved environment variable '{key}' in the command prefix"
                );
                continue;
            }
            env.retain(|(existing, _)| existing != key);
            env.push((key.clone(), value.clone()));
        }

        let gamemode_requested = settings.gamemode || command_prefix.gamemode;
        let use_gamemode = gamemode_requested && Self::gamemode_available();
        if gamemode_requested && !use_gamemode {
            warn!("[launch] GameMode is disabled for this launch (gamemoderun was not found)");
        }

        // With the FPS unlocker the game uses `run` so both Proton calls share one wineserver.
        let verb = if settings.fps_unlocker {
            "run"
        } else {
            "waitforexitandrun"
        };
        let mut windows_exe = Self::windows_path(&executable);
        // The user's own arguments come last, including those typed after `%command%`.
        let mut game_args = Self::game_args(game, settings);
        game_args.extend(command_prefix.game_args.iter().cloned());
        // A game that needs its launcher's ticket is started by a helper that hands it over (see
        // `ticket`): the helper takes the executable's place and the game becomes its argument.
        let ticket = game
            .launcher_ticket()
            .map(|spec| ticket::prepare(game, spec, &cwd, &prefix))
            .transpose()?;
        let ticket_program = ticket
            .as_ref()
            .and_then(|ticket| ticket.args.first().cloned());
        if let Some(ticket) = ticket {
            windows_exe = Self::windows_path(&ticket.helper);
            game_args.splice(0..0, ticket.args.into_iter().map(OsString::from));
            for (key, value) in ticket.env {
                env.retain(|(existing, _)| *existing != key);
                env.push((key, value));
            }
        }
        let gamescope_prefix: Option<Vec<OsString>> = gamescope_source.as_ref().map(|source| {
            // The source's own options come first so the user's can override them.
            let mut options = source.leading_options(&settings.environment);
            options.extend(settings.gamescope.args());
            Self::gamescope_prefix(source, &options)
        });
        if let Some(source) = &gamescope_source {
            for (key, value) in source.extra_env(&settings.environment) {
                env.push((key, value));
            }
        }

        // MangoHud is enabled as a Vulkan layer, not through its LD_PRELOAD script (see
        // `mangohud`), like AAGL does. It is left alone when gamescope's own `--mangoapp` is in
        // use, because gamescope then sets the layer up itself and a second one would draw twice.
        // A `MANGOHUD` the user set (in the game's environment or the prefix) wins.
        let gamescope_mangoapp = gamescope_prefix.is_some()
            && settings
                .gamescope
                .args()
                .iter()
                .any(|arg| arg == "--mangoapp");
        if mangohud_binary.is_some() && mangohud::needs_layer_variable(&env, gamescope_mangoapp) {
            env.push(("MANGOHUD".into(), "1".into()));
        }
        let with_wrapper = |rest: Vec<OsString>| -> Vec<OsString> {
            wrapper.iter().cloned().chain(rest).collect()
        };
        let argv = with_wrapper(Self::game_argv(
            &proton,
            verb,
            &windows_exe,
            use_gamemode,
            gamescope_prefix.as_deref(),
            &game_args,
        ));

        // With gamescope + FPS unlocker the game is started by a small script that gamescope runs,
        // so the unlocker (a second Wine process) shares gamescope's display (see
        // `render_launch_script` for the failure this avoids).
        let unlocker_in_gamescope = settings.fps_unlocker
            && gamescope_prefix.is_some()
            && fps_unlock::unlocker_game_id(game).is_some();
        let launch_script = unlocker_in_gamescope.then(|| Self::launch_script_path(game));
        let run_argv = match &launch_script {
            Some(script) => {
                Self::clear_unlocker_scripts(game);
                let inner = Self::proton_chain(&proton, verb, &windows_exe, &game_args);
                let text = Self::render_launch_script(
                    &inner,
                    &Self::unlocker_script_path(game),
                    &Self::fps_unlock_dir().join("last-run.log"),
                );
                std::fs::create_dir_all(Self::fps_unlock_dir())
                    .and_then(|_| fps_unlock::write_private_script(script, &text))
                    .with_context(|| format!("writing the launch script {}", script.display()))?;
                let mut wrapped = Self::launch_prefix(use_gamemode, gamescope_prefix.as_deref());
                wrapped.push("sh".into());
                wrapped.push(script.into());
                with_wrapper(wrapped)
            }
            None => argv.clone(),
        };
        let mut cmd = Self::make_command(&run_argv, &env, &cwd);
        debug!("[launch] command: {:?}", cmd);

        let log_path = Self::log_path(game);
        let header = report::render_header(&report::LaunchReport {
            game,
            settings,
            runner,
            proton: &proton,
            runner_root: &runner_root,
            executable: &executable,
            ticket_program: ticket_program.as_deref(),
            cwd: &cwd,
            prefix: &prefix,
            prefix_existed,
            env: &env,
            argv: &argv,
            verb,
            gamemode_requested,
            gamemode_active: use_gamemode,
            gamescope_active: gamescope_prefix.is_some(),
            wayland: wayland_plan,
            gamescope_source: gamescope_source
                .as_ref()
                .map(|source| source.describe(&settings.environment)),
            mangohud_source: mangohud_binary.as_deref().map(mangohud::describe),
            launch_script: launch_script.as_deref(),
            log_path: &log_path,
        });
        let (stdout, stderr) = Self::game_log_stdio(&log_path, &header);
        cmd.stdout(stdout).stderr(stderr);
        info!(
            "[launch] {} ({}) with {runner}; log: {}",
            game.title,
            game.id,
            log_path.display(),
        );
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        let mut child = cmd.spawn().context("starting game process")?;
        let pid = child.id();
        report::append_event(
            &log_path,
            "launch",
            &format!("game process started (pid {pid}, {})", report::timestamp()),
        );

        // Record in the log which synchronization primitive the runner really announces.
        let game_alive_for_sync = Arc::new(AtomicBool::new(true));
        Self::watch_sync_usage(
            log_path.clone(),
            header.len() as u64,
            settings.sync,
            Arc::clone(&game_alive_for_sync),
        );

        let unlocker_slot: Arc<Mutex<Option<std::process::Child>>> = Arc::new(Mutex::new(None));
        let game_alive = Arc::new(AtomicBool::new(true));
        if settings.fps_unlocker && fps_unlock::unlocker_game_id(game).is_some() {
            let slot = Arc::clone(&unlocker_slot);
            let alive = Arc::clone(&game_alive);
            let game = *game;
            let proton = proton.clone();
            let executable = executable.clone();
            let settings = settings.clone();
            // Wine helpers that run next to a gamescope game must not talk to the desktop's X
            // server: the wineserver they share with the game lives on gamescope's.
            let mut base_env = base_env.clone();
            if gamescope_prefix.is_some() {
                base_env.push(("DISPLAY".into(), String::new()));
                base_env.push(("WAYLAND_DISPLAY".into(), String::new()));
            }
            let log_path = log_path.clone();
            std::thread::spawn(move || {
                let event = |message: &str| report::append_event(&log_path, "fps-unlock", message);
                // HSR and HI3 create their graphics registry key only after the game first initializes.
                if fps_unlock::registry_fps(&game).is_some() {
                    let deadline = Instant::now() + Duration::from_secs(45);
                    // Every attempt starts a Proton process, so back off while the key is missing.
                    let mut delay = Duration::from_millis(750);
                    loop {
                        if !alive.load(Ordering::Acquire) {
                            return;
                        }
                        if Instant::now() >= deadline {
                            warn!(
                                "[fps-unlock] graphics registry was not created within 45s; ichigo-unlock was not started",
                            );
                            event("graphics registry was not created within 45 s; the unlocker was NOT started");
                            return;
                        }
                        match Self::prepare_registry_fps(&game, &proton, &settings, &base_env) {
                            Ok(true) => {
                                event(&format!(
                                    "registry prepared with {} fps",
                                    fps_unlock::effective_fps(&game, &settings)
                                ));
                                break;
                            }
                            Ok(false) => {}
                            Err(error) => warn!(
                                "[fps-unlock] waiting for {} registry: {error:#}",
                                game.title,
                            ),
                        }
                        std::thread::sleep(delay);
                        delay = (delay * 3 / 2).min(Duration::from_secs(3));
                    }
                }
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if unlocker_in_gamescope {
                    match Self::release_fps_unlocker(&game, &proton, &executable, &settings) {
                        Ok(_) => event(&format!(
                            "released to the gamescope launch script ({} fps, interval {} ms); it starts a few seconds later inside gamescope",
                            fps_unlock::effective_fps(&game, &settings),
                            settings.fps_interval_ms,
                        )),
                        Err(error) => {
                            warn!("[fps-unlock] could not prepare the FPS unlocker: {error:#}");
                            event(&format!("could not prepare the FPS unlocker: {error:#}"));
                        }
                    }
                    return;
                }
                match Self::spawn_fps_unlocker(&game, &proton, &executable, &settings, &base_env) {
                    Ok(child) => {
                        event(&format!(
                            "started (pid {}, {} fps, interval {} ms)",
                            child.id(),
                            fps_unlock::effective_fps(&game, &settings),
                            settings.fps_interval_ms,
                        ));
                        // Parked under the slot's lock together with the `alive` check: a game
                        // that exits right now still finds the unlocker and stops it.
                        if let Some(child) = handoff::park(&slot, &alive, child) {
                            Self::stop_unlocker(child);
                        }
                    }
                    Err(error) => {
                        warn!("[fps-unlock] could not start the FPS unlocker: {error:#}");
                        event(&format!("could not start the FPS unlocker: {error:#}"));
                    }
                }
            });
        }

        if let Ok(mut games) = running_games().lock() {
            // Only a game that shares the launcher's sandbox dies with it (see `make_command`).
            let order = games
                .values()
                .map(|game| game.order)
                .max()
                .map_or(0, |last| last + 1);
            games.insert(game.id.to_string(), RunningGame { order });
        }
        info!("[launch] game process started (pid {pid})");
        let started = Instant::now();
        let game_id = game.id.to_string();
        let game_for_exit = *game;

        std::thread::spawn(move || {
            let status = child.wait();
            let elapsed = started.elapsed();
            match &status {
                Ok(status) => {
                    info!("[launch] game process {pid} exited ({status}) after {elapsed:.0?}",)
                }
                Err(error) => error!("[launch] waiting for game process {pid} failed: {error}"),
            }
            game_alive.store(false, Ordering::Release);
            game_alive_for_sync.store(false, Ordering::Release);
            // `game_alive` was cleared above, which is what `handoff::park` checks.
            if let Some(unlocker) = handoff::take(&unlocker_slot) {
                Self::stop_unlocker(unlocker);
                report::append_event(&log_path, "fps-unlock", "stopped with the game");
            }
            if unlocker_in_gamescope {
                Self::kill_unlocker_by_name();
                Self::clear_unlocker_scripts(&game_for_exit);
                report::append_event(&log_path, "fps-unlock", "stopped with the game");
            }
            report::append(&log_path, &report::render_footer(&status, elapsed));
            if let Ok(mut games) = running_games().lock() {
                games.remove(&game_id);
            }
            on_exit();
        });
        Ok(pid)
    }

    /// Refuses to start a game whose folder cannot work, saying why and what to do about it
    /// (the same explanation the game page shows before the user presses Play).
    pub fn validate(settings: &GameSettings) -> Result<()> {
        let check = Self::check_location(settings, Purpose::Play);
        match check.problem() {
            Some(problem) => {
                error!(
                    "[launch] the game folder cannot be used ({:?}): {}",
                    check.report().status,
                    settings.path.display()
                );
                bail!("{problem}")
            }
            None => Ok(()),
        }
    }
}
