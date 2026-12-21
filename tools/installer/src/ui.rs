//! The setup window: one custom-painted GDI window in the launcher's colours.
//! Pages: Welcome -> Progress -> Done (or Error).

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::fg::{self, FgPath, Plan};
use crate::install::{self, APP_NAME, Options, Step, Summary};
use crate::payload::Payload;
use crate::shell::{self, wide};

// Launcher palette (crates/larp-ui/src/theme.rs).
const BG: u32 = 0x07141A;
const RAISED: u32 = 0x0B1D24;
const OVERLAY: u32 = 0x10272F;
const HOVER: u32 = 0x16323C;
const HAIR: u32 = 0x1B3A44;
const STRONG: u32 = 0x2C5562;
const CONTROL: u32 = 0x5E8A95;
const TEXT: u32 = 0xF3FAF9;
const TEXT2: u32 = 0xB3CDD0;
const TEXT3: u32 = 0x8CAAAE;
const MAGENTA: u32 = 0xFF77AC;
const CORAL: u32 = 0xFFA3C2;
const CYAN: u32 = 0x45E0D5;
const ON_ACCENT: u32 = 0x1A0A12;
const SUCCESS: u32 = 0x3DDC97;
const WARNING: u32 = 0xFFC24B;
const DANGER: u32 = 0xFF7A86;
const EXPERIMENTAL: u32 = 0xB79CFF;

const W: i32 = 760;
const H: i32 = 520;
const WM_PROGRESS: u32 = WM_APP + 1;
const WM_DONE: u32 = WM_APP + 2;
const ID_DIR: i32 = 101;
const ID_GAME: i32 = 102;
const TIMER_AUTOCLOSE: usize = 7;

fn cr(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF))
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Welcome,
    Progress,
    Done,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    BrowseDir,
    BrowseGame,
    ToggleFg,
    ToggleDesktop,
    ToggleLaunch,
    Install,
    Cancel,
    Finish,
    Retry,
}

#[derive(Default)]
struct Shared {
    status: String,
    detail: String,
    frac: f32,
    result: Option<Result<Summary, String>>,
}

pub struct Config {
    pub payload: Payload,
    pub dir: Option<PathBuf>,
    pub wait_pid: Option<u32>,
    pub update_mode: bool,
}

struct App {
    cfg: Config,
    page: Page,
    plan: Plan,
    fg_on: bool,
    desktop: bool,
    launch: bool,
    existing: Option<String>,
    fg_present: bool,
    game: Option<PathBuf>,
    hits: Vec<(RECT, Act)>,
    hover: Option<Act>,
    shared: Arc<Mutex<Shared>>,
    summary: Option<Summary>,
    error: String,
    scale: f32,
    fonts: Fonts,
    edit_dir: HWND,
    edit_game: HWND,
}

