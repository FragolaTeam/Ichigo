//! Hand-off of a helper process (or any resource) from the thread that starts it to the thread
//! that ends it, without a window in which it can be forgotten.
//!
//! The FPS unlocker is started by a helper thread, some seconds after the game; the thread that
//! waits for the game to exit must stop it. Both threads share a slot. The rule that keeps the
//! unlocker from outliving the game:
//!
//! 1. the exit side first clears `alive`, then calls [`take`];
//! 2. the start side calls [`park`], which checks `alive` while holding the slot's lock.
//!
//! Either `park` takes the lock first (the resource is in the slot, `take` finds it) or `take`
//! did (and `alive` was already false, so `park` refuses and gives the resource back). Checking
//! `alive` *before* locking leaves a gap where the game exits in between and nobody stops the
//! resource.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A poisoned slot still holds a valid `Option`, and a leaked process is worse than a panic that
/// already happened elsewhere, so the data is recovered.
fn lock<T>(slot: &Mutex<Option<T>>) -> MutexGuard<'_, Option<T>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Puts `value` in `slot` if the owner is still `alive`. Otherwise gives it back, and the caller
/// must stop it.
#[must_use = "a value that was not parked must be stopped by the caller"]
pub(crate) fn park<T>(slot: &Mutex<Option<T>>, alive: &AtomicBool, value: T) -> Option<T> {
    let mut guard = lock(slot);
    if alive.load(Ordering::Acquire) {
        *guard = Some(value);
        None
    } else {
        Some(value)
    }
}

/// Takes whatever was parked. Call it after clearing `alive`.
pub(crate) fn take<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    lock(slot).take()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_value_parked_while_the_owner_lives_is_found_by_take() {
        let slot = Mutex::new(None);
        let alive = AtomicBool::new(true);
        assert_eq!(park(&slot, &alive, 7), None);
        assert_eq!(take(&slot), Some(7));
        assert_eq!(take(&slot), None, "take empties the slot");
    }

    #[test]
    fn a_value_offered_after_the_owner_ended_is_refused_and_returned() {
        let slot = Mutex::new(None);
        let alive = AtomicBool::new(false);
        assert_eq!(park(&slot, &alive, 7), Some(7));
        assert_eq!(
            take(&slot),
            None,
            "nothing may be left behind for a take that already ran"
        );
    }

    #[test]
    fn a_poisoned_slot_still_hands_the_value_over() {
        let slot = Arc::new(Mutex::new(Some(1)));
        let poisoner = Arc::clone(&slot);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.lock().expect("not yet poisoned");
            panic!("poison the slot on purpose");
        })
        .join();
        assert!(slot.is_poisoned());
        assert_eq!(take(&slot), Some(1));
        let alive = AtomicBool::new(true);
        assert_eq!(park(&slot, &alive, 2), None);
        assert_eq!(take(&slot), Some(2));
    }

    /// Whatever the interleaving of the two sides, a value is either stopped by its starter or
    /// found by the exit side: never lost. Both sides start together (a barrier) many times so
    /// that the slot's lock, not luck, is what decides who wins.
    #[test]
    fn no_interleaving_loses_a_value() {
        use std::sync::Barrier;
        for _ in 0..5000 {
            let slot = Arc::new(Mutex::new(None));
            let alive = Arc::new(AtomicBool::new(true));
            let start = Arc::new(Barrier::new(2));
            let starter = {
                let (slot, alive, start) =
                    (Arc::clone(&slot), Arc::clone(&alive), Arc::clone(&start));
                std::thread::spawn(move || {
                    start.wait();
                    park(&slot, &alive, 1u8)
                })
            };
            start.wait();
            alive.store(false, Ordering::Release);
            let found = take(&slot);
            let refused = starter.join().expect("starter thread");
            // The exit side may run `take` before the starter parks (value then refused), or after
            // (value found). It must never be both lost: neither found nor refused.
            assert!(
                found.is_some() || refused.is_some(),
                "the value was lost: parked after the exit side had already looked"
            );
        }
    }
}
