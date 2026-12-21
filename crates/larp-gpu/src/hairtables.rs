//! Snapshot hair colour uploads when recording the copy.
//!
//! Ported from VODKA v0.9.0-rc.3 31c12b6 (#4932, a port of PR #1881, credit
//! @sanleesam, @pedrovl97-netizen, @fromthemoonx and @1tsethan).
//!
//! The title fills two small textures from a buffer every frame. Each
//! character references rows whose positions can change as characters come
//! and go. At 30 fps the title can reuse the buffer before submission, so a
//! deferred copy can pair this frame's row indices with next frame's colours:
//! a grey flash on hair.
//!
//! The hair resolve's descriptor table names the two textures ([`note`]).
//! Later uploads to either texture are read at recording in `crate::list`.
//! `LARP_HAIR_TABLES=0` turns it off.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::descriptor::View;
use crate::object::This;

/// The hair resolve's programs (`CS_ResolveToGBufferTiled_0` to `_7`).
const RESOLVE: [&str; 8] = [
    "1c8165626a581de4",
    "0ccc14877cbec21e",
    "a83a0864ccef9b67",
    "738350c1a01b713a",
    "d240837d597ce9d1",
    "f7fecc64e2b98ed5",
    "0c0380d9ec648626",
    "54bcc8478432ba15",
];
/// Where the resolve's first table (root slot 0) holds their views, in bytes.
pub(crate) const VIEWS_AT: [u64; 2] = [31 * 32, 32 * 32];

/// The two textures, as the last resolve named them (0: none yet).
struct Tables([AtomicUsize; 2]);

static TABLES: Tables = Tables::new();

impl Tables {
    const fn new() -> Tables {
        Tables([const { AtomicUsize::new(0) }; 2])
    }

    fn note(&self, views: [Option<View>; 2]) {
        for (table, view) in self.0.iter().zip(views) {
            if let Some(View::Shader(resource, _)) = view {
                table.store(resource, Relaxed);
            }
        }
    }

    fn holds(&self, resource: usize) -> bool {
        resource != 0 && self.0.iter().any(|t| t.load(Relaxed) == resource)
    }

    /// The title released `resource`: a new object at its address is not a
    /// table until a resolve names it.
    fn forget(&self, resource: usize) {
        for table in &self.0 {
            if table.load(Relaxed) == resource {
                // A concurrent resolve may already have named a replacement.
                let _ = table.compare_exchange(resource, 0, Relaxed, Relaxed);
            }
        }
    }
}

fn parse_on(value: Option<&str>) -> bool {
    value.map(str::trim) != Some("0")
}

/// `LARP_HAIR_TABLES` (default on; `0` turns it off).
pub(crate) fn on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let on = parse_on(std::env::var("LARP_HAIR_TABLES").ok().as_deref());
        if !on {
            tracing::info!("hair tables: LARP_HAIR_TABLES=0, colour uploads are read at submission");
        }
        on
    });
    *ON
}

/// Whether the program `hash` is one of the hair resolve's.
pub(crate) fn resolves(hash: &str) -> bool {
    RESOLVE.contains(&hash)
}

thread_local! {
    /// The last pipeline asked about on this thread and the answer.
    static LAST: Cell<(usize, bool)> = const { Cell::new((0, false)) };
}

/// Whether the compute pipeline `this` is a hair resolve. Dispatches repeat
/// pipelines, so the last answer is kept per thread.
pub(crate) fn is_resolve(this: This) -> bool {
    if !on() || this.is_null() {
        return false;
    }
    let key = this as usize;
    LAST.with(|last| {
        let (at, answer) = last.get();
        if at == key {
            return answer;
        }
        let answer = RESOLVE.iter().any(|hash| crate::pipeline::first_program_is(this, hash));
        last.set((key, answer));
        answer
    })
}

/// The hair resolve runs with these views at [`VIEWS_AT`].
pub(crate) fn note(views: [Option<View>; 2]) {
    TABLES.note(views);
}

/// The title released the object `resource` (`crate::resource`).
pub(crate) fn forget(resource: usize) {
    if resource != 0 {
        TABLES.forget(resource);
    }
}

/// Only uploads to a known table texture need a snapshot. A destination
/// described by a placed footprint is a buffer.
pub(crate) fn read_at_recording(footprint: bool, resource: usize) -> bool {
    let read = !footprint && TABLES.holds(resource);
    if read {
        static LOGGED: std::sync::Once = std::sync::Once::new();
        LOGGED.call_once(|| tracing::info!("hair tables: snapshotting colour uploads at recording (VODKA #4932)"));
    }
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_textures_the_last_resolve_named_are_tables() {
        let tables = Tables::new();
        assert!(!tables.holds(0) && !tables.holds(0x10));
        tables.note([Some(View::Shader(0x10, None)), Some(View::Shader(0x20, None))]);
        assert!(tables.holds(0x10) && tables.holds(0x20) && !tables.holds(0x30));
        // A missing view leaves the one known.
        tables.note([None, None]);
        assert!(tables.holds(0x10) && tables.holds(0x20));
        // Made again by the title: the new one, and no longer the old.
        tables.note([Some(View::Shader(0x40, None)), None]);
        assert!(tables.holds(0x40) && !tables.holds(0x10));
    }

    #[test]
    fn a_released_table_is_forgotten_and_only_it() {
        let tables = Tables::new();
        tables.note([Some(View::Shader(0x10, None)), Some(View::Shader(0x20, None))]);
        tables.forget(0x10);
        assert!(!tables.holds(0x10) && tables.holds(0x20));
        tables.forget(0x30);
        assert!(tables.holds(0x20));
        tables.note([Some(View::Shader(0x10, None)), None]);
        assert!(tables.holds(0x10) && tables.holds(0x20));
    }

    #[test]
    fn only_a_copy_into_a_table_texture_is_read_at_recording() {
        TABLES.note([Some(View::Shader(0x7a10, None)), Some(View::Shader(0x7a20, None))]);
        assert!(read_at_recording(false, 0x7a10) && read_at_recording(false, 0x7a20));
        assert!(!read_at_recording(true, 0x7a10));
        assert!(!read_at_recording(false, 0x7a30) && !read_at_recording(false, 0));
        forget(0x7a10);
        assert!(!read_at_recording(false, 0x7a10) && read_at_recording(false, 0x7a20));
        forget(0x7a20);
    }

    #[test]
    fn a_table_copy_keeps_the_rows_it_had_when_recorded() {
        let mut rows = vec![0x11u8; 64 * 4 * 150];
        let mut upload = vec![0u8; rows.len()];
        crate::host::fill_at_recording(upload.as_mut_ptr(), rows.as_ptr(), rows.len());
        // The title writes the next frame's rows there before the submission.
        rows.fill(0x22);
        assert!(upload.iter().all(|&b| b == 0x11), "the copy took the next frame's rows");
    }

    #[test]
    fn the_resolve_is_told_by_its_whole_hash() {
        assert!(resolves("1c8165626a581de4") && resolves("54bcc8478432ba15"));
        assert!(!resolves("1c81") && !resolves(""));
        assert!(!resolves("9a33a94e28209a2f"));
    }

    #[test]
    fn switch_defaults_on_and_zero_turns_it_off() {
        for value in [None, Some(""), Some("1"), Some("on")] {
            assert!(parse_on(value));
        }
        assert!(!parse_on(Some("0")) && !parse_on(Some(" 0 ")));
    }
}
