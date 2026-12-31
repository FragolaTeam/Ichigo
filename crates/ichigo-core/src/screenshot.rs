//! Where screenshots are saved and which key takes them: the rules only, with no GTK and no
//! capture. The capture itself (portal, shortcut) lives in the crates that can talk to the desktop.
//!
//! Layout on disk, fixed: `<base>/<game>/<game> <date time>.png`. The user chooses `<base>` (by
//! default `Pictures/Ichigo`); the per-game folder is not optional. A screenshot whose
//! game is unknown goes to [`UNKNOWN_GAME_FOLDER`], never to the base folder itself.
//!
//! The key is stored as text in the form of the freedesktop *shortcuts* specification
//! (`CTRL+ALT+F12`: modifiers in the order [`MODIFIERS`], then the X keysym name). It is only a
//! preference: the desktop owns the real shortcut, so what the user sees on the button must be
//! read back from the desktop once the capture exists.

use std::path::{Path, PathBuf};

use crate::access::HostDirs;

/// Folder, inside the pictures folder, that holds one folder per game.
pub const FOLDER_NAME: &str = "Ichigo";
/// Folder for a screenshot taken when the running game cannot be told. A folder name on disk, so
/// it is the same in every language.
pub const UNKNOWN_GAME_FOLDER: &str = "Unknown";
/// The key that takes a screenshot until the user picks another.
pub const DEFAULT_TRIGGER: &str = "F12";
/// Longest folder name we create, in characters (file systems allow 255 bytes).
const MAX_FOLDER_NAME_CHARS: usize = 80;
/// How many `(2)`, `(3)`... file names are tried before giving up on finding a free one.
const MAX_FILE_NAME_ATTEMPTS: u32 = 1000;

// ---------------------------------------------------------------------------------------------
// Folders and file names
// ---------------------------------------------------------------------------------------------

/// The folder screenshots go to unless the user chose another: `<Pictures>/Ichigo`, with
/// `Pictures` as the desktop says (also inside Flatpak, where `XDG_*` point into the app).
pub fn default_directory() -> PathBuf {
    default_directory_in(&HostDirs::detect())
}

fn default_directory_in(dirs: &HostDirs) -> PathBuf {
    dirs.user_dirs
        .iter()
        .find(|(shortcut, _)| shortcut == "xdg-pictures")
        .map(|(_, folder)| folder.clone())
        // `xdg-user-dirs` writes the folder in the user's language (`Imágenes`, `Bilder`...);
        // a folder set to the home itself is how a user turns it off.
        .filter(|folder| *folder != dirs.home)
        .unwrap_or_else(|| dirs.home.join("Pictures"))
        .join(FOLDER_NAME)
}

/// The folder that holds the per-game folders: what the user chose in the preferences, or
/// `default` when nothing was chosen. A relative path would depend on the working directory of
/// whatever process runs, so it counts as not chosen.
pub fn base_directory(configured: &str, default: &Path) -> PathBuf {
    let configured = configured.trim();
    if Path::new(configured).is_absolute() {
        PathBuf::from(configured)
    } else {
        default.to_path_buf()
    }
}

/// A safe folder (and file) name for a game: path separators, characters that file systems on
/// other platforms refuse (`: * ? " < > |`) and control characters become spaces, runs of white
/// space collapse, and dots and spaces at the ends are dropped. `Name: Subtitle` becomes
/// `Name Subtitle`. `None`, or a name that is nothing after cleaning, is [`UNKNOWN_GAME_FOLDER`].
pub fn game_folder_name(game: Option<&str>) -> String {
    let spaced: String = game
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = collapsed
        .trim_matches(['.', ' '])
        .chars()
        .take(MAX_FOLDER_NAME_CHARS)
        .collect();
    let trimmed = trimmed.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        UNKNOWN_GAME_FOLDER.to_string()
    } else {
        trimmed.to_string()
    }
}

/// `<base>/<game folder>`: where a screenshot of `game` is saved.
pub fn target_directory(base: &Path, game: Option<&str>) -> PathBuf {
    base.join(game_folder_name(game))
}

