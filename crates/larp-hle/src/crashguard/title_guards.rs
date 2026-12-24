//! Guards over faults of the title's own code, placed before it runs (retail
//! build 1.0.2.1 only; ported from GimzzyLarp #154 / Palmline). Each is on by
//! default, has a switch of its own that `0` turns off, and is placed only
//! where the title's bytes are the ones it was written for; anything else
//! leaves the title as it was and says so.
//!
//! Covers the 6 guards not already handled by `gamefixes.rs` / `instance_list.rs`
//! / `jobpool.rs` / `poolfull.rs`:
//!
//! | Switch | What the title does without it |
//! | --- | --- |
//! | `LARP_FWPOOL_GUARD` | Eight workers race on shared pools while loading (`+0x5247960`). |
//! | `LARP_WORKER_POOL_ROOM` | Three worker pools stop the game when full (`+0x5ABB940`, `+0x5ABBA40`, `+0x5ABBE40`). |
//! | `LARP_NULL_GUARDS` | Null reads on world teardown (`+0x810BB0`) and teleport ground checks (`+0x33AE923`). |
//! | `LARP_FLIP_GUARD` | After fast teleports the frame flip deletes an already torn-down object (`+0x9B2AF4` -> `ud2` `+0x21B9C40`). |
//! | `LARP_STALE_JOB_GUARD` | A job on a destroyed object waits on a garbage lock until the 30 s watchdog (`+0x27EFA9..+0x27EFC9`). |
//!
//! Note: `pool_bounds` (`+0x50E7329`) and `stream_stall` (`+0x2279DAA`) are
//! already installed by `super::gamefixes::install` and are intentionally not
//! duplicated here.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Once, OnceLock};
use std::time::Duration;

mod stubs;

/// Retail `1.0.2.1` (`game_scarlett_master.exe`) BLAKE3 hash.
const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// Whether switch `name` turns its guard off.
fn left_out(name: &str) -> bool {
    let off = std::env::var(name).is_ok_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no"
        )
    });
    if off {
        tracing::info!("title guard: {name}=0 leaves the title as it was");
    }
    off
}

/// The title's mapped image.
#[derive(Clone, Copy)]
struct Image {
    base: usize,
    size: usize,
}

impl Image {
    fn inside(self, rva: usize, len: usize) -> bool {
        rva.checked_add(len).is_some_and(|end| end <= self.size)
    }

    /// Whether the image has `code` at `rva`.
    fn holds(self, rva: usize, code: &[u8]) -> bool {
        // SAFETY: inside the mapped image (checked first), read only.
        self.inside(rva, code.len())
            && unsafe { std::slice::from_raw_parts((self.base + rva) as *const u8, code.len()) }
                == code
    }

    /// [`Image::holds`] for every site of `guard`, or a line that says which is not.
    fn all_hold(self, guard: &str, sites: &[(usize, &[u8])]) -> bool {
        let other = sites.iter().find(|(rva, code)| !self.holds(*rva, code));
        if let Some((rva, _)) = other {
            tracing::warn!(
                "title guard: {guard} left out: title+{rva:#x} is not the code it is for"
            );
        }
        other.is_none()
    }
}

/// Says how placing `guard` went; whether it is in.
fn said<T>(guard: &str, placed: Result<T, larp_loader::DetourError>) -> bool {
    match placed {
        Ok(_) => tracing::info!("title guard: {guard}"),
        Err(ref e) => tracing::warn!("title guard: {guard}: left out ({e})"),
    }
    placed.is_ok()
}

/// What a guard kept the title from, counted where it happens.
struct Count {
    what: &'static str,
    n: AtomicU64,
}

const fn counted(what: &'static str) -> Count {
    Count {
        what,
        n: AtomicU64::new(0),
    }
}

static GONE_OBJECTS: Count = counted("the world teardown left objects already gone be");
static NO_CONTACT_LIST: Count =
    counted("ground checks with no list of contacts found no ground");
static TORN_DOWN: Count =
    counted("the frame flip skipped the delete of objects already torn down");
static STALE_JOBS: Count = counted("jobs on destroyed objects were skipped");

