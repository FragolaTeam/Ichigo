use std::fs;
use std::path::{Path, PathBuf};

/// Application id of the Flatpak (and of the GTK application).
pub const APP_ID: &str = "io.github.FragolaTeam.Ichigo";

/// Value of the language preference that follows the system locale.
pub const SYSTEM_LANGUAGE: &str = "system";

pub fn data_dir() -> PathBuf {
    glib::user_data_dir().join("Ichigo")
}

/// The app's own folder of the Flatpak (`~/.var/app/<app id>`), as seen from the host.
pub fn launcher_dir() -> PathBuf {
    glib::home_dir().join(".var").join("app").join(APP_ID)
}

pub fn prefixes_dir() -> PathBuf {
    data_dir().join("prefixes")
}

pub fn extras_dir() -> PathBuf {
    data_dir().join("extras")
}

pub fn runners_dir() -> PathBuf {
    data_dir().join("runners")
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub(crate) fn preferences_path() -> PathBuf {
    data_dir().join("preferences.ini")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherBehavior {
    Hide,
    KeepOpen,
    Close,
}

impl LauncherBehavior {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hide => "hide",
            Self::KeepOpen => "keep-open",
            Self::Close => "close",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "keep-open" => Self::KeepOpen,
            "close" => Self::Close,
            _ => Self::Hide,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Hide => 0,
            Self::KeepOpen => 1,
            Self::Close => 2,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::KeepOpen,
            2 => Self::Close,
            _ => Self::Hide,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub theme: Theme,
    pub language: String,
    pub animated_background: bool,
    pub launcher_behavior: LauncherBehavior,
    /// Open the page of the game that was being viewed last time when the launcher starts.
    pub restore_last_game: bool,
    /// Ask before closing the launcher while a game is being installed, updated or repaired.
    pub confirm_quit_while_downloading: bool,
    /// Pause running downloads when a game starts, so they do not compete with it.
    pub pause_downloads_on_launch: bool,
    /// *Updatable runners* mode: every runner provider keeps a single, version-less prefix
    /// (`<provider>-rolling`) and a single runner that is replaced when a new version comes out.
    /// On by default; disabling it keeps one independent prefix per runner version.
    pub rolling_runners: bool,
    /// Whether the screenshot key takes a picture. When off, the launcher asks the desktop for no
    /// shortcut. On by default.
    pub screenshot_enabled: bool,
    /// Folder that holds the per-game screenshot folders, as a host path. Empty means the default
    /// (`crate::screenshot::default_directory`); read it with `screenshot::base_directory`.
    pub screenshot_directory: String,
    /// The key that takes a screenshot, in the form of `crate::screenshot::format_trigger`.
    pub screenshot_trigger: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            language: SYSTEM_LANGUAGE.to_string(),
            animated_background: true,
            launcher_behavior: LauncherBehavior::Hide,
            restore_last_game: true,
            confirm_quit_while_downloading: true,
            pause_downloads_on_launch: false,
            rolling_runners: true,
            screenshot_enabled: true,
            screenshot_directory: String::new(),
            screenshot_trigger: crate::screenshot::DEFAULT_TRIGGER.to_string(),
        }
    }
}

pub fn load_preferences() -> Preferences {
    load_preferences_from(&preferences_path())
}

/// [`load_preferences`] for any file, so the round trip can be tested without touching the user's.
fn load_preferences_from(path: &Path) -> Preferences {
    let key_file = glib::KeyFile::new();
    if key_file
        .load_from_file(path, glib::KeyFileFlags::NONE)
        .is_err()
    {
        return Preferences::default();
    }

    Preferences {
        theme: Theme::parse(
            key_file
                .string("Preferences", "theme")
                .as_deref()
                .unwrap_or("system"),
        ),
        language: key_file
            .string("Preferences", "language")
            .map(|value| value.to_string())
            .unwrap_or_else(|_| SYSTEM_LANGUAGE.to_string()),
        animated_background: key_file
            .boolean("Preferences", "animated_background")
            .unwrap_or(true),
        launcher_behavior: LauncherBehavior::parse(
            key_file
                .string("Preferences", "launcher_behavior")
                .as_deref()
                .unwrap_or("hide"),
        ),
        restore_last_game: key_file
            .boolean("Preferences", "restore_last_game")
            .unwrap_or(true),
        confirm_quit_while_downloading: key_file
            .boolean("Preferences", "confirm_quit_while_downloading")
            .unwrap_or(true),
        pause_downloads_on_launch: key_file
            .boolean("Preferences", "pause_downloads_on_launch")
            .unwrap_or(false),
        rolling_runners: key_file
            .boolean("Preferences", "rolling_runners")
            .unwrap_or(true),
        screenshot_enabled: key_file
            .boolean("Preferences", "screenshot_enabled")
            .unwrap_or(true),
        screenshot_directory: key_file
            .string("Preferences", "screenshot_directory")
            .map(|value| value.to_string())
            .unwrap_or_default(),
        // A value edited by hand into something unusable must not leave the user without a key.
        screenshot_trigger: key_file
            .string("Preferences", "screenshot_trigger")
            .map(|value| value.to_string())
            .ok()
            .filter(|value| crate::screenshot::is_valid_trigger(value))
            .unwrap_or_else(|| crate::screenshot::DEFAULT_TRIGGER.to_string()),
    }
}

pub fn save_preferences(preferences: &Preferences) -> anyhow::Result<()> {
    fs::create_dir_all(data_dir())?;
    save_preferences_to(&preferences_path(), preferences)
}

