//! The screenshot key and the screenshot itself, through the desktop portals (D-Bus, with `gio`:
//! no extra dependency).
//!
//! * `org.freedesktop.portal.GlobalShortcuts` registers the key with the desktop, so it works
//!   while a game has the keyboard focus. The desktop owns the binding: the key chosen in the
//!   preferences is only a *preferred* trigger, and what the desktop really bound is read back.
//! * `org.freedesktop.portal.Screenshot` takes the picture. The file it returns is moved by
//!   `ichigo_core::screenshot::store` into `<base>/<game>/`, which is also where the folders are
//!   created, at that moment and not before.
//!
//! The game is the one launched last (`GameLauncher::last_launched`), read when the key is
//! pressed. Which phase the registration is in is `ichigo_core::screenshot::ShortcutPhase`
//! (machine 9 of `docs/STATE_MACHINES.md`); this file only performs the calls and feeds the
//! machine the answers. Everything runs on the main thread except the file move.

use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use ichigo_core::screenshot::{self, ShortcutChange, ShortcutEvent, ShortcutPhase};
use ichigo_core::settings::Preferences;
use ichigo_launcher::{GameLauncher, LocationCheck, Purpose};
use ichigo_locale::fl;

const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS_INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const SHORTCUT_ID: &str = "take-screenshot";
const NOTIFICATION_ID: &str = "ichigo-screenshot";

thread_local! {
    // Main thread only (GTK). Listed in docs/ARCHITECTURE.md#global-state.
    static SERVICE: Rc<Service> = Rc::new(Service::default());
}

fn service() -> Rc<Service> {
    SERVICE.with(Rc::clone)
}

/// A game is starting: registers the screenshot key with the desktop if the preferences want it
/// and that has not been tried yet.
pub(crate) fn ensure_started() {
    let preferences = ichigo_core::settings::load_preferences();
    service().apply(&preferences, true);
}

/// The preferences were saved: registers a changed key, or releases the shortcut when screenshots
/// were turned off. Turning them on while a game runs registers it at once. (The desktop may keep
/// the key the user assigned there before; the status line shows the real one.)
pub(crate) fn preferences_saved(preferences: &Preferences) {
    service().apply(preferences, GameLauncher::last_launched().is_some());
}

/// A line for the preferences about what the desktop says of the key, when it says anything.
pub(crate) fn status_line() -> Option<String> {
    match &service().inner.borrow().phase {
        ShortcutPhase::Active {
            trigger: Some(trigger),
        } => Some(fl!(
            "preferences-screenshots-key-active",
            trigger = trigger.clone()
        )),
        ShortcutPhase::Unavailable => Some(fl!("preferences-screenshots-key-unavailable")),
        _ => None,
    }
}

#[derive(Default)]
struct Inner {
    phase: ShortcutPhase,
    /// Bumped by every registration: an answer that belongs to an older one is dropped.
    generation: u64,
    registered_trigger: Option<String>,
    connection: Option<gio::DBusConnection>,
    session: Option<String>,
    /// Dropping it ends the subscription.
    activated: Option<gio::SignalSubscription>,
}

#[derive(Default)]
struct Service {
    inner: RefCell<Inner>,
}

impl Service {
    fn advance(&self, event: &ShortcutEvent) {
        let mut inner = self.inner.borrow_mut();
        let next = screenshot::shortcut_step(&inner.phase, event);
        inner.phase = next;
    }

    fn is_current(&self, generation: u64) -> bool {
        self.inner.borrow().generation == generation
    }

    /// Performs what `screenshot::shortcut_change` decides.
    fn apply(self: &Rc<Self>, preferences: &Preferences, game_running: bool) {
        let change = {
            let inner = self.inner.borrow();
            screenshot::shortcut_change(
                &inner.phase,
                inner.registered_trigger.as_deref(),
                preferences.screenshot_enabled,
                &preferences.screenshot_trigger,
                game_running,
            )
        };
        match change {
            ShortcutChange::Register => self.register(preferences.screenshot_trigger.clone()),
            ShortcutChange::Stop => self.stop(),
            ShortcutChange::Keep => {}
        }
    }

    /// Releases the shortcut. The new generation drops the answer of a registration in flight.
    fn stop(&self) {
        self.close_session();
        {
            let mut inner = self.inner.borrow_mut();
            inner.generation += 1;
            inner.registered_trigger = None;
        }
        self.advance(&ShortcutEvent::Stop);
        tracing::info!("[screenshot] shortcut released");
    }

