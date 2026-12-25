//! Game folder handling in the interface: what cannot work and why, the one-click fixes, and the
//! folder row of the game settings (choosing a folder).

use adw::prelude::*;
use gtk::{gio, Entry, FileDialog};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use ichigo_core::access::Location;
use ichigo_games::library::GameSettings;
use ichigo_launcher::{GameLauncher, LocationCheck, Purpose};
use ichigo_locale::fl;

/// Checks the folder of `settings` for `purpose`. When it cannot work, tells the user why (with
/// the fix) and returns `false`, so the caller stops instead of failing later and obscurely.
pub(crate) fn ensure_usable(
    parent: &impl IsA<gtk::Widget>,
    settings: &GameSettings,
    purpose: Purpose,
) -> bool {
    let check = GameLauncher::check_location(settings, purpose);
    if check.is_ok() {
        return true;
    }
    present_location_problem(parent, &check);
    false
}

fn copy_to_clipboard(widget: &gtk::Widget, text: &str) {
    widget.clipboard().set_text(text);
}

/// Explains why the folder cannot be used; offers to copy the command that fixes it, if any.
pub(crate) fn present_location_problem(parent: &impl IsA<gtk::Widget>, check: &LocationCheck) {
    let Some(problem) = check.problem() else {
        return;
    };
    let dialog = adw::AlertDialog::new(Some(&fl!("location-dialog-title")), Some(&problem));
    dialog.add_response("close", &fl!("common-close"));
    dialog.set_close_response("close");
    dialog.set_default_response(Some("close"));
    let command = check.command();
    if command.is_some() {
        dialog.add_response("copy", &fl!("location-copy-command"));
        dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("copy"));
    }
    let widget: gtk::Widget = parent.as_ref().clone();
    dialog.choose(Some(parent), None::<&gio::Cancellable>, move |response| {
        if let (true, Some(command)) = (response.as_str() == "copy", command) {
            copy_to_clipboard(&widget, &command);
        }
    });
}

/// A folder was just chosen and it cannot be used. The user can pick another one, or keep it
/// (for example to fix the permission right after). "Copy command" copies the fix and keeps it.
fn confirm_picked_folder(
    parent: &adw::Dialog,
    check: &LocationCheck,
    on_keep: impl FnOnce() + 'static,
    on_other: impl FnOnce() + 'static,
) {
    let problem = check.problem().unwrap_or_default();
    let dialog = adw::AlertDialog::new(
        Some(&fl!("location-dialog-picked")),
        Some(&fl!("location-dialog-picked-detail", problem = problem)),
    );
    dialog.add_response("other", &fl!("location-choose-another"));
    dialog.add_response("keep", &fl!("location-keep"));
    let command = check.command();
    if command.is_some() {
        dialog.add_response("copy", &fl!("location-copy-command"));
        dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    }
    dialog.set_default_response(Some("other"));
    dialog.set_close_response("other");
    let widget: gtk::Widget = parent.clone().upcast();
    dialog.choose(
        Some(parent),
        None::<&gio::Cancellable>,
        move |response| match response.as_str() {
            "keep" => on_keep(),
            "copy" => {
                if let Some(command) = command {
                    copy_to_clipboard(&widget, &command);
                }
                on_keep();
            }
            _ => on_other(),
        },
    );
}

/// Banner of the game page that shows up when the game folder cannot be used.
#[derive(Clone)]
pub(crate) struct LocationBanner {
    banner: adw::Banner,
    check: Rc<RefCell<Option<LocationCheck>>>,
}

impl LocationBanner {
    pub(crate) fn new(parent: &adw::ApplicationWindow) -> Self {
        let banner = adw::Banner::new("");
        banner.set_button_label(Some(&fl!("location-banner-details")));
        banner.set_revealed(false);
        banner.set_halign(gtk::Align::Center);
        banner.set_valign(gtk::Align::Start);
        banner.set_margin_top(76);
        let check: Rc<RefCell<Option<LocationCheck>>> = Rc::new(RefCell::new(None));
        {
            let check = check.clone();
            let parent = parent.clone();
            banner.connect_button_clicked(move |_| {
                if let Some(check) = check.borrow().as_ref() {
                    present_location_problem(&parent, check);
                }
            });
        }
        Self { banner, check }
    }

