use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use ichigo_core::access::{is_portal_path, Location, Report};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DxvkHud {
    None,
    Fps,
    FpsFrametime,
    FpsFrametimeGpu,
    Full,
}

impl DxvkHud {
    pub const OPTIONS: &[Self] = &[
        Self::None,
        Self::Fps,
        Self::FpsFrametime,
        Self::FpsFrametimeGpu,
        Self::Full,
    ];

    pub fn options() -> impl Iterator<Item = Self> {
        Self::OPTIONS.iter().copied()
    }

    /// Fluent message id of the drop-down label (translated by the application).
    pub fn label_id(self) -> &'static str {
        match self {
            Self::None => "settings-dxvk-hud-none",
            Self::Fps => "settings-dxvk-hud-fps",
            Self::FpsFrametime => "settings-dxvk-hud-fps-frametime",
            Self::FpsFrametimeGpu => "settings-dxvk-hud-fps-frametime-gpu",
            Self::Full => "settings-dxvk-hud-full",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fps => "fps",
            Self::FpsFrametime => "fps,frametimes",
            Self::FpsFrametimeGpu => "fps,frametimes,devinfo,gpuload",
            Self::Full => "full",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "fps" => Self::Fps,
            "fps,frametimes" => Self::FpsFrametime,
            "fps,frametimes,devinfo,gpuload" => Self::FpsFrametimeGpu,
            "full" => Self::Full,
            _ => Self::None,
        }
    }

    pub fn index(self) -> usize {
        Self::OPTIONS
            .iter()
            .position(|value| *value == self)
            .unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Self {
        Self::OPTIONS.get(index).copied().unwrap_or(Self::None)
    }
}

/// Declares a small settings enum that is stored as a string and shown in a drop-down.
macro_rules! choice_enum {
    ($(#[$meta:meta])* $name:ident, default $def:ident, { $($var:ident => ($key:literal, $label:tt)),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($var),+ }

        impl Default for $name {
            fn default() -> Self { Self::$def }
        }

        impl $name {
            pub const OPTIONS: &[Self] = &[$(Self::$var),+];

            pub fn options() -> impl Iterator<Item = Self> {
                Self::OPTIONS.iter().copied()
            }

            /// Fluent message id of the drop-down label (translated by the application).
    pub fn label_id(self) -> &'static str {
                match self { $(Self::$var => $label),+ }
            }

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$var => $key),+ }
            }

            pub fn parse(value: &str) -> Self {
                match value.trim().to_ascii_lowercase().as_str() {
                    $($key => Self::$var,)+
                    _ => Self::$def,
                }
            }

            pub fn index(self) -> usize {
                Self::OPTIONS.iter().position(|value| *value == self).unwrap_or(0)
            }

            pub fn from_index(index: usize) -> Self {
                Self::OPTIONS.get(index).copied().unwrap_or_default()
            }
        }
    };
}

choice_enum!(
    /// AMD FidelityFX Super Resolution preset of the Wine fullscreen hack (same presets as AAGL).
    FsrQuality, default Balanced, {
        UltraQuality => ("ultra", "settings-fsr-ultra"),
        Quality => ("quality", "settings-fsr-quality"),
        Balanced => ("balanced", "settings-fsr-balanced"),
        Performance => ("performance", "settings-fsr-performance"),
    }
);

choice_enum!(
    /// Wine synchronization primitive. See [`SyncMode::system_default`] for the default.
    SyncMode, default FSync, {
        NtSync => ("ntsync", "settings-sync-ntsync"),
        FSync => ("fsync", "settings-sync-fsync"),
        ESync => ("esync", "settings-sync-esync"),
        None => ("none", "settings-sync-none"),
    }
);

impl SyncMode {
    /// NTSync on systems that expose a usable `/dev/ntsync`, FSync everywhere else.
    pub fn system_default() -> Self {
        if ichigo_core::system::ntsync_available() {
            Self::NtSync
        } else {
            Self::FSync
        }
    }

    pub fn display(self) -> &'static str {
        match self {
            Self::NtSync => "NTSync",
            Self::FSync => "FSync",
            Self::ESync => "ESync",
            Self::None => "none",
        }
    }
}

choice_enum!(
    GamescopeMode, default Fullscreen, {
        Fullscreen => ("fullscreen", "gamescope-mode-fullscreen"),
        Borderless => ("borderless", "gamescope-mode-borderless"),
        Windowed => ("windowed", "gamescope-mode-windowed"),
    }
);

