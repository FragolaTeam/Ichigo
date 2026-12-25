//! The "Update runner" button of a game page, used by the *updatable runners* mode.
//!
//! In that mode (a switch in the launcher preferences) the launcher keeps a single runner of each
//! kind. When a newer version of the runner a game uses is published, the game page shows this
//! button instead of "Play". Pressing it downloads the new runner, deletes the previous ones,
//! points every game that used them at the new runner and goes back to "Play"; the version-less
//! prefix of the runner kind (see `ichigo_runners::prefix_name`) is reused as it is.
//!
//! The progress goes to the same panel at the bottom left of the page that installs and updates
//! of the game use: download (size and speed), unpacking and cleaning up.

use adw::prelude::*;
use gtk::{glib, Button, ProgressBar};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::widgets::{present_notice, set_game_action_button};
use ichigo_downloads::format_bytes;
use ichigo_games::catalog::GameCatalogEntry;
use ichigo_games::library as games;
use ichigo_launcher::GameLauncher;
use ichigo_locale::fl;
use ichigo_runners::{Runner, RunnerProvider, RunnerService, RunnerStage, RunnerUpdateState};

/// The symbolic icon of the button (bundled in `src/resources/icons/scalable/actions`).
const ICON: &str = "application-x-addon-symbolic";

/// How often the page asks the runner lists again whether a newer runner was published.
pub(crate) const RECHECK: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// The widgets a runner update drives while it runs: the progress panel of the game page and
/// the buttons that must not be used meanwhile.
#[derive(Clone)]
pub(crate) struct UpdateWidgets {
    pub progress_box: gtk::Box,
    pub progress_label: gtk::Label,
    pub progress_bar: ProgressBar,
    /// Opens the details of a game download: nothing to show for a runner, so it is hidden.
    pub info_button: Button,
    /// Disabled while the runner is updated (the game's own update / pre-download buttons).
    pub locked: Vec<Button>,
    pub parent: adw::ApplicationWindow,
}

enum UpdateEvent {
    Stage(RunnerStage),
    Finished(anyhow::Result<()>),
}

/// State and button of the runner update of one game page. Everything runs on the GTK thread.
pub(crate) struct RunnerUpdate {
    button: Button,
    /// The release the game's runner would be updated to, if the mode is on and there is one.
    pending: RefCell<Option<Runner>>,
    /// Provider of the game's runner, to know which list to ask again.
    provider: Cell<Option<RunnerProvider>>,
    updating: Cell<bool>,
    /// Cancel was pressed and the update has not stopped yet.
    cancelling: Cell<bool>,
    cancel: RefCell<Option<Arc<AtomicBool>>>,
}

impl RunnerUpdate {
    pub(crate) fn new() -> Rc<Self> {
        let button = Button::new();
        button.set_size_request(150, 42);
        button.set_visible(false);
        let this = Rc::new(Self {
            button,
            pending: RefCell::new(None),
            provider: Cell::new(None),
            updating: Cell::new(false),
            cancelling: Cell::new(false),
            cancel: RefCell::new(None),
        });
        this.show_update_look(None);
        this
    }

    /// The button. It sits next to "Play" and is shown instead of it (see `library_game`).
    pub(crate) fn button(&self) -> &Button {
        &self.button
    }

    pub(crate) fn is_updating(&self) -> bool {
        self.updating.get()
    }

    /// Where the update is in its life (see `docs/STATE_MACHINES.md`, machine 5).
    pub(crate) fn state(&self) -> RunnerUpdateState {
        RunnerUpdateState::derive(
            self.has_pending(),
            self.updating.get(),
            self.cancelling.get(),
        )
    }

    /// A newer runner than the game's is available and the mode is on.
    pub(crate) fn has_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    /// Looks again at the mode, the game's runner and the newest release known, and updates the
    /// button's tooltip. Cheap (a settings file and a few `stat`s): the page calls it every second.
    pub(crate) fn refresh(&self, service: &RunnerService, game: &GameCatalogEntry) {
        let rolling = ichigo_core::settings::load_preferences().rolling_runners;
        let runner = rolling
            .then(|| games::load_settings(game.id, games::game_path(game.folder_name)).runner)
            .flatten()
            .filter(|runner| !runner.is_empty());
        self.provider.set(
            runner
                .as_deref()
                .and_then(|runner| service.provider_for(runner)),
        );
        let pending = runner
            .as_deref()
            .and_then(|runner| service.pending_update(runner));
        let changed =
            self.pending.borrow().as_ref().map(|r| &r.name) != pending.as_ref().map(|r| &r.name);
        if changed && !self.updating.get() {
            self.show_update_look(pending.as_ref());
        }
        *self.pending.borrow_mut() = pending;
    }

