//! One thread at a time in a pipeline's first `SetPipelineState`.
//!
//! The title's threads record lists side by side, so several bind pipelines at the same moment.
//! D3D12 allows that, but NVIDIA's driver finishes a pipeline inside its first bind and does not
//! guard all of that work: overlapping first binds have ended runs inside `nvwgf2umx.dll` (a read
//! at 0x444 of a null pointer, or the fast fail 0xC0000409). Here the first bind of each pipeline
//! object runs under a lock; every later one costs a load.
//!
//! After Pina Colada v2.PINA.33 (GPL-3.0) and Omega-VI 963bcdf, which keep the flag in the pipeline
//! and lock every bind for their lists recorded on worker threads. `LARP_PSO_FIRST_BIND_LOCK`:
//! unset is `first` on NVIDIA cards and off on others; `first`, `every` and `0` ask for one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    /// A pipeline's binds until a first one has returned, by stripes of addresses.
    First,
    /// Every bind, under one lock.
    Every,
}

/// The pipeline objects bound before, by their mixed address: a direct mapped table. Two that
/// share a slot, or one made at a released one's address, cost a locked bind more or less.
const SLOTS: usize = 1 << 14;
static BOUND: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static LOCKS: [Mutex<()>; 64] = [const { Mutex::new(()) }; 64];

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = parse(std::env::var("LARP_PSO_FIRST_BIND_LOCK").ok().as_deref(), larp_shader::emit::host_nvidia());
        tracing::info!(?mode, "pipelines: lock around binds (LARP_PSO_FIRST_BIND_LOCK)");
        mode
    })
}

fn parse(raw: Option<&str>, nvidia: bool) -> Mode {
    match raw.map(|raw| raw.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") => {
            if nvidia {
                Mode::First
            } else {
                Mode::Off
            }
        }
        Some("0" | "off" | "false" | "no") => Mode::Off,
        Some("every") => Mode::Every,
        Some(_) => Mode::First,
    }
}

fn mixed(key: usize) -> usize {
    ((key as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as usize
}

/// Runs `bind`, the `SetPipelineState` of the pipeline object at `key`.
#[inline]
pub(crate) fn run(key: usize, bind: impl FnOnce()) {
    run_in(mode(), key, bind);
}

#[inline]
fn run_in(mode: Mode, key: usize, bind: impl FnOnce()) {
    match mode {
        Mode::Off => bind(),
        Mode::First => {
            let at = mixed(key);
            let slot = &BOUND[at % SLOTS];
            if slot.load(Ordering::Acquire) == key {
                return bind();
            }
            // (The call never comes back into the layer: a poisoned lock guards nothing broken.)
            let _held = LOCKS[at % LOCKS.len()].lock().unwrap_or_else(|e| e.into_inner());
            bind();
            slot.store(key, Ordering::Release);
        }
        Mode::Every => {
            let _held = LOCKS[0].lock().unwrap_or_else(|e| e.into_inner());
            bind();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn the_switch_and_the_card_pick_the_mode() {
        for raw in [None, Some(""), Some("  ")] {
            assert_eq!(parse(raw, true), Mode::First);
            assert_eq!(parse(raw, false), Mode::Off);
        }
        for nvidia in [true, false] {
            assert_eq!(parse(Some("0"), nvidia), Mode::Off);
            assert_eq!(parse(Some(" Off "), nvidia), Mode::Off);
            assert_eq!(parse(Some("first"), nvidia), Mode::First);
            assert_eq!(parse(Some("1"), nvidia), Mode::First);
            assert_eq!(parse(Some("EVERY"), nvidia), Mode::Every);
        }
    }

    #[test]
    fn first_binds_of_a_pipeline_never_overlap() {
        for mode in [Mode::First, Mode::Every] {
            for round in 0..64usize {
                // (Addresses no pipeline of another test has.)
                let key = 0x7000_0000_0000 + round * 0x100 + mode as usize * 0x10_0000;
                let (done, inside) = (AtomicBool::new(false), AtomicUsize::new(0));
                std::thread::scope(|s| {
                    for _ in 0..4 {
                        s.spawn(|| {
                            run_in(mode, key, || {
                                let first = !done.load(Ordering::SeqCst);
                                let there = inside.fetch_add(1, Ordering::SeqCst);
                                assert!(!first || there == 0, "two threads in a first bind");
                                std::thread::yield_now();
                                inside.fetch_sub(1, Ordering::SeqCst);
                                done.store(true, Ordering::SeqCst);
                            });
                        });
                    }
                });
                assert!(done.load(Ordering::SeqCst));
                if mode == Mode::First {
                    assert_eq!(BOUND[mixed(key) % SLOTS].load(Ordering::SeqCst), key);
                }
            }
        }
    }
}
