//! Three of the title's screen effects the player can switch off (F10 and the launcher,
//! Graphics, Effects): the dark vignette while aiming or moving fast (`LARP_AIM_VIGNETTE=0`),
//! the lens flare (`LARP_LENS_FLARE=0`) and the black bars in cutscenes (`LARP_CUTSCENE_BARS=0`).
//!
//! From Darner (TrustNo1, GPL-3.0, release v2026.12.24.03): `title_patch.rs` and the cutscene
//! bars of `mousehook.rs`, the first two after ZiZc3's VI-Patch for the PS5 build.
//!
//! The vignette comes with the exposure meter's modifiers `SPOTMETER_aiming` and
//! `SPOTMETER_fast`: the `jne` ahead of each block becomes a `jmp`. The flare goes with the
//! title's own photo mode modifier for none, applied each frame after the frame's others. The
//! bars' "are drawn" flag takes a condition that is never true; how far they are in, which
//! scripts and the camera read, stays.
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

/// `cmp byte [rip+...], 1; jne`: the aiming block's.
const AIM: (usize, &[u8]) = (0x49_6AAF, &[0x80, 0x3D, 0xF6, 0x0F, 0x70, 0x07, 0x01, 0x75, 0x27]);
/// `test al, 40h; sete cl; or cl, bl; test cl, 1; jne`: the fast block's.
const FAST: (usize, &[u8]) = (0x49_6B47, &[0xA8, 0x40, 0x0F, 0x94, 0xC1, 0x08, 0xD9, 0xF6, 0xC1, 0x01, 0x75, 0x43]);
/// `seta al; vucomiss xmm1, xmm9; seta cl; or al, bl; and al, cl; mov ecx, esi`.
const BARS: (usize, &[u8]) =
    (0x191_488C, &[0x0F, 0x97, 0xC0, 0xC4, 0xC1, 0x78, 0x2E, 0xC9, 0x0F, 0x97, 0xC1, 0x08, 0xD8, 0x20, 0xC8, 0x89, 0xF1]);
/// The second `seta`'s condition byte, and `setl`'s: never true after a `vucomiss`.
const BARS_AT: usize = 9;
const NEVER: u8 = 0x9C;
/// The call of the frame's last modifiers, the function it calls, and what applies one more.
const FLARE_CALL: (usize, [u8; 5]) = (0x49_4DCB, [0xE8, 0xE0, 0x00, 0x00, 0x00]);
const LAST: usize = 0x49_4EB0;
const FIND: usize = 0x49_4D20;
const APPLY: usize = 0x52A_9890;
const SET: usize = 0xAB4_68C0;
/// joaat("photomode_lensflaresmin")
const NO_FLARE: u32 = 0x17E9_AD94;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// The frame's last modifiers, then the one that takes the flare away.
extern "system" fn without_flare(state: *const c_void) {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the known build's functions with the arguments its own calls give them: the
    // modifier set and a name's hash; a modifier, its strength and no slot.
    unsafe {
        let last: extern "system" fn(*const c_void) = std::mem::transmute(base + LAST);
        let find: extern "system" fn(*const c_void, u32) -> *const c_void = std::mem::transmute(base + FIND);
        let apply: extern "system" fn(*const c_void, f32, i32) = std::mem::transmute(base + APPLY);
        last(state);
        let modifier = find((base + SET) as *const c_void, NO_FLARE);
        if !modifier.is_null() {
            apply(modifier, 1.0, -1);
        }
    }
}

/// The single bytes to write for what is switched off: where, the one there, the new one.
fn bytes(aim: bool, bars: bool) -> Vec<(usize, u8, u8)> {
    let jump = |(at, code): (usize, &[u8])| (at + code.len() - 2, 0x75, 0xEB);
    let mut out = vec![];
    if aim {
        out.extend([jump(AIM), jump(FAST)]);
    }
    if bars {
        out.push((BARS.0 + BARS_AT, BARS.1[BARS_AT], NEVER));
    }
    out
}

fn off(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Before the title runs. Another build of the title is left alone.
pub fn install(hash: &str, base: usize) {
    let (aim, flare, bars) = (off("LARP_AIM_VIGNETTE"), off("LARP_LENS_FLARE"), off("LARP_CUTSCENE_BARS"));
    if !(aim || flare || bars) {
        return;
    }
    let known = larp_game::hooks::hooks(hash).is_some()
        && [AIM, FAST, BARS].iter().all(|(at, code)| {
            // SAFETY: a read of the mapped image's code; the build is known by its hash.
            unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) == *code }
        });
    if !known {
        tracing::warn!("screen effects: not known for this build of the title, left as they are");
        return;
    }
    for (at, old, new) in bytes(aim, bars) {
        // SAFETY: one byte of an instruction compared above, either value a whole instruction;
        // the title does not run yet.
        if let Err(err) = unsafe { larp_loader::patch(base + at, &[old], &[new]) } {
            tracing::warn!("screen effects: title+{at:#x} not changed: {err}");
        }
    }
    let mut flare_off = false;
    if flare {
        BASE.store(base, Ordering::Relaxed);
        // SAFETY: a direct call in the known build, compared by `call_site`; the hook has its
        // signature and stays. The title does not run yet.
        match unsafe { larp_loader::call_site(base + FLARE_CALL.0, &FLARE_CALL.1, without_flare as *const () as usize) } {
            Ok(()) => flare_off = true,
            Err(err) => tracing::warn!("screen effects: the lens flare stays: {err}"),
        }
    }
    tracing::info!(aim_vignette = !aim, lens_flare = !flare_off, cutscene_bars = !bars, "screen effects");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_byte_is_the_condition_it_should_be() {
        let all = bytes(true, true);
        assert_eq!(all, [(0x49_6AB6, 0x75, 0xEB), (0x49_6B51, 0x75, 0xEB), (0x191_4895, 0x97, 0x9C)]);
        assert_eq!(BARS.1[BARS_AT - 1], 0x0F, "a two byte setcc");
        assert!(bytes(false, false).is_empty());
        // The call is of the function named here.
        let to = i32::from_le_bytes(FLARE_CALL.1[1..].try_into().unwrap());
        assert_eq!(FLARE_CALL.0 + 5 + to as usize, LAST);
    }

    /// The title's own file, when `TITLE_EXE` names it.
    #[test]
    fn the_title_has_these_bytes() {
        let Some(path) = std::env::var_os("TITLE_EXE") else { return };
        let exe = std::fs::read(path).expect("title");
        let u32_at = |at: usize| u32::from_le_bytes(exe[at..at + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3C);
        let sections = pe + 24 + usize::from(u16::from_le_bytes([exe[pe + 20], exe[pe + 21]]));
        // (.text is the first.)
        let raw = |rva: usize| rva - u32_at(sections + 12) + u32_at(sections + 20);
        for (at, code) in [AIM, FAST, BARS, (FLARE_CALL.0, &FLARE_CALL.1)] {
            assert_eq!(&exe[raw(at)..raw(at) + code.len()], code, "{at:#x}");
        }
    }
}
