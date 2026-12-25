//! The title's check "is this model loaded", handed the handle that means no model
//! (ported from Kelvaroq-Resurrectum, build 9).
//!
//! The check (`title+0x4E68560`, five call sites) takes a model handle whose low 28 bits index its
//! table. For the handle that means no model (low 28 bits `0x0FFFFFFF`) it turns the index into
//! `0xFFFFFFFF` and still reads the table there, 16 GB past it: memory reserved but never committed
//! in this process, hence the crash at `title+0x4E68581`. The loop over the objects to draw
//! (`title+0x266A16E`) asks it about an object without looking at the object's model index first;
//! the title's later passes over the same objects do look (`title+0x266A9E9`: a model index whose
//! low 22 bits are all set is skipped).
//!
//! The branch the check takes for that handle now answers "not loaded", the title's own answer for
//! a model not streamed in yet: the loop marks the object (bit `0x40` at its `model+0x84`, which
//! those later passes skip) and goes on to the next one. Every handle that names a model is checked
//! as before: only the 7 bytes of that branch are replaced, by a call to a stub that counts its
//! answers and leaves by the check's own way out.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Retail 1.0.2.1 image these bytes were verified against.
const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The check, from its entry to its read of the table.
const CHECK: usize = 0x4E6_8560;
const CHECK_BYTES: [u8; 38] = [
    0x56, // push rsi
    0x53, // push rbx
    0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
    0x89, 0xC8, // mov eax, ecx
    0x89, 0xCE, // mov esi, ecx
    0x25, 0xFF, 0xFF, 0xFF, 0x0F, // and eax, 0FFFFFFFh
    0x3D, 0xFF, 0xFF, 0xFF, 0x0F, // cmp eax, 0FFFFFFFh
    0x74, 0x4B, // je title+0x4E685C1: the branch for no model
    0x48, 0x8B, 0x0D, 0x1B, 0x40, 0xD6, 0x05, // mov rcx, [title+0xABCC598]: the table
    0x89, 0xC0, // mov eax, eax
    0xB3, 0x01, // mov bl, 1
    0x66, 0x83, 0x3C, 0x81, 0xFF, // cmp word ptr [rcx+rax*4], 0FFFFh: the read
];
/// The bytes of `sub rsp, 28h` that make the check's frame.
const FRAME: u8 = CHECK_BYTES[5];
/// The check's way out: `mov eax, ebx; add rsp, 28h; pop rbx; pop rsi; ret`.
const LEAVE: usize = 0x4E6_8593;
const LEAVE_BYTES: [u8; 9] = [0x89, 0xD8, 0x48, 0x83, 0xC4, FRAME, 0x5B, 0x5E, 0xC3];
/// The branch for no model: `mov eax, 0FFFFFFFFh; jmp title+0x4E68576`, back to the read.
const NONE: usize = 0x4E6_85C1;
const NONE_BYTES: [u8; 7] = [0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0xEB, 0xAE];

const SWITCH: &str = "LARP_MODEL_NONE_GUARD";
const REPORT_EVERY: Duration = Duration::from_secs(30);

/// How many times the branch answered "not loaded".
static ANSWERS: AtomicU64 = AtomicU64::new(0);

fn requested(value: Option<&str>) -> bool {
    !matches!(
        value.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("0" | "off" | "false" | "no")
    )
}

/// The stub the branch calls: count, answer "not loaded", and leave by the check's own way out.
/// `larp_loader::call_stub` enters it by a call, whose return address it drops with the
/// check's frame.
fn stub(answers: usize) -> Vec<u8> {
    let mut code = Vec::with_capacity(23);
    code.extend([0x48, 0xB8]); // mov rax, answers
    code.extend((answers as u64).to_le_bytes());
    code.extend([0xF0, 0x48, 0xFF, 0x00]); // lock inc qword ptr [rax]
    code.extend([0x31, 0xC0]); // xor eax, eax: not loaded
    code.extend([0x48, 0x83, 0xC4, FRAME + 8]); // add rsp, 30h: the call's return address, then the frame
    code.extend([0x5B, 0x5E, 0xC3]); // pop rbx; pop rsi; ret
    code
}

