//! The game page's primary action as an explicit state machine.
//!
//! The page used to work this out in several places (the 250 ms tick, every click handler,
//! the operation watcher and the launch events), each one writing the button's label, icon and
//! sensitivity on its own. Here the decision is one pure function of plain inputs, so it can be
//! tested as a truth table and logged as transitions; the UI only turns the answer into widgets.
//!
//! ```text
//!                  +--------- Install <---- (nothing on disk) -----------+
//!                  |                                                      |
//!   Play <---- (finished) ---- Pause <--> Pausing --> Resume -----(click)-+
//!    |                           |                      ^
//!    |                           +--> Applying (locked) |  (partial files wait on disk)
//!    +--(click)--> Starting --> Running --(game exits)--> Play
//! ```
//!
//! The "Update runner" button is a second, independent output ([`RunnerButton`]): it replaces
//! "Play" only while the page is idle, and the runner update stays visible (as "Cancel") for as
//! long as it runs.
//!
//! The two small round buttons beside "Play" are outputs too: the game *update* button and the
//! *pre-download* button are shown only on an idle, complete game, and only while an update or a
//! pre-download is on offer (`update_visible`, `preload_visible`).
//!
//! This module is deliberately free of GTK and of I/O: the caller reads the world (disk, the
//! download registry, the launcher) into [`PageInputs`] and applies the returned [`PageView`].

use crate::state::OpPhase;
use std::time::Duration;

/// What the main button of the game page does right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionState {
    /// Nothing is installed: pressing the button starts an install.
    Install,
    /// Unfinished work waits on disk or the operation is paused: pressing it resumes.
    Resume,
    /// A transfer is running: pressing it pauses.
    Pause,
    /// Pause was requested and the worker has not stopped yet. Locked, so "Resume" is never
    /// offered while the worker still owns the files.
    Pausing,
    /// Patches are being applied. Local work that cannot be paused: locked.
    Applying,
    /// The game is installed and ready: pressing it launches.
    Play,
    /// The launcher is starting the game process. Locked.
    Starting,
    /// The game is running. Locked.
    Running,
}

impl ActionState {
    /// Whether the button reacts to presses in this state.
    pub fn is_interactive(self) -> bool {
        !matches!(
            self,
            Self::Pausing | Self::Applying | Self::Starting | Self::Running
        )
    }

    /// Stable lowercase name for logs and docs (`install`, `resume`, ...).
    pub fn name(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Resume => "resume",
            Self::Pause => "pause",
            Self::Pausing => "pausing",
            Self::Applying => "applying",
            Self::Play => "play",
            Self::Starting => "starting",
            Self::Running => "running",
        }
    }
}

/// The "Update runner" button next to "Play" (updatable runners mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunnerButton {
    /// Not shown: "Play" (or whatever the main button is) stays.
    Hidden,
    /// A newer runner is available and the page is idle: shown instead of "Play".
    Update,
    /// The runner update is running: the button cancels it.
    Cancel,
}

/// Everything the page looks at, as plain values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageInputs {
    /// Where the game's install / update / pre-download operation is.
    pub op: OpPhase,
    /// Unfinished work is on disk (interrupted install, staging directories).
    pub resumable: bool,
    /// The game's files are complete and launchable.
    pub fully_downloaded: bool,
    /// The launcher is starting the game (between pressing "Play" and the process existing).
    pub launching: bool,
    /// The game process is running.
    pub running: bool,
    /// A runner update started from this page is in progress.
    pub runner_updating: bool,
    /// A newer runner than the game's is available and the mode is on.
    pub runner_update_pending: bool,
    /// The servers publish a game version newer than the installed one.
    pub update_available: bool,
    /// A pre-download is published that is neither installed nor already downloaded.
    pub preload_offered: bool,
}

/// What the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageView {
    pub action: ActionState,
    pub runner: RunnerButton,
    /// The "update the game" button.
    pub update_visible: bool,
    /// The "pre-download the update" button.
    pub preload_visible: bool,
}

