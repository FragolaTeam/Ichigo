use adw::prelude::*;
use gtk::glib;
use ichigo_locale::fl;

use crate::MainWindow;

pub struct IchigoApplication {
    app: adw::Application,
}

impl IchigoApplication {
    pub fn new() -> Self {
        // The game registry starts from the portal's copy on disk (the network refresh follows
        // once the window exists); the texts of the games follow the interface language.
        ichigo_games::portal_source::init(&ichigo_locale::background_language());

        // Folders stored by older versions as a document portal path become the host path.
        let migrated = ichigo_games::library::migrate_stored_locations();
        if migrated > 0 {
            tracing::info!("migrated the stored game folder of {migrated} game(s)");
        }

        let app = adw::Application::builder()
            .application_id("io.github.FragolaTeam.Ichigo")
            .resource_base_path("/io/github/FragolaTeam/Ichigo")
            .build();

        // Opening the launcher again while it is alive without a window (it is kept running for
        // a game inside the Flatpak sandbox) builds a fresh window; otherwise the existing one
        // is brought to the front.
        app.connect_activate(|app| match app.windows().first() {
            Some(window) => window.present(),
            None => match MainWindow::new(app) {
                Ok(window) => window.present(),
                Err(error) => show_startup_error(app, &error),
            },
        });

        // The launcher outlives its last window only to keep a game running (see
        // `GameLauncher::any_game_running`). Closing it still stops transfers, so nothing
        // keeps downloading in the background with no window to show it.
        app.connect_window_removed(|app, _| {
            if app.windows().is_empty() && ichigo_launcher::GameLauncher::any_game_running() {
                std::thread::spawn(|| {
                    ichigo_downloads::shutdown(std::time::Duration::from_secs(5))
                });
            }
        });

        // Stop running transfers and let workers leave resumable state before the process exits.
        app.connect_shutdown(|_| {
            ichigo_downloads::shutdown(std::time::Duration::from_secs(5));
        });

        Self { app }
    }

    pub fn run(&self) -> glib::ExitCode {
        self.app.run()
    }
}

/// The main window could not be built (today: the runner folders cannot be created). Say why in
/// a dialog instead of exiting with no window at all; closing it ends the application.
fn show_startup_error(app: &adw::Application, error: &str) {
    tracing::error!("could not open the main window: {error}");
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Ichigo")
        // Big enough for the dialog's text without scrolling; the dialog cannot be taller than
        // the window it is presented on.
        .default_width(720)
        .default_height(440)
        .build();
    let dialog = adw::AlertDialog::new(
        Some(&fl!("startup-error-heading")),
        Some(&fl!("startup-error-body", error = error)),
    );
    dialog.add_response("close", &fl!("common-close"));
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    let window_for_response = window.clone();
    dialog.connect_response(None, move |_, _| window_for_response.close());
    window.present();
    dialog.present(Some(&window));
}

impl Default for IchigoApplication {
    fn default() -> Self {
        Self::new()
    }
}
