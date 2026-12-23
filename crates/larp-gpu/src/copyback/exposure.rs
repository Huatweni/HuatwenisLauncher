//! Exposure readback. The title alternates two 1x1 meters. A direct
//! Map of the GPU destination can race a newer write (vodka #912 / #1048),
//! seen as a frame of wrong brightness.
//! Keep the address returned to a reader out of rotation until the next
//! read Map of that same meter, even if several submissions finish meanwhile.
//! Slot 0 starts zeroed, just like the original buffer before the first copy.
//!
//! Ported 2026-12-23 from Pina Colada v2.PINA.35 (GPL-3.0), after `vicustom` `a05f503`;
//! `LARP_EXPOSURE_GUARD=0` (or `off`, `false`, `no`) turns it off.

use std::sync::OnceLock;

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R32G32B32A32_TYPELESS,
};

use super::buffers::Case;

pub(super) const STRIDE: u64 = 512; // D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT
pub(super) const SLOTS: usize = 8;

fn parse_enabled(raw: Option<&str>) -> bool {
    !raw.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no"
        )
    })
}

/// Whether the 8-slot completed-copy exposure meter guard is active
/// (`LARP_EXPOSURE_GUARD`, default ON; `0`/`off`/`false`/`no` disables).
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_enabled(std::env::var("LARP_EXPOSURE_GUARD").ok().as_deref());
        if !on {
            tracing::info!("copyback: exposure meter guard disabled (LARP_EXPOSURE_GUARD=0)");
        }
        on
    })
}

pub(super) fn matches(
    case: Case,
    width: u64,
    height: u32,
    parts: u32,
    format: DXGI_FORMAT,
    size: u64,
) -> bool {
    case == Case::ReadMap
        && (width, height, parts) == (1, 1, 1)
        && (format == DXGI_FORMAT_R32G32B32A32_FLOAT
            || format == DXGI_FORMAT_R32G32B32A32_TYPELESS)
        && (16..=STRIDE).contains(&size)
}

#[derive(Default, Debug)]
pub(super) struct Meter {
    next: u64,
    busy: [u64; SLOTS],
    latest: Ticket,
    reader: usize,
    maps: u64,
    pending_reads: u64,
    skipped: u64,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ticket {
    serial: u64,
    slot: usize,
}

impl Ticket {
    pub(super) fn offset(self) -> u64 {
        self.slot as u64 * STRIDE
    }
}

impl Meter {
    pub(super) fn reserve(&mut self) -> Option<Ticket> {
        let Some(slot) = (0..SLOTS)
            .find(|&i| i != self.reader && i != self.latest.slot && self.busy[i] == 0)
        else {
            // Keep the last complete sample under extreme GPU backlog.
            self.skipped += 1;
            return None;
        };
        self.next += 1;
        self.busy[slot] = self.next;
        Some(Ticket {
            serial: self.next,
            slot,
        })
    }

    pub(super) fn finish(&mut self, ticket: Ticket, landed: bool) {
        if self.busy[ticket.slot] != ticket.serial {
            return;
        }
        self.busy[ticket.slot] = 0;
        if landed && ticket.serial > self.latest.serial {
            self.latest = ticket;
        }
    }