/// Logs a count when it grew, looked at every 10 s.
fn report_counts() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let counts = [&GONE_OBJECTS, &NO_CONTACT_LIST, &TORN_DOWN, &STALE_JOBS];
        let watch = move || {
            let mut said = [0u64; 4];
            loop {
                std::thread::sleep(Duration::from_secs(10));
                for (count, said) in counts.iter().zip(&mut said) {
                    let n = count.n.load(Ordering::Relaxed);
                    if n != *said {
                        *said = n;
                        tracing::warn!(n, "title guard: {}", count.what);
                    }
                }
            }
        };
        if let Err(error) = std::thread::Builder::new()
            .name("larp-title-guards".into())
            .spawn(watch)
        {
            tracing::warn!(%error, "title guard: no thread to report what the guards did");
        }
    });
}

/// Installs the 6 retail `1.0.2.1` title crash/freeze guards in the image mapped
/// at `base` of `size` bytes. Call after crash reporting is set up, before
/// `spinfix::install`, and before any title threads start.
pub fn install(blake3_hex: &str, base: usize, size: usize) {
    if !blake3_hex.eq_ignore_ascii_case(RETAIL_BUILD) {
        return;
    }
    let image = Image { base, size };
    fw_pool_worker(image);
    worker_pools(image);
    small_pool(image);
    let mut counted_active = false;
    if !left_out("LARP_NULL_GUARDS") {
        counted_active |= world_unload(image);
        counted_active |= ground_check(image);
    }
    counted_active |= frame_flip(image);
    counted_active |= stale_jobs(image);
    if counted_active {
        report_counts();
    }
}

/// The worker of the load phase over the title's pools, run by eight threads
/// at once: here one at a time via a spin-count `CRITICAL_SECTION`.
fn fw_pool_worker(image: Image) {
    use windows_sys::Win32::System::Threading::{
        CRITICAL_SECTION, InitializeCriticalSectionAndSpinCount,
    };
    const WORKER: usize = 0x524_7960;
    const ENTRY: [u8; 16] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC,
        0x48,
    ];
    if left_out("LARP_FWPOOL_GUARD")
        || !image.all_hold("one load worker at a time", &[(WORKER, &ENTRY)])
    {
        return;
    }
    stubs::FW_POOL_LOCK.get_or_init(|| {
        // SAFETY: plain data, initialised in place before any use; never freed.
        let lock: &'static mut CRITICAL_SECTION =
            Box::leak(Box::new(unsafe { std::mem::zeroed() }));
        // SAFETY: an unused critical section of ours.
        unsafe { InitializeCriticalSectionAndSpinCount(lock, 4000) };
        std::ptr::from_mut(lock) as usize
    });
    let hook = stubs::fw_pool_worker_serialised as *const () as usize;
    // SAFETY: this exact image, compared above: the function's whole
    // prologue, no relative operand in it; no title code runs yet.
    said("the pools' load phase runs one worker at a time", unsafe {
        larp_loader::detour(
            image.base + WORKER,
            &ENTRY,
            &[],
            hook,
            &stubs::FW_POOL_WORKER,
        )
    });
}

/// The title's lookup of a pool's size in its configuration.
const POOL_LOOKUP: usize = 0x50C_EF40;

/// Where the image is, for [`pool_size`].
static BASE: OnceLock<usize> = OnceLock::new();

/// A worker pool: the hash its size is asked by, and that call.
struct WorkerPool {
    hash: u32,
    call: usize,
    bytes: [u8; 5],
}

const WORKER_POOLS: [WorkerPool; 3] = [
    WorkerPool {
        hash: 0x1EFC_75E3,
        call: 0x5AB_B940,
        bytes: [0xE8, 0xFB, 0x35, 0x61, 0xFF],
    },
    WorkerPool {
        hash: 0xDA79_3F18,
        call: 0x5AB_BA40,
        bytes: [0xE8, 0xFB, 0x34, 0x61, 0xFF],
    },
    WorkerPool {
        hash: 0x89FD_A7D2,
        call: 0x5AB_BE40,
        bytes: [0xE8, 0xFB, 0x30, 0x61, 0xFF],
    },
];

/// In place of the lookup at the three calls that make the worker pools: its
/// answer, grown.
extern "system" fn pool_size(buckets: usize, count: u32, hash: u32, fallback: u32) -> u32 {
    let Some(base) = BASE.get() else {
        return fallback;
    };
    // SAFETY: the title's lookup of this exact image (compared before the
    // calls were changed), with the arguments its call passed.
    let lookup: extern "system" fn(usize, u32, u32, u32) -> u32 =
        unsafe { std::mem::transmute(base + POOL_LOOKUP) };
    let asked = lookup(buckets, count, hash, fallback);
    let room = stubs::pool_grown(asked);
    tracing::info!("title guard: worker pool {hash:#010x} holds {room} objects, {asked} asked");
    room
}