    /// Asks the list of the game's runner provider again, off the UI thread, so a release
    /// published while the launcher stays open is noticed. The answer lands in the shared
    /// cache `refresh` reads from.
    pub(crate) fn recheck_latest(&self, service: &Arc<RunnerService>) {
        let Some(provider) = self.provider.get() else {
            return;
        };
        let service = service.clone();
        std::thread::spawn(move || {
            if let Err(error) = service.fetch(provider) {
                tracing::debug!("[{provider}] could not look for a newer runner: {error:#}");
            }
        });
    }

    /// The button as "Update runner".
    fn show_update_look(&self, release: Option<&Runner>) {
        set_game_action_button(&self.button, &fl!("game-update-runner"), ICON);
        self.button.remove_css_class("destructive-action");
        self.button.add_css_class("suggested-action");
        self.button.set_sensitive(true);
        self.button.set_tooltip_text(Some(&match release {
            Some(release) => fl!(
                "game-update-runner-tooltip",
                provider = release.provider.display_name().to_owned(),
                version = release.name.clone()
            ),
            None => fl!("game-update-runner-generic-tooltip"),
        }));
    }

    /// The button as "Cancel" while the update runs.
    fn show_cancel_look(&self) {
        set_game_action_button(
            &self.button,
            &fl!("game-cancel-runner-update"),
            "process-stop-symbolic",
        );
        self.button.remove_css_class("suggested-action");
        self.button.add_css_class("destructive-action");
        self.button.set_sensitive(true);
        self.button
            .set_tooltip_text(Some(&fl!("game-cancel-runner-update-tooltip")));
    }

    /// The button once Cancel was pressed: there is nothing left to press until the update stops.
    fn show_cancelling_look(&self) {
        set_game_action_button(
            &self.button,
            &fl!("runner-update-cancelling"),
            "process-stop-symbolic",
        );
        self.button.remove_css_class("suggested-action");
        self.button.add_css_class("destructive-action");
        self.button.set_sensitive(false);
        self.button
            .set_tooltip_text(Some(&fl!("runner-update-cancelling-tooltip")));
    }

    /// Stops the download or unpacking in progress. Once the new runner is installed the clean-up
    /// is not interrupted: the previous runners are only deleted after it.
    pub(crate) fn request_cancel(&self) {
        if let Some(cancel) = self.cancel.borrow().as_ref() {
            cancel.store(true, Ordering::Relaxed);
            self.cancelling.set(true);
            self.show_cancelling_look();
            tracing::info!("[runner-update] updating -> cancelling");
        }
    }

