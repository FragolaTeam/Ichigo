//! Explicit states of the two runner life cycles the interface shows.
//!
//! Both used to be implied by a few flags and by the look of a button. Here each is one pure
//! function of those flags, so the rules are written once and tested as truth tables; `ichigo-ui`
//! only draws the answer. See `docs/STATE_MACHINES.md` (machines 5 and 6).
//!
//! No I/O and no GTK in this file.

/// Where the "Update runner" button of a game page is (updatable runners mode).
///
/// ```text
/// Hidden -> Available -> Updating -> Hidden          (finished)
///                |            |  \-> Available       (failed or cancelled)
///                |            \-> Cancelling -> Available
///                \-> Hidden                          (the game's runner is current)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunnerUpdateState {
    /// Nothing to update: the button is not shown.
    Hidden,
    /// A newer runner than the game's exists: the button offers the update.
    Available,
    /// The update runs (download, unpacking, clean-up): the button cancels it.
    Updating,
    /// Cancel was pressed and the update has not stopped yet: nothing to press.
    Cancelling,
}

impl RunnerUpdateState {
    /// Decides the state from what the page knows.
    ///
    /// `cancel_requested` only matters while `updating`.
    pub fn derive(pending: bool, updating: bool, cancel_requested: bool) -> Self {
        if updating {
            if cancel_requested {
                Self::Cancelling
            } else {
                Self::Updating
            }
        } else if pending {
            Self::Available
        } else {
            Self::Hidden
        }
    }

    /// Whether the button reacts to presses.
    pub fn is_interactive(self) -> bool {
        matches!(self, Self::Available | Self::Updating)
    }

    /// Stable lowercase name for logs and docs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::Available => "available",
            Self::Updating => "updating",
            Self::Cancelling => "cancelling",
        }
    }
}

/// The state of one row of the runners list, which decides its single button.
///
/// ```text
/// NotInstalled -> Installing -> Installed -> Removing -> NotInstalled
///                    |  \-> Cancelling -> NotInstalled   (partial files removed)
///                    \-> NotInstalled                     (failed)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunnerRowState {
    /// Not installed: the button downloads it.
    NotInstalled,
    /// Downloading or unpacking: the button stops it.
    Installing,
    /// Stop was requested; the installing thread is cleaning up. Nothing to press.
    Cancelling,
    /// Installed: the button removes it.
    Installed,
    /// Being removed. Nothing to press.
    Removing,
    /// Not installed and not installing, yet marked busy: an action just finished or is about to
    /// start and the row will be rebuilt. Nothing to press.
    Settling,
}

impl RunnerRowState {
    /// * `installed`: the runner is on disk.
    /// * `busy`: an install or removal was started from the list and has not reported back.
    /// * `installing`: `None` when the runner is not installing, otherwise whether the stop was
    ///   already requested.
    pub fn derive(installed: bool, busy: bool, installing: Option<bool>) -> Self {
        if installed {
            return if busy {
                Self::Removing
            } else {
                Self::Installed
            };
        }
        match installing {
            Some(true) => Self::Cancelling,
            Some(false) => Self::Installing,
            None if busy => Self::Settling,
            None => Self::NotInstalled,
        }
    }

    /// Whether the row's button reacts to presses.
    pub fn is_interactive(self) -> bool {
        matches!(
            self,
            Self::NotInstalled | Self::Installing | Self::Installed
        )
    }

    /// The button stops an installation (so it carries the "Cancel download" tooltip).
    pub fn is_installing(self) -> bool {
        matches!(self, Self::Installing | Self::Cancelling)
    }

