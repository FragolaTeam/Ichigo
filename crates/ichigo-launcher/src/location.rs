//! What the game folder allows, in words the user can act on.
//!
//! [`ichigo_core::access`] decides *what* is wrong with a folder; this turns the answer into the
//! message and the fix shown to the user, in the interface language. The same check backs the
//! warning on the game page, the notice when a folder is picked, and the refusal to start an
//! install or a game that could only fail later in a confusing way.

use std::path::Path;

use ichigo_core::access::{self, Grant, Report, Status};
use ichigo_games::library::GameSettings;
use ichigo_locale::fl;

use crate::GameLauncher;

/// What the folder is going to be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Start the game: the folder must exist and be writable (the game writes its own files).
    Play,
    /// Install, update or repair: the folder may still have to be created.
    Install,
}

/// The state of a game folder for a purpose, with the words to explain it.
#[derive(Debug, Clone)]
pub struct LocationCheck {
    report: Report,
    purpose: Purpose,
}

impl LocationCheck {
    pub fn new(report: Report, purpose: Purpose) -> Self {
        Self { report, purpose }
    }

    /// The folder is fine for the purpose.
    pub fn is_ok(&self) -> bool {
        match self.purpose {
            Purpose::Play => self.report.is_ready(),
            Purpose::Install => self.report.is_installable(),
        }
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    fn path_text(&self) -> String {
        self.report.display_path().display().to_string()
    }

    /// One line that names the problem, for a banner. `None` when the folder is fine.
    pub fn headline(&self) -> Option<String> {
        if self.is_ok() {
            return None;
        }
        Some(match &self.report.status {
            Status::OutsideSandbox | Status::OtherAppData { .. } => {
                fl!("location-headline-outside")
            }
            Status::ReadOnly => fl!("location-headline-readonly"),
            _ => fl!("location-headline-unusable"),
        })
    }

    /// The complete explanation, with what to do about it. `None` when the folder is fine.
    pub fn problem(&self) -> Option<String> {
        if self.is_ok() {
            return None;
        }
        let path = self.path_text();
        let text = match &self.report.status {
            Status::Empty => fl!("location-empty"),
            Status::NotAbsolute => fl!("location-not-absolute", path = path),
            Status::Missing => fl!("location-missing", path = path),
            Status::NotADirectory => fl!("location-not-directory", path = path),
            Status::PermissionDenied => fl!("location-denied", path = path),
            Status::OutsideSandbox => fl!("location-outside-sandbox", path = path),
            Status::OtherAppData { app } => {
                fl!("location-other-app", path = path, app = app.clone())
            }
            Status::ReadOnly if self.report.grant == Some(Grant::ReadOnly) => {
                fl!("location-readonly-flatpak", path = path)
            }
            Status::ReadOnly => fl!("location-readonly", path = path),
            // `Ready` never reaches here: `is_ok` is true.
            Status::Ready => return None,
        };
        Some(match self.command() {
            Some(command) => format!(
                "{text}\n\n{}",
                fl!("location-fix-command", command = command)
            ),
            None => text,
        })
    }

    /// The `flatpak override` command that fixes the problem, when that is the fix.
    pub fn command(&self) -> Option<String> {
        self.report.override_command()
    }

    /// A remark about a folder that works: it is reached through the file chooser's portal.
    pub fn note(&self) -> Option<String> {
        if !self.is_ok() || !self.report.via_portal {
            return None;
        }
        Some(match &self.report.host_path {
            Some(host) => fl!(
                "location-portal-note",
                command = access::override_command(host)
            ),
            None => fl!("location-portal-note-plain"),
        })
    }
}

impl GameLauncher {
    /// Looks at the folder of `settings` as the launcher will use it.
    pub fn check_location(settings: &GameSettings, purpose: Purpose) -> LocationCheck {
        LocationCheck::new(settings.diagnose_location(), purpose)
    }

    /// The same for a folder that is not stored yet (the one just picked in the settings).
    pub fn check_folder(path: &Path, purpose: Purpose) -> LocationCheck {
        LocationCheck::new(access::diagnose(path), purpose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn report(status: Status) -> Report {
        Report {
            path: PathBuf::from("/home/me/Games/Genshin"),
            status,
            via_portal: false,
            host_path: None,
            grant: None,
            creatable: false,
        }
    }

    #[test]
    fn a_ready_folder_has_nothing_to_say() {
        let check = LocationCheck::new(report(Status::Ready), Purpose::Play);
        assert!(check.is_ok());
        assert!(check.problem().is_none());
        assert!(check.headline().is_none());
        assert!(check.note().is_none());
    }

    #[test]
    fn a_missing_folder_blocks_playing_but_not_installing_when_it_can_be_created() {
        let mut missing = report(Status::Missing);
        assert!(!LocationCheck::new(missing.clone(), Purpose::Install).is_ok());
        missing.creatable = true;
        assert!(LocationCheck::new(missing.clone(), Purpose::Install).is_ok());
        let play = LocationCheck::new(missing, Purpose::Play);
        assert!(!play.is_ok());
        assert!(play.problem().unwrap().contains("/home/me/Games/Genshin"));
    }

    #[test]
    fn every_blocking_status_explains_itself_with_the_path() {
        ichigo_locale::init("en");
        let statuses = [
            Status::OutsideSandbox,
            Status::OtherAppData {
                app: "moe.launcher.x".into(),
            },
            Status::ReadOnly,
            Status::PermissionDenied,
            Status::Missing,
            Status::NotADirectory,
            Status::NotAbsolute,
        ];
        for status in statuses {
            let check = LocationCheck::new(report(status.clone()), Purpose::Play);
            let problem = check.problem().unwrap_or_default();
            assert!(
                problem.contains("/home/me/Games/Genshin"),
                "{status:?}: {problem}"
            );
            assert!(
                !problem.starts_with("location-"),
                "{status:?} has no text: {problem}"
            );
            assert!(check.headline().is_some());
        }
        let empty = LocationCheck::new(report(Status::Empty), Purpose::Play);
        assert!(!empty.problem().unwrap().starts_with("location-"));
    }

    #[test]
    fn the_command_goes_on_its_own_line() {
        ichigo_locale::init("en");
        let text = fl!(
            "location-fix-command",
            command = "flatpak override x".to_string()
        );
        assert!(text.ends_with("\nflatpak override x"), "{text:?}");
    }

    #[test]
    fn the_other_apps_name_is_in_its_message() {
        ichigo_locale::init("en");
        let check = LocationCheck::new(
            report(Status::OtherAppData {
                app: "moe.launcher.x".into(),
            }),
            Purpose::Play,
        );
        assert!(check.problem().unwrap().contains("moe.launcher.x"));
    }

    #[test]
    fn a_portal_folder_that_works_carries_a_note() {
        ichigo_locale::init("en");
        let mut ready = report(Status::Ready);
        ready.via_portal = true;
        let note = LocationCheck::new(ready, Purpose::Play).note().unwrap();
        assert!(!note.starts_with("location-"), "{note}");
    }
}
