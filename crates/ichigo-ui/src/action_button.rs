//! Turns an [`ActionState`] into the look of the game page's main button.
//!
//! The decision (which state the page is in) is `ichigo_downloads::derive_page`; this file is the
//! only place that knows what each state looks like. Everything that changes the button goes
//! through [`apply_action`], which also names the state in the widget's name. That name is what the
//! page's tick compares against, so a click handler that has already given the button its new look
//! never leaves the tick out of step, and the GTK inspector shows the state while debugging.

use gtk::prelude::*;
use gtk::Button;

use crate::widgets::set_game_action_button;
use ichigo_downloads::ActionState;
use ichigo_locale::fl;

/// Wording of the pause / resume tooltips: a first install or a repair downloads, while an update
/// or a pre-download updates.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flavor {
    Download,
    Update,
}

/// Gives `button` the label, icon, tooltip and sensitivity of `state`.
pub(crate) fn apply_action(button: &Button, state: ActionState, flavor: Flavor) {
    let (label, icon, tooltip) = match state {
        ActionState::Install => (
            fl!("game-install"),
            "folder-download-symbolic",
            Some(fl!("game-action-tooltip")),
        ),
        ActionState::Resume => (
            fl!("game-resume"),
            "media-playback-start-symbolic",
            Some(match flavor {
                Flavor::Download => fl!("game-resume-download"),
                Flavor::Update => fl!("game-resume-update"),
            }),
        ),
        ActionState::Pause => (
            fl!("game-pause"),
            "media-playback-pause-symbolic",
            Some(match flavor {
                Flavor::Download => fl!("game-pause-download"),
                Flavor::Update => fl!("game-pause-update"),
            }),
        ),
        ActionState::Pausing => (
            fl!("game-pausing"),
            "media-playback-pause-symbolic",
            Some(fl!("game-pausing-tooltip")),
        ),
        ActionState::Applying => (
            fl!("game-applying"),
            "media-playback-start-symbolic",
            Some(fl!("game-applying-tooltip")),
        ),
        ActionState::Play => (
            fl!("game-play"),
            "media-playback-start-symbolic",
            Some(fl!("game-launch")),
        ),
        ActionState::Starting => (fl!("game-starting"), "system-run-symbolic", None),
        ActionState::Running => (
            fl!("game-running"),
            "emblem-ok-symbolic",
            Some(fl!("game-running-tooltip")),
        ),
    };
    set_game_action_button(button, &label, icon);
    button.set_tooltip_text(tooltip.as_deref());
    button.set_sensitive(state.is_interactive());
    button.set_widget_name(state.name());
}