/// Decides what the game page shows. Pure: the same inputs always give the same view.
pub fn derive_page(inputs: &PageInputs) -> PageView {
    let action = match inputs.op {
        OpPhase::Patching => ActionState::Applying,
        OpPhase::Running => ActionState::Pause,
        OpPhase::Pausing => ActionState::Pausing,
        OpPhase::Paused => ActionState::Resume,
        OpPhase::Idle if inputs.resumable => ActionState::Resume,
        OpPhase::Idle if inputs.launching => ActionState::Starting,
        OpPhase::Idle if inputs.running => ActionState::Running,
        OpPhase::Idle if inputs.fully_downloaded => ActionState::Play,
        OpPhase::Idle => ActionState::Install,
    };
    // "Update runner" only takes the place of a button that would be "Play": the game must be
    // installed and nothing else may be going on (including a launch that is under way).
    let idle = inputs.fully_downloaded
        && inputs.op == OpPhase::Idle
        && !inputs.resumable
        && !inputs.launching
        && !inputs.running;
    let runner = if inputs.runner_updating {
        RunnerButton::Cancel
    } else if idle && inputs.runner_update_pending {
        RunnerButton::Update
    } else {
        RunnerButton::Hidden
    };
    // Both offers are about a complete, untouched game: while anything runs, is paused or waits
    // on disk, the main button owns the page.
    let offerable = inputs.fully_downloaded && inputs.op == OpPhase::Idle && !inputs.resumable;
    PageView {
        action,
        runner,
        update_visible: offerable && inputs.update_available,
        preload_visible: offerable && inputs.preload_offered,
    }
}

/// Whether the published pre-download is still worth offering: one is published (`offered` holds
/// its version) and it is neither the installed version nor the one already downloaded into the
/// pre-download cache. This is what feeds [`PageInputs::preload_offered`].
pub fn preload_worth_offering(
    offered: Option<&str>,
    installed: Option<&str>,
    cached: Option<&str>,
) -> bool {
    offered.is_some_and(|version| installed != Some(version) && cached != Some(version))
}

/// What the page does about its update and pre-download lookups on one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferCheck {
    /// Keep the current answers.
    Keep,
    /// Ask the servers again; the current answers stay meanwhile.
    Ask,
    /// An operation has just ended and changed what is installed or cached: drop the old answers
    /// (the buttons stay hidden meanwhile) and ask again.
    ForgetAndAsk,
}

