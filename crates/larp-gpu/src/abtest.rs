//! `LARP_AB=<switch>[+<switch>..][,<frames>]`: a comparison inside one run (tests only).
//!
//! Two flights never see the same traffic, card clock and memory, so a gain of a few percent drowns in
//! them. This flips the named switches of `crate::perf_flags` on and off every `frames` presented frames
//! (90), in the order on, off, off, on, while the camera stands, leaves out the frames right after each
//! change, and logs the mean frame time either way with the error of their difference. Code that is no
//! `perf_flags` switch asks [`phase`]. Unset (every normal run): one load of a flag that is never set.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

struct Asked {
    names: Vec<String>,
    frames: u32,
}

fn parse(value: Option<&str>) -> Option<Asked> {
    let value = value?.trim();
    let (names, frames) = match value.split_once(',') {
        Some((n, f)) => (n, f.trim().parse().ok()?),
        None => (value, 90),
    };
    let names: Vec<String> = names.split('+').map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).collect();
    (!names.is_empty()).then_some(Asked { names, frames: frames.max(2 * SKIP) })
}

fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let a = parse(std::env::var("LARP_AB").ok().as_deref());
            if let Some(a) = &a {
                tracing::info!(switches = ?a.names, frames = a.frames, "A/B in one run (LARP_AB)");
            }
            a
        })
        .as_ref()
}

static PHASE: AtomicBool = AtomicBool::new(false);

/// The state now of a switch this run compares; `None` for every other one.
pub(crate) fn of(var: &str) -> Option<bool> {
    asked().filter(|a| a.names.iter().any(|n| n == var)).map(|_| PHASE.load(Relaxed))
}

/// [`of`] for places asked very often: `known` is a cell of the caller's.
#[inline]
#[allow(dead_code)]
pub(crate) fn phase(known: &AtomicU8, var: &str) -> Option<bool> {
    match known.load(Relaxed) {
        1 => None,
        2 => Some(PHASE.load(Relaxed)),
        _ => {
            let on = of(var);
            known.store(1 + u8::from(on.is_some()), Relaxed);
            on
        }
    }
}

/// Frames left out after a change: those already recorded, and the card's queue.
const SKIP: u32 = 15;

#[derive(Default)]
struct Run {
    frame: u32,
    block: u32,
    sum: f64,
    n: u32,
    /// The mean of each finished block, by phase.
    blocks: [Vec<f64>; 2],
}

/// On, off, off, on: a drift over the run weighs on both alike.
fn on_in(block: u32) -> bool {
    matches!(block % 4, 0 | 3)
}

fn mean_error(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let var = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0).max(1.0);
    (mean, var / n)
}

/// The means of the pairs on-off of each finished round of four, so a slow drift is out of the error too.
fn compare(blocks: &[Vec<f64>; 2]) -> Option<[f64; 4]> {
    let rounds = blocks[0].len().min(blocks[1].len()) / 2;
    if rounds < 2 {
        return None;
    }
    let pair = |v: &[f64], r: usize| (v[2 * r] + v[2 * r + 1]) / 2.0;
    let steps: Vec<f64> = (0..rounds).map(|r| pair(&blocks[1], r) - pair(&blocks[0], r)).collect();
    let (step, var) = mean_error(&steps);
    Some([mean_error(&blocks[0]).0, mean_error(&blocks[1]).0, step, var.sqrt()])
}

/// A frame was presented `us` after the one before it.
pub(crate) fn presented(us: u32) {
    let Some(a) = asked() else { return };
    static RUN: Mutex<Option<Run>> = Mutex::new(None);
    if !crate::world_entered() {
        return;
    }
    let mut run = RUN.lock().unwrap_or_else(|e| e.into_inner());
    let r = run.get_or_insert_with(Run::default);
    r.frame += 1;
    // A stall is another story than what is compared: it would drown a round.
    if r.frame > SKIP && us < 100_000 {
        r.sum += f64::from(us) / 1e3;
        r.n += 1;
    }
    if r.frame < a.frames {
        return;
    }
    let on = on_in(r.block);
    let mean = r.sum / f64::from(r.n.max(1));
    // The first round is left out: the place is still loading.
    if r.block >= 4 {
        r.blocks[usize::from(on)].push(mean);
    }
    (r.frame, r.sum, r.n) = (0, 0.0, 0);
    r.block += 1;
    PHASE.store(on_in(r.block), Relaxed);
    if r.block.is_multiple_of(4)
        && let Some([off, on, step, error]) = compare(&r.blocks)
    {
        let last: Vec<String> = (0..2)
            .map(|p| r.blocks[p].iter().rev().take(2).map(|m| format!("{m:.2}")).collect::<Vec<_>>().join("/"))
            .collect();
        tracing::info!(
            "A/B {}: off {off:.3} ms, on {on:.3} ms, change {step:+.3} +- {error:.3} ms after {} rounds (last off {}, on {})",
            a.names.join("+"),
            r.block / 4 - 1,
            last[0],
            last[1],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_names_its_switches_and_frames() {
        let a = parse(Some("LARP_X+LARP_Y,120")).unwrap();
        assert_eq!((a.names.len(), a.frames), (2, 120));
        assert_eq!(parse(Some("LARP_X")).unwrap().frames, 90);
        assert!(parse(None).is_none() && parse(Some(" ")).is_none() && parse(Some("A,b")).is_none());
        assert!(of("LARP_X").is_none(), "nothing is compared unless asked");
    }

    #[test]
    fn a_drift_is_no_change_and_a_change_is_seen_through_it() {
        let mut blocks = [Vec::new(), Vec::new()];
        for b in 0..16u32 {
            let on = on_in(b);
            blocks[usize::from(on)].push(20.0 + f64::from(b) * 0.1 - if on { 0.5 } else { 0.0 });
        }
        let [_, _, step, error] = compare(&blocks).unwrap();
        assert!((step + 0.5).abs() < 1e-9 && error < 1e-9, "{step} {error}");
    }
}