/// The file name of a screenshot: `<game> <stamp>.png`, then `<game> <stamp> (2).png`... until
/// `exists` says the name is free (two screenshots in the same second must not overwrite each
/// other). `stamp` is the local time already formatted by the caller, with no `:` (for example
/// `2026-11-15 19-54-02`).
pub fn file_name(game: Option<&str>, stamp: &str, exists: impl Fn(&str) -> bool) -> String {
    let stem = format!("{} {stamp}", game_folder_name(game));
    let mut candidate = format!("{stem}.png");
    for attempt in 2..=MAX_FILE_NAME_ATTEMPTS {
        if !exists(&candidate) {
            break;
        }
        candidate = format!("{stem} ({attempt}).png");
    }
    candidate
}

/// Whether the text of the folder box can be kept: empty (the default folder) or an absolute path.
/// Anything else would be ignored by [`base_directory`], so the preferences say so.
pub fn is_acceptable_directory(configured: &str) -> bool {
    let configured = configured.trim();
    configured.is_empty() || Path::new(configured).is_absolute()
}

/// Why a screenshot could not be filed: which step failed, on which path, and the system's reason.
#[derive(Debug)]
pub struct StoreError {
    pub step: StoreStep,
    pub path: PathBuf,
    pub source: std::io::Error,
}

/// The steps of [`store`], in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreStep {
    /// The screenshot file given by the desktop is not there.
    FindFile,
    /// The folder of the game (and the base above it) could not be created.
    CreateFolder,
    /// The file could not be put in the folder.
    PlaceFile,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.step {
            StoreStep::FindFile => "the screenshot file does not exist:",
            StoreStep::CreateFolder => "could not create the folder",
            StoreStep::PlaceFile => "could not save the screenshot as",
        };
        write!(f, "{what} {}: {}", self.path.display(), self.source)
    }
}

/// Moves the screenshot file `source` to its place: `<base>/<game>/<game> <stamp>.png`.
///
/// Folders are created here and nowhere else: `base` and the game's folder come into being with
/// the first screenshot of that game, so a user who never takes one never gets a folder, and the
/// folders of the other games wait for their own first screenshot. When `source` does not exist
/// nothing is created. Returns the final path.
///
/// The file is copied and then `source` is removed on a best effort: a source that cannot be
/// removed (a file the desktop owns) is not a failed screenshot, the copy is already in place.
pub fn store(
    base: &Path,
    game: Option<&str>,
    stamp: &str,
    source: &Path,
) -> Result<PathBuf, StoreError> {
    let fail = |step, path: &Path, source| StoreError {
        step,
        path: path.to_path_buf(),
        source,
    };
    if !source.is_file() {
        let error = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(fail(StoreStep::FindFile, source, error));
    }
    let folder = target_directory(base, game);
    std::fs::create_dir_all(&folder)
        .map_err(|error| fail(StoreStep::CreateFolder, &folder, error))?;
    let target = folder.join(file_name(game, stamp, |name| folder.join(name).exists()));
    // A rename cannot cross file systems (the portal may save on another one), and may not be
    // allowed on a file the desktop owns: copy then.
    if std::fs::rename(source, &target).is_err() {
        std::fs::copy(source, &target)
            .map_err(|error| fail(StoreStep::PlaceFile, &target, error))?;
        let _ = std::fs::remove_file(source);
    }
    make_owner_writable(&target);
    Ok(target)
}

/// The desktop saves its screenshots read-only (`0444`) and a copy keeps that; a file the user
/// cannot delete or edit without a `chmod` is not what they asked for. Only the owner's write bit
/// is added; the rest of the mode stays as it was. Best effort: a file that cannot be changed is
/// still a saved screenshot.
fn make_owner_writable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    let mut permissions = metadata.permissions();
    let mode = permissions.mode();
    if mode & 0o200 == 0 {
        permissions.set_mode(mode | 0o200);
        let _ = std::fs::set_permissions(path, permissions);
    }
}

/// Which of the running games a screenshot belongs to: the one launched last. `running` holds
/// `(game id, launch order)`, where a larger order is a later launch. `None` when none runs.
pub fn latest_launched<'a>(running: impl IntoIterator<Item = (&'a str, u64)>) -> Option<&'a str> {
    running
        .into_iter()
        .max_by_key(|(_, order)| *order)
        .map(|(id, _)| id)
}

// ---------------------------------------------------------------------------------------------
// The key
// ---------------------------------------------------------------------------------------------

/// Modifier names of a stored key, in the only order they are written.
pub const MODIFIERS: [&str; 4] = ["CTRL", "ALT", "SHIFT", "LOGO"];

/// The modifier keys held while a key is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Super / Windows key.
    pub logo: bool,
}

