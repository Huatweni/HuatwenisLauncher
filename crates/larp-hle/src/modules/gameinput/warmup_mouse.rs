//! Keeps mouse buttons from the title while the shader screen is up.
//!
//! The window-procedure gate in [`super::mouse`] is not enough: a mod in the
//! game folder (TrueKeys) subclasses the window above ours and reads the mouse
//! through `GetAsyncKeyState` and raw input, so a left click could still start
//! loading. While input is held this blocks button presses with a low-level
//! hook (no window message, no async key state) and takes the process's raw
//! mouse registration away, which such a hook does not cover. Both are put
//! back as they were once the screen is gone; nothing stays installed in play.

use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::{
    GetRegisteredRawInputDevices, RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// Buttons whose press was swallowed and whose release is still to come.
static HELD: AtomicU32 = AtomicU32::new(0);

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
        let blocked = || super::warmup_blocks_input() && on_our_window(event.pt);
        if swallow(wparam as u32, event.mouseData, blocked, &HELD) {
            return 1;
        }
    }
    // SAFETY: the hook's own arguments, passed on.
    unsafe { wm::CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// The process's raw mouse registration, if it has one.
fn raw_mouse() -> Option<RAWINPUTDEVICE> {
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

fn run() {
    // SAFETY: this thread's own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let mut installed: wm::HHOOK = std::ptr::null_mut();
    let mut taken: Option<RAWINPUTDEVICE> = None;
    loop {
        let warming = super::warmup_blocks_input();
        let pending = HELD.load(Ordering::Relaxed) != 0;
        if warming {
            if installed.is_null() {
                // SAFETY: a hook procedure in this module, run by this thread's message loop.
                installed = unsafe {
                    wm::SetWindowsHookExW(wm::WH_MOUSE_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0)
                };
            }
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
            if !installed.is_null() {
                // SAFETY: the hook installed above.
                unsafe { wm::UnhookWindowsHookEx(installed) };
                installed = std::ptr::null_mut();
            }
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

/// Starts the watcher, once, when the title first has a window.
pub(super) fn start() {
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
    fn side_buttons_are_held_apart() {
        let held = AtomicU32::new(0);
        assert!(swallow(wm::WM_XBUTTONDOWN, 1 << 16, || true, &held));
        assert!(!swallow(wm::WM_XBUTTONUP, 2 << 16, || false, &held));
        assert!(swallow(wm::WM_XBUTTONUP, 1 << 16, || false, &held));
    }
}
