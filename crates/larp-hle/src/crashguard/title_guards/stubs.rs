//! The code the guards of [`super`] put in the title's place, and the
//! functions of ours it calls. Ported from GimzzyLarp #154 / Palmline
//! (DismalWraps, GPL-3.0), which has the world teardown and the ground check
//! from sixm (traidy2222, GPL-3.0-or-later).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use super::FLIP_BYTES;

/// The load phase's worker as it was.
pub(super) static FW_POOL_WORKER: AtomicUsize = AtomicUsize::new(0);

/// The lock that serialises the worker's runs: a critical section, which
/// is re-entrant on its thread (a worker may reach the function again from
/// inside it). Made before the detour is placed, never moved or deleted.
pub(super) static FW_POOL_LOCK: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// In place of the load phase's worker: the function as it was, one run at
/// a time. Its four argument registers and its result are passed through
/// as they are (it takes one 32-bit argument and returns nothing, so the
/// rest are unused).
pub(super) extern "system" fn fw_pool_worker_serialised(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> usize {
    use windows_sys::Win32::System::Threading::{
        CRITICAL_SECTION, EnterCriticalSection, LeaveCriticalSection,
    };
    let lock = FW_POOL_LOCK
        .get()
        .copied()
        .map(|l| l as *mut CRITICAL_SECTION);
    // SAFETY: made in `fw_pool_worker` before the detour went in; it lives
    // for the process.
    if let Some(lock) = lock {
        unsafe { EnterCriticalSection(lock) };
    }
    // SAFETY: the function as it was, with the registers it was called with.
    let original: extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(FW_POOL_WORKER.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    if let Some(lock) = lock {
        // SAFETY: entered above on this thread.
        unsafe { LeaveCriticalSection(lock) };
    }
    result
}

/// `jmp [rip+0]; <to>`.
fn jump_to(to: usize) -> [u8; 14] {
    let mut bytes = [0u8; 14];
    bytes[..2].copy_from_slice(&[0xFF, 0x25]);
    bytes[6..].copy_from_slice(&(to as u64).to_le_bytes());
    bytes
}

/// A conditional near jump (`0F <cc> rel32`) whose target is set later by
/// [`aim`]; where its displacement lies.
fn branch(code: &mut Vec<u8>, condition: u8) -> usize {
    code.extend_from_slice(&[0x0F, condition, 0, 0, 0, 0]);
    code.len() - 4
}

/// Aims the branch whose displacement lies at `displacement` at `target`,
/// both offsets in `code`.
fn aim(code: &mut [u8], displacement: usize, target: usize) {
    let relative =
        i32::try_from(target as isize - displacement as isize - 4).expect("a branch inside the stub");
    code[displacement..displacement + 4].copy_from_slice(&relative.to_le_bytes());
}

/// `mov rax, <counter>; lock inc qword [rax]`.
fn count(code: &mut Vec<u8>, counter: &'static AtomicU64) {
    code.extend_from_slice(&[0x48, 0xB8]);
    code.extend_from_slice(&(counter.as_ptr() as u64).to_le_bytes());
    code.extend_from_slice(&[0xF0, 0x48, 0xFF, 0x00]);
}

const JE: u8 = 0x84;

/// The stub over the world teardown's head (`head`): its prologue as it was, the registry's check
/// (`registered`, called by its address); a live object goes on at
/// `resume` (the code after the `int3`, with the flags of `jne` taken),
/// a gone one is counted and the function returns 0 by its own epilogue
/// (`add rsp, 30h; pop rbx; pop rdi; pop rsi; ret`) instead of breaking.
pub(super) fn world_unload_stub(
    head: &[u8],
    resume: usize,
    registered: usize,
    counter: &'static AtomicU64,
) -> Vec<u8> {
    // push rsi; push rdi; push rbx; sub rsp, 30h; mov esi, ecx
    let mut code = head[..9].to_vec();
    code.extend_from_slice(&[0x48, 0xB8]); // mov rax, registered
    code.extend_from_slice(&(registered as u64).to_le_bytes());
    code.extend_from_slice(&[0xFF, 0xD0, 0x84, 0xC0]); // call rax; test al, al
    let gone = branch(&mut code, JE);
    code.extend_from_slice(&jump_to(resume));
    let out = code.len();
    aim(&mut code, gone, out);
    count(&mut code, counter);
    code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
    code.extend_from_slice(&[0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3]);
    code
}

/// The stub over the ground check's bytes (`bytes`): the count's load and test as they were; no
/// contacts takes the check's own way out (`none`) as before; a count with
/// no list (`[rsi]` null) is counted and takes it too, with a count of 0;
/// otherwise the `cmp` as it was and on at `resume`, which reads its flags.
/// `rax` is kept around the counting (pushed below the frame, which the
/// stub does not move).
pub(super) fn ground_check_stub(
    bytes: &[u8],
    resume: usize,
    none: usize,
    counter: &'static AtomicU64,
) -> Vec<u8> {
    // movzx ebx, word [rsi+1Eh]; test bx, bx
    let mut code = bytes[..7].to_vec();
    let no_count = branch(&mut code, JE);
    code.extend_from_slice(&[0x48, 0x83, 0x3E, 0x00]); // cmp qword [rsi], 0
    let no_list = branch(&mut code, JE);
    code.extend_from_slice(&bytes[13..]); // cmp byte [rsp+D8h], 0
    code.extend_from_slice(&jump_to(resume));
    let counted = code.len();
    aim(&mut code, no_list, counted);
    code.push(0x50); // push rax
    count(&mut code, counter);
    code.push(0x58); // pop rax
    let out = code.len();
    aim(&mut code, no_count, out);
    code.extend_from_slice(&[0x31, 0xDB]); // xor ebx, ebx
    code.extend_from_slice(&jump_to(none));
    code
}

/// The stub over [`FLIP_BYTES`]: their loads and test as they were; an
/// object whose first vtable entry is `stop` is counted and the delete is
/// skipped (on at `after`, past the call, where the slot is cleared as
/// before); any other goes back to the title's own `call [rax]` at
/// `call_at` with `rcx`, `rax` and `edx` as the bytes left them. `r8`, which
/// the stub uses for the compare, is not kept across the title's call
/// either. The stub calls nothing itself.
pub(super) fn flip_stub(
    call_at: usize,
    after: usize,
    stop: usize,
    counter: &'static AtomicU64,
) -> Vec<u8> {
    let mut code = FLIP_BYTES[..7].to_vec(); // mov rcx, [rsi+18h]; test rcx, rcx
    let none = branch(&mut code, JE);
    code.extend_from_slice(&FLIP_BYTES[9..12]); // mov rax, [rcx]
    code.extend_from_slice(&[0x49, 0xB8]); // mov r8, stop
    code.extend_from_slice(&(stop as u64).to_le_bytes());
    code.extend_from_slice(&[0x4C, 0x39, 0x00]); // cmp [rax], r8
    let gone = branch(&mut code, JE);
    code.extend_from_slice(&FLIP_BYTES[12..]); // mov edx, 1
    code.extend_from_slice(&jump_to(call_at));
    let counted = code.len();
    aim(&mut code, gone, counted);
    count(&mut code, counter);
    let out = code.len();
    aim(&mut code, none, out);
    code.extend_from_slice(&jump_to(after));
    code
}

/// The jump stub over the lock's call: a subject (its vtable word at the
/// lock's -10h) whose vtable lies in `rdata` (`start`, `bytes`) gets its
/// lock taken as before: the call's return address (`back`) is pushed and
/// the title's lock (`lock`) is entered, so it returns where the call would
/// have. One outside `.rdata` has been destroyed while its job was queued
/// (0, or a free lock word): it is counted and the job goes on at `after`,
/// past the unlock, as a job that is done, its lock never touched. `rax`,
/// `r11` and the flags are used; the lock would not keep them either.
pub(super) fn stale_job_stub(
    rdata: (usize, u32),
    lock: usize,
    back: usize,
    after: usize,
    counter: &'static AtomicU64,
) -> Vec<u8> {
    assert!(
        rdata.1 < 0x8000_0000,
        "an rdata size a sign-extended compare takes"
    );
    let mut code = vec![0x48, 0x8B, 0x41, 0xF0]; // mov rax, [rcx-10h]
    code.extend_from_slice(&[0x49, 0xBB]); // mov r11, <rdata start>
    code.extend_from_slice(&(rdata.0 as u64).to_le_bytes());
    code.extend_from_slice(&[0x4C, 0x29, 0xD8]); // sub rax, r11
    code.extend_from_slice(&[0x48, 0x3D]); // cmp rax, <rdata bytes>
    code.extend_from_slice(&rdata.1.to_le_bytes());
    let live = branch(&mut code, 0x82); // jb <live>
    count(&mut code, counter);
    code.extend_from_slice(&jump_to(after));
    let at = code.len();
    aim(&mut code, live, at);
    code.extend_from_slice(&[0x48, 0xB8]); // mov rax, <back>
    code.extend_from_slice(&(back as u64).to_le_bytes());
    code.push(0x50); // push rax
    code.extend_from_slice(&jump_to(lock));
    code
}

/// The most objects a worker pool may hold: its free list numbers them in 17 bits, and 0x1FFFE
/// marks it empty.
pub(super) const POOL_MOST: u32 = 0x1_FFF0;

/// How many times the size its configuration asks a worker pool takes.
const POOL_TIMES: u32 = 2;

/// The objects a pool whose configuration asks `asked` holds room for: [`POOL_TIMES`] as many,
/// at most [`POOL_MOST`], and never fewer than asked.
pub(super) const fn pool_grown(asked: u32) -> u32 {
    let wanted = asked.saturating_mul(POOL_TIMES);
    let most = if asked > POOL_MOST { asked } else { POOL_MOST };
    if wanted > most { most } else { wanted }
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::*;
    use super::*;

    /// Executable memory for a stub test: `entry` at 0 (then a jump to the
    /// stub), the title's code that follows the guarded bytes at 64, its
    /// way out at 128, the stub at 192.
    struct Harness(*mut u8);

    impl Drop for Harness {
        fn drop(&mut self) {
            use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
            // SAFETY: our allocation.
            unsafe { VirtualFree(self.0.cast(), 0, MEM_RELEASE) };
        }
    }

    impl Harness {
        fn new(
            entry: &[u8],
            on: &[u8],
            out: &[u8],
            make: impl FnOnce(usize, usize) -> Vec<u8>,
        ) -> Self {
            use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
            use windows_sys::Win32::System::Memory::{
                MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
            };
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            // SAFETY: a fresh page of ours, written inside its 512 bytes.
            unsafe {
                let p = VirtualAlloc(
                    std::ptr::null(),
                    512,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                )
                .cast::<u8>();
                assert!(!p.is_null());
                let h = Self(p);
                let stub = make(p.add(64) as usize, p.add(128) as usize);
                let to_stub = jump_to(p.add(192) as usize);
                for (offset, bytes) in [
                    (0, entry),
                    (entry.len(), &to_stub[..]),
                    (64, on),
                    (128, out),
                    (192, &stub[..]),
                ] {
                    assert!(offset + bytes.len() <= 512);
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.add(offset), bytes.len());
                }
                FlushInstructionCache(GetCurrentProcess(), p.cast(), 512);
                h
            }
        }

        fn call(&self, a: usize, b: usize) -> u64 {
            // SAFETY: the harness's code is a function of two arguments.
            let f: extern "system" fn(usize, usize) -> u64 = unsafe { std::mem::transmute(self.0) };
            f(a, b)
        }
    }

    extern "system" fn registered(handle: u32) -> u8 {
        u8::from(handle != 7)
    }

    /// A gone object returns 0 through the function's own epilogue and is
    /// counted; live ones go on to the code after the break.
    #[test]
    fn an_object_already_gone_is_left_be_and_the_next_is_destroyed() {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        // What the title does on from its check, with its own frame's end:
        // mov eax, esi; add rsp, 30h; pop rbx; pop rdi; pop rsi; ret.
        let on = [0x89, 0xF0, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3];
        let h = Harness::new(&[], &on, &[0xCC], |resume, _| {
            world_unload_stub(&WORLD_BYTES, resume, registered as *const () as usize, &COUNT)
        });
        assert_eq!(h.call(7, 0), 0, "gone: the check's own no");
        assert_eq!(COUNT.load(Ordering::Relaxed), 1);
        assert_eq!(h.call(0xFB797, 0), 0xFB797);
        assert_eq!(h.call(0xFB798, 0), 0xFB798);
        assert_eq!(COUNT.load(Ordering::Relaxed), 1);
    }

    /// From sixm: no list with a count takes the way out with no contacts
    /// and is counted; the flag compared after the count reaches the code
    /// that follows.
    #[test]
    fn a_ground_check_without_its_list_finds_no_ground() {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        // rbx, rsi kept; rsi = the contacts; the second argument at +D8h,
        // where the title's frame has its flag.
        let entry = [
            0x53, 0x56, 0x48, 0x81, 0xEC, 0xE8, 0, 0, 0, // push rbx; push rsi; sub rsp, E8h
            0x48, 0x89, 0xCE, // mov rsi, rcx
            0x88, 0x94, 0x24, 0xD8, 0, 0, 0, // mov [rsp+D8h], dl
        ];
        let end = [0x48, 0x81, 0xC4, 0xE8, 0, 0, 0, 0x5E, 0x5B, 0xC3];
        // setne al; movzx eax, al; shl eax, 16; or eax, ebx: the flag, the count.
        let on = [
            &[0x0F, 0x95, 0xC0, 0x0F, 0xB6, 0xC0, 0xC1, 0xE0, 0x10, 0x09, 0xD8][..],
            &end,
        ]
        .concat();
        // The title's own way out, then movzx eax, al.
        let none = [&GROUND_NONE[..], &[0x0F, 0xB6, 0xC0], &end].concat();
        let h = Harness::new(&entry, &on, &none, |resume, out| {
            ground_check_stub(&GROUND_BYTES, resume, out, &COUNT)
        });
        let list = [0u64; 8];
        let contacts = |list: usize, count: u64| [list, 0, 0, (count << 48) as usize];
        let call = |c: &[usize; 4], flag: usize| h.call(c.as_ptr() as usize, flag);
        let at = list.as_ptr() as usize;
        assert_eq!(call(&contacts(at, 3), 0), 3);
        assert_eq!(call(&contacts(at, 3), 1), (1 << 16) | 3);
        assert_eq!(call(&contacts(at, 0), 0), 0);
        assert_eq!(COUNT.load(Ordering::Relaxed), 0);
        assert_eq!(call(&contacts(0, 3), 0), 0, "a count and no list");
        assert_eq!(COUNT.load(Ordering::Relaxed), 1);
    }

    /// A worker pool takes twice the size asked, at most what its free list can number, and
    /// never less than asked.
    #[test]
    fn worker_pools_take_twice_the_size_asked() {
        assert_eq!(pool_grown(0), 0);
        assert_eq!(pool_grown(1), 2);
        assert_eq!(pool_grown(20_000), 40_000);
        assert_eq!(pool_grown(POOL_MOST / 2 + 1), POOL_MOST);
        assert_eq!(pool_grown(POOL_MOST), POOL_MOST);
        assert_eq!(pool_grown(POOL_MOST + 5), POOL_MOST + 5);
        assert_eq!(pool_grown(u32::MAX), u32::MAX);
    }
}

#[cfg(all(test, windows))]
mod frame_flip_tests {
    use super::super::*;
    use super::*;

    static TORN: AtomicU64 = AtomicU64::new(0);
    static DELETES: AtomicU64 = AtomicU64::new(0);
    static FLAG: AtomicU64 = AtomicU64::new(0);
    /// Where the title's stop would be: only compared, never run.
    static STOP: [u8; 2] = STOP_BYTES;

    extern "system" fn delete(_this: usize, flag: u32) {
        DELETES.fetch_add(1, Ordering::SeqCst);
        FLAG.store(u64::from(flag), Ordering::SeqCst);
    }

    /// The flip in a page of ours: at 0 `push rsi; sub rsp, 20h; mov rsi,
    /// rcx` (the holder) and the jump to the stub; at 64 the title's `call
    /// [rax]` and right after it the function's end; the stub at 128. A
    /// function of the holder.
    struct Flip(*mut u8);

    impl Drop for Flip {
        fn drop(&mut self) {
            use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
            // SAFETY: our allocation.
            unsafe { VirtualFree(self.0.cast(), 0, MEM_RELEASE) };
        }
    }

    impl Flip {
        fn new() -> Self {
            use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
            use windows_sys::Win32::System::Memory::{
                MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
            };
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            let entry = [0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE];
            // call [rax]; add rsp, 20h; pop rsi; ret
            let call = [0xFF, 0x10, 0x48, 0x83, 0xC4, 0x20, 0x5E, 0xC3];
            // SAFETY: a fresh page of ours, written inside its 512 bytes.
            unsafe {
                let p = VirtualAlloc(
                    std::ptr::null(),
                    512,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                )
                .cast::<u8>();
                assert!(!p.is_null());
                let f = Self(p);
                let stub = flip_stub(
                    p.add(64) as usize,
                    p.add(64 + FLIP_CALL.len()) as usize,
                    STOP.as_ptr() as usize,
                    &TORN,
                );
                let to_stub = jump_to(p.add(128) as usize);
                for (offset, bytes) in [
                    (0, &entry[..]),
                    (entry.len(), &to_stub[..]),
                    (64, &call[..]),
                    (128, &stub[..]),
                ] {
                    assert!(offset + bytes.len() <= 512);
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.add(offset), bytes.len());
                }
                FlushInstructionCache(GetCurrentProcess(), p.cast(), 512);
                f
            }
        }

        /// Runs the flip on a holder whose object at +18h is `object`.
        fn run(&self, object: usize) {
            let holder = [0usize, 0, 0, object];
            // SAFETY: the page's code is a function of one argument.
            let f: extern "system" fn(usize) = unsafe { std::mem::transmute(self.0) };
            f(holder.as_ptr() as usize);
        }
    }

    /// No object: nothing deleted, nothing counted. A live one: the title's
    /// own call with edx 1. One whose first vtable entry is the stop: no
    /// delete, counted.
    #[test]
    fn the_flip_skips_an_object_torn_down_and_deletes_a_live_one() {
        let flip = Flip::new();
        flip.run(0);
        assert_eq!(
            (DELETES.load(Ordering::SeqCst), TORN.load(Ordering::SeqCst)),
            (0, 0)
        );
        let live_vtable = [delete as *const () as usize];
        let live = [live_vtable.as_ptr() as usize];
        flip.run(live.as_ptr() as usize);
        assert_eq!(
            (
                DELETES.load(Ordering::SeqCst),
                FLAG.load(Ordering::SeqCst),
                TORN.load(Ordering::SeqCst)
            ),
            (1, 1, 0)
        );
        let torn_vtable = [STOP.as_ptr() as usize];
        let torn = [torn_vtable.as_ptr() as usize];
        flip.run(torn.as_ptr() as usize);
        assert_eq!(
            (DELETES.load(Ordering::SeqCst), TORN.load(Ordering::SeqCst)),
            (1, 1)
        );
        flip.run(live.as_ptr() as usize);
        assert_eq!(
            (DELETES.load(Ordering::SeqCst), TORN.load(Ordering::SeqCst)),
            (2, 1)
        );
    }

    /// The stub keeps the bytes' loads, and its ways out are the jumps to
    /// the title's own call and past it; it fits a jump stub.
    #[test]
    fn the_stub_keeps_the_titles_call() {
        let (call_at, after) = (0x1111_2222_3333_4444, 0x1111_2222_3333_4446);
        let stub = flip_stub(call_at, after, 0xAAAA_BBBB_CCCC_DDDD, &TORN);
        assert_eq!(stub[..7], FLIP_BYTES[..7]);
        let to_call = jump_to(call_at);
        let past = jump_to(after);
        assert_eq!(stub.windows(14).filter(|w| *w == to_call).count(), 1);
        assert_eq!(
            &stub[stub.len() - 14..],
            past,
            "the last way out is past the call"
        );
        // mov edx, 1 right before the jump to the call, as the bytes left it.
        let at = stub.windows(14).position(|w| w == to_call).unwrap();
        assert_eq!(stub[at - 5..at], FLIP_BYTES[12..]);
        assert!(stub.len() <= larp_loader::MAX_JUMP_STUB);
        // The bytes' own jz lands right after the call.
        assert_eq!(
            (FLIP_BYTES[7], 9 + FLIP_BYTES[8] as usize),
            (0x74, FLIP_BYTES.len() + FLIP_CALL.len())
        );
    }
}