choice_enum!(
    GamescopeFilter, default Default, {
        Default => ("default", "gamescope-filter-default"),
        Fsr => ("fsr", "gamescope-filter-fsr"),
        Nis => ("nis", "gamescope-filter-nis"),
        Linear => ("linear", "gamescope-filter-linear"),
        Nearest => ("nearest", "gamescope-filter-nearest"),
    }
);

/// Gamescope options. A value of `0` means "let gamescope decide" for every number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamescopeSettings {
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    pub game_width: u32,
    pub game_height: u32,
    pub fps: u32,
    pub fps_unfocused: u32,
    pub mode: GamescopeMode,
    pub filter: GamescopeFilter,
    pub sharpness: u32,
    pub integer_scaling: bool,
    pub hdr: bool,
    pub force_grab_cursor: bool,
    pub extra_args: String,
}

impl Default for GamescopeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            width: 0,
            height: 0,
            game_width: 0,
            game_height: 0,
            fps: 0,
            fps_unfocused: 0,
            mode: GamescopeMode::Fullscreen,
            filter: GamescopeFilter::Default,
            sharpness: 5,
            integer_scaling: false,
            hdr: false,
            force_grab_cursor: false,
            extra_args: String::new(),
        }
    }
}

impl GamescopeSettings {
    /// Command-line arguments for `gamescope`, without the trailing `--`.
    pub fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        if self.width > 0 && self.height > 0 {
            args.extend([
                "-W".into(),
                self.width.to_string(),
                "-H".into(),
                self.height.to_string(),
            ]);
        }
        if self.game_width > 0 && self.game_height > 0 {
            args.extend([
                "-w".into(),
                self.game_width.to_string(),
                "-h".into(),
                self.game_height.to_string(),
            ]);
        }
        if self.fps > 0 {
            args.extend(["-r".into(), self.fps.to_string()]);
        }
        if self.fps_unfocused > 0 {
            args.extend(["-o".into(), self.fps_unfocused.to_string()]);
        }
        match self.mode {
            GamescopeMode::Fullscreen => args.push("-f".into()),
            GamescopeMode::Borderless => args.push("-b".into()),
            GamescopeMode::Windowed => {}
        }
        if self.filter != GamescopeFilter::Default {
            args.extend(["-F".into(), self.filter.as_str().into()]);
            if matches!(self.filter, GamescopeFilter::Fsr | GamescopeFilter::Nis) {
                args.extend(["--sharpness".into(), self.sharpness.min(20).to_string()]);
            }
        }
        if self.integer_scaling {
            args.extend(["-S".into(), "integer".into()]);
        }
        if self.hdr {
            args.push("--hdr-enabled".into());
        }
        if self.force_grab_cursor {
            args.push("--force-grab-cursor".into());
        }
        args.extend(self.extra_args.split_whitespace().map(str::to_owned));
        args
    }
}

/// Default `refresh_delay_ms` of the FPS unlocker: how often it re-applies the FPS value.
pub const DEFAULT_FPS_REFRESH_DELAY_MS: u32 = 2000;
/// Default `init_delay_ms` of the FPS unlocker: wait before it looks for the game's FPS setting.
pub const DEFAULT_FPS_INIT_DELAY_MS: u32 = 600;

