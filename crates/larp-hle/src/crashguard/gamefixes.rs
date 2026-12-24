//! Retail `1.0.2.1` crash and deadlock guards ported from Vilocity (`gamefixes.rs`, PR #67/#68).
//! Each site is byte-verified before writing and installed before title threads start.
//! `LARP_GAME_FIXES=0` leaves these four guards out.
//!
//! - **`model_info_or_none`** (`title+0x625698` -> `title+0x4EF6280`): a person's second object
//!   model-info lookup goes unchecked and faults reading `+0x15` when null (`title+0x62569D`).
//!   Returns a zeroed `[u8; 0xA2]` sentinel so no flags are set.
//! - **`STREAM_WAIT`** (`title+0x2279DAA`): replaces the streaming wait deadlock check's `int3`
//!   with `nop` right before the jump to its normal return so the next frames retry.
//! - **`UPLOAD`** (`title+0x4E310F0`): skips early loading-screen global constants upload when its
//!   ring (`title+0x77AE318`, `title+0x77AE348`) has not been initialized yet instead of hitting
//!   `int3` at `title+0x31F50`.
//! - **`BOUNDS_CALL`** (`title+0x50E7329`): guards null interior pointers passed to the bounds
//!   helper by returning a 16-byte aligned inverted `NO_BOUNDS` box that the title's own axis
//!   check skips cleanly.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// Retail `1.0.2.1` (`game_scarlett_master.exe`) BLAKE3 hash.
const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_GAME_FIXES";

/// Code changed in place: its offset in the image, its expected bytes and replacement bytes.
struct Patch {
    what: &'static str,
    rva: usize,
    old: &'static [u8],
    new: &'static [u8],
}

/// `int3; jmp <the normal return>`.
const STREAM_WAIT: Patch = Patch {
    what: "the streaming wait goes on past its deadlock check",
    rva: 0x227_9DAA,
    old: &[0xCC, 0xEB, 0x94],
    new: &[0x90, 0xEB, 0x94],
};

const MODEL_INFO_CALL: usize = 0x62_5698;
const MODEL_INFO_CALL_OLD: [u8; 5] = [0xE8, 0xE3, 0x0B, 0x8D, 0x04];
/// The lookup `(model id) -> model info, or 0`.
const MODEL_INFO_LOOKUP: usize = 0x4EF_6280;
/// The title's lookup, as it is.
static MODEL_INFO: AtomicUsize = AtomicUsize::new(0);
/// What that call gives for an id with no model info. The code after it reads two bytes, `+0x15`
/// and `+0xA1`, for one flag each: none is set, and it keeps nothing of it.
static NO_MODEL_INFO: [u8; 0xA2] = [0; 0xA2];
/// How often an id had none (logged at 1, 2, 4, 8, ...).
static NO_MODEL_INFO_GIVEN: AtomicU32 = AtomicU32::new(0);

/// In place of that one call of the lookup.
extern "system" fn model_info_or_none(id: u32) -> usize {
    // SAFETY: the title's lookup (`install`), with the call's own argument.
    let lookup: extern "system" fn(u32) -> usize =
        unsafe { std::mem::transmute(MODEL_INFO.load(Ordering::Acquire)) };
    let found = lookup(id);
    if found != 0 {
        return found;
    }
    let times = NO_MODEL_INFO_GIVEN.fetch_add(1, Ordering::Relaxed).saturating_add(1);
    if times.is_power_of_two() {
        tracing::warn!(
            id,
            times,
            "game fixes: a person's object with no model info, read as one with no flags"
        );
    }
    NO_MODEL_INFO.as_ptr() as usize
}

/// `global constants upload (list, table, buffer)`:
/// `push r14; push rsi; push rdi; push rbp; push rbx; sub rsp, 0x70`.
const UPLOAD: usize = 0x4E3_10F0;
const UPLOAD_OLD: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x70];
/// The ring's memory and its state, 8 bytes each: the job that makes it writes the state, then
/// the memory.
const RING: [usize; 2] = [0x77A_E318, 0x77A_E348];
/// The title's upload, as it is.
static UPLOAD_OWN: AtomicUsize = AtomicUsize::new(0);
/// Where the image is mapped, for [`RING`].
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The ring was seen made: it stays.
static RING_MADE: AtomicBool = AtomicBool::new(false);

/// Whether the upload takes room in the ring: only with a table and no buffer of the caller's.
fn takes_the_ring(table: usize, buffer: usize) -> bool {
    table != 0 && buffer == 0
}

extern "system" fn upload_once_the_ring_is_made(list: usize, table: usize, buffer: usize) {
    if takes_the_ring(table, buffer) && !RING_MADE.load(Ordering::Acquire) {
        // SAFETY: two aligned words of the title's mapped image ([`install`]).
        let [memory, state] =
            RING.map(|at| unsafe { &*((BASE.load(Ordering::Acquire) + at) as *const AtomicUsize) });
        // Check memory first: it is written last.
        if memory.load(Ordering::Acquire) == 0 || state.load(Ordering::Acquire) == 0 {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::info!(
                    "game fixes: the loading screen came before its constants' ring: the upload waits for it"
                )
            });
            return;
        }
        RING_MADE.store(true, Ordering::Release);
    }
    // SAFETY: the title's function (`install`), with the call's own arguments.
    let own: extern "system" fn(usize, usize, usize) =
        unsafe { std::mem::transmute(UPLOAD_OWN.load(Ordering::Acquire)) };
    own(list, table, buffer)
}