#[cfg(all(test, windows))]
mod stale_job_tests {
    use super::super::*;
    use super::*;

    static SKIPPED: AtomicU64 = AtomicU64::new(0);

    /// The title's lock as the test has it: counts its calls at the lock's +8.
    extern "system" fn lock(at: usize) {
        // SAFETY: the test's subject, live for the call.
        unsafe {
            std::ptr::write_volatile(
                (at + 8) as *mut u64,
                std::ptr::read_volatile((at + 8) as *const u64) + 1,
            )
        };
    }

    /// The worker in a page of ours: at 0 `sub rsp, 28h` and the jump to
    /// the stub where the lock's call was; at 9, where the call returns,
    /// `mov eax, 1`; at 33, past the unlock, `mov eax, 2`; each then `add
    /// rsp, 28h; ret`. The stub at 128. A function of the lock.
    struct Worker(*mut u8);

    impl Drop for Worker {
        fn drop(&mut self) {
            use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
            // SAFETY: our allocation.
            unsafe { VirtualFree(self.0.cast(), 0, MEM_RELEASE) };
        }
    }

    impl Worker {
        fn new(rdata: (usize, u32)) -> Self {
            use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
            use windows_sys::Win32::System::Memory::{
                MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
            };
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            // SAFETY: a fresh page of ours, written inside its 512 bytes.
            unsafe {
                let p = VirtualAlloc(
                    std::ptr::null(),
                    512,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                )
                .cast::<u8>();
                assert!(!p.is_null());
                let w = Self(p);
                std::ptr::write_bytes(p, 0xCC, 512);
                let stub = stale_job_stub(
                    rdata,
                    lock as *const () as usize,
                    p.add(9) as usize,
                    p.add(33) as usize,
                    &SKIPPED,
                );
                let to_stub = (128i32 - 9).to_le_bytes();
                let head = [
                    0x48, 0x83, 0xEC, 0x28, 0xE9, to_stub[0], to_stub[1], to_stub[2], to_stub[3],
                ];
                let back = [0xB8, 1, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0xC3];
                let after = [0xB8, 2, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0xC3];
                for (offset, bytes) in [
                    (0, &head[..]),
                    (9, &back[..]),
                    (33, &after[..]),
                    (128, &stub[..]),
                ] {
                    assert!(offset + bytes.len() <= 512);
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.add(offset), bytes.len());
                }
                FlushInstructionCache(GetCurrentProcess(), p.cast(), 512);
                w
            }
        }