#[derive(Debug, Clone)]
pub struct GameSettings {
    /// The game folder to use *now*: what every part of the launcher (install, update, repair,
    /// launch) opens. It is derived from [`location`](Self::location) when the settings are
    /// loaded, so it is a path this process can actually reach, and it can differ from the path
    /// the user sees (see [`Location`]). Change the folder with
    /// [`set_location`](Self::set_location), not by assigning here: only the location is saved.
    pub path: PathBuf,
    /// The game folder as it is stored: the real path on the host and, for a folder the Flatpak
    /// sandbox does not share, the document portal path the file chooser handed out for it.
    pub location: Location,
    pub runner: Option<String>,
    pub gamemode: bool,
    pub dxvk_hud: DxvkHud,
    pub fps_unlocker: bool,
    pub fps: u32,
    /// Only for games with `features.fps_unlock.vsync_toggle`: while on, the unlocker is asked
    /// for the monitor's refresh rate and `fps` is not used; while off, `fps` applies and the
    /// unlocker is told to disable VSync.
    pub vsync: bool,
    /// FPS unlocker `refresh_delay_ms` (stored as `fps_unlocker_interval`).
    pub fps_interval_ms: u32,
    /// FPS unlocker `init_delay_ms`.
    pub fps_init_delay_ms: u32,
    /// Values of the options the game's manifest adds to the common settings, by option id
    /// (`settings.options` of its `game.json`). Only what the user changed is meaningful: a
    /// missing or invalid entry means the option's default (see `options::effective`).
    pub options: BTreeMap<String, String>,
    /// FSR through the Wine fullscreen hack (enabled by default, like AAGL).
    pub fsr: bool,
    pub fsr_quality: FsrQuality,
    pub sync: SyncMode,
    /// Run Proton with its native Wayland driver instead of XWayland (`PROTON_ENABLE_WAYLAND=1`).
    /// Runners that already do this by themselves (Proton Wineland) ignore it.
    pub wayland: bool,
    pub gamescope: GamescopeSettings,
    /// Extra command-line arguments appended after the game executable.
    pub launch_args: String,
    /// Program (and its arguments) that wraps the whole launch, e.g. `mangohud`.
    pub wrapper: String,
    /// Ask hybrid-graphics machines to render on the dedicated GPU.
    pub dedicated_gpu: bool,
    /// Write a detailed Wine/Proton log (`PROTON_LOG=1`) next to the prefix.
    pub proton_log: bool,
    pub environment: BTreeMap<String, String>,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            location: Location::default(),
            runner: None,
            gamemode: false,
            dxvk_hud: DxvkHud::None,
            fps_unlocker: false,
            fps: 120,
            vsync: true,
            fps_interval_ms: DEFAULT_FPS_REFRESH_DELAY_MS,
            fps_init_delay_ms: DEFAULT_FPS_INIT_DELAY_MS,
            options: BTreeMap::new(),
            fsr: true,
            fsr_quality: FsrQuality::Balanced,
            sync: SyncMode::system_default(),
            wayland: false,
            gamescope: GamescopeSettings::default(),
            launch_args: String::new(),
            wrapper: String::new(),
            dedicated_gpu: false,
            proton_log: false,
            environment: BTreeMap::new(),
        }
    }
}

impl GameSettings {
    /// Points the game at `location` and refreshes [`path`](Self::path) from it.
    pub fn set_location(&mut self, location: Location) {
        self.path = location.effective();
        self.location = location;
    }

    /// What the launcher can do with the game folder from where it runs.
    pub fn diagnose_location(&self) -> Report {
        self.location.diagnose()
    }
}

/// Splits a command line typed by the user into arguments. Single and double quotes group words
/// (`-title "My Game"`), a backslash escapes the next character outside single quotes. No shell is
/// involved, so nothing is expanded.
pub fn split_command(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => match chars.next() {
                Some(next @ ('"' | '\\')) => current.push(next),
                Some(next) => {
                    current.push('\\');
                    current.push(next);
                }
                None => current.push('\\'),
            },
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    started = true;
                }
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (None, c) => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

pub(crate) fn games_dir() -> PathBuf {
    ichigo_core::settings::data_dir().join("games")
}

pub fn game_path(folder_name: &str) -> PathBuf {
    games_dir().join(folder_name)
}

pub(crate) fn settings_path(game_id: &str) -> PathBuf {
    ichigo_core::settings::data_dir()
        .join("game-settings")
        .join(format!("{game_id}.ini"))
}

pub(crate) fn ensure_games_dir() -> anyhow::Result<()> {
    fs::create_dir_all(games_dir())?;
    Ok(())
}

pub fn is_in_library(folder_name: &str) -> bool {
    game_path(folder_name).is_dir()
}

pub fn add_to_library(folder_name: &str) -> anyhow::Result<()> {
    ensure_games_dir()?;
    fs::create_dir_all(game_path(folder_name))?;
    Ok(())
}

