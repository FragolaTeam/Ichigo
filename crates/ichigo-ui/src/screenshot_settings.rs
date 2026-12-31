//! The "Screenshots" group of the launcher preferences: the on/off switch, the folder that holds
//! the per-game folders, and the button that records the key which takes a screenshot (click it, press a key).
//!
//! Only drawing and wiring live here. The rules (folder names, what a key is, what the button
//! does with each event) are in `ichigo_core::screenshot`, with tests.

use adw::prelude::*;
use gtk::{gdk, gio, glib, Align, Button, Entry, Switch};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ichigo_core::access::Location;
use ichigo_core::screenshot::{self, CaptureEvent, KeyCapture, Modifiers};
use ichigo_core::settings::Preferences;
use ichigo_locale::fl;

/// What the user chose in the group. It holds no widget that leads back to the dialog (the key
/// button is referenced weakly), so the handler that saves the preferences can keep it without
/// keeping the dialog alive.
pub(crate) struct ScreenshotChoice {
    enabled: Rc<Cell<bool>>,
    directory: Rc<RefCell<String>>,
    key: Rc<KeyControl>,
}

impl ScreenshotChoice {
    pub(crate) fn enabled(&self) -> bool {
        self.enabled.get()
    }

    /// The folder to store: empty while the default is in use.
    pub(crate) fn directory(&self) -> String {
        self.directory.borrow().clone()
    }

    pub(crate) fn trigger(&self) -> String {
        self.key.trigger.borrow().clone()
    }
}