/// The stored form of a key press: `F12`, `CTRL+F12`, `CTRL+SHIFT+a`. `key` is the X keysym name
/// (`GdkKey::name`); letters are lower case, the shift state travels in `modifiers`.
pub fn format_trigger(key: &str, modifiers: Modifiers) -> String {
    let held = [
        modifiers.ctrl,
        modifiers.alt,
        modifiers.shift,
        modifiers.logo,
    ];
    let mut parts: Vec<&str> = MODIFIERS
        .iter()
        .zip(held)
        .filter_map(|(name, held)| held.then_some(*name))
        .collect();
    parts.push(key);
    parts.join("+")
}

/// Whether `trigger` is exactly what [`format_trigger`] writes for a usable key: canonical
/// modifier order, no repeats, and a last part that is a key and not a modifier key. A value
/// edited by hand into anything else is not trusted.
pub fn is_valid_trigger(trigger: &str) -> bool {
    let mut parts: Vec<&str> = trigger.split('+').collect();
    let Some(key) = parts.pop() else {
        return false;
    };
    let key_ok = !key.is_empty()
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !is_modifier_key(key);
    let mut order = MODIFIERS.iter();
    let modifiers_ok = parts
        .iter()
        .all(|part| order.any(|expected| expected == part));
    key_ok && modifiers_ok
}

