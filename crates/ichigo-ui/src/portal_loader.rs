//! Keeps the interface in step with the game portal.
//!
//! The registry (`ichigo_games::catalog`) is filled from the disk cache before the first window
//! exists and refreshed from the network in the background. Pages that list games register a
//! listener here and redraw when a refresh brings something new, so a game added to (or retired
//! from) the portal appears (or goes away) without restarting and without a new release.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use ichigo_games::portal_source::{self, Outcome};
use ichigo_media::{images, portal_media};

thread_local! {
    static LISTENERS: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Calls `listener` (on the main thread) whenever the registry or its images change, and when a
/// first load fails (so the page can show the error).
pub(crate) fn on_change(listener: impl Fn() + 'static) {
    LISTENERS.with(|listeners| listeners.borrow_mut().push(Rc::new(listener)));
}

fn notify() {
    // Clone out of the cell first: a listener may register another one while it runs.
    let listeners: Vec<_> = LISTENERS.with(|listeners| listeners.borrow().clone());
    for listener in listeners {
        listener();
    }
}

enum Message {
    Registry(Outcome),
    Images { changed: bool },
}

/// Fetches the portal in the background and redraws when something changed. Safe to call again
/// (the "retry" button does): each call is one refresh.
pub(crate) fn refresh() {
    let (sender, receiver) = async_channel::unbounded::<Message>();
    portal_source::refresh_in_background(move |outcome| {
        let ok = outcome.error.is_none();
        let _ = sender.send_blocking(Message::Registry(outcome));
        if ok {
            // Images are revalidated after the games are on screen: the cards fetch what they
            // need themselves, this only picks up art that was replaced in the repository.
            let changed = portal_media::prefetch(&portal_source::image_urls());
            let _ = sender.send_blocking(Message::Images { changed });
        }
    });
    glib::spawn_future_local(async move {
        while let Ok(message) = receiver.recv().await {
            match message {
                Message::Registry(outcome) => {
                    if let Some(error) = &outcome.error {
                        tracing::warn!("game portal: {error}");
                    }
                    // A failed refresh with games already shown changes nothing on screen.
                    if outcome.changed || (outcome.error.is_some() && games_missing()) {
                        notify();
                    }
                }
                Message::Images { changed } => {
                    if changed {
                        images::forget_decoded();
                        notify();
                    }
                }
            }
        }
    });
}

fn games_missing() -> bool {
    ichigo_games::catalog::games().is_empty()
}
