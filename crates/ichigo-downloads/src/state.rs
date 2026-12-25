use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use ichigo_locale::fl;

/// What the UI shows a running operation as doing. The numeric values are stable (they were the
/// `phase: u8` of earlier versions) and [`PATCHING_PHASE`] keeps the old constant alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum UiPhase {
    /// Asking the servers what to download (the initial value).
    #[default]
    Preparing = 0,
    Verifying = 1,
    Downloading = 2,
    Installing = 3,
    Validating = 4,
    Finishing = 5,
    /// HDiff / LDiff patches are applied to the game files: local work that cannot be paused.
    Patching = 6,
}

/// [`UiPhase::Patching`] as the number earlier versions used for it.
pub const PATCHING_PHASE: u8 = UiPhase::Patching as u8;

#[derive(Debug, Clone, Copy, Default)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: u64,
    pub net_speed: u64,
    pub phase: UiPhase,
    /// While patching: 1-based patch being applied and how many there are (`0` until known).
    pub patch_index: u32,
    pub patch_total: u32,
}

impl DownloadProgress {
    pub fn fraction(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            (self.downloaded as f64 / self.total as f64).clamp(0.0, 1.0)
        }
    }

    /// Applying patches: local work that cannot be paused, unlike a transfer.
    pub fn is_patching(&self) -> bool {
        self.phase == UiPhase::Patching
    }

    pub fn phase_label(&self) -> String {
        match self.phase {
            UiPhase::Patching => fl!("progress-patching"),
            UiPhase::Verifying => fl!("progress-verifying"),
            UiPhase::Downloading => fl!("progress-downloading"),
            UiPhase::Installing => fl!("progress-installing"),
            UiPhase::Validating => fl!("progress-validating"),
            UiPhase::Finishing => fl!("progress-finishing"),
            UiPhase::Preparing => fl!("progress-preparing"),
        }
    }
}

#[derive(Debug)]
pub enum InstallEvent {
    Status(String),
    Progress(DownloadProgress),
    Finished(std::result::Result<(), String>),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DownloadUiState {
    pub progress: DownloadProgress,
    pub paused: bool,
    /// The resumable operation is a HoYoverse pre-download, not an install/update.
    pub preload: bool,
}

/// Everything known about one game's operation, behind a single lock so readers never see the
/// running flag and the UI state disagree.
///
/// `token` exists exactly while a worker is registered. `ui` outlives it: a paused operation
/// keeps its progress (and the `paused` flag) so the page can offer "Resume".
#[derive(Default)]
struct Slot {
    token: Option<Arc<AtomicBool>>,
    ui: Option<DownloadUiState>,
}

impl Slot {
    /// Nothing left to remember: the slot can be dropped from the map.
    fn is_empty(&self) -> bool {
        self.token.is_none() && self.ui.is_none()
    }
}

type Slots = HashMap<String, Slot>;

static OPERATIONS: OnceLock<Mutex<Slots>> = OnceLock::new();

/// Lock a mutex, recovering the data if a panicking thread poisoned it. The map only holds
/// plain values, so it is always consistent and one panic must not wedge every later call.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn operations() -> &'static Mutex<Slots> {
    OPERATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Where a game's operation is in its life, as the UI sees it. One value instead of the
/// `active` / `paused` / `patching` flag combinations the game page used to decode itself.
///
/// ```text
/// Idle -> Running -> Patching -> Idle            (finished)
///            |          (not stoppable)
///            +-> Pausing -> Paused -> Running   (resume starts a new worker)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpPhase {
    /// No worker and nothing paused.
    Idle,
    /// A worker is transferring or verifying.
    Running,
    /// A worker is applying patches: it cannot be paused.
    Patching,
    /// Pause was requested but the worker has not stopped yet.
    Pausing,
    /// The worker stopped at the user's request; partial files wait for a resume.
    Paused,
}

/// The operation phase of `game_id`, read under one lock.
pub fn op_phase(game_id: &str) -> OpPhase {
    let map = lock(operations());
    let Some(slot) = map.get(game_id) else {
        return OpPhase::Idle;
    };
    let paused = slot.ui.is_some_and(|ui| ui.paused);
    let patching = slot.ui.is_some_and(|ui| ui.progress.is_patching());
    match (slot.token.is_some(), paused, patching) {
        (true, false, true) => OpPhase::Patching,
        (true, false, false) => OpPhase::Running,
        (true, true, _) => OpPhase::Pausing,
        (false, true, _) => OpPhase::Paused,
        (false, false, _) => OpPhase::Idle,
    }
}