/// The one call of `lea rax, [rcx+0x70]; ret`, an interior's bounds, that no check comes before.
const BOUNDS_CALL: usize = 0x50E_7329;
const BOUNDS_CALL_OLD: [u8; 5] = [0xE8, 0xE2, 0x02, 0, 0];
const BOUNDS_AT: usize = 0x70;

/// Bounds whose least is past their most, on 16 bytes as the title's aligned reads need: the title
/// tests each axis for `least <= most` and goes on to the next entry where one fails.
#[repr(C, align(16))]
struct Bounds {
    least: [f32; 4],
    most: [f32; 4],
}

static NO_BOUNDS: Bounds = Bounds {
    least: [1.0, 1.0, 1.0, 0.0],
    most: [-1.0, -1.0, -1.0, 0.0],
};
/// How often an entry had none (logged at 1, 2, 4, 8, ...).
static NO_BOUNDS_GIVEN: AtomicU32 = AtomicU32::new(0);

/// In place of that one call.
extern "system" fn bounds_or_none(interior: usize) -> usize {
    if interior != 0 {
        return interior + BOUNDS_AT;
    }
    let times = NO_BOUNDS_GIVEN.fetch_add(1, Ordering::Relaxed).saturating_add(1);
    if times.is_power_of_two() {
        tracing::warn!(times, "game fixes: an interior with no bounds yet, passed over");
    }
    &raw const NO_BOUNDS as usize
}

fn enabled(value: Option<&str>) -> bool {
    !matches!(
        value.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("0" | "off" | "false" | "no")
    )
}