fn same(base: usize, rva: usize, bytes: &[u8]) -> bool {
    // SAFETY: caller verified the image hash and `base` points to the mapped retail image.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes }
}

pub(crate) fn install(blake3_hex: &str, base: usize) {
    const WITHOUT: &str = "the title's model check reads its table as before for the handle meaning no model";
    if !requested(std::env::var(SWITCH).ok().as_deref()) {
        tracing::info!("models: {WITHOUT} ({SWITCH}=0)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::info!("models: no site for this build: {WITHOUT}");
        return;
    }
    if !(same(base, CHECK, &CHECK_BYTES) && same(base, LEAVE, &LEAVE_BYTES)) {
        tracing::warn!("models: the model check at title+{CHECK:#x} is not the code read for this guard: {WITHOUT}");
        return;
    }
    let code = stub(ANSWERS.as_ptr() as usize);
    // SAFETY: verified retail image mapped at `base`, no title threads run yet; `call_stub`
    // compares `NONE_BYTES` before replacing the 7-byte branch.
    match unsafe { larp_loader::call_stub(base + NONE, &NONE_BYTES, &code) } {
        Ok(()) => {
            tracing::info!(
                "models: the title's model check (title+{CHECK:#x}) answers \"not loaded\" for the handle meaning no model, \
                 instead of reading its table 16 GB too far ({SWITCH}=0: as before)"
            );
            report();
        }
        Err(e) => tracing::warn!("models: the branch at title+{NONE:#x} not replaced: {e}; {WITHOUT}"),
    }
}

/// Says, at most every 30 s and only when it changed, how many times the branch answered.
fn report() {
    let spawned = std::thread::Builder::new().name("larp-models".into()).spawn(|| {
        let mut said = 0;
        loop {
            std::thread::sleep(REPORT_EVERY);
            let now = ANSWERS.load(Ordering::Relaxed);
            if now != said {
                tracing::info!(
                    answers = now,
                    since_last = now - said,
                    "models: the model check was handed the handle meaning no model and answered \"not loaded\", \
                     where it would have read its table 16 GB too far"
                );
                said = now;
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("models: no thread to say the model check's answers: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_counts_answers_not_loaded_and_leaves_by_the_checks_way_out() {
        let code = stub(0x1122_3344_5566_7788);
        assert_eq!(code.len(), 23);
        assert_eq!(code[..2], [0x48, 0xB8]);
        assert_eq!(code[2..10], 0x1122_3344_5566_7788u64.to_le_bytes());
        assert_eq!(code[10..14], [0xF0, 0x48, 0xFF, 0x00]);
        assert_eq!(code[14..16], [0x31, 0xC0]);
        // The check's way out drops its frame (28h) and pops rbx and rsi; the stub drops the
        // return address of the call that entered it too.
        assert_eq!(CHECK_BYTES[..6], [0x56, 0x53, 0x48, 0x83, 0xEC, 0x28]);
        assert_eq!(LEAVE_BYTES[2..], [0x48, 0x83, 0xC4, 0x28, 0x5B, 0x5E, 0xC3]);
        assert_eq!(code[16..], [0x48, 0x83, 0xC4, 0x28 + 8, 0x5B, 0x5E, 0xC3]);
    }

    #[test]
    fn the_branch_replaced_is_the_one_taken_for_no_model() {
        // The je after `cmp eax, 0FFFFFFFh` lands on the branch...
        assert_eq!(CHECK_BYTES[15..22], [0x3D, 0xFF, 0xFF, 0xFF, 0x0F, 0x74, 0x4B]);
        assert_eq!(CHECK + 22 + CHECK_BYTES[21] as usize, NONE);
        // ...whose jmp goes back to the table's load, the read that faults.
        let back = (NONE + NONE_BYTES.len()) as isize + isize::from(NONE_BYTES[6] as i8);
        assert_eq!(back as usize, CHECK + 22);
        // A call is 5 bytes: the branch holds it whole.
        assert!(NONE_BYTES.len() >= 5);
    }

    #[test]
    fn the_switch_is_on_unless_turned_off() {
        assert!(requested(None));
        assert!(requested(Some("1")));
        assert!(requested(Some("on")));
        for off in ["0", "off", " OFF ", "false", "no"] {
            assert!(!requested(Some(off)), "{off}");
        }
    }
}