    fn register(self: &Rc<Self>, trigger: String) {
        self.close_session();
        let generation = {
            let mut inner = self.inner.borrow_mut();
            inner.generation += 1;
            inner.registered_trigger = Some(trigger.clone());
            inner.generation
        };
        self.advance(&ShortcutEvent::Start);
        let this = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let result = this.bind(generation, &trigger).await;
            if !this.is_current(generation) {
                return;
            }
            match result {
                Ok(bound) => {
                    tracing::info!("[screenshot] shortcut registered (desktop says {bound:?})");
                    this.advance(&ShortcutEvent::Registered { trigger: bound });
                }
                Err(error) => {
                    tracing::warn!("[screenshot] no global shortcut: {error}");
                    this.advance(&ShortcutEvent::Failed);
                }
            }
        });
    }

    /// Ends the session with the desktop, if there is one.
    fn close_session(&self) {
        let (connection, session, activated) = {
            let mut inner = self.inner.borrow_mut();
            (
                inner.connection.take(),
                inner.session.take(),
                inner.activated.take(),
            )
        };
        // Dropping the subscription stops the key presses from reaching this service.
        drop(activated);
        let Some(connection) = connection else {
            return;
        };
        if let Some(session) = session {
            connection.call(
                Some(PORTAL_NAME),
                &session,
                "org.freedesktop.portal.Session",
                "Close",
                None,
                None,
                gio::DBusCallFlags::NONE,
                -1,
                None::<&gio::Cancellable>,
                |_| {},
            );
        }
    }

    /// Creates the session and asks for the shortcut. Returns how the desktop describes the key
    /// it bound, when it says.
    async fn bind(
        self: &Rc<Self>,
        generation: u64,
        trigger: &str,
    ) -> Result<Option<String>, String> {
        let connection = gio::bus_get_future(gio::BusType::Session)
            .await
            .map_err(|error| error.to_string())?;

        let created = portal_request(&connection, SHORTCUTS_INTERFACE, "CreateSession", |token| {
            let options = glib::VariantDict::new(None);
            options.insert_value("handle_token", &token.to_variant());
            options.insert_value("session_handle_token", &format!("{token}s").to_variant());
            glib::Variant::tuple_from_iter([options.end()])
        })
        .await?;
        let session = lookup(&created, "session_handle")
            .and_then(|handle| handle.str().map(str::to_string))
            .ok_or("the desktop gave no session")?;

        if !self.is_current(generation) {
            // Registered again while this one was starting: leave nothing behind.
            connection.call(
                Some(PORTAL_NAME),
                &session,
                "org.freedesktop.portal.Session",
                "Close",
                None,
                None,
                gio::DBusCallFlags::NONE,
                -1,
                None::<&gio::Cancellable>,
                |_| {},
            );
            return Err("superseded by a newer registration".to_string());
        }

        // Listen before asking, so that a key press right after the answer is not lost.
        let activated = connection.subscribe_to_signal(
            Some(PORTAL_NAME),
            Some(SHORTCUTS_INTERFACE),
            Some("Activated"),
            Some(PORTAL_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            {
                let (session, this) = (session.clone(), Rc::downgrade(self));
                move |signal| on_activated(&this, &session, signal.parameters)
            },
        );
        {
            let mut inner = self.inner.borrow_mut();
            inner.connection = Some(connection.clone());
            inner.session = Some(session.clone());
            inner.activated = Some(activated);
        }

        let session_path = glib::variant::ObjectPath::try_from(session.clone())
            .map_err(|error| error.to_string())?;
        let bound = portal_request(&connection, SHORTCUTS_INTERFACE, "BindShortcuts", |token| {
            let properties = glib::VariantDict::new(None);
            properties.insert_value(
                "description",
                &fl!("screenshot-shortcut-description").to_variant(),
            );
            properties.insert_value("preferred_trigger", &trigger.to_variant());
            let shortcut =
                glib::Variant::tuple_from_iter([SHORTCUT_ID.to_variant(), properties.end()]);
            let shortcuts = glib::Variant::array_from_iter_with_type(
                glib::VariantTy::new("(sa{sv})").expect("a constant, valid type string"),
                [shortcut],
            );
            let options = glib::VariantDict::new(None);
            options.insert_value("handle_token", &token.to_variant());
            glib::Variant::tuple_from_iter([
                session_path.to_variant(),
                shortcuts,
                "".to_variant(),
                options.end(),
            ])
        })
        .await?;

        Ok(lookup(&bound, "shortcuts")
            .and_then(|shortcuts| {
                shortcuts.iter().find_map(|shortcut| {
                    lookup(&shortcut.child_value(1), "trigger_description")
                        .and_then(|description| description.str().map(str::to_string))
                })
            })
            .filter(|description| !description.is_empty()))
    }

    /// The key was pressed: takes the screenshot for the game launched last.
    fn take_screenshot(self: &Rc<Self>) {
        let Some(connection) = self.inner.borrow().connection.clone() else {
            return;
        };
        // Decided now, at the key press, not when the portal has answered.
        let game = GameLauncher::last_launched()
            .and_then(|id| ichigo_games::catalog::by_id(&id))
            .map(|game| game.title);
        glib::MainContext::default().spawn_local(async move {
            let outcome = capture(&connection, game).await;
            match &outcome {
                Ok(saved) => tracing::info!("[screenshot] saved {}", saved.display()),
                Err(error) => tracing::warn!("[screenshot] failed: {error}"),
            }
            notify(&outcome);
        });
    }
}

/// The value of `key` in an `a{sv}` (the options and results of the portals), without its `v`.
fn lookup(dictionary: &glib::Variant, key: &str) -> Option<glib::Variant> {
    glib::VariantDict::new(Some(dictionary)).lookup_value(key, None)
}

