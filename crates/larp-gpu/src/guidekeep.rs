//! Ray reconstruction's guides over the title's own release of them.
//!
//! The G-buffer targets the guides are read from lie in the title's alias pool. Now and then the
//! title takes one to the undefined layout, which ends its use of the memory, and the upscaling
//! recorded next found no layout to read it in. The guides of the frame before stood in then: right
//! for a camera at rest, a step behind for one that moves. Two cases, told apart by whether the
//! G-buffer was bound since:
//! - it was: the target was let go ahead of this frame's G-buffer, whose lists are recorded but not
//!   submitted yet. It is read in the layout it has at every other upscaling ([`alive`]).
//! - it was not: this frame's texels go with the barrier. They are copied right in front of it and
//!   the copy is read in the target's place ([`releasing`], [`take`]).
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

use crate::barriers::{ACCESS_COPY_SOURCE, LAYOUT_UNDEFINED, WHOLE, around, flush, record_textures7};
use crate::host::HostList;
use crate::resource::HostTexture;

/// Frames a copy may be old at the upscaling that reads it (the title begins frames ahead of the
/// threads that record).
const FRESH: u64 = 1;

struct Kept {
    texture: Arc<ID3D12Resource>,
    key: (u64, u32, i32),
    /// The frame it was taken in, until an upscaling has read it.
    frame: Option<u64>,
}

static KEPT: Mutex<[Option<Kept>; 3]> = Mutex::new([None, None, None]);
static TAKEN: AtomicU64 = AtomicU64::new(0);
static READ: AtomicU64 = AtomicU64::new(0);
static ALIVE: AtomicU64 = AtomicU64::new(0);
/// Binds of the scene's G-buffer so far, and as many as there were at the last release by slot.
static BINDS: AtomicU64 = AtomicU64::new(0);
static BINDS_AT_RELEASE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The layout each guide's target was last read in, undefined before the first time.
static USUAL: [AtomicU32; 3] = [const { AtomicU32::new(LAYOUT_UNDEFINED) }; 3];

/// The scene's G-buffer was bound.
pub(crate) fn bound() {
    BINDS.fetch_add(1, Relaxed);
}

/// Guide `slot`'s target is read in `layout`.
pub(crate) fn read_in(slot: usize, layout: u32) {
    if let Some(usual) = USUAL.get(slot) {
        usual.store(layout, Relaxed);
    }
}

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool_default_on(&ON, "LARP_RR_GUIDE_KEEP", "ray reconstruction's guides kept over the title's release")
}

fn said(count: u64) -> bool {
    count <= 4 || count.is_power_of_two()
}

/// The title is about to take guide `slot`'s target, at `layout` in `list`, to the undefined layout.
pub(crate) fn releasing(list: &HostList, slot: usize, copy: &Arc<HostTexture>, layout: u32) {
    if slot >= 3 {
        return;
    }
    BINDS_AT_RELEASE[slot].store(BINDS.load(Relaxed), Relaxed);
    if !on() || layout == LAYOUT_UNDEFINED || copy.shape() != [1, 1, 1] {
        return;
    }
    // SAFETY: a live texture.
    let desc = unsafe { copy.texture.GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count != 1 {
        return;
    }
    let key = (desc.Width, desc.Height, desc.Format.0);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept[slot].as_ref().is_none_or(|k| k.key != key) {
        let ours = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, Alignment: 0, ..desc };
        let Some(texture) = crate::dlssfg::texture(&ours, D3D12_RESOURCE_STATE_COPY_DEST) else { return };
        // One of another size goes once the lists that hold it have run.
        kept[slot] = Some(Kept { texture: Arc::new(texture), key, frame: None });
    }
    let Some(k) = kept[slot].as_mut() else { return };
    let texture = k.texture.clone();
    k.frame = Some(crate::frame::current());
    drop(kept);
    flush(list);
    list.mark_work();
    let [to, back] = around(&copy.texture, WHOLE, layout, ACCESS_COPY_SOURCE);
    record_textures7(&list.list7, std::slice::from_ref(&to));
    // SAFETY: an open list; the source is in a copy source's layout, ours rests as a copy's
    // destination; both have the same size, format and one level.
    unsafe { list.list.CopyResource(texture.as_ref(), &copy.texture) };
    record_textures7(&list.list7, std::slice::from_ref(&back));
    list.hold(Box::new(texture));
    list.hold(Box::new(copy.clone()));
    TAKEN.fetch_add(1, Relaxed);
}