/// Makes the title's three worker pools twice the size asked.
fn worker_pools(image: Image) {
    if left_out("LARP_WORKER_POOL_ROOM")
        || !image.all_hold(
            "larger worker pools",
            &[(POOL_LOOKUP, &[0x85, 0xD2, 0x74, 0x2A, 0x41, 0x89])],
        )
    {
        return;
    }
    let _ = BASE.set(image.base);
    for pool in &WORKER_POOLS {
        // `mov r8d, <hash>`, 13h bytes before the call.
        let mut names = [0x41, 0xB8, 0, 0, 0, 0];
        names[2..].copy_from_slice(&pool.hash.to_le_bytes());
        if !image.all_hold(
            "a larger worker pool",
            &[(pool.call - 0x13, &names), (pool.call, &pool.bytes)],
        ) {
            continue;
        }
        // SAFETY: a direct call of this exact image to the lookup, compared;
        // `pool_size` takes its arguments and calls it; no title code runs yet.
        said("a worker pool holds twice the objects asked", unsafe {
            larp_loader::call_site(
                image.base + pool.call,
                &pool.bytes,
                pool_size as *const () as usize,
            )
        });
    }
}

/// The world teardown's destroy of one object, up to its break on one that is
/// not in the registry any more.
const WORLD: usize = 0x81_0BB0;
const WORLD_BYTES: [u8; 19] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x89, 0xCE, 0xE8, 0x22, 0x5A, 0x75, 0x04, 0x84, 0xC0,
    0x75, 0x01, 0xCC,
];
/// The registry's check, which that calls.
const REGISTERED: usize = 0x4F6_65E0;

/// Loading a save or changing the mode destroys the old world's objects from
/// a list, and one can take others of the list along: a gone one is left be.
fn world_unload(image: Image) -> bool {
    if !image.inside(REGISTERED, 1)
        || !image.all_hold("the world teardown", &[(WORLD, &WORLD_BYTES)])
    {
        return false;
    }
    let resume = image.base + WORLD + WORLD_BYTES.len();
    let stub =
        stubs::world_unload_stub(&WORLD_BYTES, resume, image.base + REGISTERED, &GONE_OBJECTS.n);
    // SAFETY: this exact image, compared (whole instructions, entered only at
    // the function's start); the stub does what they did and leaves by the
    // title's own code; no title code runs yet.
    said(
        "the world teardown leaves an object already gone be",
        unsafe { larp_loader::jump_stub(image.base + WORLD, &WORLD_BYTES, &stub) },
    )
}

/// A character's ground check: `movzx ebx, word [rsi+1Eh]` (the count of
/// contacts), its test, and its way out for none.
const GROUND: usize = 0x33A_E923;
const GROUND_BYTES: [u8; 21] = [
    0x0F, 0xB7, 0x5E, 0x1E, 0x66, 0x85, 0xDB, 0x0F, 0x84, 0xA3, 0x00, 0x00, 0x00, 0x80, 0xBC, 0x24,
    0xD8, 0x00, 0x00, 0x00, 0x00,
];
const GROUND_NO: usize = 0x33A_E9D3;
const GROUND_NONE: [u8; 6] = [0x66, 0x85, 0xDB, 0x0F, 0x95, 0xC0];

/// Moved at that moment (a teleport), a character's list of contacts can be
/// gone while their count is not: that check finds no ground, the next does.
fn ground_check(image: Image) -> bool {
    if !image.all_hold(
        "the ground check",
        &[(GROUND, &GROUND_BYTES), (GROUND_NO, &GROUND_NONE)],
    ) {
        return false;
    }
    let resume = image.base + GROUND + GROUND_BYTES.len();
    let stub = stubs::ground_check_stub(
        &GROUND_BYTES,
        resume,
        image.base + GROUND_NO,
        &NO_CONTACT_LIST.n,
    );
    // SAFETY: as in `world_unload`; the stub runs on the same frame.
    said(
        "a ground check whose contacts are gone finds no ground",
        unsafe { larp_loader::jump_stub(image.base + GROUND, &GROUND_BYTES, &stub) },
    )
}