fn on_activated(this: &Weak<Service>, session: &str, parameters: &glib::Variant) {
    if parameters.n_children() < 2 {
        return;
    }
    let (from_session, shortcut) = (parameters.child_value(0), parameters.child_value(1));
    if from_session.str() != Some(session) || shortcut.str() != Some(SHORTCUT_ID) {
        return;
    }
    if let Some(this) = this.upgrade() {
        this.take_screenshot();
    }
}

/// Takes the screenshot with the portal and files it. Returns where it ended up.
async fn capture(
    connection: &gio::DBusConnection,
    game: Option<&'static str>,
) -> Result<PathBuf, String> {
    let results = portal_request(
        connection,
        "org.freedesktop.portal.Screenshot",
        "Screenshot",
        |token| {
            let options = glib::VariantDict::new(None);
            options.insert_value("handle_token", &token.to_variant());
            // No dialog: the key press is the whole interaction.
            options.insert_value("interactive", &false.to_variant());
            glib::Variant::tuple_from_iter(["".to_variant(), options.end()])
        },
    )
    .await?;
    let uri = lookup(&results, "uri")
        .and_then(|uri| uri.str().map(str::to_string))
        .ok_or("the desktop gave no file")?;
    let shared = gio::File::for_uri(&uri)
        .path()
        .ok_or_else(|| format!("cannot reach {uri}"))?;
    // A file the desktop shares through the document portal cannot be moved or removed from
    // there, which would leave a second copy behind. The same file on the host is reachable
    // (the sandbox shares Pictures), so that one is moved.
    let source = ichigo_core::access::portal_host_path(&shared)
        .filter(|host| host.is_file())
        .unwrap_or_else(|| shared.clone());
    tracing::info!(
        "[screenshot] the desktop saved {} (shared as {})",
        source.display(),
        shared.display()
    );

    let preferences = ichigo_core::settings::load_preferences();
    let base = screenshot::base_directory(
        &preferences.screenshot_directory,
        &screenshot::default_directory(),
    );
    let stamp = glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%d %H-%M-%S"))
        .map_err(|error| error.to_string())?
        .to_string();

    gio::spawn_blocking(move || -> Result<PathBuf, String> {
        let report = ichigo_core::access::diagnose(&base);
        if !report.is_installable() {
            let check = LocationCheck::new(report, Purpose::Install);
            return Err(check
                .problem()
                .or_else(|| check.headline())
                .unwrap_or_else(|| base.display().to_string()));
        }
        let stored =
            screenshot::store(&base, game, &stamp, &source).map_err(|error| error.to_string())?;
        if source.exists() {
            // Typical for a file the desktop owns: the copy is in place, the original stays.
            tracing::info!(
                "[screenshot] the desktop's original {} could not be removed",
                source.display()
            );
        }
        Ok(stored)
    })
    .await
    .map_err(|_| "the task that saves the file stopped".to_string())?
}

/// The player is looking at a game, not at the launcher: say what happened with a notification.
fn notify(outcome: &Result<PathBuf, String>) {
    let Some(application) = gio::Application::default() else {
        return;
    };
    let (title, body) = match outcome {
        Ok(saved) => (fl!("screenshot-saved"), saved.display().to_string()),
        Err(error) => (fl!("screenshot-failed"), error.clone()),
    };
    let notification = gio::Notification::new(&title);
    notification.set_body(Some(&body));
    application.send_notification(Some(NOTIFICATION_ID), &notification);
}

/// Calls a portal method that answers through a `Response` signal and waits for the answer.
/// `parameters` builds the arguments from the request token it is given (the token goes in the
/// options). Returns the `a{sv}` of results when the answer is success (0).
async fn portal_request(
    connection: &gio::DBusConnection,
    interface: &str,
    method: &str,
    parameters: impl FnOnce(&str) -> glib::Variant,
) -> Result<glib::Variant, String> {
    let token = format!("ichigo{}", glib::random_int());
    let sender = connection
        .unique_name()
        .ok_or("no D-Bus connection name")?
        .trim_start_matches(':')
        .replace('.', "_");
    let request_path = format!("{PORTAL_PATH}/request/{sender}/{token}");

    // Subscribe first: the answer may come before the call returns.
    let (answer, answered) = async_channel::bounded::<(u32, glib::Variant)>(1);
    let subscription = connection.subscribe_to_signal(
        Some(PORTAL_NAME),
        Some("org.freedesktop.portal.Request"),
        Some("Response"),
        Some(&request_path),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let parameters = signal.parameters;
            if parameters.n_children() >= 2 {
                let code = parameters.child_value(0).get::<u32>().unwrap_or(2);
                let _ = answer.try_send((code, parameters.child_value(1)));
            }
        },
    );
    let called = connection
        .call_future(
            Some(PORTAL_NAME),
            PORTAL_PATH,
            interface,
            method,
            Some(&parameters(&token)),
            None,
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await;
    let outcome = match called {
        Ok(_) => answered.recv().await.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    drop(subscription);
    let (code, results) = outcome?;
    if code == 0 {
        Ok(results)
    } else {
        Err(format!("{method} was refused or cancelled (code {code})"))
    }
}