#[derive(Default)]
struct Fonts {
    title: HFONT,
    h2: HFONT,
    body: HFONT,
    small: HFONT,
    pill: HFONT,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
static EDIT_BRUSH: AtomicIsize = AtomicIsize::new(0);

fn font(px: f32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -(px.round() as i32),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

impl Fonts {
    fn new(s: f32) -> Fonts {
        Fonts {
            title: font(30.0 * s, 600),
            h2: font(17.0 * s, 600),
            body: font(14.5 * s, 400),
            small: font(12.5 * s, 400),
            pill: font(12.0 * s, 700),
        }
    }
    fn free(&self) {
        unsafe {
            for f in [self.title, self.h2, self.body, self.small, self.pill] {
                let _ = DeleteObject(f.into());
            }
        }
    }
}

struct Painter {
    dc: HDC,
    s: f32,
}

impl Painter {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.s).round() as i32
    }
    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT { left: self.px(x), top: self.px(y), right: self.px(x + w), bottom: self.px(y + h) }
    }
    fn fill(&self, rc: RECT, rgb: u32) {
        unsafe {
            let b = CreateSolidBrush(cr(rgb));
            FillRect(self.dc, &rc, b);
            let _ = DeleteObject(b.into());
        }
    }
    fn round(&self, rc: RECT, radius: i32, fill: u32, border: Option<u32>) {
        unsafe {
            let b = CreateSolidBrush(cr(fill));
            let p = CreatePen(PS_SOLID, self.px(1).max(1), cr(border.unwrap_or(fill)));
            let ob = SelectObject(self.dc, b.into());
            let op = SelectObject(self.dc, p.into());
            let rr = self.px(radius);
            let _ = RoundRect(self.dc, rc.left, rc.top, rc.right, rc.bottom, rr, rr);
            SelectObject(self.dc, ob);
            SelectObject(self.dc, op);
            let _ = DeleteObject(b.into());
            let _ = DeleteObject(p.into());
        }
    }
    fn hgrad(&self, rc: RECT, a: u32, b: u32) {
        let w = (rc.right - rc.left).max(1);
        let step = 2;
        let mut x = rc.left;
        while x < rc.right {
            let t = (x - rc.left) as f32 / w as f32;
            self.fill(RECT { left: x, top: rc.top, right: (x + step).min(rc.right), bottom: rc.bottom }, mix(a, b, t));
            x += step;
        }
    }
    fn text(&self, s: &str, rc: RECT, f: HFONT, rgb: u32, fmt: DRAW_TEXT_FORMAT) -> i32 {
        // An empty slice hands DrawTextW a dangling pointer: skip it.
        if s.is_empty() {
            return 0;
        }
        unsafe {
            let of = SelectObject(self.dc, f.into());
            SetTextColor(self.dc, cr(rgb));
            SetBkMode(self.dc, TRANSPARENT);
            let mut buf: Vec<u16> = s.encode_utf16().collect();
            let mut r = rc;
            let h = DrawTextW(self.dc, &mut buf, &mut r, fmt | DT_NOPREFIX);
            SelectObject(self.dc, of);
            h
        }
    }
    fn text_width(&self, s: &str, f: HFONT) -> i32 {
        if s.is_empty() {
            return 0;
        }
        unsafe {
            let of = SelectObject(self.dc, f.into());
            let mut buf: Vec<u16> = s.encode_utf16().collect();
            let mut r = RECT { left: 0, top: 0, right: 10000, bottom: 1000 };
            DrawTextW(self.dc, &mut buf, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(self.dc, of);
            r.right - r.left
        }
    }
    fn check_mark(&self, rc: RECT, rgb: u32) {
        unsafe {
            let p = CreatePen(PS_SOLID, self.px(2).max(2), cr(rgb));
            let op = SelectObject(self.dc, p.into());
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            let pts = [
                POINT { x: rc.left + w * 25 / 100, y: rc.top + h * 52 / 100 },
                POINT { x: rc.left + w * 43 / 100, y: rc.top + h * 70 / 100 },
                POINT { x: rc.left + w * 76 / 100, y: rc.top + h * 32 / 100 },
            ];
            let _ = Polyline(self.dc, &pts);
            SelectObject(self.dc, op);
            let _ = DeleteObject(p.into());
        }
    }
}