/// A per-frame flip of two buffers resets the one it moves to and deletes
/// that buffer's object at +18h through its vtable: `mov rcx, [rsi+18h];
/// test rcx, rcx; jz <past the call>; mov rax, [rcx]; mov edx, 1`, then the
/// delete's `call [rax]` ([`FLIP_CALL`]) and the slot cleared after it.
/// Whole instructions; the `jz` lands right after the call.
const FLIP_AT: usize = 0x9B_2AF4;
const FLIP_BYTES: [u8; 17] = [
    0x48, 0x8B, 0x4E, 0x18, 0x48, 0x85, 0xC9, 0x74, 0x0A, 0x48, 0x8B, 0x01, 0xBA, 0x01, 0x00, 0x00,
    0x00,
];
const FLIP_CALL: [u8; 2] = [0xFF, 0x10];
/// The title's stop (`ud2`): the first entry of an abstract base's vtable,
/// which an object already torn down is left with.
const STOP_AT: usize = 0x21B_9C40;
const STOP_BYTES: [u8; 2] = [0x0F, 0x0B];

fn frame_flip(image: Image) -> bool {
    let call_at = FLIP_AT + FLIP_BYTES.len();
    let sites: [(usize, &[u8]); 3] = [
        (FLIP_AT, &FLIP_BYTES),
        (call_at, &FLIP_CALL),
        (STOP_AT, &STOP_BYTES),
    ];
    if left_out("LARP_FLIP_GUARD") || !image.all_hold("the frame flip", &sites) {
        return false;
    }
    let base = image.base;
    let stub = stubs::flip_stub(
        base + call_at,
        base + call_at + FLIP_CALL.len(),
        base + STOP_AT,
        &TORN_DOWN.n,
    );
    // SAFETY: this exact image, compared (whole instructions; the only branch
    // into the code around them, their own `jz`, lands past the call); the
    // stub does what they did on the same frame; no title code runs yet.
    said(
        "the frame flip skips an object already torn down",
        unsafe { larp_loader::jump_stub(base + FLIP_AT, &FLIP_BYTES, &stub) },
    )
}

/// A title job worker's take of its subject's lock: `mov rcx, r13` (the
/// lock, at +10h of the subject in r15), the `call` of the lock
/// ([`STALE_LOCK_CALL`], at [`STALE_AT`]), the skip test of a subject in
/// state 3, the virtual call of its method and the unlock.
const STALE_CONTEXT_AT: usize = 0x27_EFA9;
const STALE_CONTEXT: [u8; 32] = [
    0x4C, 0x89, 0xE9, 0xE8, 0x8F, 0x5B, 0xD8, 0xFF, 0x41, 0x83, 0x7F, 0x0C, 0x03, 0x74, 0x09, 0x49,
    0x8B, 0x07, 0x4C, 0x89, 0xF9, 0xFF, 0x50, 0x08, 0x4C, 0x89, 0xE9, 0xE8, 0xE7, 0xEA, 0xB1, 0x04,
];
const STALE_AT: usize = 0x27_EFAC;
const STALE_LOCK_CALL: [u8; 5] = [0xE8, 0x8F, 0x5B, 0xD8, 0xFF];
/// The title's lock, the call's target.
const STALE_LOCK_AT: usize = 0x4B40;
const STALE_LOCK_HEAD: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
/// After the unlock: where a job goes on when it is done, holding no lock.
const STALE_AFTER_UNLOCK: usize = 0x27_EFC9;
/// The title's `.rdata`, where every vtable lies.
const STALE_RDATA_AT: usize = 0x5F4_1000;
const STALE_RDATA_BYTES: u32 = 0x8A_0C0C;