/// The key as the button shows it: `CTRL+F12` is `Ctrl+F12`, `LOGO+a` is `Super+A`.
pub fn trigger_label(trigger: &str) -> String {
    trigger
        .split('+')
        .map(|part| match part {
            "CTRL" => "Ctrl".to_string(),
            "ALT" => "Alt".to_string(),
            "SHIFT" => "Shift".to_string(),
            "LOGO" => "Super".to_string(),
            single if single.chars().count() == 1 => single.to_uppercase(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Keys that are only a modifier or a lock: pressing one does not choose anything, the user is
/// still on the way to the real key.
pub fn is_modifier_key(name: &str) -> bool {
    const NAMES: [&str; 17] = [
        "Shift_L",
        "Shift_R",
        "Control_L",
        "Control_R",
        "Alt_L",
        "Alt_R",
        "Meta_L",
        "Meta_R",
        "Super_L",
        "Super_R",
        "Hyper_L",
        "Hyper_R",
        "ISO_Level3_Shift",
        "ISO_Level5_Shift",
        "Caps_Lock",
        "Shift_Lock",
        "Num_Lock",
    ];
    NAMES.contains(&name)
}

// ---------------------------------------------------------------------------------------------
// Choosing the key: the button that waits for a key press
// ---------------------------------------------------------------------------------------------

/// The button of the preferences that records the key. Machine 8 of `docs/STATE_MACHINES.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyCapture {
    /// Shows the current key; a click starts listening.
    #[default]
    Idle,
    /// Shows "press a key": the next key press is the new key.
    Listening,
}

/// What happened to the button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureEvent {
    Clicked,
    /// A key went down. `key` is the keysym name, in lower case for letters.
    KeyPressed {
        key: String,
        modifiers: Modifiers,
    },
    /// The button or its window lost the keyboard focus: nobody is going to press a key for it.
    FocusLost,
}

/// What to do after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureStep {
    pub state: KeyCapture,
    /// The key to store, in the form of [`format_trigger`], when this event chose one.
    pub assigned: Option<String>,
    /// The key press belonged to the button and must not reach anything else (otherwise Escape
    /// would also close the dialog).
    pub consumed: bool,
}

/// The whole behavior of the button as a pure function; the widget only draws `state` and stores
/// `assigned`.
///
/// | State | Event | Next | Stores | Consumes the key |
/// | --- | --- | --- | --- | --- |
/// | Idle | Clicked | Listening | | |
/// | Idle | key, focus lost | Idle | | |
/// | Listening | Clicked | Idle (cancel) | | |
/// | Listening | Escape without modifiers | Idle (cancel) | | yes |
/// | Listening | only a modifier key | Listening | | yes |
/// | Listening | any other key | Idle | the key | yes |
/// | Listening | focus lost | Idle | | |
pub fn step(state: KeyCapture, event: &CaptureEvent) -> CaptureStep {
    let step = |state, assigned, consumed| CaptureStep {
        state,
        assigned,
        consumed,
    };
    match (state, event) {
        (KeyCapture::Idle, CaptureEvent::Clicked) => step(KeyCapture::Listening, None, false),
        (KeyCapture::Idle, _) => step(KeyCapture::Idle, None, false),
        (KeyCapture::Listening, CaptureEvent::Clicked | CaptureEvent::FocusLost) => {
            step(KeyCapture::Idle, None, false)
        }
        (KeyCapture::Listening, CaptureEvent::KeyPressed { key, modifiers }) => {
            if key == "Escape" && *modifiers == Modifiers::default() {
                step(KeyCapture::Idle, None, true)
            } else if is_modifier_key(key) {
                step(KeyCapture::Listening, None, true)
            } else {
                step(
                    KeyCapture::Idle,
                    Some(format_trigger(key, *modifiers)),
                    true,
                )
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The shortcut registered with the desktop
// ---------------------------------------------------------------------------------------------

/// Whether the desktop has been asked for the screenshot shortcut, and what it answered. Machine 9
/// of `docs/STATE_MACHINES.md`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ShortcutPhase {
    /// Nothing asked yet (or stopped).
    #[default]
    Idle,
    /// The request to the desktop is in flight.
    Registering,
    /// The desktop accepted the shortcut. `trigger` is how the desktop describes the key it really
    /// bound, which may differ from the one the user chose here.
    Active { trigger: Option<String> },
    /// The desktop has no global shortcuts, or the user refused them. Asking again is allowed.
    Unavailable,
}

/// What happened to the registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutEvent {
    /// Register (again): see [`shortcut_change`].
    Start,
    Registered {
        trigger: Option<String>,
    },
    Failed,
    Stop,
}

/// The whole behavior of the registration as a pure function. An answer that arrives when nothing
/// was asked (`Registered` or `Failed` outside `Registering`) is stale and changes nothing.
///
/// | Phase | Event | Next |
/// | --- | --- | --- |
/// | any | Start | Registering |
/// | any | Stop | Idle |
/// | Registering | Registered | Active |
/// | Registering | Failed | Unavailable |
/// | other | Registered, Failed | unchanged |
pub fn shortcut_step(phase: &ShortcutPhase, event: &ShortcutEvent) -> ShortcutPhase {
    match (phase, event) {
        (_, ShortcutEvent::Start) => ShortcutPhase::Registering,
        (_, ShortcutEvent::Stop) => ShortcutPhase::Idle,
        (ShortcutPhase::Registering, ShortcutEvent::Registered { trigger }) => {
            ShortcutPhase::Active {
                trigger: trigger.clone(),
            }
        }
        (ShortcutPhase::Registering, ShortcutEvent::Failed) => ShortcutPhase::Unavailable,
        (other, _) => other.clone(),
    }
}

/// What to do with the registration when a game starts or the preferences are saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutChange {
    /// Ask the desktop for the shortcut (again).
    Register,
    /// End the session with the desktop.
    Stop,
    Keep,
}

/// Decides [`ShortcutChange`] from the phase, the key that was last asked for, the preferences
/// (`enabled`, `trigger`) and whether a game is running. A launcher that never starts a game never
/// asks the desktop for anything.
///
/// | Enabled | Phase | Condition | Change |
/// | --- | --- | --- | --- |
/// | no | Idle | | Keep |
/// | no | other | | Stop |
/// | yes | Idle | a game runs | Register |
/// | yes | Idle | no game | Keep |
/// | yes | other | the key changed | Register |
/// | yes | other | same key | Keep |
pub fn shortcut_change(
    phase: &ShortcutPhase,
    registered: Option<&str>,
    enabled: bool,
    trigger: &str,
    game_running: bool,
) -> ShortcutChange {
    let idle = *phase == ShortcutPhase::Idle;
    let wanted = if idle {
        game_running
    } else {
        registered != Some(trigger)
    };
    match (enabled, idle, wanted) {
        (false, false, _) => ShortcutChange::Stop,
        (true, _, true) => ShortcutChange::Register,
        _ => ShortcutChange::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(pictures: Option<&str>) -> HostDirs {
        HostDirs {
            home: PathBuf::from("/home/me"),
            uid: 1000,
            data: PathBuf::from("/home/me/.local/share"),
            config: PathBuf::from("/home/me/.config"),
            cache: PathBuf::from("/home/me/.cache"),
            state: PathBuf::from("/home/me/.local/state"),
            user_dirs: pictures
                .map(|folder| vec![("xdg-pictures".to_string(), PathBuf::from(folder))])
                .unwrap_or_default(),
        }
    }

    #[test]
    fn the_default_folder_is_ichigo_launcher_inside_the_pictures_folder() {
        assert_eq!(
            default_directory_in(&dirs(Some("/home/me/Imágenes"))),
            Path::new("/home/me/Imágenes/Ichigo")
        );
        assert_eq!(
            default_directory_in(&dirs(None)),
            Path::new("/home/me/Pictures/Ichigo")
        );
        // Any language: the folder is whatever the user's configuration says.
        for folder in ["Bilder", "Images", "Изображения", "画像"] {
            let path = format!("/home/me/{folder}");
            assert_eq!(
                default_directory_in(&dirs(Some(&path))),
                Path::new(&path).join(FOLDER_NAME)
            );
        }
        // A pictures folder set to the home itself means "none": not a place for ours.
        assert_eq!(
            default_directory_in(&dirs(Some("/home/me"))),
            Path::new("/home/me/Pictures/Ichigo")
        );
    }

    #[test]
    fn a_blank_or_relative_choice_means_the_default() {
        let default = Path::new("/home/me/Pictures/Ichigo");
        for configured in ["", "   ", "relative/folder", "./here", "~/Pictures"] {
            assert_eq!(
                base_directory(configured, default),
                default,
                "{configured:?}"
            );
        }
        assert_eq!(
            base_directory("/mnt/games/shots", default),
            Path::new("/mnt/games/shots")
        );
        assert_eq!(
            base_directory("  /mnt/games/shots  ", default),
            Path::new("/mnt/games/shots"),
            "surrounding spaces are not part of the path"
        );
    }

    #[test]
    fn game_folder_names_are_safe_and_readable() {
        let cases: [(Option<&str>, &str); 14] = [
            (Some("Genshin Impact"), "Genshin Impact"),
            (Some("Honkai: Star Rail"), "Honkai Star Rail"),
            (Some("Zenless Zone Zero"), "Zenless Zone Zero"),
            (Some("a/b\\c"), "a b c"),
            (Some("  spaced   out  "), "spaced out"),
            (Some("..hidden.."), "hidden"),
            (Some("../../etc"), "etc"),
            (Some("what?*\"<>|"), "what"),
            (Some("tab\tnew\nline"), "tab new line"),
            (Some("日本語 ゲーム"), "日本語 ゲーム"),
            (Some(""), UNKNOWN_GAME_FOLDER),
            (Some("///"), UNKNOWN_GAME_FOLDER),
            (Some(".."), UNKNOWN_GAME_FOLDER),
            (None, UNKNOWN_GAME_FOLDER),
        ];
        for (game, expected) in cases {
            assert_eq!(game_folder_name(game), expected, "{game:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut_without_leaving_a_trailing_dot_or_space() {
        let long = format!("{} end", "x".repeat(MAX_FOLDER_NAME_CHARS - 2));
        let name = game_folder_name(Some(&long));
        assert!(name.chars().count() <= MAX_FOLDER_NAME_CHARS);
        assert!(!name.ends_with(' ') && !name.ends_with('.'), "{name:?}");
    }

    #[test]
    fn a_name_can_never_leave_its_folder() {
        for hostile in ["..", "../x", "a/../../b", "/abs", "C:\\x", "x/.."] {
            let target = target_directory(Path::new("/base"), Some(hostile));
            assert_eq!(target.parent(), Some(Path::new("/base")), "{hostile}");
            assert!(
                !target.components().any(|c| c.as_os_str() == ".."),
                "{hostile}"
            );
        }
    }

    #[test]
    fn screenshots_go_to_one_folder_per_game() {
        assert_eq!(
            target_directory(Path::new("/pics/Ichigo"), Some("Genshin Impact")),
            Path::new("/pics/Ichigo/Genshin Impact")
        );
        assert_eq!(
            target_directory(Path::new("/pics/Ichigo"), None),
            Path::new("/pics/Ichigo/Unknown")
        );
    }

    #[test]
    fn file_names_carry_the_game_and_never_overwrite() {
        let stamp = "2026-11-15 19-54-02";
        assert_eq!(
            file_name(Some("Genshin Impact"), stamp, |_| false),
            "Genshin Impact 2026-11-15 19-54-02.png"
        );
        let taken = ["Genshin Impact 2026-11-15 19-54-02.png"];
        assert_eq!(
            file_name(Some("Genshin Impact"), stamp, |n| taken.contains(&n)),
            "Genshin Impact 2026-11-15 19-54-02 (2).png"
        );
        let taken = [
            "Unknown 2026-11-15 19-54-02.png",
            "Unknown 2026-11-15 19-54-02 (2).png",
        ];
        assert_eq!(
            file_name(None, stamp, |n| taken.contains(&n)),
            "Unknown 2026-11-15 19-54-02 (3).png"
        );
    }

    #[test]
    fn looking_for_a_free_name_always_ends() {
        let name = file_name(Some("G"), "s", |_| true);
        assert_eq!(name, format!("G s ({MAX_FILE_NAME_ATTEMPTS}).png"));
    }

    #[test]
    fn triggers_are_written_in_one_canonical_form() {
        let none = Modifiers::default();
        assert_eq!(format_trigger("F12", none), "F12");
        assert_eq!(
            format_trigger("F12", Modifiers { ctrl: true, ..none }),
            "CTRL+F12"
        );
        let all = Modifiers {
            ctrl: true,
            alt: true,
            shift: true,
            logo: true,
        };
        assert_eq!(format_trigger("a", all), "CTRL+ALT+SHIFT+LOGO+a");
        assert_eq!(
            format_trigger(
                "Print",
                Modifiers {
                    logo: true,
                    alt: true,
                    ..none
                }
            ),
            "ALT+LOGO+Print"
        );
    }

    #[test]
    fn only_what_format_trigger_writes_is_a_valid_trigger() {
        for valid in [
            "F12",
            "Print",
            "a",
            "CTRL+F12",
            "CTRL+ALT+SHIFT+LOGO+a",
            "ALT+KP_0",
            DEFAULT_TRIGGER,
        ] {
            assert!(is_valid_trigger(valid), "{valid}");
        }
        for invalid in [
            "",
            "+",
            "F12+",
            "+F12",
            "CTRL+",
            "CTRL+CTRL+F12",
            "ALT+CTRL+F12",
            "CTRL+Shift_L",
            "Shift_L",
            "ctrl+F12",
            "F 12",
            "F12 ",
            "F-12",
            "NUM+F12",
        ] {
            assert!(!is_valid_trigger(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn the_button_shows_a_readable_key() {
        assert_eq!(trigger_label("F12"), "F12");
        assert_eq!(trigger_label("CTRL+SHIFT+F12"), "Ctrl+Shift+F12");
        assert_eq!(trigger_label("LOGO+a"), "Super+A");
        assert_eq!(trigger_label("ALT+Print"), "Alt+Print");
    }

    #[test]
    fn modifier_keys_are_recognised_by_their_keysym_name() {
        for name in [
            "Shift_L",
            "Control_R",
            "Alt_L",
            "Super_L",
            "ISO_Level3_Shift",
            "Caps_Lock",
        ] {
            assert!(is_modifier_key(name), "{name}");
        }
        for name in ["F12", "a", "Escape", "Print", "Return"] {
            assert!(!is_modifier_key(name), "{name}");
        }
    }

    fn pressed(key: &str, modifiers: Modifiers) -> CaptureEvent {
        CaptureEvent::KeyPressed {
            key: key.to_string(),
            modifiers,
        }
    }

    /// Every row of the table in the documentation of [`step`].
    #[test]
    fn key_capture_truth_table() {
        use CaptureEvent::{Clicked, FocusLost};
        use KeyCapture::{Idle, Listening};
        let none = Modifiers::default();
        let ctrl = Modifiers { ctrl: true, ..none };
        // (state, event, next state, stores, consumes the key)
        let cases: Vec<(KeyCapture, CaptureEvent, KeyCapture, Option<&str>, bool)> = vec![
            (Idle, Clicked, Listening, None, false),
            (Idle, pressed("F12", none), Idle, None, false),
            (Idle, pressed("Escape", none), Idle, None, false),
            (Idle, FocusLost, Idle, None, false),
            (Listening, Clicked, Idle, None, false),
            (Listening, FocusLost, Idle, None, false),
            (Listening, pressed("Escape", none), Idle, None, true),
            (Listening, pressed("Shift_L", none), Listening, None, true),
            (Listening, pressed("Control_L", ctrl), Listening, None, true),
            (Listening, pressed("F11", none), Idle, Some("F11"), true),
            (
                Listening,
                pressed("F12", ctrl),
                Idle,
                Some("CTRL+F12"),
                true,
            ),
            (Listening, pressed("Print", none), Idle, Some("Print"), true),
            // Escape with a modifier is a real choice, not a cancel.
            (
                Listening,
                pressed("Escape", ctrl),
                Idle,
                Some("CTRL+Escape"),
                true,
            ),
        ];
        for (state, event, next, stores, consumes) in cases {
            let got = step(state, &event);
            assert_eq!(
                got,
                CaptureStep {
                    state: next,
                    assigned: stores.map(str::to_string),
                    consumed: consumes
                },
                "{state:?} + {event:?}"
            );
        }
    }

    /// Every branch of [`shortcut_change`].
    #[test]
    fn shortcut_change_truth_table() {
        use ShortcutChange::{Keep, Register, Stop};
        use ShortcutPhase::{Active, Idle, Registering, Unavailable};
        let active = Active { trigger: None };
        // (phase, registered key, enabled, game running, change)
        let cases = [
            (&Idle, None, true, true, Register),
            (&Idle, None, true, false, Keep),
            (&Idle, None, false, true, Keep),
            (&Idle, None, false, false, Keep),
            (&Registering, Some("F12"), false, true, Stop),
            (&active, Some("F12"), false, false, Stop),
            (&Unavailable, Some("F12"), false, true, Stop),
            (&Registering, Some("F12"), true, true, Keep),
            (&active, Some("F12"), true, false, Keep),
            (&Unavailable, Some("F12"), true, true, Keep),
            (&active, Some("F11"), true, false, Register),
            (&Unavailable, Some("F11"), true, true, Register),
        ];
        for (phase, registered, enabled, running, expected) in cases {
            assert_eq!(
                shortcut_change(phase, registered, enabled, "F12", running),
                expected,
                "{phase:?} {registered:?} enabled={enabled} running={running}"
            );
        }
    }

    /// A directory that does not exist yet, unique to one test, removed at the end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("ichigo-screenshot-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            Scratch(root)
        }

        fn file(&self, name: &str) -> PathBuf {
            std::fs::create_dir_all(&self.0).expect("scratch");
            let path = self.0.join(name);
            std::fs::write(&path, b"png").expect("write");
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_folder_box_takes_nothing_or_an_absolute_path() {
        for good in ["", "   ", "/", "/mnt/games/shots", "  /mnt/x  "] {
            assert!(is_acceptable_directory(good), "{good:?}");
        }
        for bad in ["shots", "./shots", "~/Pictures", "C:\\shots"] {
            assert!(!is_acceptable_directory(bad), "{bad:?}");
        }
    }

    #[test]
    fn no_folder_exists_until_the_first_screenshot_of_that_game() {
        let scratch = Scratch::new("lazy");
        let base = scratch.0.join("Pictures").join(FOLDER_NAME);
        let source = scratch.file("portal.png");
        assert!(!base.exists(), "nothing is created by choosing a folder");

        let first = store(
            &base,
            Some("Genshin Impact"),
            "2026-11-15 20-00-00",
            &source,
        )
        .expect("stored");
        assert_eq!(
            first,
            base.join("Genshin Impact")
                .join("Genshin Impact 2026-11-15 20-00-00.png")
        );
        assert_eq!(std::fs::read(&first).expect("read"), b"png");
        assert!(!source.exists(), "the portal file was moved, not copied");

        // The base and Genshin's folder exist; no other game has a folder yet.
        let folders: Vec<_> = std::fs::read_dir(&base)
            .expect("base")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(folders, vec![std::ffi::OsString::from("Genshin Impact")]);

        // The first screenshot of another game creates only that game's folder.
        let other = scratch.file("portal2.png");
        store(
            &base,
            Some("Honkai: Star Rail"),
            "2026-11-15 20-00-01",
            &other,
        )
        .expect("stored");
        let mut folders: Vec<_> = std::fs::read_dir(&base)
            .expect("base")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        folders.sort();
        assert_eq!(folders, ["Genshin Impact", "Honkai Star Rail"]);
    }

    #[test]
    fn an_unknown_game_goes_to_the_fallback_folder() {
        let scratch = Scratch::new("unknown");
        let base = scratch.0.join("shots");
        let source = scratch.file("portal.png");
        let stored = store(&base, None, "t", &source).expect("stored");
        assert_eq!(stored, base.join(UNKNOWN_GAME_FOLDER).join("Unknown t.png"));
    }

    #[test]
    fn a_read_only_original_gives_a_file_the_user_can_manage() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("read-only");
        let source = scratch.file("portal.png");
        std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o444)).expect("chmod");
        let stored = store(&scratch.0.join("shots"), Some("G"), "t", &source).expect("stored");
        let mode = std::fs::metadata(&stored)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o644, "owner write added, the rest as it was");
    }

    #[test]
    fn a_missing_screenshot_file_creates_nothing() {
        let scratch = Scratch::new("missing");
        let base = scratch.0.join("shots");
        let error = store(&base, Some("G"), "t", &scratch.0.join("nope.png")).expect_err("no file");
        assert_eq!(error.step, StoreStep::FindFile);
        assert_eq!(error.source.kind(), std::io::ErrorKind::NotFound);
        assert!(!base.exists());
    }

    #[test]
    fn two_screenshots_in_the_same_second_both_survive() {
        let scratch = Scratch::new("same-second");
        let base = scratch.0.join("shots");
        let a = store(&base, Some("G"), "t", &scratch.file("a.png")).expect("a");
        let b = store(&base, Some("G"), "t", &scratch.file("b.png")).expect("b");
        assert_ne!(a, b);
        assert!(a.exists() && b.exists());
        assert_eq!(b.file_name().and_then(|n| n.to_str()), Some("G t (2).png"));
    }

    #[test]
    fn a_base_that_is_a_file_is_an_error_not_a_panic() {
        let scratch = Scratch::new("base-is-file");
        let not_a_folder = scratch.file("file");
        let error =
            store(&not_a_folder, Some("G"), "t", &scratch.file("a.png")).expect_err("fails");
        assert_eq!(
            error.step,
            StoreStep::CreateFolder,
            "says which step failed"
        );
        assert!(
            error.to_string().contains("could not create the folder"),
            "{error}"
        );
    }

    #[test]
    fn the_screenshot_belongs_to_the_game_launched_last() {
        assert_eq!(latest_launched([]), None);
        assert_eq!(
            latest_launched([("genshin-impact", 4)]),
            Some("genshin-impact")
        );
        assert_eq!(
            latest_launched([("genshin-impact", 4), ("honkai-star-rail", 9), ("zzz", 7)]),
            Some("honkai-star-rail"),
            "the order is the launch order, not the name and not the position"
        );
    }

    /// Every row of the table in the documentation of [`shortcut_step`].
    #[test]
    fn shortcut_phase_truth_table() {
        use ShortcutEvent::{Failed, Registered, Start, Stop};
        use ShortcutPhase::{Active, Idle, Registering, Unavailable};
        let key = || Some("Press F12".to_string());
        let active = Active { trigger: key() };
        let cases: Vec<(ShortcutPhase, ShortcutEvent, ShortcutPhase)> = vec![
            (Idle, Start, Registering),
            (Registering, Start, Registering),
            (active.clone(), Start, Registering),
            (Unavailable, Start, Registering),
            (Idle, Stop, Idle),
            (Registering, Stop, Idle),
            (active.clone(), Stop, Idle),
            (Unavailable, Stop, Idle),
            (Registering, Registered { trigger: key() }, active.clone()),
            (
                Registering,
                Registered { trigger: None },
                Active { trigger: None },
            ),
            (Registering, Failed, Unavailable),
            // Stale answers change nothing.
            (Idle, Registered { trigger: key() }, Idle),
            (Idle, Failed, Idle),
            (active.clone(), Failed, active.clone()),
            (active.clone(), Registered { trigger: None }, active.clone()),
            (Unavailable, Registered { trigger: key() }, Unavailable),
            (Unavailable, Failed, Unavailable),
        ];
        for (phase, event, next) in cases {
            assert_eq!(shortcut_step(&phase, &event), next, "{phase:?} + {event:?}");
        }
    }

    #[test]
    fn whatever_the_button_stores_is_a_valid_trigger() {
        let none = Modifiers::default();
        for key in ["F1", "F12", "Print", "a", "space", "KP_Enter", "Tab"] {
            let got = step(KeyCapture::Listening, &pressed(key, none));
            assert!(is_valid_trigger(&got.assigned.expect("stored")), "{key}");
        }
    }
}