pub fn remove_from_library(folder_name: &str) -> anyhow::Result<()> {
    let path = game_path(folder_name);
    if path.exists() {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

pub fn last_game_id() -> Option<String> {
    let path = games_dir().join(".last-game");
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn set_last_game_id(game_id: &str) -> anyhow::Result<()> {
    ensure_games_dir()?;
    fs::write(games_dir().join(".last-game"), game_id)?;
    Ok(())
}

pub fn load_settings(game_id: &str, default_path: PathBuf) -> GameSettings {
    let mut settings = GameSettings {
        location: Location::new(default_path.clone()),
        path: default_path,
        ..Default::default()
    };
    let path = settings_path(game_id);
    let key_file = glib::KeyFile::new();
    if key_file
        .load_from_file(&path, glib::KeyFileFlags::NONE)
        .is_err()
    {
        return settings;
    }

    settings.gamemode = key_file.boolean("Game", "gamemode").unwrap_or(false);
    settings.dxvk_hud = DxvkHud::parse(
        key_file
            .string("Game", "dxvk_hud")
            .as_deref()
            .unwrap_or("none"),
    );
    settings.fps_unlocker = key_file.boolean("Game", "fps_unlocker").unwrap_or(false);
    settings.fps = key_file
        .integer("Game", "fps_unlocker_fps")
        .unwrap_or(120)
        .clamp(30, 1000) as u32;
    settings.vsync = key_file
        .boolean("Game", "fps_unlocker_vsync")
        .unwrap_or(true);
    settings.fps_interval_ms = key_file
        .integer("Game", "fps_unlocker_interval")
        .unwrap_or(DEFAULT_FPS_REFRESH_DELAY_MS as i32)
        .clamp(100, 60000) as u32;
    settings.fps_init_delay_ms = key_file
        .integer("Game", "fps_unlocker_init_delay")
        .unwrap_or(DEFAULT_FPS_INIT_DELAY_MS as i32)
        .clamp(0, 600000) as u32;
    // Option values: one key per option id. Settings saved by launchers that predate the portal
    // kept the Graphics API as `Game/graphics_api`; that value is adopted once, under the id the
    // manifest uses for it.
    if let Ok(keys) = key_file.keys(OPTIONS_GROUP) {
        for key in keys {
            if let Ok(value) = key_file.string(OPTIONS_GROUP, key.as_str()) {
                settings.options.insert(key.to_string(), value.to_string());
            }
        }
    }
    if let Ok(legacy) = key_file.string("Game", "graphics_api") {
        settings
            .options
            .entry("graphics_api".to_owned())
            .or_insert_with(|| legacy.trim().to_ascii_lowercase());
    }
    settings.fsr = key_file.boolean("Game", "fsr").unwrap_or(true);
    settings.fsr_quality = FsrQuality::parse(
        key_file
            .string("Game", "fsr_quality")
            .as_deref()
            .unwrap_or("balanced"),
    );
    // No stored choice yet: keep the system default chosen by `GameSettings::default()`.
    if let Ok(value) = key_file.string("Game", "sync") {
        settings.sync = SyncMode::parse(value.as_str());
    }
    settings.wayland = key_file.boolean("Game", "wayland").unwrap_or(false);
    load_gamescope(&key_file, &mut settings.gamescope);
    settings.launch_args = key_file
        .string("Game", "launch_args")
        .map(|v| v.to_string())
        .unwrap_or_default();
    settings.wrapper = key_file
        .string("Game", "wrapper")
        .map(|v| v.to_string())
        .unwrap_or_default();
    settings.dedicated_gpu = key_file.boolean("Game", "dedicated_gpu").unwrap_or(false);
    settings.proton_log = key_file.boolean("Game", "proton_log").unwrap_or(false);
    settings.runner = key_file
        .string("Game", "runner")
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    if let Ok(path) = key_file.string("Game", "path") {
        if !path.is_empty() {
            let location = Location {
                path: PathBuf::from(path),
                portal: key_file
                    .string("Game", "portal_path")
                    .ok()
                    .filter(|portal| !portal.is_empty())
                    .map(|portal| PathBuf::from(portal.as_str())),
            };
            settings.set_location(upgrade_location(location));
        }
    }
    if let Ok(keys) = key_file.keys("Environment") {
        for key in keys {
            if let Ok(value) = key_file.string("Environment", key.as_str()) {
                settings
                    .environment
                    .insert(key.to_string(), value.to_string());
            }
        }
    }
    settings
}

/// Older versions stored what the file chooser returned as it was. Inside Flatpak that is a
/// document portal path (`/run/user/<uid>/doc/<id>/<name>`): tied to one portal entry and
/// meaningless on the host. When the portal says where the folder really is, the host path
/// becomes the stored one and the portal path moves to its own field.
fn upgrade_location(location: Location) -> Location {
    if location.portal.is_none() && is_portal_path(&location.path) {
        let upgraded = Location::from_picked(&location.path);
        if upgraded.portal.is_some() {
            return upgraded;
        }
    }
    location
}

/// Rewrites, once at startup, the settings of games whose stored folder is a document portal
/// path (see [`upgrade_location`]), so the file holds the host path from then on. Settings that
/// need no change are left untouched, and a file is never created. Returns how many games were
/// changed.
pub fn migrate_stored_locations() -> usize {
    let mut changed = 0;
    for game in crate::catalog::games() {
        let file = glib::KeyFile::new();
        if file
            .load_from_file(settings_path(game.id), glib::KeyFileFlags::NONE)
            .is_err()
        {
            continue;
        }
        let stored = file
            .string("Game", "path")
            .map(|p| PathBuf::from(p.as_str()));
        let needs_migration = stored.as_ref().is_ok_and(|path| is_portal_path(path))
            && file.string("Game", "portal_path").is_err();
        if !needs_migration {
            continue;
        }
        let settings = load_settings(game.id, game_path(game.folder_name));
        if settings.location.portal.is_some() && save_settings(game.id, &settings).is_ok() {
            changed += 1;
        }
    }
    changed
}

fn load_gamescope(key_file: &glib::KeyFile, gs: &mut GamescopeSettings) {
    const GROUP: &str = "Gamescope";
    let number = |key: &str, max: i32| key_file.integer(GROUP, key).map(|v| v.clamp(0, max) as u32);
    gs.enabled = key_file.boolean(GROUP, "enabled").unwrap_or(false);
    gs.width = number("width", 16384).unwrap_or(0);
    gs.height = number("height", 16384).unwrap_or(0);
    gs.game_width = number("game_width", 16384).unwrap_or(0);
    gs.game_height = number("game_height", 16384).unwrap_or(0);
    gs.fps = number("fps", 1000).unwrap_or(0);
    gs.fps_unfocused = number("fps_unfocused", 1000).unwrap_or(0);
    gs.sharpness = number("sharpness", 20).unwrap_or(5);
    gs.mode = GamescopeMode::parse(
        key_file
            .string(GROUP, "mode")
            .as_deref()
            .unwrap_or("fullscreen"),
    );
    gs.filter = GamescopeFilter::parse(
        key_file
            .string(GROUP, "filter")
            .as_deref()
            .unwrap_or("default"),
    );
    gs.integer_scaling = key_file.boolean(GROUP, "integer_scaling").unwrap_or(false);
    gs.hdr = key_file.boolean(GROUP, "hdr").unwrap_or(false);
    gs.force_grab_cursor = key_file
        .boolean(GROUP, "force_grab_cursor")
        .unwrap_or(false);
    gs.extra_args = key_file
        .string(GROUP, "extra_args")
        .map(|v| v.to_string())
        .unwrap_or_default();
}

fn save_gamescope(key_file: &glib::KeyFile, gs: &GamescopeSettings) {
    const GROUP: &str = "Gamescope";
    key_file.set_boolean(GROUP, "enabled", gs.enabled);
    key_file.set_integer(GROUP, "width", gs.width as i32);
    key_file.set_integer(GROUP, "height", gs.height as i32);
    key_file.set_integer(GROUP, "game_width", gs.game_width as i32);
    key_file.set_integer(GROUP, "game_height", gs.game_height as i32);
    key_file.set_integer(GROUP, "fps", gs.fps as i32);
    key_file.set_integer(GROUP, "fps_unfocused", gs.fps_unfocused as i32);
    key_file.set_integer(GROUP, "sharpness", gs.sharpness as i32);
    key_file.set_string(GROUP, "mode", gs.mode.as_str());
    key_file.set_string(GROUP, "filter", gs.filter.as_str());
    key_file.set_boolean(GROUP, "integer_scaling", gs.integer_scaling);
    key_file.set_boolean(GROUP, "hdr", gs.hdr);
    key_file.set_boolean(GROUP, "force_grab_cursor", gs.force_grab_cursor);
    key_file.set_string(GROUP, "extra_args", gs.extra_args.as_str());
}

/// Key-file group of the values of a game's manifest-declared options.
const OPTIONS_GROUP: &str = "Options";

pub fn save_settings(game_id: &str, settings: &GameSettings) -> anyhow::Result<()> {
    let path = settings_path(game_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let key_file = glib::KeyFile::new();
    key_file.set_boolean("Game", "gamemode", settings.gamemode);
    key_file.set_string("Game", "dxvk_hud", settings.dxvk_hud.as_str());
    key_file.set_boolean("Game", "fps_unlocker", settings.fps_unlocker);
    key_file.set_integer("Game", "fps_unlocker_fps", settings.fps as i32);
    key_file.set_boolean("Game", "fps_unlocker_vsync", settings.vsync);
    key_file.set_integer(
        "Game",
        "fps_unlocker_interval",
        settings.fps_interval_ms as i32,
    );
    key_file.set_integer(
        "Game",
        "fps_unlocker_init_delay",
        settings.fps_init_delay_ms as i32,
    );
    for (id, value) in &settings.options {
        key_file.set_string(OPTIONS_GROUP, id, value);
    }
    key_file.set_boolean("Game", "fsr", settings.fsr);
    key_file.set_string("Game", "fsr_quality", settings.fsr_quality.as_str());
    // The system default (NTSync when supported, otherwise FSync) is not stored, so it keeps
    // following the machine; only an explicit different choice is written.
    if settings.sync != SyncMode::system_default() {
        key_file.set_string("Game", "sync", settings.sync.as_str());
    }
    key_file.set_boolean("Game", "wayland", settings.wayland);
    save_gamescope(&key_file, &settings.gamescope);
    key_file.set_string("Game", "launch_args", settings.launch_args.trim());
    key_file.set_string("Game", "wrapper", settings.wrapper.trim());
    key_file.set_boolean("Game", "dedicated_gpu", settings.dedicated_gpu);
    key_file.set_boolean("Game", "proton_log", settings.proton_log);
    key_file.set_string("Game", "runner", settings.runner.as_deref().unwrap_or(""));
    // The stored folder is the real one on the host, never a path that only this sandbox
    // understands; the portal path is kept next to it for as long as it is needed.
    let location = if settings.location.path.as_os_str().is_empty() {
        Location::new(settings.path.clone())
    } else {
        settings.location.clone()
    };
    key_file.set_string("Game", "path", location.path.to_string_lossy().as_ref());
    if let Some(portal) = &location.portal {
        key_file.set_string("Game", "portal_path", portal.to_string_lossy().as_ref());
    }
    for (name, value) in &settings.environment {
        if !name.is_empty() {
            key_file.set_string("Environment", name, value);
        }
    }
    key_file.save_to_file(path)?;
    Ok(())
}

/// Points every game whose runner is one of `removed` at `new_runner` instead, and returns how
/// many games were changed. Used when an update of the runners deletes the previous versions, so
/// no game is left selecting a runner that is gone.
pub fn replace_runner(removed: &[String], new_runner: &str) -> usize {
    let mut changed = 0;
    for game in crate::catalog::games() {
        let mut settings = load_settings(game.id, game_path(game.folder_name));
        let uses_removed = settings
            .runner
            .as_deref()
            .is_some_and(|runner| removed.iter().any(|name| name == runner));
        if !uses_removed {
            continue;
        }
        settings.runner = Some(new_runner.to_owned());
        // A game whose settings cannot be written keeps its old runner; the settings dialog
        // falls back to an installed runner for it the next time it is opened.
        if save_settings(game.id, &settings).is_ok() {
            changed += 1;
        }
    }
    changed
}

pub fn ensure_runner_setting(
    game_id: &str,
    folder_name: &str,
    default_runner: Option<String>,
) -> anyhow::Result<()> {
    let mut settings = load_settings(game_id, game_path(folder_name));
    if settings.runner.as_deref().unwrap_or("").is_empty() {
        settings.runner = default_runner;
    }
    save_settings(game_id, &settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Once;

    /// glib reads `XDG_DATA_HOME` once per process, so every test shares one scratch folder.
    fn scratch_data_home() -> PathBuf {
        static INIT: Once = Once::new();
        let dir = std::env::temp_dir().join(format!("ichigo-games-test-{}", std::process::id()));
        INIT.call_once(|| {
            fs::create_dir_all(&dir).unwrap();
            std::env::set_var("XDG_DATA_HOME", &dir);
        });
        dir
    }

    #[test]
    fn a_default_folder_round_trips() {
        scratch_data_home();
        let default = game_path("round-trip");
        let mut settings = load_settings("round-trip", default.clone());
        assert_eq!(settings.path, default);
        assert_eq!(settings.location, Location::new(default.clone()));
        settings.gamemode = true;
        save_settings("round-trip", &settings).unwrap();
        let loaded = load_settings("round-trip", default.clone());
        assert!(loaded.gamemode);
        assert_eq!(loaded.location.path, default);
        assert_eq!(loaded.location.portal, None);
    }

    #[test]
    fn option_values_round_trip_and_the_old_graphics_api_key_is_adopted() {
        scratch_data_home();
        let default = game_path("options");
        let mut settings = load_settings("options", default.clone());
        assert!(settings.options.is_empty());
        settings
            .options
            .insert("graphics_api".into(), "dx11".into());
        save_settings("options", &settings).unwrap();
        assert_eq!(
            load_settings("options", default.clone())
                .options
                .get("graphics_api"),
            Some(&"dx11".to_owned())
        );

        // A file written before options existed kept the value as `Game/graphics_api`.
        let file = glib::KeyFile::new();
        file.set_string("Game", "graphics_api", "DX11");
        fs::create_dir_all(settings_path("old").parent().unwrap()).unwrap();
        file.save_to_file(settings_path("old")).unwrap();
        assert_eq!(
            load_settings("old", default).options.get("graphics_api"),
            Some(&"dx11".to_owned())
        );
    }

    #[test]
    fn the_host_path_and_the_portal_path_are_stored_separately() {
        scratch_data_home();
        let default = game_path("portal");
        let reachable =
            std::env::temp_dir().join(format!("ichigo-games-portal-{}", std::process::id()));
        fs::create_dir_all(&reachable).unwrap();

        let mut settings = load_settings("portal", default.clone());
        settings.set_location(Location {
            path: PathBuf::from("/definitely/not/shared/Genshin"),
            portal: Some(reachable.clone()),
        });
        // The host path cannot be reached, the portal one can: that one is used right now.
        assert_eq!(settings.path, reachable);
        save_settings("portal", &settings).unwrap();

        let text = fs::read_to_string(settings_path("portal")).unwrap();
        assert!(
            text.contains("path=/definitely/not/shared/Genshin"),
            "{text}"
        );
        assert!(
            text.contains(&format!("portal_path={}", reachable.display())),
            "{text}"
        );

        let loaded = load_settings("portal", default.clone());
        assert_eq!(loaded.location, settings.location);
        assert_eq!(loaded.path, reachable);

        // Once the host path is reachable by itself (a permission was added), it wins and the
        // portal path is no longer needed.
        let mut shared = loaded;
        shared.set_location(Location {
            path: reachable.clone(),
            portal: Some(PathBuf::from("/run/user/1000/doc/ab12/Genshin")),
        });
        assert_eq!(shared.path, reachable);
        let _ = fs::remove_dir_all(&reachable);
    }

    #[test]
    fn saving_without_a_portal_path_drops_the_old_one() {
        scratch_data_home();
        let default = game_path("no-portal");
        let mut settings = load_settings("no-portal", default.clone());
        settings.set_location(Location {
            path: PathBuf::from("/a/b"),
            portal: Some(PathBuf::from("/run/user/1000/doc/ab12/b")),
        });
        save_settings("no-portal", &settings).unwrap();
        settings.set_location(Location::new("/c/d"));
        save_settings("no-portal", &settings).unwrap();
        let loaded = load_settings("no-portal", default);
        assert_eq!(loaded.location.path, Path::new("/c/d"));
        assert_eq!(loaded.location.portal, None);
    }

    #[test]
    fn a_stored_portal_path_without_an_answer_from_the_portal_is_left_alone() {
        scratch_data_home();
        let default = game_path("legacy");
        let legacy = "/run/user/1000/doc/ab12cd34/Genshin";
        let mut settings = load_settings("legacy", default.clone());
        settings.set_location(Location::new(legacy));
        save_settings("legacy", &settings).unwrap();
        // There is no portal in the test machine, so there is nothing to upgrade to.
        let loaded = load_settings("legacy", default);
        assert_eq!(loaded.location.path, Path::new(legacy));
        assert_eq!(loaded.location.portal, None);
        assert_eq!(migrate_stored_locations(), 0);
    }
}