fn fresh(taken: Option<u64>, now: u64) -> bool {
    taken.is_some_and(|taken| now.saturating_sub(taken) <= FRESH)
}

/// The copy of guide `slot`'s target for the upscaling recorded into `list`, once; it rests as a
/// copy's destination.
pub(crate) fn take(list: &HostList, slot: usize) -> Option<Arc<ID3D12Resource>> {
    if !on() {
        return None;
    }
    let texture = {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let k = kept.get_mut(slot)?.as_mut()?;
        if !fresh(k.frame.take(), crate::frame::current()) {
            return None;
        }
        k.texture.clone()
    };
    list.hold(Box::new(texture.clone()));
    let read = READ.fetch_add(1, Relaxed) + 1;
    if said(read) {
        tracing::info!(
            slot,
            read,
            taken = TAKEN.load(Relaxed),
            alive = ALIVE.load(Relaxed),
            "DLSS Ray Reconstruction: a guide the title had released was read from its copy (LARP_RR_GUIDE_KEEP)"
        );
    }
    Some(texture)
}

/// The layout to read guide `slot`'s target in though the last submitted one is undefined
/// (`recorded`: the last recorded one): this frame's G-buffer was bound after the title let it go.
pub(crate) fn alive(slot: usize, recorded: u32) -> Option<u32> {
    if !on() {
        return None;
    }
    let binds = BINDS.load(Relaxed).saturating_sub(BINDS_AT_RELEASE.get(slot)?.load(Relaxed));
    let layout = alive_in(recorded, binds, USUAL[slot].load(Relaxed))?;
    let alive = ALIVE.fetch_add(1, Relaxed) + 1;
    if said(alive) {
        tracing::info!(
            slot,
            recorded,
            layout,
            binds,
            alive,
            read = READ.load(Relaxed),
            "DLSS Ray Reconstruction: a guide was let go before this frame's G-buffer, whose lists are not \
             submitted yet; read as at every upscaling (LARP_RR_GUIDE_KEEP)"
        );
    }
    Some(layout)
}

fn alive_in(recorded: u32, binds: u64, usual: u32) -> Option<u32> {
    (recorded != LAYOUT_UNDEFINED && binds != 0 && usual != LAYOUT_UNDEFINED).then_some(usual)
}

/// At the title's frame reset: its targets are made again.
pub(crate) fn clear() {
    let old = std::mem::take(&mut *KEPT.lock().unwrap_or_else(|e| e.into_inner()));
    crate::host::retire(old.into_iter().flatten().map(|k| k.texture).collect::<Vec<_>>());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_serves_its_own_frame_or_the_next_and_only_once() {
        assert!(fresh(Some(7), 7));
        assert!(fresh(Some(7), 8));
        assert!(!fresh(Some(7), 9));
        assert!(!fresh(None, 7));
        let mut taken = Some(7);
        assert!(fresh(taken.take(), 7));
        assert!(!fresh(taken.take(), 7));
    }

    #[test]
    fn a_guide_is_alive_only_if_the_gbuffer_was_bound_since_and_is_read_in_its_usual_layout() {
        assert_eq!(alive_in(2, 1, 6), Some(6));
        assert_eq!(alive_in(LAYOUT_UNDEFINED, 1, 6), None);
        assert_eq!(alive_in(2, 0, 6), None);
        assert_eq!(alive_in(2, 1, LAYOUT_UNDEFINED), None);
    }
}