    pub(crate) fn widget(&self) -> &adw::Banner {
        &self.banner
    }

    /// Shows the banner for a folder that cannot be used, hides it for one that can.
    pub(crate) fn update(&self, check: LocationCheck) {
        match check.headline() {
            Some(headline) => {
                self.banner.set_title(&headline);
                self.banner.set_revealed(true);
            }
            None => self.banner.set_revealed(false),
        }
        *self.check.borrow_mut() = Some(check);
    }
}

/// The folder row of the game settings: what is shown, what will be stored, and how to change it.
#[derive(Clone)]
pub(crate) struct FolderChoice {
    entry: Entry,
    row: adw::ActionRow,
    location: Rc<RefCell<Location>>,
}

impl FolderChoice {
    pub(crate) fn new(entry: Entry, row: adw::ActionRow, location: Location) -> Self {
        entry.set_text(&location.path.to_string_lossy());
        let choice = Self {
            entry,
            row,
            location: Rc::new(RefCell::new(location)),
        };
        choice.refresh();
        choice
    }

    /// The folder as it will be stored.
    pub(crate) fn location(&self) -> Location {
        self.location.borrow().clone()
    }

    /// The path this process has to open to reach the folder right now.
    pub(crate) fn current(&self) -> PathBuf {
        self.location.borrow().effective()
    }

    fn apply(&self, location: Location) {
        self.entry.set_text(&location.path.to_string_lossy());
        *self.location.borrow_mut() = location;
        self.refresh();
    }

    /// Shows under the row whether the folder works.
    fn refresh(&self) {
        let location = self.location();
        let check = LocationCheck::new(location.diagnose(), Purpose::Install);
        match check.headline() {
            Some(headline) => {
                self.row.set_subtitle(&headline);
                self.row.set_tooltip_text(check.problem().as_deref());
                self.row.add_css_class("error");
            }
            None => {
                let note = check
                    .report()
                    .via_portal
                    .then(|| fl!("location-status-portal"));
                self.row.set_subtitle(note.as_deref().unwrap_or(""));
                self.row.set_tooltip_text(check.note().as_deref());
                self.row.remove_css_class("error");
            }
        }
    }

    /// Opens the folder chooser. A folder the sandbox does not share is shared by the chooser
    /// itself (through the portal), which is why this is the way to add a folder.
    pub(crate) fn pick(&self, dialog: &adw::Dialog) {
        let chooser = FileDialog::builder()
            .title(fl!("settings-location-dialog"))
            .accept_label("Select")
            .build();
        let current = self.current();
        let start = current
            .parent()
            .filter(|parent| parent.is_dir())
            .or_else(|| current.is_dir().then_some(current.as_path()));
        if let Some(start) = start {
            chooser.set_initial_folder(Some(&gio::File::for_path(start)));
        }
        let (this, dialog_for_result) = (self.clone(), dialog.clone());
        // AdwDialog is a widget inside its parent window, not a GtkWindow itself.
        let root = dialog.root();
        let parent_window = root
            .as_ref()
            .and_then(|root| root.downcast_ref::<gtk::Window>());
        chooser.select_folder(parent_window, None::<&gio::Cancellable>, move |result| {
            if let Some(path) = result.ok().and_then(|file| file.path()) {
                this.consider(&dialog_for_result, Location::from_picked(&path));
            }
        });
    }

    /// Takes `location` when it works; otherwise asks what to do about it.
    fn consider(&self, dialog: &adw::Dialog, location: Location) {
        let check = LocationCheck::new(location.diagnose(), Purpose::Install);
        if check.is_ok() {
            self.apply(location);
            return;
        }
        let keep = {
            let this = self.clone();
            move || this.apply(location)
        };
        let other = {
            let (this, dialog) = (self.clone(), dialog.clone());
            move || this.pick(&dialog)
        };
        confirm_picked_folder(dialog, &check, keep, other);
    }
}
