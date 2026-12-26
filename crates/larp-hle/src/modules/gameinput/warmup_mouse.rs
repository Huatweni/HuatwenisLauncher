//! Keeps clicks and key presses from the title while the shader screen is up.
//!
//! The window-procedure gate in [`super::mouse`] is not enough: a mod in the
//! game folder (TrueKeys) subclasses the window above ours and reads keys and
//! the mouse itself, so a left click could still start loading. Three gates,
//! all open again once the screen is gone:
//!
//! - a message filter on the window's thread, which runs before every window
//!   procedure and turns presses into `WM_NULL`;
//! - TrueKeys' saved `GetAsyncKeyState` pointer, swapped for one that reads
//!   "up" meanwhile;
//! - as an extra, a low-level mouse hook, put back every second since Windows
//!   drops one that answers late, and the raw mouse registration taken away.

use std::cell::Cell;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_PROTECTION_FLAGS, PAGE_READWRITE, PAGE_WRITECOPY,
    VirtualQuery,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::{
    GetRegisteredRawInputDevices, RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// Buttons whose press was swallowed and whose release is still to come.
static HELD: AtomicU32 = AtomicU32::new(0);
/// The same, for the window thread's messages.
static QUEUED: AtomicU32 = AtomicU32::new(0);
/// Keys, by scan code, pressed during the screen and not yet pressed afresh.
static TYPED: Latch = Latch::new();
/// Virtual keys TrueKeys saw down during the screen and not yet up.
static POLLED: Latch = Latch::new();

/// Clicks and keys kept by the low-level hook and by the message filter.
static KEPT_HOOK: AtomicU64 = AtomicU64::new(0);
static KEPT_MESSAGES: AtomicU64 = AtomicU64::new(0);
/// TrueKeys' saved pointers to `GetAsyncKeyState` swapped for [`key_state`].
static SWAPPED: AtomicUsize = AtomicUsize::new(0);

/// 256 bits, one per key.
struct Latch([AtomicU64; 4]);

impl Latch {
    const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; 4])
    }

    fn set(&self, key: usize, on: bool) {
        let (word, bit) = (&self.0[(key >> 6) & 3], 1u64 << (key & 63));
        if on {
            word.fetch_or(bit, Ordering::Relaxed);
        } else {
            word.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    fn get(&self, key: usize) -> bool {
        self.0[(key >> 6) & 3].load(Ordering::Relaxed) & (1 << (key & 63)) != 0
    }
}

/// Whether TrueKeys is to read `key` as up: all of the screen, and after it
/// while a key that was down during it stays down.
fn hide_poll(key: usize, down: bool, blocked: bool, latch: &Latch) -> bool {
    if !down {
        latch.set(key, false);
        return blocked;
    }
    if blocked {
        latch.set(key, true);
    }
    latch.get(key)
}

/// Whether a window message is kept from every window procedure. `WM_SYSKEYDOWN`
/// passes so Alt+Tab and Alt+F4 keep working.
fn keep_message(
    message: u32,
    wparam: usize,
    lparam: isize,
    blocked: bool,
    buttons: &AtomicU32,
    keys: &Latch,
) -> bool {
    let button = match message {
        wm::WM_LBUTTONDBLCLK => wm::WM_LBUTTONDOWN,
        wm::WM_RBUTTONDBLCLK => wm::WM_RBUTTONDOWN,
        wm::WM_MBUTTONDBLCLK => wm::WM_MBUTTONDOWN,
        wm::WM_XBUTTONDBLCLK => wm::WM_XBUTTONDOWN,
        other => other,
    };
    let scan = (lparam as usize >> 16) & 0xff;
    match message {
        wm::WM_KEYDOWN => {
            // Bit 30: an autorepeat of a key already down.
            if blocked || lparam & (1 << 30) == 0 {
                keys.set(scan, blocked);
            }
            blocked || keys.get(scan)
        }
        wm::WM_CHAR => blocked || keys.get(scan),
        _ => swallow(button, wparam as u32, || blocked, buttons),
    }
}

/// Runs on the window's thread as it takes each message, before the title or a
/// mod can see it.
unsafe extern "system" fn message_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 {
        // SAFETY: a `WH_GETMESSAGE` hook's `lparam` is the message being taken.
        let msg = unsafe { &mut *(lparam as *mut wm::MSG) };
        if matches!(msg.message, wm::WM_KEYFIRST..=wm::WM_KEYLAST | wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST) {
            // SAFETY: no arguments.
            let now = unsafe { GetTickCount64() };
            let blocked = blocked()
                || super::mouse::queued_before_release(
                    larp_gpu::overlay::ingame::boot_release_ms(),
                    now,
                    msg.time,
                );
            if keep_message(msg.message, msg.wParam, msg.lParam, blocked, &QUEUED, &TYPED) {
                msg.message = wm::WM_NULL;
                KEPT_MESSAGES.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    // SAFETY: the hook's own arguments, passed on.
    unsafe { wm::CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(test)]
thread_local! {
    static TEST_BLOCKED: Cell<bool> = const { Cell::new(false) };
    static TEST_MENU: Cell<bool> = const { Cell::new(false) };
}

fn blocked() -> bool {
    #[cfg(test)]
    if TEST_BLOCKED.get() {
        return true;
    }
    super::warmup_blocks_input()
}

/// Filters this thread's messages from now on. Once per thread.
fn filter_this_thread() {
    thread_local!(static FILTERED: Cell<bool> = const { Cell::new(false) });
    if FILTERED.replace(true) {
        return;
    }
    // SAFETY: a hook procedure in this module, on the calling thread only.
    let hook = unsafe {
        wm::SetWindowsHookExW(
            wm::WH_GETMESSAGE,
            Some(message_hook),
            std::ptr::null_mut(),
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
        )
    };
    if hook.is_null() {
        tracing::warn!("input: the window thread's messages could not be filtered");
    }
}

/// The settings window or the full menu is open: the mouse and keys are theirs.
fn menu_open() -> bool {
    #[cfg(test)]
    if TEST_MENU.get() {
        return true;
    }
    crate::settings::is_open()
}

/// What TrueKeys calls in place of `GetForegroundWindow`. It pins the cursor to the middle and
/// turns the camera with the mouse while the game is in front, and knows nothing of our menu:
/// while that is open it is told that no window is.
unsafe extern "system" fn front_window() -> windows_sys::Win32::Foundation::HWND {
    if menu_open() {
        return std::ptr::null_mut();
    }
    // SAFETY: no arguments.
    unsafe { wm::GetForegroundWindow() }
}

/// What TrueKeys calls in place of `GetAsyncKeyState`.
unsafe extern "system" fn key_state(key: i32) -> i16 {
    // SAFETY: forwards the caller's argument.
    let state = unsafe { GetAsyncKeyState(key) };
    if hide_poll(key as usize & 0xff, state < 0, blocked() || menu_open(), &POLLED) { 0 } else { state }
}

/// Replaces every aligned `from` in the writable pages of the allocation at
/// `base` with `to`; returns how many.
///
/// # Safety
///
/// `base` is the start of a live allocation, and `to` does what `from` does.
pub(super) unsafe fn swap_pointers(base: usize, from: usize, to: usize) -> usize {
    const WRITABLE: PAGE_PROTECTION_FLAGS = PAGE_READWRITE | PAGE_WRITECOPY;
    let mut at = base;
    let mut swapped = 0;
    loop {
        let mut region = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: a query into a local of the right size.
        let got = unsafe { VirtualQuery(at as *const _, &mut region, size_of_val(&region)) };
        if got == 0 || region.AllocationBase as usize != base {
            return swapped;
        }
        let end = region.BaseAddress as usize + region.RegionSize;
        if region.State == MEM_COMMIT && WRITABLE & region.Protect != 0 {
            for slot in (at..end).step_by(size_of::<usize>()) {
                // SAFETY: an aligned word in a committed, writable region.
                let word = unsafe { AtomicUsize::from_ptr(slot as *mut usize) };
                if word.load(Ordering::Relaxed) == from
                    && word.compare_exchange(from, to, Ordering::Relaxed, Ordering::Relaxed).is_ok()
                {
                    swapped += 1;
                }
            }
        }
        at = end;
    }
}

/// Our menu closed: a key or button still down then was for it, and stays unseen by TrueKeys
/// until it is let go.
pub(super) fn menu_closed() {
    for key in 1..=0xff_usize {
        // SAFETY: no pointers.
        if unsafe { GetAsyncKeyState(key as i32) } < 0 {
            POLLED.set(key, true);
        }
    }
}

/// Swaps TrueKeys' saved `GetAsyncKeyState` and `GetForegroundWindow`, once it has looked them up.
pub(super) fn gate_truekeys() {
    // TrueKeys goes by the FidelityFX loader's name in the game folder.
    let Some(base) = crate::runtime::image_named("amd_fidelityfx_loader_xbox.dll") else {
        return;
    };
    super::truekeys_status::spare(base);
    let key_state: unsafe extern "system" fn(i32) -> i16 = key_state;
    let front: unsafe extern "system" fn() -> windows_sys::Win32::Foundation::HWND = front_window;
    for (name, ours) in [(c"GetAsyncKeyState", key_state as usize), (c"GetForegroundWindow", front as usize)] {
        // SAFETY: NUL-terminated names of a module that is loaded.
        let real = unsafe { GetProcAddress(GetModuleHandleW(windows_sys::w!("user32.dll")), name.as_ptr().cast()) };
        let Some(real) = real else { continue };
        // SAFETY: a mapped title image; the replacements have the same signatures.
        let swapped = unsafe { swap_pointers(base, real as usize, ours) };
        SWAPPED.fetch_add(swapped, Ordering::Relaxed);
    }
}

/// Whether a mouse event is kept from the process. A press is swallowed while
/// input is held and the click is on the game; its release is swallowed too,
/// however late, so only a fresh press ever gets through.
fn swallow(message: u32, data: u32, blocked: impl FnOnce() -> bool, held: &AtomicU32) -> bool {
    let extra = if data >> 16 == 1 { 8 } else { 16 };
    let (bit, down) = match message {
        wm::WM_LBUTTONDOWN => (1, true),
        wm::WM_LBUTTONUP => (1, false),
        wm::WM_RBUTTONDOWN => (2, true),
        wm::WM_RBUTTONUP => (2, false),
        wm::WM_MBUTTONDOWN => (4, true),
        wm::WM_MBUTTONUP => (4, false),
        wm::WM_XBUTTONDOWN => (extra, true),
        wm::WM_XBUTTONUP => (extra, false),
        _ => return false,
    };
    if !down {
        return held.fetch_and(!bit, Ordering::Relaxed) & bit != 0;
    }
    if blocked() {
        held.fetch_or(bit, Ordering::Relaxed);
        true
    } else {
        held.fetch_and(!bit, Ordering::Relaxed);
        false
    }
}

/// Whether `point` is inside the picture of the focused window and that window
/// is ours. Sends no messages: the title's window thread may be busy.
fn on_our_window(point: POINT) -> bool {
    // SAFETY: plain queries into local out-parameters.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        let mut process = 0;
        if hwnd.is_null() || wm::GetWindowThreadProcessId(hwnd, &mut process) == 0 {
            return false;
        }
        let (mut rect, mut origin) = (RECT::default(), POINT::default());
        if process != GetCurrentProcessId()
            || wm::GetClientRect(hwnd, &mut rect) == 0
            || ClientToScreen(hwnd, &mut origin) == 0
        {
            return false;
        }
        let (x, y) = (point.x - origin.x, point.y - origin.y);
        x >= 0 && y >= 0 && x < rect.right && y < rect.bottom
    }
}

unsafe extern "system" fn hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 {
        // SAFETY: a low-level mouse hook's `lparam` is its `MSLLHOOKSTRUCT`.
        let event = unsafe { &*(lparam as *const wm::MSLLHOOKSTRUCT) };
        let blocked = || blocked() && on_our_window(event.pt);
        if swallow(wparam as u32, event.mouseData, blocked, &HELD) {
            KEPT_HOOK.fetch_add(1, Ordering::Relaxed);
            return 1;
        }
    }
    // SAFETY: the hook's own arguments, passed on.
    unsafe { wm::CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// The process's raw mouse registration, if it has one.
pub(super) fn raw_mouse() -> Option<RAWINPUTDEVICE> {
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    // SAFETY: an all-zero registration is a valid empty one.
    let mut list: [RAWINPUTDEVICE; 16] = unsafe { std::mem::zeroed() };
    let mut count = list.len() as u32;
    // SAFETY: `count` is the length of `list`.
    let got = unsafe { GetRegisteredRawInputDevices(list.as_mut_ptr(), &mut count, size) };
    if got == u32::MAX {
        return None;
    }
    list.into_iter().take(got as usize).find(|d| d.usUsagePage == 1 && d.usUsage == 2)
}

fn register(device: &RAWINPUTDEVICE) {
    // SAFETY: one initialized registration.
    unsafe { RegisterRawInputDevices(device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
}

const REHOOK: Duration = Duration::from_secs(1);

fn low_level_hook() -> wm::HHOOK {
    // SAFETY: a hook procedure in this module, run by this thread's message loop.
    unsafe { wm::SetWindowsHookExW(wm::WH_MOUSE_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0) }
}

fn unhook(hook: wm::HHOOK) {
    if !hook.is_null() {
        // SAFETY: a hook this thread installed.
        unsafe { wm::UnhookWindowsHookEx(hook) };
    }
}

fn run() {
    // SAFETY: this thread's own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let mut installed: wm::HHOOK = std::ptr::null_mut();
    let mut since = Instant::now();
    let mut taken: Option<RAWINPUTDEVICE> = None;
    let mut held_since: Option<Instant> = None;
    let mut prompt = super::start_prompt::Prompt::default();
    loop {
        let warming = blocked();
        prompt.tick(warming);
        if warming && held_since.is_none() {
            held_since = Some(Instant::now());
            tracing::info!("input: held while shaders compile");
        } else if !warming && let Some(began) = held_since.take() {
            tracing::info!(
                seconds = began.elapsed().as_secs(),
                clicks_kept_by_hook = KEPT_HOOK.swap(0, Ordering::Relaxed),
                messages_kept = KEPT_MESSAGES.swap(0, Ordering::Relaxed),
                truekeys_key_reads_gated = SWAPPED.load(Ordering::Relaxed),
                "input: released, the shader screen is gone"
            );
        }
        let pending = HELD.load(Ordering::Relaxed) != 0;
        if warming {
            if installed.is_null() || since.elapsed() >= REHOOK {
                let fresh = low_level_hook();
                if !fresh.is_null() {
                    unhook(std::mem::replace(&mut installed, fresh));
                    since = Instant::now();
                }
            }
            gate_truekeys();
            // Again every turn: the title or a mod may register during the wait.
            if let Some(device) = raw_mouse() {
                taken = Some(device);
                register(&RAWINPUTDEVICE {
                    dwFlags: RIDEV_REMOVE,
                    hwndTarget: std::ptr::null_mut(),
                    ..device
                });
            }
        } else if !pending {
            unhook(std::mem::replace(&mut installed, std::ptr::null_mut()));
            if let Some(device) = taken.take()
                && raw_mouse().is_none()
            {
                register(&device);
            }
        }
        if installed.is_null() {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        // SAFETY: waits for and pumps this thread's messages, which is what calls the hook.
        unsafe {
            wm::MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 50, wm::QS_ALLINPUT);
            let mut msg = wm::MSG::default();
            while wm::PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, wm::PM_REMOVE) != 0 {
                wm::DispatchMessageW(&msg);
            }
        }
    }
}

/// Called on the window's thread for each of its messages: filters that
/// thread and starts the watcher, once.
pub(super) fn start() {
    filter_this_thread();
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        if let Err(e) = std::thread::Builder::new().name("larp-warmup-mouse".into()).spawn(run) {
            tracing::warn!(error = %e, "mouse: no thread to hold clicks during shader warmup");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_menu_takes_the_mouse_from_truekeys() {
        TEST_MENU.set(true);
        // SAFETY: no arguments.
        assert!(unsafe { front_window() }.is_null(), "no pin, no camera");
        // The click that closes the menu is not a shot: up again before it counts.
        let held = Latch::new();
        assert!(hide_poll(1, true, true, &held));
        assert!(hide_poll(1, true, false, &held));
        assert!(!hide_poll(1, false, false, &held));
        assert!(!hide_poll(1, true, false, &held));
        TEST_MENU.set(false);
    }

    #[test]
    fn a_click_begun_on_the_shader_screen_never_reaches_the_title() {
        let held = AtomicU32::new(0);
        let event = |message, blocked| swallow(message, 0, || blocked, &held);
        // Click, then a double click's second press, on the screen.
        for _ in 0..2 {
            assert!(event(wm::WM_LBUTTONDOWN, true));
            assert!(event(wm::WM_LBUTTONUP, true));
        }
        // Held past the end of the screen: its release is swallowed as well.
        assert!(event(wm::WM_LBUTTONDOWN, true));
        assert!(event(wm::WM_LBUTTONUP, false));
        // A fresh click afterwards passes, as does a release never swallowed.
        assert!(!event(wm::WM_LBUTTONDOWN, false));
        assert!(!event(wm::WM_LBUTTONUP, false));
        assert!(!event(wm::WM_RBUTTONUP, true));
        assert!(!event(wm::WM_MOUSEMOVE, true));
        assert_eq!(held.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn the_raw_mouse_registration_can_be_taken_and_put_back() {
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: 0,
            hwndTarget: std::ptr::null_mut(),
        };
        register(&mouse);
        let taken = raw_mouse().expect("registered");
        register(&RAWINPUTDEVICE { dwFlags: RIDEV_REMOVE, ..mouse });
        assert!(raw_mouse().is_none());
        register(&taken);
        assert!(raw_mouse().is_some());
        register(&RAWINPUTDEVICE { dwFlags: RIDEV_REMOVE, ..mouse });
    }

    #[test]
    fn presses_on_the_shader_screen_are_kept_from_window_procedures() {
        let (buttons, keys) = (AtomicU32::new(0), Latch::new());
        let kept = |message, lparam, blocked| keep_message(message, 0, lparam, blocked, &buttons, &keys);
        let space = 0x39 << 16;
        let repeat = space | 1 << 30;
        assert!(kept(wm::WM_LBUTTONDOWN, 0, true));
        assert!(kept(wm::WM_LBUTTONDBLCLK, 0, true));
        assert!(kept(wm::WM_LBUTTONUP, 0, false));
        assert!(kept(wm::WM_KEYDOWN, space, true));
        // Still held after the screen: its repeats are kept, a fresh press is not.
        assert!(kept(wm::WM_KEYDOWN, repeat, false));
        assert!(kept(wm::WM_CHAR, repeat, false));
        assert!(!kept(wm::WM_KEYUP, space, false));
        assert!(!kept(wm::WM_KEYDOWN, space, false));
        assert!(!kept(wm::WM_KEYDOWN, repeat, false));
        assert!(!kept(wm::WM_LBUTTONDOWN, 0, false));
        assert!(!kept(wm::WM_SYSKEYDOWN, space, true));
        assert!(!kept(wm::WM_MOUSEMOVE, 0, true));
    }

    #[test]
    fn a_taken_click_message_arrives_as_nothing() {
        std::thread::spawn(|| {
            let take = |post| {
                let mut msg = wm::MSG::default();
                // SAFETY: this thread's own queue.
                unsafe {
                    wm::PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, wm::PM_NOREMOVE);
                    wm::PostThreadMessageW(
                        windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                        post,
                        0,
                        0,
                    );
                    assert_ne!(wm::PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, wm::PM_REMOVE), 0);
                }
                msg.message
            };
            filter_this_thread();
            TEST_BLOCKED.set(true);
            assert_eq!(take(wm::WM_LBUTTONDOWN), wm::WM_NULL);
            assert_eq!(take(wm::WM_LBUTTONUP), wm::WM_NULL);
            TEST_BLOCKED.set(false);
            assert_eq!(take(wm::WM_LBUTTONDOWN), wm::WM_LBUTTONDOWN);
        })
        .join()
        .unwrap();
    }

    #[test]
    fn polled_keys_read_up_until_released() {
        let latch = Latch::new();
        assert!(hide_poll(1, true, true, &latch));
        assert!(hide_poll(1, true, false, &latch));
        assert!(!hide_poll(1, false, false, &latch));
        assert!(!hide_poll(1, true, false, &latch));
    }

    #[test]
    fn saved_pointers_are_swapped_in_an_allocation() {
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree};
        // SAFETY: a fresh allocation, written within its length and freed.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), 8192, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
                .cast::<usize>();
            base.add(3).write(0x1234);
            base.add(700).write(0x1234);
            base.add(4).write(0x1235);
            assert_eq!(swap_pointers(base as usize, 0x1234, 0x9999), 2);
            assert_eq!([base.add(3).read(), base.add(700).read(), base.add(4).read()], [0x9999, 0x9999, 0x1235]);
            VirtualFree(base.cast(), 0, MEM_RELEASE);
        }
    }

    #[test]
    fn side_buttons_are_held_apart() {
        let held = AtomicU32::new(0);
        assert!(swallow(wm::WM_XBUTTONDOWN, 1 << 16, || true, &held));
        assert!(!swallow(wm::WM_XBUTTONUP, 2 << 16, || false, &held));
        assert!(swallow(wm::WM_XBUTTONUP, 1 << 16, || false, &held));
    }
}
