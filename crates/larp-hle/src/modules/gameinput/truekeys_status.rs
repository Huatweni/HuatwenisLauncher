//! Spares the game TrueKeys' status file.
//!
//! TrueKeys replaces `truekeys-status.txt` every five seconds from inside the game. Protection
//! software with a file filter (seen with Acronis Active Protection) looks at each new file of
//! an unknown program, and now and then holds the whole process for 60 to 180 ms while it does:
//! one to three stutters a minute, standing still or driving.
//!
//! The file only says how the last read of `truekeys.ini` went. So it is written at the start
//! and for a while after each change of `truekeys.ini`; in between, the write goes to `NUL`.
//! `LARP_TRUEKEYS_STATUS=1` writes it every time.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, GetFileAttributesExW, GetFileExInfoStandard, MoveFileExW, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

/// What TrueKeys writes before it takes the status file's place.
const DRAFT: &str = "truekeys-status.txt.tmp";
const SETTINGS: &str = "truekeys.ini";
/// TrueKeys reads changed settings within a second, and may write the status in between with
/// what it had read before: both writes count as news.
const NEWS: Duration = Duration::from_secs(12);

/// Longest path looked at, in UTF-16 units.
const LONGEST: usize = 32_768;

/// The handle of the draft that went to `NUL`; 0 if the last one is a real file.
static NOWHERE: AtomicUsize = AtomicUsize::new(0);
static CHANGES: Mutex<Changes> = Mutex::new(Changes { seen: None, since: None });

/// When the settings last changed, as far as the status writes saw.
struct Changes {
    seen: Option<u64>,
    since: Option<Instant>,
}

impl Changes {
    /// Whether a status write with the settings last saved at `saved` says anything new.
    fn news(&mut self, saved: u64, now: Instant) -> bool {
        if self.seen != Some(saved) {
            self.seen = Some(saved);
            self.since = Some(now);
        }
        self.since.is_some_and(|t| now.duration_since(t) < NEWS)
    }
}

/// `path` without its last part, if that is `name` in any case.
fn folder_of<'a>(path: &'a [u16], name: &str) -> Option<&'a [u16]> {
    let (folder, last) = path.split_at(path.len().checked_sub(name.len())?);
    let same = last.iter().zip(name.bytes()).all(|(&a, b)| {
        u8::try_from(a).is_ok_and(|a| a.eq_ignore_ascii_case(&b))
    });
    let whole = folder.last().is_none_or(|&c| c == u16::from(b'\\') || c == u16::from(b'/'));
    (same && whole).then_some(folder)
}

/// # Safety
///
/// `text` is null or NUL-terminated.
unsafe fn wide<'a>(text: *const u16) -> Option<&'a [u16]> {
    if text.is_null() {
        return None;
    }
    // SAFETY: read up to the terminator the caller vouches for.
    unsafe {
        let len = (0..LONGEST).find(|&i| *text.add(i) == 0)?;
        Some(std::slice::from_raw_parts(text, len))
    }
}

/// The last save of the settings beside the status file; `None` if they cannot be seen.
fn saved(folder: &[u16]) -> Option<u64> {
    let path: Vec<u16> = folder.iter().copied().chain(SETTINGS.encode_utf16()).chain([0]).collect();
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    // SAFETY: a NUL-terminated path and a local of the size this level asks for.
    let ok = unsafe { GetFileAttributesExW(path.as_ptr(), GetFileExInfoStandard, (&raw mut data).cast::<c_void>()) };
    let t = data.ftLastWriteTime;
    (ok != 0).then_some(u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime))
}

/// What TrueKeys calls in place of `CreateFileW`.
unsafe extern "system" fn create(
    name: *const u16,
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    how: u32,
    flags: u32,
    template: HANDLE,
) -> HANDLE {
    // SAFETY: the caller's path, as `CreateFileW` takes it.
    let folder = unsafe { wide(name) }.and_then(|path| folder_of(path, DRAFT));
    let stale = folder.is_some_and(|folder| {
        // Settings that cannot be seen: write as always.
        saved(folder).is_some_and(|at| {
            !CHANGES.lock().unwrap_or_else(|e| e.into_inner()).news(at, Instant::now())
        })
    });
    let name = if stale { windows_sys::w!("NUL") } else { name };
    // SAFETY: forwards the caller's arguments; the path is the caller's or a constant.
    let file = unsafe { CreateFileW(name, access, share, security, how, flags, template) };
    if folder.is_some() {
        NOWHERE.store(if stale { file as usize } else { 0 }, Ordering::Relaxed);
    }
    file
}

/// What TrueKeys calls in place of `FlushFileBuffers`, which `NUL` answers with an error.
unsafe extern "system" fn flush(file: HANDLE) -> i32 {
    let nowhere = NOWHERE.load(Ordering::Relaxed);
    if nowhere != 0 && nowhere == file as usize {
        return 1;
    }
    // SAFETY: forwards the caller's handle.
    unsafe { FlushFileBuffers(file) }
}