/// The group to add to the preferences page, and the choice it edits.
pub(crate) fn screenshots_group(
    dialog: &adw::PreferencesDialog,
    preferences: &Preferences,
) -> (adw::PreferencesGroup, ScreenshotChoice) {
    let group = adw::PreferencesGroup::new();
    group.set_title(&fl!("preferences-screenshots"));
    let enabled = Rc::new(Cell::new(preferences.screenshot_enabled));
    let switch = Switch::new();
    switch.set_active(enabled.get());
    switch.connect_active_notify({
        let enabled = enabled.clone();
        move |switch| enabled.set(switch.is_active())
    });
    group.add(&crate::menu::switch_row(
        &fl!("preferences-screenshots-enabled-title"),
        &fl!("preferences-screenshots-enabled-subtitle"),
        &switch,
    ));
    let directory = Rc::new(RefCell::new(preferences.screenshot_directory.clone()));
    let folder_row = folder_row(&directory);
    let (key_row, key) = key_row(dialog, &preferences.screenshot_trigger);
    for row in [&folder_row, &key_row] {
        // Nothing to set up while no key takes screenshots.
        switch
            .bind_property("active", row, "sensitive")
            .sync_create()
            .build();
        group.add(row);
    }
    (
        group,
        ScreenshotChoice {
            enabled,
            directory,
            key,
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Folder
// ---------------------------------------------------------------------------------------------

fn folder_row(directory: &Rc<RefCell<String>>) -> adw::ActionRow {
    // Same shape as the folder of a game: a box with the path, which can be typed or pasted, and
    // a button that opens the folder chooser. An empty box means the default folder, which the
    // box shows as its placeholder.
    let entry = Entry::new();
    entry.set_width_chars(30);
    entry.set_max_width_chars(30);
    entry.set_placeholder_text(Some(&screenshot::default_directory().to_string_lossy()));
    entry.set_text(&directory.borrow());
    let browse = Button::from_icon_name("folder-open-symbolic");
    browse.set_valign(Align::Center);
    browse.set_tooltip_text(Some(&fl!("preferences-screenshots-folder-choose")));
    let path_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    path_box.append(&entry);
    path_box.append(&browse);

    let row = adw::ActionRow::new();
    row.set_title(&fl!("preferences-screenshots-folder-title"));
    row.add_suffix(&path_box);
    path_box.set_valign(Align::Center);
    show_folder_problem(&row, &directory.borrow());

    // The row belongs to the entry's window, and the handler belongs to the entry: a weak
    // reference to the row keeps that from being a cycle.
    entry.connect_changed({
        let (directory, row) = (directory.clone(), row.downgrade());
        move |entry| {
            *directory.borrow_mut() = entry.text().trim().to_string();
            if let Some(row) = row.upgrade() {
                show_folder_problem(&row, &directory.borrow());
            }
        }
    });
    browse.connect_clicked({
        let (directory, entry) = (directory.clone(), entry.downgrade());
        move |button| {
            let chooser = gtk::FileDialog::builder()
                .title(fl!("preferences-screenshots-folder-choose"))
                .build();
            // The folder may not exist yet (it is created with the first screenshot): start at the
            // closest one that does.
            let current =
                screenshot::base_directory(&directory.borrow(), &screenshot::default_directory());
            if let Some(start) = current.ancestors().find(|folder| folder.is_dir()) {
                chooser.set_initial_folder(Some(&gio::File::for_path(start)));
            }
            // AdwDialog is a widget inside its parent window, not a GtkWindow itself.
            let root = button.root();
            let parent = root
                .as_ref()
                .and_then(|root| root.downcast_ref::<gtk::Window>());
            let entry = entry.clone();
            chooser.select_folder(parent, None::<&gio::Cancellable>, move |result| {
                let Some(picked) = result.ok().and_then(|file| file.path()) else {
                    return;
                };
                // Inside Flatpak the chooser may answer with a document-portal path; the stored
                // folder is the real one on the host. Setting the text runs `connect_changed`.
                if let Some(entry) = entry.upgrade() {
                    entry.set_text(&Location::from_picked(&picked).path.to_string_lossy());
                }
            });
        }
    });
    row
}

/// Under the row: nothing while the box is empty or holds a folder, a warning for text that cannot
/// be one (a relative path would depend on where the launcher was started from).
fn show_folder_problem(row: &adw::ActionRow, configured: &str) {
    if screenshot::is_acceptable_directory(configured) {
        row.set_subtitle(&fl!("preferences-screenshots-folder-subtitle"));
        row.remove_css_class("error");
    } else {
        row.set_subtitle(&fl!("preferences-screenshots-folder-relative"));
        row.add_css_class("error");
    }
}

// ---------------------------------------------------------------------------------------------
// Key
// ---------------------------------------------------------------------------------------------

/// The key button and what it remembers. The state machine itself is
/// `ichigo_core::screenshot::step`; this only feeds it events and draws the answer. It holds the
/// widgets weakly, so the handlers that share it do not keep the dialog alive.
struct KeyControl {
    state: Cell<KeyCapture>,
    trigger: RefCell<String>,
    button: glib::WeakRef<Button>,
    reset: glib::WeakRef<Button>,
}

impl KeyControl {
    /// Feeds `event` to the state machine and draws the result. Returns whether the key press
    /// belonged to the button and must not go any further.
    fn advance(&self, event: &CaptureEvent) -> bool {
        let step = screenshot::step(self.state.get(), event);
        self.state.set(step.state);
        if let Some(assigned) = step.assigned {
            *self.trigger.borrow_mut() = assigned;
        }
        self.draw();
        step.consumed
    }

    fn use_default(&self) {
        *self.trigger.borrow_mut() = screenshot::DEFAULT_TRIGGER.to_string();
        self.state.set(KeyCapture::Idle);
        self.draw();
    }

    fn draw(&self) {
        let trigger = self.trigger.borrow();
        if let Some(button) = self.button.upgrade() {
            match self.state.get() {
                KeyCapture::Listening => {
                    button.set_label(&fl!("preferences-screenshots-key-waiting"));
                    button.add_css_class("suggested-action");
                }
                KeyCapture::Idle => {
                    button.set_label(&screenshot::trigger_label(&trigger));
                    button.remove_css_class("suggested-action");
                }
            }
        }
        if let Some(reset) = self.reset.upgrade() {
            reset.set_visible(*trigger != screenshot::DEFAULT_TRIGGER);
        }
    }
}

fn key_row(dialog: &adw::PreferencesDialog, trigger: &str) -> (adw::ActionRow, Rc<KeyControl>) {
    let row = adw::ActionRow::new();
    row.set_title(&fl!("preferences-screenshots-key-title"));
    // What the desktop says about the key, when it has been asked (it is asked when a game starts).
    row.set_subtitle(&match crate::screenshot_service::status_line() {
        Some(status) => format!("{}\n{status}", fl!("preferences-screenshots-key-subtitle")),
        None => fl!("preferences-screenshots-key-subtitle"),
    });

    let button = Button::new();
    button.set_valign(Align::Center);
    button.set_width_request(150);
    let reset = Button::with_label(&fl!("common-default"));
    reset.set_valign(Align::Center);
    row.add_suffix(&reset);
    row.add_suffix(&button);

    let key = Rc::new(KeyControl {
        state: Cell::new(KeyCapture::Idle),
        trigger: RefCell::new(trigger.to_string()),
        button: button.downgrade(),
        reset: reset.downgrade(),
    });
    key.draw();

    button.connect_clicked({
        let key = key.clone();
        move |_| {
            key.advance(&CaptureEvent::Clicked);
        }
    });
    reset.connect_clicked({
        let key = key.clone();
        move |_| key.use_default()
    });

    // Nobody is going to press a key for a button that lost the focus.
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave({
        let key = key.clone();
        move |_| {
            key.advance(&CaptureEvent::FocusLost);
        }
    });
    button.add_controller(focus);

    // The key press is taken at the dialog, before any widget sees it, so that Escape records
    // nothing instead of closing the dialog and Enter or Space can be chosen as the key.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let key = key.clone();
        move |_, keyval, _, state| {
            if key.state.get() == KeyCapture::Idle {
                return glib::Propagation::Proceed;
            }
            let Some(name) = keyval.to_lower().name() else {
                return glib::Propagation::Proceed;
            };
            let event = CaptureEvent::KeyPressed {
                key: name.to_string(),
                modifiers: Modifiers {
                    ctrl: state.contains(gdk::ModifierType::CONTROL_MASK),
                    alt: state.contains(gdk::ModifierType::ALT_MASK),
                    shift: state.contains(gdk::ModifierType::SHIFT_MASK),
                    logo: state.contains(gdk::ModifierType::SUPER_MASK),
                },
            };
            if key.advance(&event) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    });
    dialog.add_controller(keys);

    (row, key)
}
