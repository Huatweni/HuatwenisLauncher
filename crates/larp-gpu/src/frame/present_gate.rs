//! Direct frames share a single deadline between flip and Present.
//! Adapted from VODKA 0.9.2 frame/cadence.rs for our absolute tick clock.
//! Leave the entire wait at flip until a real present has succeeded.

use super::{Duration, FLIP, Instant, Mutex, Ordering, Tick};
use std::sync::OnceLock;

const MARGIN: Duration = Duration::from_micros(300);
const MAX: Duration = Duration::from_millis(6);

#[derive(Clone, Copy)]
pub(crate) struct Gate {
    generation: u64,
    tick: u64,
    release: Instant,
    deadline: Instant,
}

#[derive(Default)]
struct State {
    pending: Option<Gate>,
    // Generation, last accepted frame, and the recent peak copy time.
    recent: Option<(u64, Instant, Duration)>,
}

impl State {
    fn plan(&mut self, next: Tick, start: Instant, direct: bool) -> Option<Gate> {
        if self.pending.take().is_some() {
            self.recent = None;
        }
        if !direct || next.interval < Duration::from_millis(4) {
            self.recent = None;
            return None;
        }
        let deadline = start.checked_add(next.wait)?;
        let reserve = match self.recent {
            Some((generation, last, peak))
                if generation == next.generation
                    && start.saturating_duration_since(last) < Duration::from_millis(250) =>
            {
                (peak + MARGIN).clamp(Duration::from_millis(1), MAX.min(next.interval * 55 / 100))
            }
            _ => {
                self.recent = None;
                Duration::ZERO
            }
        };
        let release = deadline - reserve.min(next.wait);
        Some(Gate {
            generation: next.generation,
            tick: next.tick,
            release,
            deadline,
        })
    }

    fn observe(&mut self, gate: Gate, ready: Instant, accepted: bool) {
        if !accepted {
            self.recent = None;
            return;
        }
        let old = self.recent.map_or(Duration::ZERO, |(_, _, peak)| peak);
        let work = ready.saturating_duration_since(gate.release);
        let peak = work.max(old - old / 500).min(MAX - MARGIN);
        self.recent = Some((gate.generation, ready, peak));
    }
}

static STATE: Mutex<State> = Mutex::new(State {
    pending: None,
    recent: None,
});

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_PRESENT_GATE").map_or(true, |s| {
            !matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "0" | "off" | "false" | "no"
            )
        })
    })
}

pub(super) fn plan(next: Tick, start: Instant, direct: bool) -> Option<Gate> {
    if !enabled() {
        return None;
    }
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .plan(next, start, direct)
}

pub(crate) fn take() -> Option<Gate> {
    if !enabled() {
        return None;
    }
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pending
        .take()
}

impl Gate {
    pub(super) fn first_wait(self) -> Duration {
        self.release.saturating_duration_since(Instant::now())
    }

    pub(super) fn arm(self) {
        STATE.lock().unwrap_or_else(|e| e.into_inner()).pending = Some(self);
    }

    fn current(self) -> bool {
        super::last(FLIP).load(Ordering::Relaxed) == self.tick
            && super::clock()
                .as_ref()
                .is_some_and(|c| c.generation == self.generation)
    }

    /// Called after copy preparation and before taking a queue turn.
    /// No scheduler, clock or graphics queue lock is held during the wait.
    pub(crate) fn wait(self, direct: bool) -> Option<Instant> {
        if !direct || !self.current() {
            return None;
        }
        let ready = Instant::now();
        super::sleep_precise(self.deadline.saturating_duration_since(ready));
        Some(ready)
    }

    pub(crate) fn finish(self, ready: Instant, accepted: bool) {
        if self.current() {
            STATE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .observe(self, ready, accepted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(ms: u64) -> Tick {
        let interval = Duration::from_millis(ms);
        Tick {
            tick: 4,
            wait: interval,
            interval,
            generation: 1,
        }
    }

    #[test]
    fn one_deadline_absorbs_copy_variation_without_extra_wait() {
        let mut state = State::default();
        let start = Instant::now();
        let first = state.plan(tick(16), start, true).unwrap();
        assert_eq!(first.release, first.deadline);
        state.observe(first, first.deadline + Duration::from_millis(4), true);
        let next = state.plan(tick(16), first.deadline, true).unwrap();
        for micros in [100, 2000, 4000, 5000] {
            let ready = next.release + Duration::from_micros(micros);
            let held = next.deadline.saturating_duration_since(ready);
            assert_eq!(ready + held, ready.max(start + Duration::from_millis(32)));
        }
        assert_eq!(next.deadline - next.release, Duration::from_micros(4300));
    }

    #[test]
    fn generator_cap_change_missing_present_and_loading_gaps_disarm() {
        let start = Instant::now();
        let mut state = State::default();
        let first = state.plan(tick(8), start, true).unwrap();
        state.observe(first, first.deadline + Duration::from_millis(90), true);
        let now = start + Duration::from_millis(100);
        let next = state.plan(tick(8), now, true).unwrap();
        assert_eq!(next.deadline - next.release, Duration::from_micros(4400));
        assert!(state.plan(tick(8), now, false).is_none());
        assert!(state.plan(tick(1), now, true).is_none());
        for case in 0..4 {
            state.observe(first, now, true);
            let mut t = tick(8);
            let mut at = now;
            match case {
                0 => t.generation += 1,
                1 => at += Duration::from_secs(1),
                2 => state.pending = Some(first),
                _ => state.observe(first, now, false),
            }
            let gate = state.plan(t, at, true).unwrap();
            assert_eq!(gate.deadline, gate.release);
        }
    }
}