        fn run(&self, lock: usize) -> u32 {
            // SAFETY: the page's code is a function of one argument.
            let f: extern "system" fn(usize) -> u32 = unsafe { std::mem::transmute(self.0) };
            f(lock)
        }
    }

    /// A live subject's lock is taken and the call returns where it would
    /// have; one with a vtable word of 0 or a free lock word is skipped past
    /// the unlock, its lock untouched, and counted.
    #[test]
    fn a_destroyed_subject_is_skipped_before_its_lock() {
        let rdata = [0u64; 4];
        let worker = Worker::new((rdata.as_ptr() as usize, 32));
        let live = rdata.as_ptr() as u64 + 8;
        for (vtable, expected, locks) in [
            (live, 1, 1),
            (0, 2, 0),
            (0xFFFF_FFFF_0000_0000, 2, 0),
            (live + 32, 2, 0),
        ] {
            // The vtable word, the state, then the lock at +10h (its +8 counts the lock's calls).
            let mut subject = [vtable, 0, 0, 0];
            let before = SKIPPED.load(Ordering::SeqCst);
            assert_eq!(
                worker.run(subject.as_mut_ptr() as usize + 0x10),
                expected,
                "{vtable:#x}"
            );
            // SAFETY: the array is live; the test's lock wrote it behind the compiler's back.
            assert_eq!(
                unsafe { std::ptr::read_volatile(&subject[3]) },
                locks,
                "{vtable:#x}"
            );
            assert_eq!(
                SKIPPED.load(Ordering::SeqCst) - before,
                1 - locks,
                "{vtable:#x}"
            );
        }
    }

    /// The sites lie where the context says, the call names the lock, and
    /// the stub fits a jump stub.
    #[test]
    fn the_sites_are_the_contexts() {
        let call = STALE_AT - STALE_CONTEXT_AT;
        assert_eq!(STALE_CONTEXT[call..call + 5], STALE_LOCK_CALL);
        let rel = i32::from_le_bytes(STALE_LOCK_CALL[1..].try_into().unwrap());
        assert_eq!(
            (STALE_AT + 5).wrapping_add_signed(rel as isize),
            STALE_LOCK_AT
        );
        // The unlock's call ends the context, right before where a skipped job goes on.
        assert_eq!(STALE_CONTEXT_AT + STALE_CONTEXT.len(), STALE_AFTER_UNLOCK);
        let stub = stale_job_stub(
            (0x1_4000_0000, STALE_RDATA_BYTES),
            0x1_4000_4B40,
            0x1_4027_EFB1,
            0x1_4027_EFC9,
            &SKIPPED,
        );
        assert!(stub.len() <= larp_loader::MAX_JUMP_STUB);
        assert_eq!(stub[..4], [0x48, 0x8B, 0x41, 0xF0]);
        assert_eq!(
            &stub[stub.len() - 14..],
            jump_to(0x1_4000_4B40),
            "the last way out is the lock"
        );
    }
}
