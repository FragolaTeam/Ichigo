mod config;

use config::PKGDATADIR;
use gtk::{gio, glib};
use ichigo_ui::IchigoApplication;

// Every crate logs under its own target, so each one needs its own directive.
const DEFAULT_LOG_FILTER: &str = "ichigo=info,ichigo_core=info,ichigo_downloads=info,\
ichigo_games=info,ichigo_installer=info,ichigo_launcher=info,ichigo_locale=info,ichigo_media=info,\
ichigo_runners=info,ichigo_ui=info,warn";

fn main() -> glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| DEFAULT_LOG_FILTER.into()),
        )
        .with_target(false)
        .init();
    tracing::info!("Ichigo {} starting", config::VERSION);

    // Relative to the binary first: the extra-data build runs from a tree other than the prefix.
    let data_dir = ichigo_core::datadir::resolve_pkgdatadir(
        std::env::current_exe().ok().as_deref(),
        std::path::Path::new(PKGDATADIR),
    );
    let resources =
        gio::Resource::load(data_dir.join("ichigo.gresource")).expect("Could not load resources");
    gio::resources_register(&resources);

    ichigo_locale::init(&ichigo_core::settings::load_preferences().language);

    // Background preparation (FPS unlocker, machine description) starts once
    // the window had time to appear, so it does not compete with the application's startup.
    glib::timeout_add_local_once(std::time::Duration::from_secs(2), || {
        ichigo_launcher::GameLauncher::prefetch_fps_unlocker();
        ichigo_launcher::GameLauncher::prefetch_system_info();
    });

    let application = IchigoApplication::new();
    application.run()
}