    pub(super) fn map(&mut self) -> usize {
        self.reader = self.latest.slot;
        self.maps += 1;
        self.pending_reads += u64::from(self.busy.iter().any(|&s| s > self.latest.serial));
        if self.maps == 1 || self.maps % 600 == 0 {
            tracing::info!(
                maps = self.maps,
                pending_reads = self.pending_reads,
                skipped = self.skipped,
                completed = self.latest.serial,
                "copyback: exposure meter guard"
            );
        }
        self.latest.offset() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8_UNORM;

    #[test]
    fn exposure_guard_env_defaults_on_and_honors_disable_values() {
        assert!(parse_enabled(None));
        for on in ["1", "on", "true", "yes", "", "auto"] {
            assert!(parse_enabled(Some(on)), "{on:?}");
        }
        for off in ["0", "off", "OFF", "false", "FALSE", "no", " NO "] {
            assert!(!parse_enabled(Some(off)), "{off:?}");
        }
    }

    #[test]
    fn only_single_float4_read_maps() {
        let f = DXGI_FORMAT_R32G32B32A32_FLOAT;
        assert!(matches(Case::ReadMap, 1, 1, 1, f, 256));
        assert!(matches(
            Case::ReadMap,
            1,
            1,
            1,
            DXGI_FORMAT_R32G32B32A32_TYPELESS,
            256
        ));
        assert!(!matches(Case::ReadMap, 256, 256, 1, DXGI_FORMAT_R8_UNORM, 65536));
        assert!(!matches(Case::ReadMap, 1, 1, 1, DXGI_FORMAT_R8_UNORM, 256));
        assert!(!matches(Case::ReadMap, 1, 1, 2, f, 256));
        assert!(!matches(Case::ReadMap, 2, 1, 1, f, 256));
        assert!(!matches(Case::ReadMap, 1, 1, 1, f, 1024));
        assert!(!matches(Case::WaterTarget, 1, 1, 1, f, 256));
    }

    #[test]
    fn publishes_only_completed_writes_in_order() {
        let mut m = Meter::default();
        let a = m.reserve().unwrap();
        let b = m.reserve().unwrap();
        assert_eq!(m.map(), 0);
        m.finish(b, true);
        m.finish(a, true);
        assert_eq!(m.map(), b.offset() as usize);
        let c = m.reserve().unwrap();
        m.finish(c, false);
        assert_eq!(m.map(), b.offset() as usize);
        assert_eq!(m.pending_reads, 1);
    }

    #[test]
    fn reader_and_last_sample_survive_a_full_queue() {
        let mut m = Meter::default();
        let a = m.reserve().unwrap();
        m.finish(a, true);
        let pinned = m.map();
        let b = m.reserve().unwrap();
        m.finish(b, true);
        let mut pending = Vec::new();
        while let Some(t) = m.reserve() {
            assert_ne!(t.offset() as usize, pinned);
            assert_ne!(t.slot, b.slot);
            assert!(t.offset().is_multiple_of(512) && t.slot < SLOTS);
            pending.push(t);
        }
        assert_eq!(pending.len(), SLOTS - 2);
        assert_eq!(m.map(), b.offset() as usize);
        assert_eq!(m.reserve().unwrap().offset() as usize, pinned);
        for t in pending {
            m.finish(t, true);
        }
        assert_eq!(m.skipped, 1);
    }

    #[test]
    fn unrun_drop_returns_slot_unpublished() {
        struct Guard {
            meter: Arc<Mutex<Meter>>,
            ticket: Option<Ticket>,
        }
        impl Drop for Guard {
            fn drop(&mut self) {
                if let Some(t) = self.ticket.take() {
                    self.meter.lock().unwrap().finish(t, false);
                }
            }
        }

        let meter = Arc::new(Mutex::new(Meter::default()));
        // Publish slot `first` and pin it to reader; publish slot `second` as latest.
        let first = meter.lock().unwrap().reserve().unwrap();
        meter.lock().unwrap().finish(first, true);
        assert_eq!(meter.lock().unwrap().map(), first.offset() as usize);
        let second = meter.lock().unwrap().reserve().unwrap();
        meter.lock().unwrap().finish(second, true);

        // Fill all remaining SLOTS - 2 slots; drop one without running (`landed = false`).
        let mut guards = Vec::new();
        while let Some(t) = meter.lock().unwrap().reserve() {
            guards.push(Guard {
                meter: meter.clone(),
                ticket: Some(t),
            });
        }
        assert_eq!(guards.len(), SLOTS - 2);
        assert!(meter.lock().unwrap().reserve().is_none());

        let returned_slot = guards.pop().unwrap();
        let expected_slot = returned_slot.ticket.unwrap().slot;
        drop(returned_slot);

        // Dropping unrun returns the exact slot without publishing it as latest.
        assert_eq!(meter.lock().unwrap().latest, second);
        let reused = meter.lock().unwrap().reserve().unwrap();
        assert_eq!(reused.slot, expected_slot);
        meter.lock().unwrap().finish(reused, false);
        drop(guards);
    }
}
