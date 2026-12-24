//! Observe the existing input gate from the warmup watcher. This also logs
//! a timeout when presents stop and no new hint can reach the display.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static ACCEPTED: AtomicBool = AtomicBool::new(false);

/// A real reading reached the title's input queue after all gates and remaps.
pub(super) fn accepted() {
    ACCEPTED.store(true, Ordering::Relaxed);
}

#[derive(Default, PartialEq, Debug, Clone, Copy)]
enum Hint {
    #[default]
    Hidden,
    Focus,
    Start,
    Delayed,
}

fn hint(seconds: u64, focused: bool, accepted: bool, compiling: bool) -> Hint {
    if compiling {
        return Hint::Hidden;
    }
    match seconds {
        90..=109 => Hint::Delayed,
        _ if accepted => Hint::Hidden,
        _ if !focused => Hint::Focus,
        _ => Hint::Start,
    }
}

#[derive(Default)]
pub(super) struct Prompt {
    armed: bool,
    done: bool,
    released: Option<Instant>,
    observed: bool,
    quiet_since: Option<Instant>,
    shown: Hint,
}

impl Prompt {
    fn show(&mut self, next: Hint) {
        if self.shown == next {
            return;
        }
        self.shown = next;
        larp_gpu::overlay::start_hint(match next {
            Hint::Hidden => &[],
            Hint::Focus => &["Switch back to the game window to continue"],
            Hint::Start => &["Press Enter (Space with TrueKeys) or controller Start / A"],
            Hint::Delayed => &["Still grey? Focus the game and try Enter, Space or Start / A.",
                               "If nothing changes, check logs/play.log.err"],
        });
    }

    pub(super) fn tick(&mut self, warming: bool) {
        if self.done {
            return;
        }
        if warming {
            if !self.armed {
                self.armed = true;
                ACCEPTED.store(false, Ordering::Relaxed);
                self.done = std::env::var("LARP_START_HINT").is_ok_and(|s| s.trim() == "0");
            }
            self.released = None;
            self.quiet_since = None;
            self.show(Hint::Hidden);
            return;
        }
        if !self.armed {
            return;
        }
        if larp_gpu::overlay::ingame::bench() || !larp_gpu::menu_accept_window() {
            self.show(Hint::Hidden);
            self.done = true;
            return;
        }
        let focused = super::mouse::game_window_focused();
        let start = self.released.get_or_insert_with(|| {
            tracing::info!(focused, "startup: input available, focus the window and press Enter, Space (TrueKeys) or Start / A");
            Instant::now()
        });
        let seconds = start.elapsed().as_secs();
        if !self.observed && ACCEPTED.load(Ordering::Relaxed) {
            self.observed = true;
            tracing::info!(seconds, focused, "startup: confirm input reached the input queue");
        }
        // The title can submit another large batch only after Start.
        // Count time without compile work, even if the title reports play.
        let compiling = larp_gpu::pipeline::compiling();
        if compiling {
            self.quiet_since = None;
        }
        let quiet = self.quiet_since.get_or_insert_with(Instant::now).elapsed().as_secs();
        let next = hint(quiet, focused, self.observed, compiling);
        if next == Hint::Delayed && self.shown != next {
            tracing::warn!(seconds, focused, start_received = self.observed,
                "startup: world not detected yet. If stuck, include logs/play.log.err");
        }
        self.show(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_and_input_change_the_hint_without_pressing_a_button() {
        assert_eq!(hint(0, false, false, false), Hint::Focus);
        assert_eq!(hint(1, true, false, false), Hint::Start);
        assert_eq!(hint(2, true, true, false), Hint::Hidden);
        assert_eq!(hint(89, false, true, false), Hint::Hidden);
    }

    #[test]
    fn delayed_help_is_temporary_even_if_input_was_seen() {
        for accepted in [true, false] {
            assert_eq!(hint(90, true, accepted, true), Hint::Hidden);
            assert_eq!(hint(90, true, accepted, false), Hint::Delayed);
            assert_eq!(hint(109, false, accepted, false), Hint::Delayed);
        }
        assert_eq!(hint(110, true, true, false), Hint::Hidden);
        assert_eq!(hint(110, true, false, false), Hint::Start);
    }
}