/// Installs the retail 1.0.2.1 crash and deadlock guards in the image mapped at `base`.
/// Call before title threads start.
pub fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(RETAIL_BUILD) {
        tracing::debug!("game fixes: none for this build");
        return;
    }
    if !enabled(std::env::var(SWITCH).ok().as_deref()) {
        tracing::info!("game fixes: left out ({SWITCH}=0)");
        return;
    }
    let said = |what: &str, rva: usize, placed: Result<(), larp_loader::DetourError>| match placed {
        Ok(()) => tracing::info!("game fixes: {what} (title+{rva:#x})"),
        Err(e) => tracing::warn!("game fixes: {what}: not placed at title+{rva:#x}: {e}"),
    };

    // 1. STREAM_WAIT (`int3` -> `nop` at +0x2279DAA).
    // SAFETY: retail build hash checked above, mapped at `base`, bytes compared before write,
    // and no title threads run yet.
    said(STREAM_WAIT.what, STREAM_WAIT.rva, unsafe {
        larp_loader::patch(base + STREAM_WAIT.rva, STREAM_WAIT.old, STREAM_WAIT.new)
    });

    // 4. model_info_or_none (+0x625698 -> +0x4EF6280).
    MODEL_INFO.store(base + MODEL_INFO_LOOKUP, Ordering::Release);
    // SAFETY: `model_info_or_none` matches the lookup's signature and preserves callee-saved
    // registers read after the call.
    said(
        "a person's object with no model info is read as one with no flags",
        MODEL_INFO_CALL,
        unsafe {
            larp_loader::call_site(
                base + MODEL_INFO_CALL,
                &MODEL_INFO_CALL_OLD,
                model_info_or_none as *const () as usize,
            )
        },
    );

    // 5. UPLOAD (+0x4E310F0 constants ring check).
    BASE.store(base, Ordering::Release);
    // SAFETY: 10 displaced bytes are whole instructions with no RIP-relative addressing; the
    // detour target has the function's exact signature.
    said("the loading screen's constants wait for their ring", UPLOAD, unsafe {
        larp_loader::detour(
            base + UPLOAD,
            &UPLOAD_OLD,
            &[],
            upload_once_the_ring_is_made as *const () as usize,
            &UPLOAD_OWN,
        )
    });

    // 6. BOUNDS_CALL (+0x50E7329 null interior bounds guard).
    // SAFETY: `bounds_or_none` matches the called helper's signature.
    said("an interior with no bounds is passed over", BOUNDS_CALL, unsafe {
        larp_loader::call_site(
            base + BOUNDS_CALL,
            &BOUNDS_CALL_OLD,
            bounds_or_none as *const () as usize,
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

    unsafe extern "system" {
        fn VirtualAlloc(
            address: *const c_void,
            size: usize,
            allocation_type: u32,
            protect: u32,
        ) -> *mut c_void;
    }

    const MEM_COMMIT_RESERVE: u32 = 0x1000 | 0x2000;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;

    /// `code` in a page that can run, kept for the test process's life (its stand-ins lie near it).
    fn page(code: &[u8]) -> usize {
        // SAFETY: a new executable page larger than `code`.
        unsafe {
            let page =
                VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT_RESERVE, PAGE_EXECUTE_READWRITE)
                    .cast::<u8>();
            assert!(!page.is_null() && code.len() <= 0x1000);
            page.copy_from_nonoverlapping(code.as_ptr(), code.len());
            page as usize
        }
    }

    #[test]
    fn the_stream_wait_runs_on_to_its_return() {
        let back = (STREAM_WAIT.rva + 3) - 0x227_9D41;
        assert_eq!(STREAM_WAIT.old[2], (back as u8).wrapping_neg());
        let mut code = vec![0xB8, 9, 0, 0, 0, 0xC3]; // mov eax, 9; ret
        code.resize(back - 3, 0xCC);
        let site = code.len();
        code.extend_from_slice(STREAM_WAIT.old);
        let start = page(&code);
        // SAFETY: the page above, not yet running; then called with matching signature.
        let run: extern "system" fn() -> u32 = unsafe {
            larp_loader::patch(start + site, STREAM_WAIT.old, STREAM_WAIT.new).unwrap();
            std::mem::transmute(start + site)
        };
        assert_eq!(run(), 9);
    }

    static FOUND: [u8; 0xA2] = [0x20; 0xA2];
    extern "system" fn lookup_all_but_zero(id: u32) -> usize {
        if id == 0 { 0 } else { FOUND.as_ptr() as usize }
    }

    #[test]
    fn an_object_with_no_model_info_reads_as_one_with_no_flags() {
        MODEL_INFO.store(lookup_all_but_zero as *const () as usize, Ordering::Release);
        assert_eq!(model_info_or_none(7), FOUND.as_ptr() as usize);
        let none = model_info_or_none(0);
        assert_eq!(none, NO_MODEL_INFO.as_ptr() as usize);
        // SAFETY: `NO_MODEL_INFO` is 0xA2 bytes long.
        let flags = unsafe { [*(none as *const u8).add(0x15), *(none as *const u8).add(0xA1)] };
        assert_eq!(flags, [0, 0]);
    }

    #[test]
    fn the_model_info_call_is_the_lookups() {
        let to = i32::from_le_bytes(MODEL_INFO_CALL_OLD[1..].try_into().unwrap());
        assert_eq!(MODEL_INFO_CALL_OLD[0], 0xE8);
        assert_eq!((MODEL_INFO_CALL + 5).wrapping_add_signed(to as isize), MODEL_INFO_LOOKUP);
    }

    #[test]
    fn an_interior_with_no_bounds_gives_a_box_the_title_skips() {
        assert_eq!(bounds_or_none(0x1234_5000), 0x1234_5070);
        let none = bounds_or_none(0);
        assert_eq!(none % 16, 0, "read with aligned instructions");
        // SAFETY: `NO_BOUNDS` static above.
        let b = unsafe { &*(none as *const Bounds) };
        assert!((0..3).all(|axis| b.least[axis] > b.most[axis]));
        let to = i32::from_le_bytes(BOUNDS_CALL_OLD[1..].try_into().unwrap());
        assert_eq!((BOUNDS_CALL + 5).wrapping_add_signed(to as isize), 0x50E_7610);
    }

    #[test]
    fn the_loading_screens_upload_waits_for_the_ring_and_no_other_does() {
        static UPLOADS: AtomicU32 = AtomicU32::new(0);
        extern "system" fn own(_: usize, _: usize, _: usize) {
            UPLOADS.fetch_add(1, Ordering::Relaxed);
        }
        UPLOAD_OWN.store(own as *const () as usize, Ordering::Release);
        RING_MADE.store(false, Ordering::Release);
        // An image in which only the ring's two words are.
        let words: Box<[AtomicUsize; 7]> = Box::new([const { AtomicUsize::new(0) }; 7]);
        BASE.store((words.as_ptr() as usize).wrapping_sub(RING[0]), Ordering::Release);
        let uploads = |table, buffer| {
            let before = UPLOADS.load(Ordering::Relaxed);
            upload_once_the_ring_is_made(1, table, buffer);
            UPLOADS.load(Ordering::Relaxed) - before
        };
        assert_eq!(uploads(1, 0), 0, "no ring");
        assert_eq!([uploads(0, 0), uploads(1, 1)], [1, 1], "these take nothing from it");
        words[(RING[1] - RING[0]) / 8].store(5, Ordering::Release);
        assert_eq!(uploads(1, 0), 0, "half made");
        words[0].store(5, Ordering::Release);
        assert_eq!(uploads(1, 0), 1);
        words[0].store(0, Ordering::Release);
        assert_eq!(uploads(1, 0), 1, "once made it is not asked again");
    }

    #[test]
    fn switch_defaults_on_and_honors_off_values() {
        assert!(enabled(None));
        assert!(enabled(Some("1")));
        assert!(enabled(Some("on")));
        for off in ["0", "off", " OFF ", "false", "no"] {
            assert!(!enabled(Some(off)), "{off}");
        }
    }
}
