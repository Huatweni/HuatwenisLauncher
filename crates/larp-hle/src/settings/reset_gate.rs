//! Spaces out the changes that make the title reset its frame.
//!
//! A frame reset builds the targets, pools and alias pool again while the
//! host copies of the old ones are still on the card. A second reset before
//! they are let go stacks a third set: on an 8-10 GB card that went over the
//! budget and left the game at 3-10 fps until a restart. A change that needs
//! a reset therefore stays queued until the last one has settled; the newest
//! pick of each setting is the one given then.

use std::time::{Duration, Instant};

/// The least time between two resets: a single one dips for 5-10 s.
const MIN_GAP: Duration = Duration::from_secs(10);
/// The longest a change waits for the old pool to be let go.
const MAX_WAIT: Duration = Duration::from_secs(45);

/// Whether a change that resets the frame waits at `now`: `last` is when the
/// last reset was asked for, `old_pool` whether a replaced alias pool is
/// still on the card.
pub(super) fn holds(last: Option<Instant>, now: Instant, old_pool: bool) -> bool {
    last.is_some_and(|last| {
        let since = now.saturating_duration_since(last);
        since < MIN_GAP || (old_pool && since < MAX_WAIT)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_reset_is_not_held() {
        assert!(!holds(None, Instant::now(), true));
    }

    #[test]
    fn a_second_reset_waits_for_the_gap_and_the_old_pool() {
        let last = Instant::now();
        let at = |s| last + Duration::from_secs(s);
        assert!(holds(Some(last), at(0), false));
        assert!(holds(Some(last), at(9), false));
        assert!(!holds(Some(last), at(10), false));
        assert!(holds(Some(last), at(10), true));
        assert!(holds(Some(last), at(44), true));
        assert!(!holds(Some(last), at(45), true), "a pool that is never let go does not hold changes for good");
    }
}
