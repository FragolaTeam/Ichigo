//! "Wish history" group of the game settings: copies the link of the in-game history, which is
//! what wish trackers import from.
//!
//! The link only exists after the player has opened the history in the game, so every way this
//! can fail ends in an explanation of how to make the game create it.

use adw::prelude::*;
use gtk::{gio, glib, Button};

use crate::widgets::{present_notice, suffix_row};
use ichigo_games::catalog::GameCatalogEntry;
use ichigo_games::wishes::{self, WishLinkError};
use ichigo_locale::fl;

/// The group for `game`, or `None` for games without a wish history link. `folder` gives the
/// installation folder of the same dialog, as the launcher can reach it right now.
pub(crate) fn build_group(
    game: GameCatalogEntry,
    dialog: &adw::Dialog,
    folder: impl Fn() -> std::path::PathBuf + 'static,
) -> Option<adw::PreferencesGroup> {
    let support = game.wish_history()?;
    let screen = support.screen_label().to_owned();

    let group = adw::PreferencesGroup::new();
    group.set_title(&fl!("settings-wishes-group"));
    group.set_description(Some(&fl!(
        "settings-wishes-description",
        screen = screen.clone()
    )));
    let export = Button::with_label(&fl!("settings-wishes-button"));
    group.add(&suffix_row(
        &fl!("settings-wishes-title"),
        Some(&fl!("settings-wishes-subtitle")),
        &export,
    ));

    let dialog = dialog.clone();
    export.connect_clicked(move |button| {
        let root = folder();
        // The cache file has several megabytes: read it off the UI thread, and keep the button
        // disabled meanwhile so a second click does not start a second read.
        let (sender, receiver) = async_channel::bounded(1);
        button.set_sensitive(false);
        std::thread::spawn(move || {
            let _ = sender.send_blocking(wishes::find_wish_link(&game, &root));
        });
        let (dialog, button, screen) = (dialog.clone(), button.clone(), screen.clone());
        glib::MainContext::default().spawn_local(async move {
            let outcome = receiver.recv().await;
            button.set_sensitive(true);
            match outcome {
                Ok(Ok(link)) => present_link(&dialog, &screen, &link),
                Ok(Err(error)) => present_error(&dialog, &game, &screen, &error),
                Err(_) => {}
            }
        });
    });
    Some(group)
}

/// Puts `link` on the clipboard and says what to do with it. The link is a credential for the
/// player's history: it is never logged.
fn present_link(parent: &adw::Dialog, screen: &str, link: &str) {
    parent.clipboard().set_text(link);
    let dialog = adw::AlertDialog::builder()
        .heading(fl!("settings-wishes-done"))
        .body(fl!(
            "settings-wishes-done-detail",
            screen = screen.to_owned()
        ))
        .build();
    let (open, close) = (fl!("settings-wishes-open"), fl!("common-close"));
    dialog.add_response("close", &close);
    dialog.add_response("open", &open);
    dialog.set_close_response("close");
    dialog.set_default_response(Some("close"));
    let link = link.to_owned();
    let parent_widget = parent.clone();
    dialog.choose(Some(parent), None::<&gio::Cancellable>, move |choice| {
        if choice.as_str() == "open" {
            open_link(&parent_widget, &link);
        }
    });
}

/// Explains why there is no link, and how to get one.
fn present_error(
    parent: &adw::Dialog,
    game: &GameCatalogEntry,
    screen: &str,
    error: &WishLinkError,
) {
    match error {
        WishLinkError::Unsupported | WishLinkError::NotInstalled => present_notice(
            parent,
            &fl!("settings-wishes-not-installed"),
            Some(&fl!("settings-wishes-not-installed-detail")),
        ),
        WishLinkError::NoCache | WishLinkError::NoLink => present_notice(
            parent,
            &fl!("settings-wishes-missing"),
            Some(&fl!(
                "settings-wishes-missing-detail",
                game = game.localized_title(),
                screen = screen.to_owned()
            )),
        ),
        WishLinkError::Io(_) => present_notice(
            parent,
            &fl!("settings-wishes-failed"),
            Some(&error.to_string()),
        ),
    }
}

/// Opens `link` in the user's browser (through the portal inside Flatpak).
fn open_link(parent: &impl IsA<gtk::Widget>, link: &str) {
    let launcher = gtk::UriLauncher::new(link);
    let root = parent.root();
    let parent_window = root
        .as_ref()
        .and_then(|root| root.downcast_ref::<gtk::Window>());
    launcher.launch(parent_window, None::<&gio::Cancellable>, move |result| {
        if let Err(error) = result {
            tracing::warn!("Could not open the wish history link: {error}");
        }
    });
}
