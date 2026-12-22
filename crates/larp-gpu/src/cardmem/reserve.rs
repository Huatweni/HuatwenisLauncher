//! Asks Windows to keep this process's video memory on a small card.
//!
//! Without a reservation, one spike past the budget (another program, a
//! resize, an overlay) can leave an 8 or 10 GB card running from the PC's
//! memory for a long time. `IDXGIAdapter3::SetVideoMemoryReservation` sets the
//! least the system holds the budget at.
//!
//! Adapted from Pina Colada v2.PINA.32 (GPL-3.0-or-later), after GimzzyLarp
//! #155 and LarpCity #430.

use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use super::Figures;

/// Discrete cards under this much memory reserve by default: 8 GB cards, and
/// 10 GB cards, which report a little under 10 GiB.
const SMALL_CARD: u64 = 10 << 30;
const EVERY: Duration = Duration::from_secs(1);
const STEP: u64 = 32 << 20;
const TRIES: u32 = 5;

/// `LARP_VRAM_RESERVE`: unset or empty leaves the choice to the card's size.
fn asked(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn wanted(asked: Option<bool>, uma: bool, memory: u64) -> bool {
    !uma && memory != 0 && asked.unwrap_or(memory < SMALL_CARD)
}

/// What to reserve now, or `None` to leave it. `available` is what the system
/// says could be reserved, `current` what it holds.
fn due(budget: u64, available: u64, current: u64, set: Option<u64>) -> Option<u64> {
    let target = available.min(budget);
    if target == 0 {
        return None;
    }
    let moved = set.is_none_or(|s| s.abs_diff(target) >= STEP) || current.abs_diff(target) > STEP;
    moved.then_some(target)
}

#[derive(Default)]
struct State {
    at: Option<Instant>,
    set: Option<u64>,
    refused: u32,
}

static STATE: Mutex<State> = Mutex::new(State { at: None, set: None, refused: 0 });

/// Called after each fresh look at the card's memory; asks at most once a second.
pub(super) fn look(figures: Option<Figures>) {
    static ON: OnceLock<bool> = OnceLock::new();
    let (Some(f), Some(host)) = (figures, crate::host::host_if_initialized()) else { return };
    if !*ON.get_or_init(|| {
        let value = std::env::var("LARP_VRAM_RESERVE").ok();
        wanted(asked(value.as_deref()), host.is_uma(), host.adapter_memory())
    }) {
        return;
    }
    let mut state = match STATE.try_lock() {
        Ok(state) => state,
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    if state.refused >= TRIES || state.at.is_some_and(|at| at.elapsed() < EVERY) {
        return;
    }
    state.at = Some(Instant::now());
    let Some([available, current]) = host.video_memory_reservation() else { return };
    let Some(target) = due(f.budget, available, current, state.set) else { return };
    match host.reserve_video_memory(target) {
        Ok(()) => {
            if state.set.is_none() {
                tracing::info!(
                    reserved_mb = target >> 20,
                    available_mb = available >> 20,
                    budget_mb = f.budget >> 20,
                    "card memory: reserved for this process (LARP_VRAM_RESERVE)"
                );
            }
            (state.set, state.refused) = (Some(target), 0);
        }
        Err(error) => {
            state.refused += 1;
            if state.refused == 1 {
                tracing::warn!(%error, asked_mb = target >> 20, "card memory: the system refused a reservation");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SMALL_CARD, STEP, asked, due, wanted};

    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;

    #[test]
    fn small_discrete_cards_reserve_unless_told_otherwise() {
        for memory in [6 * GB, 8 * GB, 10_067 * MB] {
            assert!(wanted(None, false, memory));
            assert!(!wanted(Some(false), false, memory));
            assert!(!wanted(Some(true), true, memory), "integrated");
        }
        for memory in [0, SMALL_CARD, 12 * GB, 24 * GB] {
            assert!(!wanted(None, false, memory));
        }
        assert!(wanted(Some(true), false, 24 * GB));
    }

    #[test]
    fn switch_words() {
        assert_eq!(asked(None), None);
        assert_eq!(asked(Some("")), None);
        assert_eq!(asked(Some("auto")), None);
        assert_eq!(asked(Some(" ON ")), Some(true));
        assert_eq!(asked(Some("0 ")), Some(false));
    }

    #[test]
    fn asks_only_for_a_real_change() {
        assert_eq!(due(7300 * MB, 8000 * MB, 0, None), Some(7300 * MB));
        assert_eq!(due(7300 * MB, 3900 * MB, 0, None), Some(3900 * MB), "no more than the system offers");
        assert_eq!(due(7300 * MB, 0, 0, None), None);
        let set = Some(7300 * MB);
        assert_eq!(due(7300 * MB, 8000 * MB, 7300 * MB, set), None);
        assert_eq!(due(7300 * MB + STEP, 8000 * MB, 7300 * MB, set), Some(7300 * MB + STEP));
        assert_eq!(due(7300 * MB, 8000 * MB, 0, set), Some(7300 * MB), "the system dropped it");
    }
}