/// What TrueKeys calls in place of `MoveFileExW`: a draft that went nowhere is not moved.
unsafe extern "system" fn rename(from: *const u16, to: *const u16, flags: u32) -> i32 {
    // SAFETY: the caller's path, as `MoveFileExW` takes it.
    let draft = unsafe { wide(from) }.is_some_and(|path| folder_of(path, DRAFT).is_some());
    if draft && NOWHERE.swap(0, Ordering::Relaxed) != 0 {
        return 1;
    }
    // SAFETY: forwards the caller's arguments.
    unsafe { MoveFileExW(from, to, flags) }
}

/// Puts [`create`], [`flush`] and [`rename`] in place of the pointers TrueKeys saved in its image at
/// `base`. Harmless to repeat.
pub(super) fn spare(base: usize) {
    static ALWAYS: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("LARP_TRUEKEYS_STATUS").is_ok_and(|v| v.trim() == "1"));
    static DONE: AtomicUsize = AtomicUsize::new(0);
    if *ALWAYS || DONE.load(Ordering::Relaxed) & 7 == 7 {
        return;
    }
    // Without the other two a draft that went nowhere would leave an error behind: those first.
    for (bit, name, ours) in [
        (4, c"FlushFileBuffers", flush as unsafe extern "system" fn(_) -> _ as usize),
        (2, c"MoveFileExW", rename as unsafe extern "system" fn(_, _, _) -> _ as usize),
        (1, c"CreateFileW", create as unsafe extern "system" fn(_, _, _, _, _, _, _) -> _ as usize),
    ] {
        if DONE.load(Ordering::Relaxed) & bit != 0 {
            continue;
        }
        let mut swapped = 0;
        for module in [windows_sys::w!("kernel32.dll"), windows_sys::w!("kernelbase.dll")] {
            // SAFETY: NUL-terminated names of modules every process has.
            let Some(real) = (unsafe { GetProcAddress(GetModuleHandleW(module), name.as_ptr().cast()) }) else {
                continue;
            };
            // SAFETY: a mapped title image; the replacements have the same signatures.
            swapped += unsafe { super::warmup_mouse::swap_pointers(base, real as usize, ours) };
        }
        if swapped == 0 {
            return;
        }
        DONE.fetch_or(bit, Ordering::Relaxed);
        if bit == 1 {
            tracing::info!("truekeys: its status file is written when its settings change, not every five seconds");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn a_status_is_news_at_the_start_and_after_a_change_of_the_settings() {
        let (mut c, t) = (Changes { seen: None, since: None }, Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert!(c.news(7, at(0)) && c.news(7, at(5)));
        assert!(!c.news(7, at(15)) && !c.news(7, at(20)));
        // Saved: a write with the old reading, then the one that counts.
        assert!(c.news(8, at(25)) && c.news(8, at(26)) && c.news(8, at(31)));
        assert!(!c.news(8, at(40)));
    }

    #[test]
    fn only_the_draft_of_the_status_file_is_meant() {
        let is = |p: &str| folder_of(&p.encode_utf16().collect::<Vec<_>>(), DRAFT).map(<[u16]>::len);
        assert_eq!(is(r"D:\g\truekeys-status.txt.tmp"), Some(5));
        assert_eq!(is(r"D:\g\TrueKeys-Status.txt.TMP"), Some(5));
        assert_eq!(is("truekeys-status.txt.tmp"), Some(0));
        assert_eq!(is(r"D:\g\truekeys-status.txt"), None);
        assert_eq!(is(r"D:\g\my-truekeys-status.txt.tmp"), None);
        assert_eq!(is("tmp"), None);
    }

    /// The same calls TrueKeys makes: written while it is news, then left alone without an error.
    #[test]
    fn stale_drafts_go_nowhere_and_leave_the_file_as_it_was() {
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, MOVEFILE_REPLACE_EXISTING, WriteFile,
        };
        let dir = std::env::temp_dir().join(format!("truekeys-status-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SETTINGS), "x").unwrap();
        let (draft, status) = (dir.join(DRAFT), dir.join("truekeys-status.txt"));
        let write = |text: &[u8]| {
            let (from, to) = (w(draft.to_str().unwrap()), w(status.to_str().unwrap()));
            let mut n = 0;
            // SAFETY: NUL-terminated paths, a live buffer, and the handle opened here.
            unsafe {
                let h = create(from.as_ptr(), GENERIC_WRITE, 0, std::ptr::null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
                assert_ne!(h, INVALID_HANDLE_VALUE);
                assert_ne!(WriteFile(h, text.as_ptr(), text.len() as u32, &mut n, std::ptr::null_mut()), 0);
                assert_eq!(n as usize, text.len());
                assert_ne!(flush(h), 0);
                CloseHandle(h);
                assert_ne!(rename(from.as_ptr(), to.as_ptr(), MOVEFILE_REPLACE_EXISTING), 0);
            }
            std::fs::read(&status).unwrap()
        };
        assert_eq!(write(b"one"), b"one");
        CHANGES.lock().unwrap().since = Instant::now().checked_sub(NEWS);
        assert_eq!(write(b"two"), b"one");
        assert!(!draft.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