/// Registration of a running operation. Dropping it (normally, on panic, or when the thread
/// could not be spawned) removes only this operation's entry, never a newer one.
pub(super) struct ActiveGuard {
    game_id: String,
    token: Arc<AtomicBool>,
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        let mut map = lock(operations());
        if let Some(slot) = map.get_mut(&self.game_id) {
            if slot
                .token
                .as_ref()
                .is_some_and(|t| Arc::ptr_eq(t, &self.token))
            {
                slot.token = None;
            }
            if slot.is_empty() {
                map.remove(&self.game_id);
            }
        }
    }
}

/// Claim the game for an operation; `None` if one is already running.
pub(super) fn register(game_id: &str, token: &Arc<AtomicBool>) -> Option<ActiveGuard> {
    let mut map = lock(operations());
    let slot = map.entry(game_id.to_owned()).or_default();
    if slot.token.is_some() {
        return None;
    }
    slot.token = Some(token.clone());
    Some(ActiveGuard {
        game_id: game_id.to_owned(),
        token: token.clone(),
    })
}

pub fn ui_state(game_id: &str) -> Option<DownloadUiState> {
    lock(operations()).get(game_id).and_then(|slot| slot.ui)
}

pub(super) fn set_state(game_id: &str, state: DownloadUiState) {
    lock(operations()).entry(game_id.to_owned()).or_default().ui = Some(state);
}

pub(super) fn set_progress(game_id: &str, mut progress: DownloadProgress) {
    let mut map = lock(operations());
    // Called every ~500 ms per transfer: only allocate the key the first time.
    if !map.contains_key(game_id) {
        map.insert(game_id.to_owned(), Slot::default());
    }
    let slot = map.get_mut(game_id).expect("slot inserted above");
    match slot.ui.as_mut() {
        Some(state) => {
            // Patch counts come from their own events (see `set_patch`): a plain progress
            // report must not wipe them while patching, and must not leak them afterwards.
            if progress.is_patching() {
                progress.patch_index = state.progress.patch_index;
                progress.patch_total = state.progress.patch_total;
            }
            state.progress = progress;
        }
        None => {
            slot.ui = Some(DownloadUiState {
                progress,
                ..Default::default()
            });
        }
    }
}

/// Which patch is being applied (`0, 0` when a patch run starts).
pub(super) fn set_patch(game_id: &str, index: u32, total: u32) {
    let mut map = lock(operations());
    let state = map
        .entry(game_id.to_owned())
        .or_default()
        .ui
        .get_or_insert_with(DownloadUiState::default);
    state.progress.patch_index = index;
    state.progress.patch_total = total;
}

pub(super) fn set_paused(game_id: &str, paused: bool) {
    lock(operations())
        .entry(game_id.to_owned())
        .or_default()
        .ui
        .get_or_insert_with(DownloadUiState::default)
        .paused = paused;
}

pub(super) fn clear_state(game_id: &str) {
    let mut map = lock(operations());
    if let Some(slot) = map.get_mut(game_id) {
        slot.ui = None;
        if slot.is_empty() {
            map.remove(game_id);
        }
    }
}

pub fn is_downloading(game_id: &str) -> bool {
    lock(operations())
        .get(game_id)
        .is_some_and(|slot| slot.token.is_some())
}

/// The game's operation is applying patches right now. That step is not a download: it cannot be
/// paused, and closing the launcher during it deserves its own warning.
pub fn is_patching(game_id: &str) -> bool {
    op_phase(game_id) == OpPhase::Patching
}

