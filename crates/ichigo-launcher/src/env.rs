use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use tracing::warn;

use super::{GameLauncher, WaylandPlan};
use ichigo_games::catalog::GameCatalogEntry;
use ichigo_games::library::GameSettings;

impl GameLauncher {
    /// Wine compatibility switches of the game (`launch.compat_config`); `noxalia` when the
    /// manifest does not say.
    pub(super) fn compat_config(game: &GameCatalogEntry) -> &'static str {
        match game.compat_config() {
            "" => "noxalia",
            config => config,
        }
    }

    pub(super) fn windows_path(path: &Path) -> String {
        format!("z:\\{}", path.to_string_lossy())
    }

    pub(super) fn is_reserved_launch_environment(key: &str) -> bool {
        matches!(
            key,
            "WINEPREFIX"
                | "WINEARCH"
                | "GAMEID"
                | "PROTONPATH"
                | "PROTON_VERB"
                | "STEAM_COMPAT_DATA_PATH"
                | "STEAM_COMPAT_INSTALL_PATH"
                | "STEAM_COMPAT_CLIENT_INSTALL_PATH"
                | "STEAM_COMPAT_APP_ID"
                | "STEAM_COMPAT_TOOL_PATHS"
                | "STEAM_COMPAT_LIBRARY_PATHS"
                | "STEAM_COMPAT_SHADER_PATH"
                | "SteamAppId"
                | "SteamGameId"
                | "SteamOverlayGameId"
                | "SteamOS"
                | "DXVK_HUD"
        )
    }

    /// Steam app id the game is run as (`launch.steam_game_id`).
    pub(super) fn steam_game_id(game: &GameCatalogEntry) -> &'static str {
        game.steam_game_id()
    }

    /// `WINEDLLOVERRIDES`: Proton's Steam client shim for every game, plus what the game's
    /// manifest disables.
    fn dll_overrides(game: &GameCatalogEntry) -> String {
        std::iter::once("lsteamclient")
            .chain(game.disabled_dlls().iter().map(String::as_str))
            .map(|name| format!("{name}=d"))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub(super) fn proton_env(
        game: &GameCatalogEntry,
        prefix_name: &str,
        runner_root: &Path,
        settings: &GameSettings,
        wayland: WaylandPlan,
    ) -> Vec<(String, String)> {
        let compat = Self::compat_dir(game.id, prefix_name);
        let install_path = settings.path.to_string_lossy().into_owned();
        let compat_s = compat.to_string_lossy().into_owned();
        let mut env = vec![
            (
                "WINEPREFIX".to_string(),
                Self::proton_prefix(game.id, prefix_name)
                    .to_string_lossy()
                    .into_owned(),
            ),
            ("WINEARCH".into(), "win64".into()),
            ("SteamGameId".into(), Self::steam_game_id(game).into()),
            ("SteamOS".into(), "1".into()),
            ("STEAM_COMPAT_APP_ID".into(), "0".into()),
            ("STEAM_COMPAT_DATA_PATH".into(), compat_s.clone()),
            ("STEAM_COMPAT_INSTALL_PATH".into(), install_path.clone()),
            ("STEAM_COMPAT_CLIENT_INSTALL_PATH".into(), String::new()),
            ("SteamOverlayGameId".into(), "0".into()),
            ("PROTON_USE_XALIA".into(), "0".into()),
            ("PROTONFIXES_DISABLE".into(), "1".into()),
            (
                "STEAM_COMPAT_CONFIG".into(),
                Self::compat_config(game).into(),
            ),
            (
                "STEAM_COMPAT_TOOL_PATHS".into(),
                runner_root.to_string_lossy().into_owned(),
            ),
            (
                "STEAM_COMPAT_LIBRARY_PATHS".into(),
                format!("{install_path}:{compat_s}/pfx"),
            ),
            (
                "STEAM_COMPAT_SHADER_PATH".into(),
                format!("{compat_s}/shadercache"),
            ),
            ("WINEDLLOVERRIDES".into(), Self::dll_overrides(game)),
            ("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP".into(), "1".into()),
        ];
        if let Some(locale) = ichigo_locale::wine_locale() {
            env.push(("LANG".into(), locale));
        }
        for (key, value) in Self::fsr_env(settings) {
            env.push((key.into(), value.into()));
        }
        for (key, value) in Self::sync_env(settings.sync) {
            env.push((key.into(), value.into()));
        }
        if settings.dedicated_gpu {
            for (key, value) in Self::dedicated_gpu_env() {
                env.push((key.into(), value.into()));
            }
        }
        if settings.proton_log {
            env.push(("PROTON_LOG".into(), "1".into()));
            env.push(("PROTON_LOG_DIR".into(), compat_s.clone()));
        }
        env.extend(wayland.env());
        for (key, value) in &settings.environment {
            if Self::is_reserved_launch_environment(key) {
                warn!("[launch] ignoring reserved environment variable '{key}'");
                continue;
            }
            if key
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                env.retain(|(k, _)| k != key);
                env.push((key.clone(), value.clone()));
            } else {
                warn!("[launch] ignoring invalid environment variable name '{key}'");
            }
        }
        env
    }

    // The command runs as a child of the launcher, inside its own Flatpak sandbox.
    pub(super) fn make_command(argv: &[OsString], env: &[(String, String)], cwd: &Path) -> Command {
        let mut command = Command::new(&argv[0]);
        command
            .args(&argv[1..])
            .current_dir(cwd)
            .envs(env.iter().map(|(k, v)| (k, v)));
        // The game inherits the launcher's sandbox environment. Library paths that point
        // into Flatpak extensions (gamescope, ...) are meant for the tools of those
        // extensions, not for Proton / Wine, which they can break (see below).
        if !env.iter().any(|(k, _)| k == "LD_LIBRARY_PATH") {
            let inherited = std::env::var("LD_LIBRARY_PATH").ok();
            if let Some(inherited) = inherited {
                match Self::sandbox_library_path(&inherited) {
                    Some(path) => command.env("LD_LIBRARY_PATH", path),
                    None => command.env_remove("LD_LIBRARY_PATH"),
                };
            }
        }
        command
    }

    /// `LD_LIBRARY_PATH` for a game started inside the Flatpak sandbox: the inherited value
    /// without the entries that point into Flatpak extensions (`/app/lib/extensions/...`,
    /// `/usr/lib/extensions/...`). `None` when nothing is left, so the variable is unset.
    ///
    /// Why: a manifest that exports the gamescope extension's library directory
    /// globally makes *every* child process (Proton's Python, Wine, DXVK) load the extension's
    /// private copies of libraries ahead of the runtime's own. That is enough to crash
    /// runners that are sensitive to their libraries, DWProton for one. The extensions that
    /// need `add-ld-path` are already found through the sandbox's library cache.
    pub(super) fn sandbox_library_path(value: &str) -> Option<String> {
        let kept: Vec<&str> = value
            .split(':')
            .filter(|entry| !entry.is_empty())
            .filter(|entry| {
                !(entry.starts_with("/app/lib/extensions/")
                    || entry.starts_with("/usr/lib/extensions/"))
            })
            .collect();
        (!kept.is_empty()).then(|| kept.join(":"))
    }

    /// FSR through the Wine fullscreen hack, with the same presets AAGL exposes.
    pub(super) fn fsr_env(settings: &GameSettings) -> Vec<(&'static str, &'static str)> {
        if settings.fsr {
            vec![
                ("WINE_FULLSCREEN_FSR", "1"),
                ("WINE_FULLSCREEN_FSR_MODE", settings.fsr_quality.as_str()),
            ]
        } else {
            vec![("WINE_FULLSCREEN_FSR", "0")]
        }
    }

    /// Render offload for hybrid-graphics machines: NVIDIA PRIME render offload plus Mesa's
    /// `DRI_PRIME` for AMD / Intel. On a single-GPU desktop they change nothing.
    pub(super) fn dedicated_gpu_env() -> [(&'static str, &'static str); 4] {
        [
            ("DRI_PRIME", "1"),
            ("__NV_PRIME_RENDER_OFFLOAD", "1"),
            ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
        ]
    }

    /// Variables that make Proton / Wine pick the chosen synchronization primitive.
    /// Proton prefers ntsync, then fsync, then esync, so each mode switches the better ones off.
    pub(super) fn sync_env(
        mode: ichigo_games::library::SyncMode,
    ) -> Vec<(&'static str, &'static str)> {
        use ichigo_games::library::SyncMode;
        match mode {
            SyncMode::NtSync => vec![("PROTON_USE_NTSYNC", "1"), ("WINENTSYNC", "1")],
            SyncMode::FSync => vec![
                ("PROTON_USE_NTSYNC", "0"),
                ("PROTON_NO_NTSYNC", "1"),
                ("WINENTSYNC", "0"),
            ],
            SyncMode::ESync => vec![
                ("PROTON_USE_NTSYNC", "0"),
                ("PROTON_NO_NTSYNC", "1"),
                ("WINENTSYNC", "0"),
                ("PROTON_NO_FSYNC", "1"),
                ("WINEFSYNC", "0"),
            ],
            SyncMode::None => vec![
                ("PROTON_USE_NTSYNC", "0"),
                ("PROTON_NO_NTSYNC", "1"),
                ("WINENTSYNC", "0"),
                ("PROTON_NO_FSYNC", "1"),
                ("WINEFSYNC", "0"),
                ("PROTON_NO_ESYNC", "1"),
                ("WINEESYNC", "0"),
            ],
        }
    }

    /// Arguments appended after the game executable: the ones the options of the game's manifest
    /// add (`settings.options[].choices[].launch_args`), then the user's own.
    pub(super) fn game_args(game: &GameCatalogEntry, settings: &GameSettings) -> Vec<OsString> {
        let mut args: Vec<OsString> = ichigo_games::options::launch_args(game, settings)
            .into_iter()
            .map(OsString::from)
            .collect();
        // The user's own arguments come last so they can override the defaults above.
        args.extend(
            ichigo_games::library::split_command(&settings.launch_args)
                .into_iter()
                .map(OsString::from),
        );
        args
    }

    pub(super) fn game_argv(
        proton: &Path,
        verb: &str,
        exe: &str,
        gamemode: bool,
        gamescope: Option<&[OsString]>,
        extra_args: &[OsString],
    ) -> Vec<OsString> {
        let mut argv = Self::launch_prefix(gamemode, gamescope);
        argv.extend(Self::proton_chain(proton, verb, exe, extra_args));
        argv
    }

    /// `gamemoderun gamescope <options> --`: whatever wraps the Proton chain.
    /// `gamescope` is the complete gamescope prefix (see `gamescope_prefix`), separator included.
    pub(super) fn launch_prefix(gamemode: bool, gamescope: Option<&[OsString]>) -> Vec<OsString> {
        let mut argv: Vec<OsString> = Vec::new();
        if gamemode {
            argv.push("gamemoderun".into());
        }
        // gamescope wraps the whole Proton chain: `gamescope <options> -- <command>`.
        if let Some(prefix) = gamescope {
            argv.extend(prefix.iter().cloned());
        }
        argv
    }

    /// Proton and the game itself.
    pub(super) fn proton_chain(
        proton: &Path,
        verb: &str,
        exe: &str,
        extra_args: &[OsString],
    ) -> Vec<OsString> {
        let mut argv: Vec<OsString> = vec![proton.into(), verb.into(), exe.into()];
        argv.extend(extra_args.iter().cloned());
        argv
    }

    /// Script that gamescope runs in place of the game when the FPS unlocker is on.
    ///
    /// Why: the unlocker is a second Proton process that joins the game's wineserver. Started from
    /// the launcher it inherits the *desktop's* DISPLAY while the game lives on gamescope's own X
    /// server, and two Wine processes of one wineserver talking to two X servers end in
    /// `X Error BadWindow (X_UnmapWindow)` and the game quits. Started from this script it gets
    /// exactly gamescope's environment (DISPLAY, WAYLAND_DISPLAY, ...), like the game does.
    ///
    /// The unlocker's own command is written later, by the launcher thread, to `unlocker_script`
    /// once the game's registry is ready; this script waits for that file and then runs it.
    pub(super) fn render_launch_script(
        game_command: &[OsString],
        unlocker_script: &Path,
        unlocker_log: &Path,
    ) -> String {
        use super::report::shell_quote;
        let quote = |path: &Path| shell_quote(&path.to_string_lossy());
        let command = game_command
            .iter()
            .map(|argument| shell_quote(&argument.to_string_lossy()))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "#!/bin/sh\n\
             # Generated by Ichigo for every launch with gamescope + FPS unlocker.\n\
             UNLOCKER_SCRIPT={script}\n\
             UNLOCKER_LOG={log}\n\
             (\n\
             \x20 unset LD_PRELOAD DXVK_HUD\n\
             \x20 waited=0\n\
             \x20 while [ ! -e \"$UNLOCKER_SCRIPT\" ]; do\n\
             \x20   [ \"$waited\" -ge {timeout} ] && exit 0\n\
             \x20   sleep 1\n\
             \x20   waited=$((waited + 1))\n\
             \x20 done\n\
             \x20 sleep 2\n\
             \x20 exec sh \"$UNLOCKER_SCRIPT\" >\"$UNLOCKER_LOG\" 2>&1\n\
             ) &\n\
             unlocker=$!\n\
             {command}\n\
             status=$?\n\
             kill \"$unlocker\" 2>/dev/null\n\
             pkill -f 'ichigo-unlock[.]exe' 2>/dev/null\n\
             exit \"$status\"\n",
            script = quote(unlocker_script),
            log = quote(unlocker_log),
            timeout = Self::UNLOCKER_SCRIPT_TIMEOUT_SECS,
        )
    }

    /// How long the launch script waits for the launcher to release the unlocker.
    pub(super) const UNLOCKER_SCRIPT_TIMEOUT_SECS: u32 = 240;

    // Runs a shell snippet silently where the game runs and returns its exit status.
    pub(super) fn shell_status(script: &str) -> std::io::Result<std::process::ExitStatus> {
        Self::shell_status_args(script, &[])
    }

    // Same, with positional parameters (`$1`, `$2`...): untrusted text goes here and is never
    // spliced into the script, so it cannot be interpreted by the shell.
    pub(super) fn shell_status_args(
        script: &str,
        args: &[&str],
    ) -> std::io::Result<std::process::ExitStatus> {
        Command::new("sh")
            .args(["-c", script, "sh"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    }

    /// Can `program` (a name looked up on `PATH`, or a path) be started where the game runs?
    /// Checked before launching so a typo in the command prefix is reported by name instead of as
    /// a bare "No such file or directory". A relative path is not checked: it is resolved against
    /// the game's own directory, which only exists at launch.
    pub(super) fn program_available(program: &str) -> bool {
        if program.is_empty() || program.starts_with('-') {
            return false;
        }
        if program.contains('/') && !program.starts_with('/') {
            return true;
        }
        Self::shell_status_args(
            r#"case "$1" in /*) [ -f "$1" ] && [ -x "$1" ];; *) command -v "$1" >/dev/null 2>&1;; esac"#,
            &[program],
        )
        .map(|status| status.success())
        .unwrap_or(false)
    }

    // `command -v` alone misses wrappers shipped without libgamemode, so gamemoderun is smoke-tested.
    pub(super) fn gamemode_available() -> bool {
        Self::shell_status(
            "command -v gamemoderun >/dev/null 2>&1 && gamemoderun true >/dev/null 2>&1",
        )
        .map(|status| status.success())
        .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_availability_is_looked_up_without_a_shell_injection() {
        assert!(GameLauncher::program_available("sh"));
        assert!(GameLauncher::program_available("/bin/sh"));
        assert!(GameLauncher::program_available("./relative-is-not-checked"));
        assert!(!GameLauncher::program_available(
            "definitely-not-a-program-xyz"
        ));
        assert!(!GameLauncher::program_available("/definitely/not/here"));
        assert!(
            !GameLauncher::program_available("/tmp"),
            "a directory is not a program"
        );
        assert!(!GameLauncher::program_available(""));
        assert!(!GameLauncher::program_available("-n"));
        // The text is a positional parameter, never part of the script.
        // (no `/` in the text: those are paths, which are not looked up through the shell.)
        let marker = format!("ichigo-injection-marker-{}", std::process::id());
        for attack in [
            format!("sh; touch {marker}"),
            format!("$(touch {marker})"),
            format!("`touch {marker}`"),
            format!("nope || touch {marker}"),
        ] {
            assert!(!GameLauncher::program_available(&attack), "{attack}");
        }
        assert!(!std::path::Path::new(&marker).exists());
    }

    #[test]
    fn the_prefix_wraps_everything_and_no_preload_script_survives() {
        use crate::prefix::CommandPrefix;
        let prefix = CommandPrefix::parse(
            "FOO=1 /usr/bin/mangohud --dlsym taskset -c 0-7 %command% -windowed",
        );
        let mut game_args: Vec<OsString> = Vec::new();
        game_args.extend(prefix.game_args.iter().cloned());
        let gamescope: Vec<OsString> = ["gamescope", "-f", "--"].map(OsString::from).to_vec();
        let argv: Vec<OsString> = prefix
            .program
            .iter()
            .cloned()
            .chain(GameLauncher::game_argv(
                Path::new("/runners/proton"),
                "waitforexitandrun",
                "z:\\game\\game.exe",
                false,
                Some(&gamescope),
                &game_args,
            ))
            .collect();
        let text: Vec<String> = argv
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            text,
            [
                "taskset",
                "-c",
                "0-7",
                "gamescope",
                "-f",
                "--",
                "/runners/proton",
                "waitforexitandrun",
                "z:\\game\\game.exe",
                "-windowed",
            ]
        );
        assert!(prefix.mangohud);
        assert_eq!(prefix.env, vec![("FOO".to_owned(), "1".to_owned())]);
        assert!(!text.iter().any(|word| word.contains("mangohud")));
    }

    #[test]
    fn dll_overrides_follow_the_game_manifest() {
        ichigo_games::fixtures::install();
        let game = |id| ichigo_games::catalog::by_id(id).unwrap();
        assert_eq!(
            GameLauncher::dll_overrides(game("wuthering-waves")),
            "lsteamclient=d;KRSDKExternal.exe=d"
        );
        assert_eq!(
            GameLauncher::dll_overrides(game("genshin-impact")),
            "lsteamclient=d"
        );
    }
}