    /// Updates the game's runner: downloads the new one, deletes the previous ones and selects
    /// the new one for every game that used them. Progress and errors are shown through
    /// `widgets`. Does nothing while an update is running or when there is none pending.
    pub(crate) fn start(
        self: &Rc<Self>,
        service: &Arc<RunnerService>,
        game: GameCatalogEntry,
        widgets: UpdateWidgets,
    ) {
        if self.updating.get() {
            return;
        }
        let Some(runner) = self.pending.borrow().clone() else {
            return;
        };
        // The previous runners are deleted: a running game may be using one of them.
        if ichigo_games::catalog::games()
            .iter()
            .any(|other| GameLauncher::is_running(other.id))
        {
            present_notice(
                &widgets.parent,
                &fl!("game-error-runner-update"),
                Some(&fl!("game-error-runner-update-running")),
            );
            return;
        }

        self.updating.set(true);
        self.cancelling.set(false);
        tracing::info!(
            "[runner-update] available -> updating ({} {})",
            runner.provider,
            runner.name
        );
        let cancel = Arc::new(AtomicBool::new(false));
        *self.cancel.borrow_mut() = Some(cancel.clone());
        self.show_cancel_look();
        for button in &widgets.locked {
            button.set_sensitive(false);
        }
        widgets.progress_bar.set_fraction(0.0);
        widgets
            .progress_label
            .set_text(&fl!("runner-update-preparing"));
        widgets.progress_box.set_visible(true);
        // The info button follows the panel's visibility; there is no game download to inspect.
        widgets.info_button.set_visible(false);

        let (tx, rx) = async_channel::unbounded::<UpdateEvent>();
        {
            let service = service.clone();
            let runner = runner.clone();
            std::thread::spawn(move || {
                let provider = runner.provider;
                let before = service.installed_for(provider);
                let stage_tx = tx.clone();
                let result = service.update_runner(&runner, &cancel, move |stage| {
                    let _ = stage_tx.send_blocking(UpdateEvent::Stage(stage));
                });
                // What is gone, whether or not every step worked: games must not keep selecting
                // a runner that no longer exists.
                let after = service.installed_for(provider);
                let removed: Vec<String> = before
                    .into_iter()
                    .filter(|name| !after.contains(name))
                    .collect();
                if !removed.is_empty() && service.is_installed(provider, &runner.name) {
                    games::replace_runner(&removed, &runner.name);
                }
                let _ = tx.send_blocking(UpdateEvent::Finished(result));
            });
        }

        let this = self.clone();
        let service = service.clone();
        let pulsing = Rc::new(Cell::new(false));
        glib::MainContext::default().spawn_local(async move {
            while let Ok(event) = rx.recv().await {
                match event {
                    UpdateEvent::Stage(stage) => {
                        show_stage(&widgets, &runner.name, stage, &pulsing);
                    }
                    UpdateEvent::Finished(result) => {
                        pulsing.set(false);
                        this.updating.set(false);
                        this.cancelling.set(false);
                        *this.cancel.borrow_mut() = None;
                        widgets.progress_box.set_visible(false);
                        for button in &widgets.locked {
                            button.set_sensitive(true);
                        }
                        // The game's runner may have changed: the next look decides whether
                        // the button is still needed.
                        this.refresh(&service, &game);
                        this.show_update_look(this.pending.borrow().as_ref());
                        tracing::info!("[runner-update] finished (now {})", this.state().name());
                        match result {
                            Ok(()) => {}
                            Err(error) if ichigo_runners::is_cancelled(&error) => {}
                            Err(error) => {
                                tracing::warn!(
                                    "[{}] updating to {} failed: {error:#}",
                                    runner.provider,
                                    runner.name
                                );
                                present_notice(
                                    &widgets.parent,
                                    &fl!("game-error-runner-update"),
                                    Some(&format!("{error:#}")),
                                );
                            }
                        }
                        break;
                    }
                }
            }
        });
    }
}

/// Puts a step of the update in the progress panel.
fn show_stage(widgets: &UpdateWidgets, name: &str, stage: RunnerStage, pulsing: &Rc<Cell<bool>>) {
    match stage {
        RunnerStage::Downloading {
            received,
            total,
            speed,
        } => {
            let name = name.to_owned();
            let done = format_bytes(received);
            let speed = format_bytes(speed);
            match total {
                Some(total) => {
                    pulsing.set(false);
                    widgets
                        .progress_bar
                        .set_fraction((received as f64 / total as f64).clamp(0.0, 1.0));
                    widgets.progress_label.set_text(&fl!(
                        "runner-update-downloading",
                        name = name,
                        done = done,
                        total = format_bytes(total),
                        speed = speed
                    ));
                }
                None => {
                    start_pulsing(&widgets.progress_bar, pulsing);
                    widgets.progress_label.set_text(&fl!(
                        "runner-update-downloading-unknown",
                        name = name,
                        done = done,
                        speed = speed
                    ));
                }
            }
        }
        RunnerStage::Extracting => {
            start_pulsing(&widgets.progress_bar, pulsing);
            widgets
                .progress_label
                .set_text(&fl!("runner-update-extracting", name = name.to_owned()));
        }
        RunnerStage::RemovingOld => {
            start_pulsing(&widgets.progress_bar, pulsing);
            widgets
                .progress_label
                .set_text(&fl!("runner-update-removing"));
        }
    }
}

/// Makes the bar pulse (steps with no size to report) until `pulsing` is cleared.
fn start_pulsing(bar: &ProgressBar, pulsing: &Rc<Cell<bool>>) {
    if pulsing.replace(true) {
        return;
    }
    let (bar, pulsing) = (bar.downgrade(), pulsing.clone());
    glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
        match bar.upgrade() {
            Some(bar) if pulsing.get() => {
                bar.pulse();
                glib::ControlFlow::Continue
            }
            _ => glib::ControlFlow::Break,
        }
    });
}