pub fn pause_game(game_id: &str) -> bool {
    // One lock for the whole decision: the worker cannot move into patching between the check
    // and the request.
    let mut map = lock(operations());
    let Some(slot) = map.get_mut(game_id) else {
        return false;
    };
    let Some(token) = slot.token.clone() else {
        return false;
    };
    let ui = slot.ui.get_or_insert_with(DownloadUiState::default);
    if !ui.paused && ui.progress.is_patching() {
        // Patches are applied without looking at the stop flag: asking would only make the
        // window claim a pause that does not happen.
        tracing::info!("[pause] ignored for {game_id}: patches are being applied");
        return false;
    }
    // The worker logs "paused after ..." when it really stops; the gap is the stop latency.
    tracing::info!("[pause] requested for {game_id}");
    token.store(true, Ordering::SeqCst);
    ui.paused = true;
    true
}

/// Ask every running operation to stop and wait (up to `timeout`) for the workers to
/// leave their files in a resumable state. Call when the application shuts down.
pub fn shutdown(timeout: Duration) {
    for slot in lock(operations()).values() {
        if let Some(token) = &slot.token {
            token.store(true, Ordering::SeqCst);
        }
    }
    let deadline = Instant::now() + timeout;
    while lock(operations()).values().any(|slot| slot.token.is_some()) && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_reports_do_not_wipe_the_patch_counter_but_other_phases_clear_it() {
        let id = "test-patch-counter";
        let report = |phase: UiPhase| DownloadProgress {
            phase,
            ..Default::default()
        };
        set_progress(id, report(UiPhase::Patching));
        set_patch(id, 668, 1177);
        set_progress(id, report(UiPhase::Patching));
        let progress = ui_state(id).unwrap().progress;
        assert!(progress.is_patching());
        assert_eq!((progress.patch_index, progress.patch_total), (668, 1177));

        set_progress(id, report(UiPhase::Downloading));
        let progress = ui_state(id).unwrap().progress;
        assert!(!progress.is_patching());
        assert_eq!((progress.patch_index, progress.patch_total), (0, 0));
        clear_state(id);
    }

    #[test]
    fn op_phase_follows_the_life_of_an_operation() {
        let id = "test-op-phase";
        let progress = |phase| DownloadProgress {
            phase,
            ..Default::default()
        };
        assert_eq!(op_phase(id), OpPhase::Idle);

        let token = Arc::new(AtomicBool::new(false));
        let guard = register(id, &token).expect("first registration");
        assert!(
            register(id, &Arc::new(AtomicBool::new(false))).is_none(),
            "a game has one operation at a time"
        );
        set_state(id, DownloadUiState::default());
        assert_eq!(op_phase(id), OpPhase::Running);

        // Patching cannot be paused: the request is refused and the flag stays down.
        set_progress(id, progress(UiPhase::Patching));
        assert_eq!(op_phase(id), OpPhase::Patching);
        assert!(!pause_game(id));
        assert!(!token.load(Ordering::SeqCst));
        assert_eq!(op_phase(id), OpPhase::Patching);

        // A transfer can: "pausing" until the worker lets go, then "paused".
        set_progress(id, progress(UiPhase::Downloading));
        assert!(pause_game(id));
        assert!(token.load(Ordering::SeqCst));
        assert_eq!(op_phase(id), OpPhase::Pausing);
        assert!(is_downloading(id));
        drop(guard);
        assert_eq!(op_phase(id), OpPhase::Paused);
        assert!(!is_downloading(id));
        assert!(ui_state(id).is_some_and(|state| state.paused));

        clear_state(id);
        assert_eq!(op_phase(id), OpPhase::Idle);
        assert!(ui_state(id).is_none());
    }

    #[test]
    fn a_stale_guard_never_releases_a_newer_operation() {
        let id = "test-stale-guard";
        let first = Arc::new(AtomicBool::new(false));
        let guard = register(id, &first).expect("registered");
        drop(guard);
        let second = Arc::new(AtomicBool::new(false));
        let _newer = register(id, &second).expect("registered again");
        assert!(is_downloading(id));
        assert!(!first.load(Ordering::SeqCst));
    }

    #[test]
    fn ui_phase_keeps_the_numbers_older_versions_used() {
        assert_eq!(PATCHING_PHASE, 6);
        assert_eq!(UiPhase::default() as u8, 0);
        assert_eq!(UiPhase::Downloading as u8, 2);
        assert_eq!(UiPhase::Finishing as u8, 5);
    }

    #[test]
    fn a_game_with_no_operation_is_never_patching() {
        assert!(!is_patching("test-no-operation"));
    }
}
