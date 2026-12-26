//! `LARP_LIVE=<file>`: values changed while the game runs, for comparisons with a standing camera
//! (tests only).
//!
//! The file has one `NAME=number` a line and is read again every 50 ms. The few places that have a
//! factor or a distance of their own ask [`value`] for it once a frame. Unset (every normal run):
//! one load of a flag that is never set, and no thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, Once};

static ON: AtomicBool = AtomicBool::new(false);
static VALUES: Mutex<Option<HashMap<String, f32>>> = Mutex::new(None);

/// The lines of the file.
fn parse(text: &str) -> HashMap<String, f32> {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.split_once('=')?;
            Some((name.trim().to_owned(), value.trim().parse().ok().filter(|v: &f32| v.is_finite())?))
        })
        .collect()
}

/// Begins to watch the file, if one is asked for.
fn begin() {
    let Some(path) = std::env::var_os("LARP_LIVE").filter(|p| !p.is_empty()) else { return };
    tracing::info!(file = %path.to_string_lossy(), "live values for tests (LARP_LIVE)");
    ON.store(true, Relaxed);
    std::thread::spawn(move || {
        loop {
            if let Ok(text) = std::fs::read_to_string(&path) {
                *VALUES.lock().unwrap_or_else(|e| e.into_inner()) = Some(parse(&text));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
}

/// What the file says for `name` now, `None` in every normal run.
#[inline]
pub fn value(name: &str) -> Option<f32> {
    static BEGIN: Once = Once::new();
    BEGIN.call_once(begin);
    if !ON.load(Relaxed) {
        return None;
    }
    VALUES.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(name).copied()
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_without_a_number_are_left_out() {
        let v = super::parse("A = 1.5\nB=x\n\nC=0\nD=inf\n");
        assert_eq!((v.len(), v["A"], v["C"]), (2, 1.5, 0.0));
    }
}