    /// Stable lowercase name for logs and docs.
    pub fn name(self) -> &'static str {
        match self {
            Self::NotInstalled => "not-installed",
            Self::Installing => "installing",
            Self::Cancelling => "cancelling",
            Self::Installed => "installed",
            Self::Removing => "removing",
            Self::Settling => "settling",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runner_update_states_follow_the_flags() {
        use RunnerUpdateState::*;
        assert_eq!(RunnerUpdateState::derive(false, false, false), Hidden);
        assert_eq!(RunnerUpdateState::derive(true, false, false), Available);
        assert_eq!(RunnerUpdateState::derive(true, true, false), Updating);
        assert_eq!(RunnerUpdateState::derive(true, true, true), Cancelling);
        // While it runs the update stays visible even after the pending release was installed
        // (the flag drops to false once the game's runner is the new one).
        assert_eq!(RunnerUpdateState::derive(false, true, false), Updating);
        assert_eq!(RunnerUpdateState::derive(false, true, true), Cancelling);
    }

    #[test]
    fn a_stale_cancel_request_does_not_matter_once_the_update_is_over() {
        assert_eq!(
            RunnerUpdateState::derive(true, false, true),
            RunnerUpdateState::Available
        );
        assert_eq!(
            RunnerUpdateState::derive(false, false, true),
            RunnerUpdateState::Hidden
        );
    }

    #[test]
    fn only_available_and_updating_can_be_pressed() {
        for pending in [false, true] {
            for updating in [false, true] {
                for cancel in [false, true] {
                    let state = RunnerUpdateState::derive(pending, updating, cancel);
                    let expected = matches!(
                        state,
                        RunnerUpdateState::Available | RunnerUpdateState::Updating
                    );
                    assert_eq!(state.is_interactive(), expected);
                }
            }
        }
    }

    /// The rule the runners list followed before this enum existed.
    fn legacy_sensitive(installed: bool, busy: bool, installing: Option<bool>) -> bool {
        let installing = if installed { None } else { installing };
        match installing {
            Some(cancelling) => !cancelling,
            None => !busy,
        }
    }

    fn legacy_stop_button(installed: bool, installing: Option<bool>) -> bool {
        !installed && installing.is_some()
    }

    #[test]
    fn row_states_agree_with_the_previous_list_logic_for_every_combination() {
        for installed in [false, true] {
            for busy in [false, true] {
                for installing in [None, Some(false), Some(true)] {
                    let state = RunnerRowState::derive(installed, busy, installing);
                    assert_eq!(
                        state.is_interactive(),
                        legacy_sensitive(installed, busy, installing),
                        "{installed} {busy} {installing:?} -> {state:?}"
                    );
                    assert_eq!(
                        state.is_installing(),
                        legacy_stop_button(installed, installing),
                        "{installed} {busy} {installing:?} -> {state:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn row_states_have_the_expected_names_for_the_usual_cases() {
        use RunnerRowState::*;
        assert_eq!(RunnerRowState::derive(false, false, None), NotInstalled);
        assert_eq!(RunnerRowState::derive(false, true, Some(false)), Installing);
        assert_eq!(RunnerRowState::derive(false, true, Some(true)), Cancelling);
        assert_eq!(RunnerRowState::derive(true, false, None), Installed);
        assert_eq!(RunnerRowState::derive(true, true, None), Removing);
        assert_eq!(RunnerRowState::derive(false, true, None), Settling);
        // An installed runner is never "installing", whatever a stale cancel flag says.
        assert_eq!(RunnerRowState::derive(true, false, Some(true)), Installed);
    }

    #[test]
    fn names_are_unique() {
        let mut names = vec![
            RunnerRowState::NotInstalled.name(),
            RunnerRowState::Installing.name(),
            RunnerRowState::Cancelling.name(),
            RunnerRowState::Installed.name(),
            RunnerRowState::Removing.name(),
            RunnerRowState::Settling.name(),
            RunnerUpdateState::Hidden.name(),
            RunnerUpdateState::Available.name(),
            RunnerUpdateState::Updating.name(),
            RunnerUpdateState::Cancelling.name(),
        ];
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        // `cancelling` is shared on purpose: it names the same idea in both life cycles.
        assert_eq!(names.len(), before - 1);
    }
}