fn contains(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

impl App {
    fn title_line(&self) -> String {
        format!("{} {} Setup", APP_NAME, self.cfg.payload.meta.version)
    }

    fn primary_label(&self) -> &'static str {
        if self.existing.is_some() { "Update" } else { "Install" }
    }

    fn paint(&mut self, p: &Painter) {
        self.hits.clear();
        let f = &self.fonts;
        let meta = &self.cfg.payload.meta;
        p.fill(p.r(0, 0, W, H), BG);

        // Header.
        p.fill(p.r(0, 0, W, 118), RAISED);
        p.hgrad(p.r(0, 118, W, 3), CYAN, MAGENTA);
        p.text(APP_NAME, p.r(40, 26, 600, 42), f.title, TEXT, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        let sub = if self.existing.is_some() { "Update" } else { "Setup" };
        p.text(sub, p.r(40, 72, 90, 24), f.body, TEXT2, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        let sub_w = (p.text_width(sub, f.body) as f32 / p.s) as i32;
        let mut x = 40 + sub_w + 12;
        let ver = format!("v{}", meta.version);
        let vw = (p.text_width(&ver, f.pill) as f32 / p.s) as i32 + 20;
        p.round(p.r(x, 73, vw, 22), 22, OVERLAY, Some(CYAN));
        p.text(&ver, p.r(x, 73, vw, 22), f.pill, CYAN, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        x += vw + 8;
        if meta.channel.eq_ignore_ascii_case("test") || meta.version.to_ascii_uppercase().contains("TEST") {
            let t = "TEST BUILD";
            let tw = (p.text_width(t, f.pill) as f32 / p.s) as i32 + 20;
            p.round(p.r(x, 73, tw, 22), 22, OVERLAY, Some(EXPERIMENTAL));
            p.text(t, p.r(x, 73, tw, 22), f.pill, EXPERIMENTAL, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        }

        match self.page {
            Page::Welcome => self.paint_welcome(p),
            Page::Progress => self.paint_progress(p),
            Page::Done => self.paint_done(p),
            Page::Error => self.paint_error(p),
        }
    }

    fn button(&mut self, p: &Painter, rc: RECT, label: &str, act: Act, primary: bool) {
        let hov = self.hover == Some(act);
        let (fill, border, fg) = if primary {
            (if hov { CORAL } else { MAGENTA }, None, ON_ACCENT)
        } else {
            (if hov { HOVER } else { OVERLAY }, Some(STRONG), TEXT)
        };
        p.round(rc, 10, fill, border);
        p.text(label, rc, self.fonts.h2, fg, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        self.hits.push((rc, act));
    }

    fn checkbox(&mut self, p: &Painter, x: i32, y: i32, w: i32, label: &str, on: bool, act: Act) {
        let hov = self.hover == Some(act);
        let bx = p.r(x, y + 1, 20, 20);
        if on {
            p.round(bx, 6, CYAN, None);
            p.check_mark(bx, ON_ACCENT);
        } else {
            p.round(bx, 6, if hov { HOVER } else { OVERLAY }, Some(CONTROL));
        }
        let lr = p.r(x + 32, y, w - 32, 22);
        p.text(label, lr, self.fonts.body, if hov { TEXT } else { TEXT2 }, DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        self.hits.push((p.r(x, y, w, 22), act));
    }

    fn footer(&mut self, p: &Painter) {
        p.fill(p.r(0, 440, W, 1), HAIR);
    }

    fn paint_welcome(&mut self, p: &Painter) {
        let f = &self.fonts;
        let (h2, small, body) = (f.h2, f.small, f.body);
        p.text("Install folder", p.r(40, 140, 400, 24), h2, TEXT, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        p.round(p.r(40, 170, 556, 36), 10, OVERLAY, Some(STRONG));
        self.button(p, p.r(608, 170, 112, 36), "Browse…", Act::BrowseDir, false);
        let note = match &self.existing {
            Some(v) => format!("Found {APP_NAME} {v} here. It will be updated; your settings, saves and mod settings are kept."),
            None => "About 300 MB. Installs for your Windows account only, no admin rights needed.".into(),
        };
        p.text(&note, p.r(40, 210, 680, 20), small, if self.existing.is_some() { CYAN } else { TEXT3 }, DT_SINGLELINE | DT_LEFT | DT_END_ELLIPSIS);

        p.text("Game folder", p.r(40, 240, 400, 24), h2, TEXT, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        p.round(p.r(40, 270, 556, 36), 10, OVERLAY, Some(STRONG));
        self.button(p, p.r(608, 270, 112, 36), "Browse…", Act::BrowseGame, false);
        let gnote = if self.game.is_some() {
            "Found automatically. The launcher uses this folder; game files are never copied or changed."
        } else {
            "Not found. Pick the folder that holds MicrosoftGame.config, or choose it later in the launcher."
        };
        p.text(gnote, p.r(40, 310, 680, 20), small, if self.game.is_some() { TEXT3 } else { WARNING }, DT_SINGLELINE | DT_LEFT | DT_END_ELLIPSIS);

        // GPU + frame generation.
        let gpu = match &self.plan.gpu {
            Some(g) if g.vram_mb > 0 => format!("Graphics card: {} ({} GB)", g.name, (g.vram_mb + 512) / 1024),
            Some(g) => format!("Graphics card: {}", g.name),
            None => "Graphics card: not detected".into(),
        };
        p.text(&gpu, p.r(40, 342, 680, 22), body, TEXT, DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        if self.plan.path == FgPath::Download && self.fg_present {
            p.text(
                "Frame generation for RTX 20/30: MFG Unlocker is already installed (checked).",
                p.r(40, 370, 680, 22),
                body,
                TEXT2,
                DT_SINGLELINE | DT_LEFT | DT_VCENTER,
            );
        } else if self.plan.path == FgPath::Download {
            let label = format!("Frame generation for RTX 20/30: download {} from its author", fg::download_info().label);
            self.checkbox(p, 40, 370, 680, &label, self.fg_on, Act::ToggleFg);
        } else {
            let msg = match self.plan.path {
                FgPath::Builtin => "Frame generation: built in for RTX 40/50, nothing extra to download.",
                _ => "Frame generation: AMD FSR, included in this setup.",
            };
            p.text(msg, p.r(40, 370, 680, 22), body, TEXT2, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        }
        self.checkbox(p, 40, 402, 400, "Create a desktop shortcut", self.desktop, Act::ToggleDesktop);

        self.footer(p);
        p.text("Free, unofficial, not affiliated with any publisher.", p.r(40, 462, 400, 36), small, TEXT3, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        self.button(p, p.r(480, 460, 112, 40), "Cancel", Act::Cancel, false);
        let lbl = self.primary_label();
        self.button(p, p.r(604, 460, 116, 40), lbl, Act::Install, true);
    }

    fn paint_progress(&mut self, p: &Painter) {
        let (status, detail, frac) = {
            let s = self.shared.lock().unwrap();
            (s.status.clone(), s.detail.clone(), s.frac)
        };
        let head = if self.existing.is_some() { "Updating…" } else { "Installing…" };
        p.text(head, p.r(40, 160, 680, 30), self.fonts.h2, TEXT, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        p.text(&status, p.r(40, 200, 680, 24), self.fonts.body, TEXT2, DT_SINGLELINE | DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        let track = p.r(40, 240, 680, 10);
        p.round(track, 10, OVERLAY, None);
        let fw = ((track.right - track.left) as f32 * frac.clamp(0.0, 1.0)) as i32;
        if fw > p.px(10) {
            let fr = RECT { right: track.left + fw, ..track };
            p.hgrad(RECT { left: fr.left + p.px(4), right: fr.right - p.px(4), ..fr }, CYAN, mix(CYAN, MAGENTA, frac));
            p.round(RECT { right: fr.left + p.px(10), ..fr }, 10, CYAN, None);
            p.round(RECT { left: fr.right - p.px(10), ..fr }, 10, mix(CYAN, MAGENTA, frac), None);
        }
        p.text(&detail, p.r(40, 262, 680, 20), self.fonts.small, TEXT3, DT_SINGLELINE | DT_LEFT | DT_PATH_ELLIPSIS);
        p.text(&format!("{}%", (frac * 100.0).round() as i32), p.r(620, 262, 100, 20), self.fonts.small, TEXT3, DT_SINGLELINE | DT_RIGHT);
        self.footer(p);
        p.text("Please keep this window open.", p.r(40, 462, 500, 36), self.fonts.small, TEXT3, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
    }

    fn paint_done(&mut self, p: &Painter) {
        let Some(sum) = self.summary.clone() else { return };
        let dot = p.r(40, 150, 28, 28);
        p.round(dot, 28, SUCCESS, None);
        p.check_mark(dot, ON_ACCENT);
        let head = if sum.upgraded_from.is_some() { "Update finished" } else { "Ready to play" };
        p.text(head, p.r(80, 148, 600, 32), self.fonts.h2, TEXT, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        let mut y = 196;
        let what = match &sum.upgraded_from {
            Some(v) => format!("Updated from {v} to {}. Your settings were kept, and a backup is in settings-backup.", self.cfg.payload.meta.version),
            None => format!("Installed to {}", self.cfg.dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default()),
        };
        y += (p.text(&what, p.r(40, y, 680, 44), self.fonts.body, TEXT2, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS) as f32 / p.s) as i32 + 10;
        let fgc = if sum.fg_ok { TEXT2 } else { WARNING };
        y += (p.text(&sum.fg, p.r(40, y, 680, 66), self.fonts.body, fgc, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS) as f32 / p.s) as i32 + 10;
        let upd = "Updates: press Update in the launcher when it shows one, or run a newer setup over this one.";
        p.text(upd, p.r(40, y.max(300), 680, 40), self.fonts.small, TEXT3, DT_LEFT | DT_WORDBREAK);
        if !self.cfg.update_mode {
            self.checkbox(p, 40, 400, 400, &format!("Start {APP_NAME} now"), self.launch, Act::ToggleLaunch);
        }
        self.footer(p);
        self.button(p, p.r(604, 460, 116, 40), "Finish", Act::Finish, true);
    }

    fn paint_error(&mut self, p: &Painter) {
        p.text("Setup could not finish", p.r(40, 150, 680, 32), self.fonts.h2, DANGER, DT_SINGLELINE | DT_LEFT | DT_VCENTER);
        let e = self.error.clone();
        p.text(&e, p.r(40, 196, 680, 180), self.fonts.body, TEXT2, DT_LEFT | DT_WORDBREAK);
        p.text("Nothing you set up before was removed.", p.r(40, 390, 680, 22), self.fonts.small, TEXT3, DT_SINGLELINE | DT_LEFT);
        self.footer(p);
        self.button(p, p.r(480, 460, 112, 40), "Close", Act::Cancel, false);
        self.button(p, p.r(604, 460, 116, 40), "Try again", Act::Retry, true);
    }

    fn layout_edits(&self) {
        let s = self.scale;
        let px = |v: i32| (v as f32 * s).round() as i32;
        let show = self.page == Page::Welcome;
        unsafe {
            for (h, y) in [(self.edit_dir, 170), (self.edit_game, 270)] {
                let _ = SetWindowPos(h, None, px(52), px(y + 9), px(532), px(20), SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(h, if show { SW_SHOW } else { SW_HIDE });
                SendMessageW(h, WM_SETFONT, Some(WPARAM(self.fonts.body.0 as usize)), Some(LPARAM(1)));
            }
        }
    }
}

fn fg_present(dir: &std::path::Path) -> bool {
    let d = fg::download_info();
    fg::installed(dir, &d)
        || dir.join(&d.legacy).is_file()
            && crate::payload::sha256_file(&dir.join(&d.legacy)).ok().as_deref() == Some(d.file_sha256.as_str())
}

fn edit_text(h: HWND) -> String {
    unsafe {
        let mut buf = vec![0u16; 1024];
        let n = GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().trim_matches('"').to_owned()
    }
}

fn set_edit(h: HWND, s: &str) {
    unsafe {
        let w = wide(s);
        let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
    }
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn start_install(hwnd: HWND) {
    let Some((opts, payload, shared, wait)) = with_app(|app| {
        let dir = PathBuf::from(edit_text(app.edit_dir));
        let game = edit_text(app.edit_game);
        app.cfg.dir = Some(dir.clone());
        app.existing = install::existing_version(&dir);
        app.page = Page::Progress;
        *app.shared.lock().unwrap() = Shared { status: "Getting ready…".into(), ..Default::default() };
        app.layout_edits();
        let opts = Options {
            dir,
            game_dir: (!game.is_empty()).then(|| PathBuf::from(game)),
            desktop_shortcut: app.desktop,
            fg_download: app.fg_on,
            fg_path: app.plan.path,
        };
        (opts, app.cfg.payload.clone(), app.shared.clone(), app.cfg.wait_pid)
    }) else {
        return;
    };
    if opts.dir.as_os_str().is_empty() || !opts.dir.is_absolute() {
        with_app(|app| {
            app.page = Page::Error;
            app.error = "Please choose a full folder path, for example C:\\Games\\Huatweni Launcher.".into();
            app.layout_edits();
        });
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        return;
    }
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(raw as *mut _);
        let post = |m: u32| unsafe {
            let _ = PostMessageW(Some(hwnd), m, WPARAM(0), LPARAM(0));
        };
        if let Some(pid) = wait {
            shared.lock().unwrap().status = "Waiting for the launcher to close…".into();
            post(WM_PROGRESS);
            shell::wait_pid(pid, 60_000);
        }
        shell::com_init();
        let res = install::install(&payload, &opts, |st| {
            {
                let mut s = shared.lock().unwrap();
                match st {
                    Step::Verify(f) => {
                        s.status = "Checking the setup file…".into();
                        s.frac = f * 0.15;
                    }
                    Step::Files { done, total, name } => {
                        s.status = format!("Copying files ({done} of {total})");
                        s.detail = name;
                        s.frac = 0.15 + 0.75 * done as f32 / total.max(1) as f32;
                    }
                    Step::Fg(msg) => {
                        s.status = msg;
                        s.detail.clear();
                        s.frac = 0.92;
                    }
                    Step::Finish(msg) => {
                        s.status = msg;
                        s.detail.clear();
                        s.frac = 0.97;
                    }
                }
            }
            post(WM_PROGRESS);
        });
        {
            let mut s = shared.lock().unwrap();
            s.frac = 1.0;
            s.result = Some(res);
        }
        post(WM_DONE);
    });
}

fn launch_launcher(dir: &std::path::Path) {
    let exe = dir.join(install::LAUNCHER_EXE);
    let _ = std::process::Command::new(exe).current_dir(dir).spawn();
}

fn do_action(hwnd: HWND, act: Act) {
    match act {
        Act::BrowseDir | Act::BrowseGame => {
            let Some((edit, start)) = with_app(|a| {
                let e = if act == Act::BrowseDir { a.edit_dir } else { a.edit_game };
                (e, PathBuf::from(edit_text(e)))
            }) else {
                return;
            };
            if let Some(mut picked) = shell::pick_folder(hwnd, &start) {
                if act == Act::BrowseDir && !picked.join(install::LAUNCHER_EXE).is_file() {
                    // Picking a parent folder: install into a subfolder of it.
                    let leaf = picked.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    if !leaf.contains("huatweni") {
                        picked.push("Huatweni Launcher");
                    }
                }
                set_edit(edit, &picked.to_string_lossy());
                with_app(|a| {
                    if act == Act::BrowseDir {
                        a.existing = install::existing_version(&picked);
                        a.fg_present = fg_present(&picked);
                        if a.game.is_none()
                            && let Some(g) = install::detect_game(&picked)
                        {
                            set_edit(a.edit_game, &g.to_string_lossy());
                            a.game = Some(g);
                        }
                    } else {
                        a.game = Some(picked.clone());
                    }
                });
            }
        }
        Act::ToggleFg => {
            with_app(|a| a.fg_on = !a.fg_on);
        }
        Act::ToggleDesktop => {
            with_app(|a| a.desktop = !a.desktop);
        }
        Act::ToggleLaunch => {
            with_app(|a| a.launch = !a.launch);
        }
        Act::Install => start_install(hwnd),
        Act::Retry => {
            with_app(|a| {
                a.page = Page::Welcome;
                a.layout_edits();
            });
        }
        Act::Cancel => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        Act::Finish => {
            if let Some((launch, dir)) = with_app(|a| (a.launch || a.cfg.update_mode, a.cfg.dir.clone())) {
                if launch && let Some(d) = dir {
                    launch_launcher(&d);
                }
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn lparam_xy(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, ((l.0 >> 16) & 0xFFFF) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let mem = CreateCompatibleDC(Some(hdc));
                let bmp = CreateCompatibleBitmap(hdc, rc.right, rc.bottom);
                let old = SelectObject(mem, bmp.into());
                with_app(|a| {
                    let p = Painter { dc: mem, s: a.scale };
                    a.paint(&p);
                });
                let _ = BitBlt(hdc, 0, 0, rc.right, rc.bottom, Some(mem), 0, 0, SRCCOPY);
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(mem);
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_CTLCOLOREDIT => {
                let dc = HDC(wp.0 as *mut _);
                SetTextColor(dc, cr(TEXT));
                SetBkColor(dc, cr(OVERLAY));
                return LRESULT(EDIT_BRUSH.load(Ordering::Relaxed));
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                let changed = with_app(|a| {
                    let h = a.hits.iter().find(|(r, _)| contains(r, x, y)).map(|(_, act)| *act);
                    let c = h != a.hover;
                    a.hover = h;
                    c
                });
                if changed == Some(true) {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                let over = with_app(|a| a.hits.iter().any(|(r, _)| contains(r, pt.x, pt.y))).unwrap_or(false);
                if over && (lp.0 & 0xFFFF) as u32 == HTCLIENT {
                    if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(c));
                        return LRESULT(1);
                    }
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_xy(lp);
                let act = with_app(|a| a.hits.iter().find(|(r, _)| contains(r, x, y)).map(|(_, act)| *act)).flatten();
                if let Some(act) = act {
                    do_action(hwnd, act);
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                let page = with_app(|a| a.page);
                let act = match (wp.0 as u32, page) {
                    (0x0D, Some(Page::Welcome)) => Some(Act::Install),
                    (0x0D, Some(Page::Done)) => Some(Act::Finish),
                    (0x1B, Some(Page::Welcome | Page::Error)) => Some(Act::Cancel),
                    _ => None,
                };
                if let Some(a) = act {
                    do_action(hwnd, a);
                }
                return LRESULT(0);
            }
            WM_PROGRESS => {
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_DONE => {
                let auto = with_app(|a| {
                    let res = a.shared.lock().unwrap().result.take();
                    match res {
                        Some(Ok(sum)) => {
                            a.page = Page::Done;
                            let auto = a.cfg.update_mode && sum.warnings.is_empty();
                            a.summary = Some(sum);
                            auto
                        }
                        Some(Err(e)) => {
                            a.page = Page::Error;
                            a.error = e;
                            false
                        }
                        None => false,
                    }
                });
                if auto == Some(true) {
                    SetTimer(Some(hwnd), TIMER_AUTOCLOSE, 2500, None);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == TIMER_AUTOCLOSE => {
                let _ = KillTimer(Some(hwnd), TIMER_AUTOCLOSE);
                do_action(hwnd, Act::Finish);
                return LRESULT(0);
            }
            WM_CLOSE => {
                if with_app(|a| a.page == Page::Progress) == Some(true) {
                    
                    return LRESULT(0);
                }
            }
            WM_DPICHANGED => {
                let dpi = (wp.0 & 0xFFFF) as f32;
                with_app(|a| {
                    a.fonts.free();
                    a.scale = dpi / 96.0;
                    a.fonts = Fonts::new(a.scale);
                    a.layout_edits();
                });
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Runs the setup window; returns the process exit code.
pub fn run(cfg: Config) -> i32 {
    unsafe {
        let hinst = GetModuleHandleW(None).map(|h| h.into()).ok();
        let icon = LoadIconW(hinst, PCWSTR(1 as _)).ok();
        let class = w!("HuatweniSetupWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.unwrap_or_default(),
            hIcon: icon.unwrap_or_default(),
            hIconSm: icon.unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        EDIT_BRUSH.store(CreateSolidBrush(cr(OVERLAY)).0 as isize, Ordering::Relaxed);

        let dpi = GetDpiForSystem().max(96);
        let scale = dpi as f32 / 96.0;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut rc = RECT { left: 0, top: 0, right: (W as f32 * scale) as i32, bottom: (H as f32 * scale) as i32 };
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, WINDOW_EX_STYLE(0), dpi);
        let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
        let sx = (GetSystemMetrics(SM_CXSCREEN) - ww) / 2;
        let sy = (GetSystemMetrics(SM_CYSCREEN) - wh) / 2;

        let gpus = shell::gpus();
        let plan = fg::plan_for(&gpus);
        let dir = cfg.dir.clone().unwrap_or_else(install::default_dir);
        let existing = install::existing_version(&dir);
        let fg_here = fg_present(&dir);
        let game = install::detect_game(&dir);
        let title = wide(&format!("{} {} Setup", APP_NAME, cfg.payload.meta.version));
        let hwnd = match CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR(title.as_ptr()), style, sx.max(0), sy.max(0), ww, wh, None, None, hinst, None) {
            Ok(h) => h,
            Err(_) => return 1,
        };
        let on: u32 = 1;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        let cap = cr(RAISED);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &cap as *const _ as _, 4);
        let tc = cr(TEXT2);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &tc as *const _ as _, 4);
        let round: u32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);

        let mk_edit = |id: i32, text: &str| {
            let t = wide(text);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR(t.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                10,
                10,
                Some(hwnd),
                Some(HMENU(id as isize as *mut _)),
                hinst,
                None,
            )
            .unwrap_or_default()
        };
        let edit_dir = mk_edit(ID_DIR, &dir.to_string_lossy());
        let edit_game = mk_edit(ID_GAME, &game.as_ref().map(|g| g.to_string_lossy().to_string()).unwrap_or_default());

        let real_scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let update_mode = cfg.update_mode;
        let app = App {
            fg_on: plan.default_on,
            plan,
            cfg: Config { dir: Some(dir), ..cfg },
            page: Page::Welcome,
            desktop: existing.is_none(),
            launch: true,
            existing,
            fg_present: fg_here,
            game,
            hits: Vec::new(),
            hover: None,
            shared: Arc::new(Mutex::new(Shared::default())),
            summary: None,
            error: String::new(),
            scale: real_scale,
            fonts: Fonts::new(real_scale),
            edit_dir,
            edit_game,
        };
        let _ = app.title_line();
        app.layout_edits();
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if update_mode {
            start_install(hwnd);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let ok = APP.with(|a| a.borrow().as_ref().is_some_and(|a| a.summary.is_some()));
        if ok { 0 } else { 1 }
    }
}