/// A subject destroyed while its job was queued has no vtable and a garbage
/// lock: its job is skipped as done, before the lock. One destroyed between
/// that check and its method still faults there, as before.
fn stale_jobs(image: Image) -> bool {
    let sites: [(usize, &[u8]); 2] = [
        (STALE_CONTEXT_AT, &STALE_CONTEXT),
        (STALE_LOCK_AT, &STALE_LOCK_HEAD),
    ];
    if left_out("LARP_STALE_JOB_GUARD")
        || !image.inside(STALE_RDATA_AT, STALE_RDATA_BYTES as usize)
        || !image.all_hold("jobs on destroyed objects", &sites)
    {
        return false;
    }
    let base = image.base;
    let stub = stubs::stale_job_stub(
        (base + STALE_RDATA_AT, STALE_RDATA_BYTES),
        base + STALE_LOCK_AT,
        base + STALE_AT + STALE_LOCK_CALL.len(),
        base + STALE_AFTER_UNLOCK,
        &STALE_JOBS.n,
    );
    // SAFETY: this exact image, compared (one whole instruction, no branch
    // into it); for a live subject the stub makes the title's own call, with
    // its return address; no title code runs yet.
    said("a job on a destroyed object is skipped", unsafe {
        larp_loader::jump_stub(base + STALE_AT, &STALE_LOCK_CALL, &stub)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each call's displacement names the lookup, and each guard's sites lie
    /// where the code around them says.
    #[test]
    fn the_calls_name_their_targets() {
        let target = |at: usize, call: &[u8]| {
            (at + 5).wrapping_add_signed(i32::from_le_bytes(call[1..5].try_into().unwrap()) as isize)
        };
        for pool in &WORKER_POOLS {
            assert_eq!(target(pool.call, &pool.bytes), POOL_LOOKUP);
        }
        assert_eq!(target(WORLD + 9, &WORLD_BYTES[9..14]), REGISTERED);
        assert_eq!(target(STALE_AT, &STALE_LOCK_CALL), STALE_LOCK_AT);
        assert_eq!(
            STALE_CONTEXT[STALE_AT - STALE_CONTEXT_AT..][..5],
            STALE_LOCK_CALL
        );
        assert_eq!(STALE_CONTEXT_AT + STALE_CONTEXT.len(), STALE_AFTER_UNLOCK);
        // The ground check's `je rel32` at +7.
        assert_eq!(
            GROUND + 13 + u32::from_le_bytes(GROUND_BYTES[9..13].try_into().unwrap()) as usize,
            GROUND_NO
        );
        // The flip's own `jz` lands right after the call.
        assert_eq!(
            9 + usize::from(FLIP_BYTES[8]),
            FLIP_BYTES.len() + FLIP_CALL.len()
        );
    }
}

// LMB #505 via Pi?a Colada. Verify the maker's unique hash and call to the
// size lookup before enlarging the short-indexed pool used by long sessions.
static SMALL_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn scaled_small(count: u32, scale: u32) -> u32 {
    count.saturating_mul(scale).min(0x8000).max(count)
}

extern "system" fn small_size(table: usize, buckets: u32, hash: u32, fallback: u32) -> u32 {
    let Some(base) = BASE.get() else { return fallback };
    // SAFETY: verified direct call to this function with these arguments.
    let lookup: extern "system" fn(usize, u32, u32, u32) -> u32 =
        unsafe { std::mem::transmute(base + POOL_LOOKUP) };
    let stock = lookup(table, buckets, hash, fallback);
    if hash == 0xFD0C_01EF { scaled_small(stock, SMALL_SCALE.load(Ordering::Acquire)) } else { stock }
}

fn small_pool(image: Image) {
    let scale = std::env::var("LARP_SMALLPOOL_SCALE")
        .map_or(4, |s| s.trim().parse::<u32>().unwrap_or(1));
    const CALL: usize = 0x5DC_1020;
    const OLD: [u8; 5] = [0xE8, 0x1B, 0xDF, 0x30, 0xFF];
    if !(2..=64).contains(&scale) || !image.all_hold("small pool", &[
        (CALL, &OLD),
        (0x5DC_100F, &0xFD0C_01EFu32.to_le_bytes()),
        (POOL_LOOKUP, &[0x85, 0xD2, 0x74, 0x2A, 0x41, 0x89]),
    ]) {
        return;
    }
    let _ = BASE.set(image.base);
    SMALL_SCALE.store(scale, Ordering::Release);
    // SAFETY: exact image and instructions verified before title startup.
    said("extra small pool capacity", unsafe {
        larp_loader::call_site(image.base + CALL, &OLD, small_size as *const () as usize)
    });
}

#[test]
fn small_pool_respects_index_capacity_and_never_shrinks() {
    assert_eq!(scaled_small(256, 4), 1024);
    assert_eq!(scaled_small(16384, 4), 32768);
    assert_eq!(scaled_small(40000, 4), 40000);
}