/// Decides, once per tick, whether the offers are looked up again. Pure.
///
/// - `was_active` / `active`: whether a download operation was / is running (previous and
///   current tick).
/// - `since_last_check`: time since the offers were last looked up.
/// - `recheck_every`: how often an idle page asks again, so an offer published while the launcher
///   stays open appears without reopening the page.
pub fn offer_check(
    was_active: bool,
    active: bool,
    since_last_check: Duration,
    recheck_every: Duration,
) -> OfferCheck {
    if was_active && !active {
        OfferCheck::ForgetAndAsk
    } else if !active && since_last_check >= recheck_every {
        OfferCheck::Ask
    } else {
        OfferCheck::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHASES: [OpPhase; 5] = [
        OpPhase::Idle,
        OpPhase::Running,
        OpPhase::Patching,
        OpPhase::Pausing,
        OpPhase::Paused,
    ];

    fn idle_installed() -> PageInputs {
        PageInputs {
            op: OpPhase::Idle,
            resumable: false,
            fully_downloaded: true,
            launching: false,
            running: false,
            runner_updating: false,
            runner_update_pending: false,
            update_available: false,
            preload_offered: false,
        }
    }

    /// Every combination of the inputs (5 x 2^8 = 1280).
    fn all_inputs() -> Vec<PageInputs> {
        let mut all = Vec::new();
        for op in PHASES {
            for bits in 0u16..256 {
                all.push(PageInputs {
                    op,
                    resumable: bits & 1 != 0,
                    fully_downloaded: bits & 2 != 0,
                    launching: bits & 4 != 0,
                    running: bits & 8 != 0,
                    runner_updating: bits & 16 != 0,
                    runner_update_pending: bits & 32 != 0,
                    update_available: bits & 64 != 0,
                    preload_offered: bits & 128 != 0,
                });
            }
        }
        all
    }

    fn action(inputs: PageInputs) -> ActionState {
        derive_page(&inputs).action
    }

    #[test]
    fn a_fresh_folder_offers_install_and_an_installed_game_offers_play() {
        let fresh = PageInputs {
            fully_downloaded: false,
            ..idle_installed()
        };
        assert_eq!(action(fresh), ActionState::Install);
        assert_eq!(action(idle_installed()), ActionState::Play);
    }

    #[test]
    fn unfinished_work_on_disk_offers_resume_not_install_or_play() {
        let interrupted = PageInputs {
            resumable: true,
            fully_downloaded: false,
            ..idle_installed()
        };
        assert_eq!(action(interrupted), ActionState::Resume);
        // An update that was interrupted leaves the game installed *and* resumable.
        let interrupted_update = PageInputs {
            resumable: true,
            ..idle_installed()
        };
        assert_eq!(action(interrupted_update), ActionState::Resume);
    }

    #[test]
    fn each_operation_phase_has_its_own_button() {
        let with = |op| PageInputs {
            op,
            ..idle_installed()
        };
        assert_eq!(action(with(OpPhase::Running)), ActionState::Pause);
        assert_eq!(action(with(OpPhase::Pausing)), ActionState::Pausing);
        assert_eq!(action(with(OpPhase::Paused)), ActionState::Resume);
        assert_eq!(action(with(OpPhase::Patching)), ActionState::Applying);
    }

    #[test]
    fn pausing_is_locked_so_resume_is_never_offered_while_the_worker_runs() {
        assert!(!ActionState::Pausing.is_interactive());
        assert!(ActionState::Resume.is_interactive());
        assert!(ActionState::Pause.is_interactive());
    }

    #[test]
    fn launching_and_running_show_their_own_locked_buttons() {
        let launching = PageInputs {
            launching: true,
            ..idle_installed()
        };
        assert_eq!(action(launching), ActionState::Starting);
        let running = PageInputs {
            running: true,
            ..idle_installed()
        };
        assert_eq!(action(running), ActionState::Running);
        assert!(!ActionState::Starting.is_interactive());
        assert!(!ActionState::Running.is_interactive());
        assert!(!ActionState::Applying.is_interactive());
    }

    #[test]
    fn a_running_download_wins_over_everything_the_game_is_doing() {
        let download_while_playing = PageInputs {
            op: OpPhase::Running,
            running: true,
            ..idle_installed()
        };
        assert_eq!(action(download_while_playing), ActionState::Pause);
    }

    #[test]
    fn update_runner_replaces_play_only_when_the_page_is_idle() {
        let pending = PageInputs {
            runner_update_pending: true,
            ..idle_installed()
        };
        assert_eq!(derive_page(&pending).runner, RunnerButton::Update);
        assert_eq!(derive_page(&pending).action, ActionState::Play);

        for blocked in [
            PageInputs {
                op: OpPhase::Running,
                ..pending
            },
            PageInputs {
                op: OpPhase::Paused,
                ..pending
            },
            PageInputs {
                op: OpPhase::Patching,
                ..pending
            },
            PageInputs {
                resumable: true,
                ..pending
            },
            PageInputs {
                running: true,
                ..pending
            },
            PageInputs {
                launching: true,
                ..pending
            },
            PageInputs {
                fully_downloaded: false,
                ..pending
            },
        ] {
            assert_eq!(
                derive_page(&blocked).runner,
                RunnerButton::Hidden,
                "{blocked:?}"
            );
        }
    }

    #[test]
    fn a_running_runner_update_keeps_its_cancel_button_whatever_else_happens() {
        for inputs in all_inputs().into_iter().filter(|i| i.runner_updating) {
            assert_eq!(
                derive_page(&inputs).runner,
                RunnerButton::Cancel,
                "{inputs:?}"
            );
        }
    }

    #[test]
    fn invariants_hold_for_every_combination_of_inputs() {
        for inputs in all_inputs() {
            let view = derive_page(&inputs);
            // The operation, when there is one, always decides the main button.
            match inputs.op {
                OpPhase::Idle => {}
                OpPhase::Running => assert_eq!(view.action, ActionState::Pause, "{inputs:?}"),
                OpPhase::Pausing => assert_eq!(view.action, ActionState::Pausing, "{inputs:?}"),
                OpPhase::Paused => assert_eq!(view.action, ActionState::Resume, "{inputs:?}"),
                OpPhase::Patching => assert_eq!(view.action, ActionState::Applying, "{inputs:?}"),
            }
            // "Update runner" never shows over a main button that is not "Play".
            if view.runner == RunnerButton::Update {
                assert_eq!(view.action, ActionState::Play, "{inputs:?}");
            }
            // Nothing offers Play or Install while work is pending on disk.
            if inputs.resumable {
                assert!(
                    !matches!(view.action, ActionState::Play | ActionState::Install),
                    "{inputs:?}"
                );
            }
            // Deterministic.
            assert_eq!(view, derive_page(&inputs));
        }
    }

    /// The rules the game page followed before this module existed (the `ActionMode` block of
    /// its tick), kept here as the reference the new function must agree with.
    #[derive(Debug, PartialEq, Eq)]
    enum Legacy {
        Applying,
        Pause,
        Resume,
        Untouched,
    }

    fn legacy(op: OpPhase, resumable: bool) -> Legacy {
        let patching = op == OpPhase::Patching;
        let active = matches!(op, OpPhase::Running | OpPhase::Patching | OpPhase::Pausing);
        let paused = matches!(op, OpPhase::Pausing | OpPhase::Paused);
        if patching {
            Legacy::Applying
        } else if active && !paused {
            Legacy::Pause
        } else if active || resumable || paused {
            Legacy::Resume
        } else {
            Legacy::Untouched
        }
    }

    #[test]
    fn agrees_with_the_previous_page_logic_except_for_the_new_pausing_state() {
        for inputs in all_inputs() {
            let new = derive_page(&inputs).action;
            match legacy(inputs.op, inputs.resumable) {
                Legacy::Applying => assert_eq!(new, ActionState::Applying, "{inputs:?}"),
                Legacy::Pause => assert_eq!(new, ActionState::Pause, "{inputs:?}"),
                // "Resume" while the worker was still stopping is the one deliberate change.
                Legacy::Resume => assert!(
                    matches!(new, ActionState::Resume | ActionState::Pausing),
                    "{inputs:?} -> {new:?}"
                ),
                // The old tick left the button alone: Install / Play / Starting / Running.
                Legacy::Untouched => assert!(
                    matches!(
                        new,
                        ActionState::Install
                            | ActionState::Play
                            | ActionState::Starting
                            | ActionState::Running
                    ),
                    "{inputs:?} -> {new:?}"
                ),
            }
        }
    }

    #[test]
    fn the_previous_runner_button_rule_is_preserved_apart_from_the_launch_guard() {
        for inputs in all_inputs() {
            let old_idle = inputs.fully_downloaded
                && inputs.op == OpPhase::Idle
                && !inputs.resumable
                && !inputs.running;
            let old_shown = inputs.runner_updating || (old_idle && inputs.runner_update_pending);
            let new_shown = derive_page(&inputs).runner != RunnerButton::Hidden;
            if inputs.launching && !inputs.runner_updating {
                // New: a launch under way keeps "Starting" instead of swapping in the update button.
                assert!(!new_shown, "{inputs:?}");
            } else {
                assert_eq!(old_shown, new_shown, "{inputs:?}");
            }
        }
    }

    #[test]
    fn the_update_and_preload_buttons_show_only_on_an_idle_complete_game() {
        let offers = PageInputs {
            update_available: true,
            preload_offered: true,
            ..idle_installed()
        };
        let view = derive_page(&offers);
        assert!(view.update_visible && view.preload_visible);

        for blocked in [
            PageInputs {
                op: OpPhase::Running,
                ..offers
            },
            PageInputs {
                op: OpPhase::Pausing,
                ..offers
            },
            PageInputs {
                op: OpPhase::Paused,
                ..offers
            },
            PageInputs {
                op: OpPhase::Patching,
                ..offers
            },
            PageInputs {
                resumable: true,
                ..offers
            },
            PageInputs {
                fully_downloaded: false,
                ..offers
            },
        ] {
            let view = derive_page(&blocked);
            assert!(!view.update_visible && !view.preload_visible, "{blocked:?}");
        }
        // Nothing on offer, nothing shown.
        let quiet = derive_page(&idle_installed());
        assert!(!quiet.update_visible && !quiet.preload_visible);
    }

    #[test]
    fn offers_never_show_over_a_main_button_other_than_play_or_a_locked_game_state() {
        for inputs in all_inputs() {
            let view = derive_page(&inputs);
            if view.update_visible || view.preload_visible {
                assert!(
                    matches!(
                        view.action,
                        ActionState::Play | ActionState::Starting | ActionState::Running
                    ),
                    "{inputs:?} -> {:?}",
                    view.action
                );
            }
        }
    }

    /// The expression the page used for the pre-download button before it moved here:
    /// `!paused_preload && !active && fully_downloaded && offered`, where `paused_preload` came
    /// from the stored UI state and `active` from the registry.
    fn legacy_preload(op: OpPhase, paused_preload: bool, fully: bool, offered: bool) -> bool {
        let active = matches!(op, OpPhase::Running | OpPhase::Patching | OpPhase::Pausing);
        !paused_preload && !active && fully && offered
    }

    #[test]
    fn the_preload_rule_matches_the_previous_expression_in_every_reachable_world() {
        for op in PHASES {
            for preload_kind in [false, true] {
                for fully in [false, true] {
                    for offered in [false, true] {
                        // The kind of operation only exists while there is one.
                        if op == OpPhase::Idle && preload_kind {
                            continue;
                        }
                        // A paused install / update leaves unfinished work, so the game is not
                        // complete; only a paused *pre-download* leaves a complete game.
                        if matches!(op, OpPhase::Paused | OpPhase::Pausing)
                            && !preload_kind
                            && fully
                        {
                            continue;
                        }
                        let inputs = PageInputs {
                            op,
                            fully_downloaded: fully,
                            preload_offered: offered,
                            ..idle_installed()
                        };
                        let paused_preload = preload_kind;
                        assert_eq!(
                            derive_page(&inputs).preload_visible,
                            legacy_preload(op, paused_preload, fully, offered),
                            "{op:?} preload_kind={preload_kind} fully={fully} offered={offered}"
                        );
                    }
                }
            }
        }
    }

    const EVERY: Duration = Duration::from_secs(30 * 60);

    #[test]
    fn offers_are_forgotten_and_asked_again_when_an_operation_has_just_ended() {
        for since in [Duration::ZERO, EVERY, EVERY * 2] {
            assert_eq!(
                offer_check(true, false, since, EVERY),
                OfferCheck::ForgetAndAsk
            );
        }
    }

    #[test]
    fn an_idle_page_asks_again_only_once_the_interval_has_passed() {
        let just_before = EVERY - Duration::from_secs(1);
        assert_eq!(
            offer_check(false, false, just_before, EVERY),
            OfferCheck::Keep
        );
        assert_eq!(offer_check(false, false, EVERY, EVERY), OfferCheck::Ask);
        assert_eq!(offer_check(false, false, EVERY * 2, EVERY), OfferCheck::Ask);
    }

    #[test]
    fn offers_are_never_looked_up_while_an_operation_is_active() {
        for was_active in [false, true] {
            for since in [Duration::ZERO, EVERY, EVERY * 10] {
                assert_eq!(
                    offer_check(was_active, true, since, EVERY),
                    OfferCheck::Keep,
                    "was_active={was_active} since={since:?}"
                );
            }
        }
    }

    /// The `if` chain the game page's tick used before it called `offer_check`.
    fn legacy_offer_check(
        was_active: bool,
        active: bool,
        since: Duration,
        every: Duration,
    ) -> OfferCheck {
        let just_finished = was_active && !active;
        if just_finished {
            OfferCheck::ForgetAndAsk
        } else if !active && since >= every {
            OfferCheck::Ask
        } else {
            OfferCheck::Keep
        }
    }

    #[test]
    fn offer_check_agrees_with_the_previous_inline_rule() {
        for was_active in [false, true] {
            for active in [false, true] {
                for since in [
                    Duration::ZERO,
                    EVERY - Duration::from_nanos(1),
                    EVERY,
                    EVERY * 3,
                ] {
                    assert_eq!(
                        offer_check(was_active, active, since, EVERY),
                        legacy_offer_check(was_active, active, since, EVERY),
                        "was_active={was_active} active={active} since={since:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_pre_download_is_worth_offering_only_when_published_and_neither_installed_nor_cached() {
        assert!(!preload_worth_offering(None, None, None));
        assert!(!preload_worth_offering(None, Some("5.1"), Some("5.2")));
        assert!(preload_worth_offering(Some("5.2"), None, None));
        assert!(preload_worth_offering(Some("5.2"), Some("5.1"), None));
        assert!(!preload_worth_offering(Some("5.2"), Some("5.2"), None));
        assert!(!preload_worth_offering(
            Some("5.2"),
            Some("5.1"),
            Some("5.2")
        ));
    }

    /// `PreloadDiskState::needs_preload` of `ichigo-ui`, which this function replaced.
    fn legacy_needs_preload(offered: &str, installed: Option<&str>, cached: Option<&str>) -> bool {
        installed != Some(offered) && cached != Some(offered)
    }

    #[test]
    fn the_pre_download_rule_agrees_with_the_previous_page_method() {
        let versions = [None, Some("5.1"), Some("5.2")];
        for offered in versions {
            for installed in versions {
                for cached in versions {
                    let expected = offered
                        .map(|version| legacy_needs_preload(version, installed, cached))
                        .unwrap_or(false);
                    assert_eq!(
                        preload_worth_offering(offered, installed, cached),
                        expected,
                        "offered={offered:?} installed={installed:?} cached={cached:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn names_are_unique_and_stable() {
        let all = [
            ActionState::Install,
            ActionState::Resume,
            ActionState::Pause,
            ActionState::Pausing,
            ActionState::Applying,
            ActionState::Play,
            ActionState::Starting,
            ActionState::Running,
        ];
        let mut names: Vec<_> = all.iter().map(|state| state.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert_eq!(ActionState::Pausing.name(), "pausing");
    }
}