/// [`save_preferences`] for any file; the folder must exist.
fn save_preferences_to(path: &Path, preferences: &Preferences) -> anyhow::Result<()> {
    let key_file = glib::KeyFile::new();
    key_file.set_string("Preferences", "theme", preferences.theme.as_str());
    key_file.set_string("Preferences", "language", &preferences.language);
    key_file.set_boolean(
        "Preferences",
        "animated_background",
        preferences.animated_background,
    );
    key_file.set_string(
        "Preferences",
        "launcher_behavior",
        preferences.launcher_behavior.as_str(),
    );
    key_file.set_boolean(
        "Preferences",
        "restore_last_game",
        preferences.restore_last_game,
    );
    key_file.set_boolean(
        "Preferences",
        "confirm_quit_while_downloading",
        preferences.confirm_quit_while_downloading,
    );
    key_file.set_boolean(
        "Preferences",
        "pause_downloads_on_launch",
        preferences.pause_downloads_on_launch,
    );
    key_file.set_boolean(
        "Preferences",
        "rolling_runners",
        preferences.rolling_runners,
    );
    key_file.set_boolean(
        "Preferences",
        "screenshot_enabled",
        preferences.screenshot_enabled,
    );
    key_file.set_string(
        "Preferences",
        "screenshot_directory",
        &preferences.screenshot_directory,
    );
    key_file.set_string(
        "Preferences",
        "screenshot_trigger",
        &preferences.screenshot_trigger,
    );
    key_file.save_to_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder removed when the test ends, even if it fails.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("ichigo-prefs-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("scratch folder");
            Scratch(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("preferences.ini")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Every field is listed on purpose and none comes from `..Default::default()`: adding a
    /// field to `Preferences` stops this test from compiling until its round trip is covered.
    /// Each value differs from the default, so a field that `save_preferences_to` forgets to write
    /// (or `load_preferences_from` forgets to read) comes back as its default and fails the test.
    fn every_field_changed() -> Preferences {
        Preferences {
            theme: Theme::Dark,
            language: "es".to_string(),
            animated_background: false,
            launcher_behavior: LauncherBehavior::Close,
            restore_last_game: false,
            confirm_quit_while_downloading: false,
            pause_downloads_on_launch: true,
            rolling_runners: false,
            screenshot_enabled: false,
            screenshot_directory: "/mnt/shots".to_string(),
            screenshot_trigger: "CTRL+F11".to_string(),
        }
    }

    #[test]
    fn the_test_values_really_differ_from_the_defaults() {
        let (changed, default) = (every_field_changed(), Preferences::default());
        assert_ne!(changed.theme, default.theme);
        assert_ne!(changed.language, default.language);
        assert_ne!(changed.animated_background, default.animated_background);
        assert_ne!(changed.launcher_behavior, default.launcher_behavior);
        assert_ne!(changed.restore_last_game, default.restore_last_game);
        assert_ne!(
            changed.confirm_quit_while_downloading,
            default.confirm_quit_while_downloading
        );
        assert_ne!(
            changed.pause_downloads_on_launch,
            default.pause_downloads_on_launch
        );
        assert_ne!(changed.rolling_runners, default.rolling_runners);
        assert_ne!(changed.screenshot_enabled, default.screenshot_enabled);
        assert_ne!(changed.screenshot_directory, default.screenshot_directory);
        assert_ne!(changed.screenshot_trigger, default.screenshot_trigger);
    }

    #[test]
    fn every_preference_survives_a_save_and_a_load() {
        let scratch = Scratch::new("round-trip");
        let saved = every_field_changed();
        save_preferences_to(&scratch.file(), &saved).expect("save");
        assert_eq!(load_preferences_from(&scratch.file()), saved);
    }

    #[test]
    fn the_defaults_survive_a_save_and_a_load() {
        let scratch = Scratch::new("defaults");
        save_preferences_to(&scratch.file(), &Preferences::default()).expect("save");
        assert_eq!(
            load_preferences_from(&scratch.file()),
            Preferences::default()
        );
    }

    #[test]
    fn an_unusable_screenshot_key_in_the_file_falls_back_to_the_default() {
        let scratch = Scratch::new("bad-key");
        for bad in ["", "ctrl+f12", "CTRL+", "Shift_L", "F 12"] {
            fs::write(
                scratch.file(),
                format!("[Preferences]\nscreenshot_trigger={bad}\n"),
            )
            .expect("write");
            assert_eq!(
                load_preferences_from(&scratch.file()).screenshot_trigger,
                crate::screenshot::DEFAULT_TRIGGER,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let scratch = Scratch::new("missing");
        assert_eq!(
            load_preferences_from(&scratch.file()),
            Preferences::default()
        );
    }

    #[test]
    fn a_file_without_a_key_keeps_that_default() {
        let scratch = Scratch::new("partial");
        fs::write(scratch.file(), "[Preferences]\ntheme=dark\n").expect("write");
        let loaded = load_preferences_from(&scratch.file());
        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(
            Preferences {
                theme: Theme::System,
                ..loaded
            },
            Preferences::default()
        );
    }

    #[test]
    fn enum_indexes_follow_the_order_the_dialog_lists_them() {
        for (index, behavior) in [
            LauncherBehavior::Hide,
            LauncherBehavior::KeepOpen,
            LauncherBehavior::Close,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(behavior.index(), index);
            assert_eq!(LauncherBehavior::from_index(index), behavior);
            assert_eq!(LauncherBehavior::parse(behavior.as_str()), behavior);
        }
    }
}
