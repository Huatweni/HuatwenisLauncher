use larp_ui::hits::Part;
use larp_ui::primitives::{Rect, SLOT_CORNER, SLOT_MIDDLE, SLOT_TOP, Shape};
use larp_ui::theme::{Rgba, TypeToken, ty, vd};
use larp_ui::views::Painter;

use crate::achievements::{
    AchievementFilter, AchievementNotice, AchievementRowView, AchievementTier,
    AchievementToastPosition, AchievementToastsMode, AchievementsSnapshot,
};
use crate::bundle;
use crate::conflict::ConflictSet;
use crate::extra::Extras;
use crate::host::{DisplayInfo, ScreenshotNotice, ToastKind};
use crate::input::Device;
use crate::line::Line;
use crate::prewarm::{self, PrewarmLook, PrewarmView};
use crate::restart::PendingSet;
use crate::settings::{Control, HEAD_H, ROW_H, RowRef, Rows, SETTING_COUNT, SettingId, Settings, Tab, When, row_disabled_reason};
use crate::shell::{UndoRecord, ViewMode, node, row_code};
use crate::telemetry::{FgHealth, PerfStats, PerfStatus, SPARK_FRAMES, VRAM_PARTS, base_and_output_fps};

pub const ACH_ROW_H: f32 = 64.0;
pub const HUD_MARGIN: f32 = 28.0;
pub const HUD_COMPACT_H: f32 = 48.0;
pub const HUD_EXPANDED_W: f32 = 340.0;
/// The detailed HUD at its tallest (every VRAM line); fewer lines make it shorter.
pub const HUD_EXPANDED_H: f32 = 324.0 + 16.0 * VRAM_PARTS as f32;
pub const SPARK_MS_RANGE: f32 = 25.0;
pub const VRAM_AMBER: f32 = 0.85;
pub const VRAM_CORAL: f32 = 0.93;
/// The HUD glass: the v0.6.3 look, tinted deep enough that white text keeps
/// 4.5:1 over a 1000-nit HDR sky.
pub const HUD_GLASS: Rgba = Rgba::hex(0x07141A).with_alpha(252);
/// The one line about where the native renderer comes from.
pub const NATIVE_CREDIT: &str = "Native renderer based on Tequila by recompdev";
const PAD_CHORD: &str = " / Start+Select";
const PAD: f32 = 28.0;
const FOOTER_H: f32 = 60.0;
const GAP: f32 = 12.0;
const WHITE: Rgba = Rgba::hex(0xFFFFFF);
const VISIBLE: f32 = 0.002;
const BUTTON_H: f32 = 34.0;
const BUTTON_W: f32 = 118.0;
pub const FULL_MENU_LABEL: &str = "Full Menu";
pub const EXIT_GAME_LABEL: &str = "Exit Game";
/// The first footer button of the native game.
pub const KEYS_LABEL: &str = "Key Bindings";
const FOOTER_TYPE: TypeToken = TypeToken {
    size: 15.0,
    line: 20.0,
    semibold: true,
};
const PILL_PLATE: f32 = 0.9;
const PILL_TINT: f32 = 0.063;
/// The window at its largest, and the least room left around it.
pub const WIN_W: f32 = 1180.0;
pub const WIN_H: f32 = 860.0;
pub const WIN_MARGIN: f32 = 28.0;
const HEADER_H: f32 = 96.0;
const TABS_H: f32 = 44.0;
/// From the window's top to what its tab shows.
const BODY_TOP: f32 = HEADER_H + TABS_H + 16.0;
const COLUMN_GAP: f32 = 22.0;
const SCROLL_W: f32 = 6.0;
pub const OBSIDIAN: Rgba = vd::SURFACE_VOID.with_alpha(224);

/// The window, in the middle of a screen of this size.
pub fn window(fw: f32, fh: f32) -> Rect {
    let w = WIN_W.min(fw - 2.0 * WIN_MARGIN).max(0.0);
    let h = WIN_H.min(fh - 2.0 * WIN_MARGIN).max(0.0);
    Rect::new(((fw - w) * 0.5).round(), ((fh - h) * 0.5).round(), w, h)
}

fn side_w(win: Rect) -> f32 {
    (win.w * 0.31).clamp(260.0, 360.0)
}

fn list_rect(win: Rect) -> Rect {
    let y = win.y + BODY_TOP;
    let w = win.w - 2.0 * PAD - side_w(win) - COLUMN_GAP;
    Rect::new(win.x + PAD, y, w, (win.bottom() - FOOTER_H - 14.0 - y).max(ROW_H))
}

/// How much of the list shows on a screen this high.
pub fn list_view_h(fh: f32) -> f32 {
    list_rect(window(1920.0, fh)).h
}

/// The scrollbar's thumb in a track of height `track` while `shown` of the list is in view.
pub fn thumb_h(track: f32, shown: f32) -> f32 {
    track * shown.clamp(0.08, 1.0)
}

pub fn delta_label(delta: f32) -> Option<(Line<16>, Rgba)> {
    let n = delta.round();
    if n >= 1.0 {
        Some((Line::format(format_args!("+{n:.0} FPS")), vd::STATUS_SUCCESS))
    } else if n <= -1.0 {
        Some((Line::format(format_args!("-{:.0} FPS", -n)), vd::ACCENT_CORAL))
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Strong,
    Muted,
    Faint,
}

impl Tone {
    fn color(self) -> Rgba {
        match self {
            Tone::Strong => vd::TEXT_PRIMARY,
            Tone::Muted => vd::TEXT_SECONDARY,
            Tone::Faint => vd::TEXT_TERTIARY,
        }
    }
}

pub fn hint_segments(settings: &Settings) -> [(&'static str, Tone); 6] {
    use crate::keys;
    [
        ("Graphics: ", Tone::Muted),
        (keys::name(keys::menu()), Tone::Strong),
        (if settings.is_on(SettingId::PadChord) { PAD_CHORD } else { "" }, Tone::Strong),
        ("  ·  ", Tone::Faint),
        ("Perf HUD: ", Tone::Muted),
        (keys::name(keys::counter()), Tone::Strong),
    ]
}

pub fn hint_text(settings: &Settings) -> Line<64> {
    let mut l = Line::new();
    for (s, _) in hint_segments(settings) {
        let _ = core::fmt::Write::write_str(&mut l, s);
    }
    l
}

pub fn restart_banner_lines(n: u32) -> (Line<64>, &'static str) {
    let head = if n == 1 {
        Line::format(format_args!("1 setting needs a game restart to apply"))
    } else {
        Line::format(format_args!("{n} settings need a game restart to apply"))
    };
    (head, "Keep playing or Restart later")
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub t: f64,
    pub reduce_motion: bool,
    pub settings: Settings,
    pub effective: [When; SETTING_COUNT],
    pub locked: u64,
    pub lock_reasons: [Option<crate::host::LockReason>; crate::settings::SETTING_COUNT],
    pub clamped: u64,
    pub display: DisplayInfo,
    pub sheet: f32,
    pub sheet_open: bool,
    pub native_pause: bool,
    pub exit_confirm: bool,
    pub tab: Tab,
    pub tab_pos: f32,
    pub mode: ViewMode,
    pub mode_pos: f32,
    pub rows: Rows,
    pub scroll: f32,
    /// The mouse holds a slider or the scrollbar.
    pub held: bool,
    pub hover: Option<usize>,
    pub focus_visible: bool,
    pub fps_delta: Option<f32>,
    pub focus: usize,
    pub focus_y: f32,
    pub flash: [f32; SETTING_COUNT],
    pub conflicts: ConflictSet,
    pub pending: PendingSet,
    pub banner: bool,
    pub hud_vis: f32,
    pub hud_morph: f32,
    pub stats: PerfStats,
    pub spark: [f32; SPARK_FRAMES],
    pub spark_n: usize,
    pub status: PerfStatus,
    pub hint: f32,
    pub notice: f32,
    pub notice_kind: ToastKind,
    pub undo_live: bool,
    pub fixed: UndoRecord,
    pub device: Device,
    pub prewarm: Option<PrewarmView>,
    pub achievements_enabled: bool,
    pub ach_filter: AchievementFilter,
    pub ach_scroll_px: f32,
    pub ach_scroll_manual: bool,
    pub ach_toast: Option<AchievementNotice>,
    pub ach_toast_level: f32,
    pub footer_slot_base: usize,
}

impl View {
    fn motion(&self) -> f32 {
        if self.reduce_motion { 0.0 } else { 1.0 }
    }

    /// The row the card at the side explains: the one under the mouse, else the chosen one.
    pub(crate) fn explained(&self) -> Option<RowRef> {
        if !self.sheet_open || self.tab == Tab::Achievements {
            return None;
        }
        let at = self.hover.filter(|_| !self.held).unwrap_or(self.focus);
        self.rows.refs().get(at).copied()
    }
}

fn faded(c: Rgba, f: f32) -> Rgba {
    c.with_alpha((c.a as f32 * f.clamp(0.0, 1.0)).round() as u8)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn overlay(p: &mut Painter, v: &View) {
    overlay_with(p, v, None, &Extras::default());
}

pub fn overlay_with(
    p: &mut Painter,
    v: &View,
    achievements: Option<&AchievementsSnapshot>,
    extras: &Extras,
) {
    p.set_screen_origin();
    let fw = p.full_w();
    let boot = v.prewarm.filter(|w| w.look == PrewarmLook::Boot && w.level > VISIBLE);
    let banner = v.prewarm.filter(|w| w.look == PrewarmLook::Banner && w.level > VISIBLE);
    if v.sheet > VISIBLE || boot.is_some() {
        p.begin_slot(SLOT_MIDDLE);
        if let Some(w) = boot {
            prewarm::paint_boot(p, &w);
        }
        if v.sheet > VISIBLE {
            sheet(p, v, achievements, extras);
        }
    }
    if v.hud_vis > VISIBLE {
        p.begin_slot(SLOT_CORNER);
        hud(p, v);
    }
    let has_ach_toast = v.ach_toast.is_some() && v.ach_toast_level > VISIBLE;
    if v.hint > VISIBLE || v.notice > VISIBLE || has_ach_toast || banner.is_some() {
        p.begin_slot(SLOT_TOP);
        if let Some(w) = banner {
            prewarm::paint_banner(p, &w);
        }
        let lane = ToastLane {
            center: fw * 0.5,
            avoid: hud_footprint(p, v),
        };
        let other_top = v.hint > VISIBLE || v.notice > VISIBLE;
        if v.hint > VISIBLE {
            hint_toast(p, v, lane);
        }
        if v.notice > VISIBLE {
            notice_toast(p, v, lane);
        }
        if let Some(notice) = v.ach_toast.filter(|_| v.ach_toast_level > VISIBLE) {
            achievement_toast(p, v, notice, lane, 0.0, other_top);
        }
    }
    p.set_opacity(1.0);
}

fn sheen_line(p: &mut Painter, r: Rect, strength: f32) {
    let edge = faded(WHITE, 0.0);
    let mid = faded(WHITE, strength);
    p.gradient(Rect::new(r.x, r.y, r.w, 1.0), [edge, mid, edge], 90.0, 0.0);
}

fn sheet(p: &mut Painter, v: &View, achievements: Option<&AchievementsSnapshot>, extras: &Extras) {
    let (fw, fh) = (p.full_w(), p.full_h());
    let level = v.sheet.clamp(0.0, 1.0);
    let mut win = window(fw, fh);
    win.y += (1.0 - v.sheet.min(1.02)) * 28.0 * v.motion();

    p.set_opacity(1.0);
    p.hit(node::SCRIM, Part::Button, Rect::new(0.0, 0.0, fw, fh));
    p.set_opacity(if v.reduce_motion {
        level
    } else {
        (level * 2.5).min(1.0)
    });
    let radius = 12.0;
    // The glass pass dims its backdrop even for light themes. Tint the surface separately.
    p.glass(win, OBSIDIAN, [radius; 4], 0.08);
    p.rect(win, OBSIDIAN, radius);
    p.border(win, vd::BORDER_HAIRLINE, 1.0, radius, None);
    p.hit(node::SHEET, Part::Row, win);
    p.push_clip(win);
    // Between the rounded corners.
    p.gradient(Rect::new(win.x + radius, win.y, win.w - radius * 2.0, 2.0), vd::SUNSET_STOPS, 90.0, 0.0);

    let x = win.x + PAD;
    let right = win.right() - PAD;
    header(p, v, win.y, x, right);
    tabs(p, v, win.y + HEADER_H, x, right);

    let footer_top = win.bottom() - FOOTER_H;
    if v.tab == Tab::Achievements {
        achievements_tab(p, v, achievements, win, x + 12.0, right - 12.0, win.y + BODY_TOP, footer_top);
    } else {
        let list = list_rect(win);
        p.push_clip(Rect::new(win.x, list.y - 6.0, list.right() - win.x, list.h + 8.0));
        rows(p, v, extras, list);
        p.pop_clip();
        scrollbar(p, v, list);
        let side = Rect::new(right - side_w(win), list.y, side_w(win), list.h);
        inspector(p, v, extras, side);
    }

    p.rect(Rect::new(x, footer_top, right - x, 1.0), vd::BORDER_HAIRLINE, 0.0);
    let cy = footer_top + FOOTER_H * 0.5;
    let step = BUTTON_W + 10.0;
    let y = cy - BUTTON_H * 0.5;
    let buttons = if extras.own { 2.0 } else { 3.0 };
    let first = Rect::new(right - step * buttons + 10.0, y, BUTTON_W, BUTTON_H);
    let last = Rect::new(right - BUTTON_W, y, BUTTON_W, BUTTON_H);
    if extras.own {
        footer_button(p, v, first, v.footer_slot_base, KEYS_LABEL, node::FULL_MENU);
        footer_button(p, v, last, v.footer_slot_base + 1, EXIT_GAME_LABEL, node::EXIT_GAME);
    } else {
        full_menu_button(p, v, first);
        bundle_button(p, v, Rect::new(right - step * 2.0 + 10.0, y, BUTTON_W, BUTTON_H));
        exit_game_button(p, v, last);
    }
    let hints = Rect::new(x, footer_top, right - step * buttons - x, FOOTER_H);
    p.push_clip(hints);
    if v.exit_confirm {
        p.text("Exit to the desktop? Press Exit Game again to confirm", x, cy + 5.0, FOOTER_TYPE, vd::TEXT_PRIMARY, false);
    } else {
        glyph_bar(p, v, x, cy, hints.right());
    }
    p.pop_clip();
    p.pop_clip();
}

fn full_menu_button(p: &mut Painter, v: &View, r: Rect) {
    footer_button(p, v, r, v.footer_slot_base, FULL_MENU_LABEL, node::FULL_MENU);
}

fn bundle_button(p: &mut Painter, v: &View, r: Rect) {
    footer_button(p, v, r, v.footer_slot_base + 1, "Bug Bundle", node::BUG_BUNDLE);
}

fn exit_game_button(p: &mut Painter, v: &View, r: Rect) {
    footer_button(p, v, r, v.footer_slot_base + 2, EXIT_GAME_LABEL, node::EXIT_GAME);
}

fn footer_button(p: &mut Painter, v: &View, r: Rect, slot: usize, label: &str, node: u32) {
    let focused = v.sheet_open && v.focus_visible && v.focus == slot;
    let lean = r.h * 0.24;
    let fill = if focused { vd::TEXT_PRIMARY } else { vd::SURFACE_RAISED };
    p.slant(r, lean, fill);
    p.slant_frame(r, lean, 1.0, vd::BORDER_HAIRLINE);
    for row in (2..r.h as usize).step_by(4) {
        let y = row as f32;
        let x = r.x + lean * (1.0 - y / r.h);
        p.rect(Rect::new(x, r.y + y, r.w - lean - 1.0, 1.0), faded(vd::TEXT_SECONDARY, 0.08), 0.0);
    }
    let ink = if focused { vd::SURFACE_VOID } else { vd::TEXT_PRIMARY };
    p.text_center(label, r.x + r.w * 0.5, r.y + r.h * 0.5 + 5.0, FOOTER_TYPE, ink);
    p.hit(node, Part::Button, r);
}

fn header(p: &mut Painter, v: &View, top: f32, x: f32, right: f32) {
    p.text("HUATWENI'S LAUNCHER", x, top + 32.0, ty::OVERLINE, vd::ACCENT_CYAN, false);
    p.text(v.tab.label(), x, top + 62.0, ty::TITLE_L, vd::TEXT_PRIMARY, false);
    let y = top + 18.0;
    let close = Rect::new(right - 38.0, y, 38.0, 38.0);
    p.rect(close, faded(vd::SURFACE_BASE, 0.85), vd::RADIUS_M);
    p.border(close, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_M, None);
    let (cx, cy, s) = (close.x + 19.0, close.y + 19.0, 6.5);
    p.segment([cx - s, cy - s], [cx + s, cy + s], 2.0, vd::TEXT_PRIMARY);
    p.segment([cx - s, cy + s], [cx + s, cy - s], 2.0, vd::TEXT_PRIMARY);
    p.hit(node::CLOSE, Part::Button, close);

    let labels = ["Simple", "Advanced"];
    let seg_w = 104.0;
    let seg = Rect::new(close.x - 14.0 - seg_w * 2.0, y, seg_w * 2.0, 38.0);
    p.rect(seg, faded(vd::SURFACE_BASE, 0.85), vd::RADIUS_PILL);
    p.border(seg, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_PILL, None);
    let knob = Rect::new(
        seg.x + 3.0 + seg_w * v.mode_pos.clamp(0.0, 1.0),
        seg.y + 3.0,
        seg_w - 6.0,
        seg.h - 6.0,
    );
    p.rect(knob, vd::SURFACE_HOVER, vd::RADIUS_PILL);
    p.border(knob, vd::BORDER_STRONG, 1.0, vd::RADIUS_PILL, None);
    for (i, label) in labels.iter().enumerate() {
        let active = (i == 1) == (v.mode == ViewMode::Advanced);
        let color = if active { vd::TEXT_PRIMARY } else { vd::TEXT_SECONDARY };
        let cx = seg.x + seg_w * (i as f32 + 0.5);
        p.text_center(label, cx, seg.y + 25.0, ty::CAPTION, color);
        let id = if i == 0 { node::MODE_SIMPLE } else { node::MODE_ADVANCED };
        p.hit(id, Part::Button, Rect::new(seg.x + seg_w * i as f32, seg.y, seg_w, seg.h));
    }

    let base = top + 82.0;
    let rate_left = rate_badge(p, v, right, base);
    let about_w = p.text(v.tab.about(), x, base, ty::CAPTION, vd::TEXT_SECONDARY, false);
    let room = rate_left - 18.0 - (x + about_w + 18.0);
    for long in [true, false] {
        let line = display_line(&v.display, long);
        let w = p.measure(line.as_str(), ty::CAPTION, true);
        if w <= room {
            p.text(line.as_str(), rate_left - 18.0 - w, base, ty::CAPTION, vd::TEXT_TERTIARY, true);
            break;
        }
    }
}

fn display_line(d: &DisplayInfo, long: bool) -> Line<96> {
    let sync = if d.vrr { "VRR" } else { "Fixed" };
    match (long, d.hdr) {
        (false, _) => Line::format(format_args!(
            "{} × {} · {} Hz",
            d.width, d.height, d.refresh_hz
        )),
        (true, true) => Line::format(format_args!(
            "{} × {} · {} Hz {} · HDR {} nits",
            d.width, d.height, d.refresh_hz, sync, d.peak_nits
        )),
        (true, false) => Line::format(format_args!(
            "{} × {} · {} Hz {} · SDR",
            d.width, d.height, d.refresh_hz, sync
        )),
    }
}

fn rate_badge(p: &mut Painter, v: &View, right: f32, baseline: f32) -> f32 {
    let mut edge = right;
    if let Some((label, color)) = v.fps_delta.and_then(delta_label) {
        let w = p.measure(label.as_str(), ty::CAPTION, true) + 20.0;
        let pill = Rect::new(right - w, baseline - 17.0, w, 24.0);
        p.rect(pill, faded(vd::SURFACE_VOID, PILL_PLATE), vd::RADIUS_PILL);
        p.rect(pill, faded(color, PILL_TINT), vd::RADIUS_PILL);
        p.text(label.as_str(), pill.x + 10.0, baseline, ty::CAPTION, color, true);
        edge = pill.x - 8.0;
    }
    p.text_right(
        rate_line(&v.stats).as_str(),
        edge,
        baseline,
        ty::CAPTION,
        vd::TEXT_PRIMARY,
        true,
    )
}

fn tabs(p: &mut Painter, v: &View, y: f32, x: f32, right: f32) {
    let h = TABS_H;
    let inner = right - x;
    let mut shown = [Tab::Quick; Tab::ALL.len()];
    let mut count = 0;
    for tab in Tab::ALL {
        if (tab == Tab::Quick && v.native_pause) || (tab == Tab::Achievements && !v.achievements_enabled) {
            continue;
        }
        shown[count] = tab;
        count += 1;
    }
    let tabs = &shown[..count];
    let mut widths = [0.0f32; Tab::ALL.len()];
    for (i, tab) in tabs.iter().enumerate() {
        widths[i] = p.measure(tab.label(), ty::CAPTION, false) + 12.0;
    }
    let total = widths.iter().sum::<f32>();
    let extra = ((inner - total) / count as f32).max(0.0);
    let scale = (inner / total).min(1.0);
    let mut xs = [0.0f32; Tab::ALL.len() + 1];
    xs[0] = x;
    for i in 0..count {
        widths[i] = widths[i] * scale + extra;
        xs[i + 1] = xs[i] + widths[i];
    }
    let bar = Rect::new(x, y, inner, h);
    p.rect(bar, faded(vd::SURFACE_BASE, 0.85), vd::RADIUS_PILL);
    let last = count - 1;
    // The place among the tabs shown, between two while the marker slides.
    let place = |at: f32| shown[..count].iter().filter(|t| (t.index() as f32) < at).count() as f32;
    let (low, frac) = (v.tab_pos.max(0.0).floor(), v.tab_pos.max(0.0).fract());
    let pos = lerp(place(low), place(low + 1.0), frac).clamp(0.0, last as f32);
    let (i0, frac) = (pos.floor() as usize, pos.fract());
    let i1 = (i0 + 1).min(last);
    let ix = lerp(xs[i0], xs[i1], frac);
    let iw = lerp(widths[i0], widths[i1], frac);
    p.rect(
        Rect::new(ix + 3.0, y + 3.0, iw - 6.0, h - 6.0),
        vd::SURFACE_HOVER,
        vd::RADIUS_PILL,
    );
    p.gradient(
        Rect::new(ix + iw * 0.5 - 16.0, y + h - 7.0, 32.0, 3.0),
        vd::SUNSET_STOPS,
        90.0,
        1.5,
    );
    for (i, tab) in tabs.iter().enumerate() {
        let color = if *tab == v.tab {
            vd::TEXT_PRIMARY
        } else {
            vd::TEXT_SECONDARY
        };
        let slot = Rect::new(xs[i], y, widths[i], h);
        p.push_clip(slot);
        p.text_center(
            tab.label(),
            xs[i] + widths[i] * 0.5,
            y + 28.0,
            ty::CAPTION,
            color,
        );
        p.pop_clip();
        p.hit(node::TAB_BASE + tab.index() as u32, Part::Tab, slot);
    }
}


fn when_color(w: When) -> Rgba {
    match w {
        When::Now => vd::STATUS_SUCCESS,
        When::Reset => vd::STATUS_INFO,
        When::Start => vd::STATUS_WARNING,
    }
}

fn octagon(p: &mut Painter, x: f32, cy: f32, size: f32) {
    p.shape(
        Rect::new(x, cy - size * 0.5, size, size),
        Shape::Octagon,
        vd::STATUS_DANGER,
    );
    let bar = (size * 0.11).max(2.0);
    p.rect(
        Rect::new(x + (size - bar) * 0.5, cy - size * 0.28, bar, size * 0.36),
        vd::TEXT_PRIMARY,
        1.0,
    );
    p.rect(
        Rect::new(x + (size - bar) * 0.5, cy + size * 0.16, bar, bar),
        vd::TEXT_PRIMARY,
        1.0,
    );
}

fn focus_frame(p: &mut Painter, r: Rect) {
    p.rect(r, vd::FOCUS_FILL, vd::RADIUS_M);
    p.border(
        r,
        vd::FOCUS_RING,
        2.0,
        vd::RADIUS_M,
        Some((vd::FOCUS_GLOW, 12.0)),
    );
}

/// How a row looks right now, a catalog setting or one of the host's.
struct Shown<'a> {
    label: &'a str,
    value: &'a str,
    control: Control,
    at: u16,
    last: u16,
    default: u16,
    badge: &'static str,
    tone: Rgba,
    editable: bool,
}

fn shown<'a>(v: &'a View, extras: &'a Extras, row: RowRef) -> Option<Shown<'a>> {
    match row {
        RowRef::Setting(id) => {
            let spec = id.spec();
            let bit = 1u64 << id.index();
            let when = v.effective[id.index()];
            let reason = row_disabled_reason(&v.settings, id);
            let (tone, badge) = if v.locked & bit != 0 {
                (vd::TEXT_TERTIARY, v.lock_reasons[id.index()].unwrap_or(crate::host::LockReason::Launch).label())
            } else if let Some(reason) = reason {
                (vd::TEXT_TERTIARY, reason)
            } else if v.clamped & bit != 0 {
                (vd::STATUS_WARNING, "(clamped)")
            } else if when == When::Start {
                if v.pending.contains(id) {
                    (vd::STATUS_WARNING, "Restart required")
                } else {
                    (vd::TEXT_SECONDARY, "Restart")
                }
            } else if id == SettingId::FrameGen && v.status.fg_name == "DLSS" {
                (when_color(when), "Live · DLSS")
            } else if id == SettingId::FrameGen && v.status.fg_name == "NGX" {
                (when_color(when), "Live · NGX")
            } else {
                (when_color(when), when.badge())
            };
            Some(Shown {
                label: spec.label,
                value: v.settings.label(id),
                control: spec.control,
                at: u16::from(v.settings.get(id)),
                last: spec.options.len() as u16 - 1,
                default: u16::from(spec.default),
                badge,
                tone,
                editable: v.locked & bit == 0 && reason.is_none(),
            })
        }
        RowRef::Extra(i) => {
            let r = extras.get(i)?;
            let (tone, badge) = if let Some(lock) = r.locked {
                (vd::TEXT_TERTIARY, lock.label())
            } else if r.pending {
                (vd::STATUS_WARNING, "Restart required")
            } else if r.when == When::Start {
                (vd::TEXT_SECONDARY, "Restart")
            } else {
                (when_color(r.when), r.when.badge())
            };
            Some(Shown {
                label: &r.label,
                value: r.text(),
                control: r.control,
                at: r.value,
                last: r.last(),
                default: r.default,
                badge,
                tone,
                editable: r.locked.is_none(),
            })
        }
    }
}

fn rows(p: &mut Painter, v: &View, extras: &Extras, list: Rect) {
    let n = v.rows.len();
    let (x, right) = (list.x + 14.0, list.right() - SCROLL_W - 24.0);
    let row_w = right + 14.0 - list.x;
    let ring = v.sheet_open && v.focus_visible && v.focus < n;
    if ring {
        let fy = list.y + v.focus_y.clamp(0.0, v.rows.top(n - 1)) - v.scroll;
        focus_frame(p, Rect::new(list.x, fy, row_w, ROW_H - 6.0));
    }
    for (i, &row_ref) in v.rows.refs().iter().enumerate() {
        let y = list.y + v.rows.top(i) - v.scroll;
        if y > list.bottom() + HEAD_H {
            break;
        }
        if y + ROW_H < list.y - 8.0 {
            continue;
        }
        let Some(s) = shown(v, extras, row_ref) else {
            continue;
        };
        if let Some(title) = v.rows.head(i) {
            let w = p.text(title, x, y - 12.0, ty::OVERLINE, vd::ACCENT_CYAN, false);
            p.rect(Rect::new(x + w + 12.0, y - 17.0, (right - x - w - 12.0).max(0.0), 1.0), vd::BORDER_HAIRLINE, 0.0);
        }
        let row = Rect::new(list.x, y, row_w, ROW_H - 6.0);
        let focused = ring && i == v.focus;
        // The mouse's own mark of the chosen row, whose card stands beside the list.
        let chosen = v.sheet_open && !v.focus_visible && i == v.focus;
        let hovered = v.sheet_open && v.hover == Some(i);
        if hovered && !focused {
            p.rect(row, vd::SURFACE_HOVER, vd::RADIUS_M);
        } else if chosen {
            p.rect(row, faded(vd::SURFACE_HOVER, 0.55), vd::RADIUS_M);
        }
        if chosen {
            p.rect(Rect::new(row.x, row.y + 10.0, 3.0, row.h - 20.0), vd::ACCENT_CYAN, 1.5);
        }
        let flash = match row_ref {
            RowRef::Setting(id) => v.flash[id.index()],
            RowRef::Extra(_) => 0.0,
        };
        if flash > 0.01 {
            p.border(
                row,
                faded(vd::ACCENT_CYAN, 0.95 * flash),
                2.0,
                vd::RADIUS_M,
                Some((faded(vd::ACCENT_CYAN, 0.3 * flash), 10.0)),
            );
        }
        let label_w = p.text(s.label, x, y + 24.0, ty::LABEL, vd::TEXT_PRIMARY, false);
        if matches!(row_ref, RowRef::Setting(id) if v.conflicts.involves(id)) {
            octagon(p, x + label_w + 10.0, y + 18.0, 18.0);
        }
        p.rect(Rect::new(x + 1.0, y + 35.0, 6.0, 6.0), s.tone, vd::RADIUS_PILL);
        p.text(s.badge, x + 13.0, y + 42.0, ty::OVERLINE, s.tone, false);

        let cy = y + row.h * 0.5;
        let value_color = if focused || hovered || chosen { vd::TEXT_PRIMARY } else { vd::TEXT_SECONDARY };
        let node = node::ROW_BASE + row_code(row_ref);
        p.hit(node, Part::Label, row);
        match s.control {
            _ if !s.editable => {
                p.text_right(s.value, right, cy + 6.0, ty::LABEL, vd::TEXT_TERTIARY, false);
            }
            Control::Toggle => {
                let track = toggle(p, right, cy, s.at != 0);
                p.hit(node, Part::Toggle, arrow_target(track, row));
            }
            Control::Choice => {
                let (left, right_arrow) = stepper(p, right, cy, s.value, value_color);
                p.hit(node, Part::StepLeft, arrow_target(left, row));
                p.hit(node, Part::StepRight, arrow_target(right_arrow, row));
            }
            Control::Press => {
                let key = pressable(p, right, cy, s.value, value_color);
                p.hit(node, Part::Toggle, arrow_target(key, row));
            }
            Control::Slider => {
                let (track, knob_x) = slider(p, right, cy, &s, value_color);
                p.hit_slider(node, track, knob_x);
            }
        }
    }
}

fn scrollbar(p: &mut Painter, v: &View, list: Rect) {
    let content = v.rows.height();
    let max = content - list.h;
    if max <= 1.0 {
        return;
    }
    let track = Rect::new(list.right() - SCROLL_W - 2.0, list.y, SCROLL_W, list.h);
    let h = thumb_h(track.h, list.h / content);
    let y = track.y + (track.h - h) * (v.scroll / max).clamp(0.0, 1.0);
    p.rect(track, faded(vd::BORDER_HAIRLINE, 0.5), SCROLL_W * 0.5);
    p.rect(Rect::new(track.x, y, track.w, h), if v.held { vd::ACCENT_CYAN } else { vd::BORDER_CONTROL }, SCROLL_W * 0.5);
    p.hit(node::SCROLLBAR, Part::SliderTrack, Rect::new(track.x - 7.0, track.y, track.w + 14.0, track.h));
}

/// The card beside the list: what the row does, what it can be, and what needs attention.
fn inspector(p: &mut Painter, v: &View, extras: &Extras, r: Rect) {
    let mut bottom = r.bottom();
    if v.banner {
        let h = 112.0;
        restart_banner(p, v, Rect::new(r.x, bottom - h, r.w, h));
        bottom -= h + GAP;
    }
    if !v.conflicts.is_empty() {
        let h = 148.0;
        conflict_card(p, v, Rect::new(r.x, bottom - h, r.w, h));
        bottom -= h + GAP;
    }
    let card = Rect::new(r.x, r.y, r.w, (bottom - r.y).max(0.0));
    p.rect(card, faded(vd::SURFACE_BASE, 0.85), vd::RADIUS_M);
    p.border(card, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_M, None);
    let Some((row, s)) = v.explained().and_then(|row| Some((row, shown(v, extras, row)?))) else {
        return;
    };
    p.push_clip(card);
    let x = card.x + 18.0;
    let w = card.w - 36.0;
    let mut y = p.wrap(s.label, x, card.y + 36.0, w, ty::TITLE_M, vd::TEXT_PRIMARY);
    y += 26.0;
    p.rect(Rect::new(x + 1.0, y - 7.0, 6.0, 6.0), s.tone, vd::RADIUS_PILL);
    p.text(s.badge, x + 13.0, y, ty::OVERLINE, s.tone, false);
    y += 28.0;
    match row {
        RowRef::Setting(id) => {
            for line in id.spec().blurb {
                y = p.wrap(line, x, y, w, ty::CAPTION, vd::TEXT_SECONDARY) + ty::CAPTION.line;
            }
        }
        RowRef::Extra(i) => {
            if let Some(extra) = extras.get(i) {
                y = p.wrap(&extra.help, x, y, w, ty::CAPTION, vd::TEXT_SECONDARY) + ty::CAPTION.line;
            }
        }
    }
    let option = |i: u16| match row {
        RowRef::Setting(id) => id.spec().options.get(usize::from(i)).copied().unwrap_or(""),
        RowRef::Extra(e) => extras.get(e).and_then(|r| r.options.get(usize::from(i))).map_or("", String::as_str),
    };
    if extras.own && v.tab == Tab::Expert {
        y = p.wrap(NATIVE_CREDIT, x, y + 8.0, w, ty::CAPTION, vd::TEXT_TERTIARY) + ty::CAPTION.line;
    }
    let known = !matches!(row, RowRef::Setting(id) if !v.settings.is_known(id));
    let reset_y = card.bottom() - 52.0;
    if s.editable && !matches!(s.control, Control::Slider | Control::Press) && u32::from(s.last) < node::CHIPS {
        y += 8.0;
        let (mut cx, h) = (x, 32.0);
        for i in 0..=s.last {
            let label = option(i);
            let cw = (p.measure(label, ty::CAPTION, false) + 24.0).min(w);
            if cx > x && cx + cw > x + w {
                cx = x;
                y += h + 8.0;
            }
            if y + h > reset_y - 8.0 {
                break;
            }
            let chip = Rect::new(cx, y, cw, h);
            let on = known && i == s.at;
            p.rect(chip, if on { vd::TEXT_PRIMARY } else { vd::SURFACE_RAISED }, vd::RADIUS_PILL);
            if !on {
                p.border(chip, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_PILL, None);
            }
            let ink = if on { vd::SURFACE_VOID } else { vd::TEXT_PRIMARY };
            p.push_clip(chip);
            p.text_center(label, cx + cw * 0.5, y + 21.0, ty::CAPTION, ink);
            p.pop_clip();
            p.hit(node::CHIP_BASE + row_code(row) * node::CHIPS + u32::from(i), Part::Chip, chip);
            cx += cw + 8.0;
        }
    }
    p.rect(Rect::new(x, reset_y, w, 1.0), vd::BORDER_HAIRLINE, 0.0);
    let base = reset_y + 31.0;
    if s.control == Control::Press && s.default == s.at {
        p.pop_clip();
        return;
    }
    if s.editable && (!known || s.at != s.default) {
        let label = "Back to default";
        let lw = p.text(label, x, base, ty::CAPTION, vd::ACCENT_CYAN, false);
        p.hit(node::RESET_BASE + row_code(row), Part::Button, Rect::new(x - 8.0, reset_y + 6.0, lw + 16.0, 38.0));
        p.push_clip(Rect::new(x + lw + 12.0, reset_y, w - lw - 12.0, 50.0));
        p.text_right(option(s.default), x + w, base, ty::CAPTION, vd::TEXT_SECONDARY, false);
        p.pop_clip();
    } else {
        p.text("Default value", x, base, ty::CAPTION, vd::TEXT_TERTIARY, false);
    }
    p.pop_clip();
}

const ARROW_PAD: f32 = 6.0;

fn arrow_target(painted: Rect, row: Rect) -> Rect {
    Rect::new(
        painted.x - ARROW_PAD,
        row.y,
        painted.w + 2.0 * ARROW_PAD,
        row.h,
    )
}

fn toggle(p: &mut Painter, right: f32, cy: f32, on: bool) -> Rect {
    let track = Rect::new(right - 46.0, cy - 12.0, 46.0, 24.0);
    p.rect(track, if on { vd::TEXT_PRIMARY } else { vd::SURFACE_HOVER }, 12.0);
    if !on {
        p.border(track, vd::BORDER_HAIRLINE, 1.0, 12.0, None);
    }
    let kx = track.x + if on { 25.0 } else { 3.0 };
    let knob = if on { vd::SURFACE_VOID } else { vd::TEXT_SECONDARY };
    p.rect(Rect::new(kx, cy - 9.0, 18.0, 18.0), knob, 9.0);
    track
}

fn stepper(p: &mut Painter, right: f32, cy: f32, value: &str, color: Rgba) -> (Rect, Rect) {
    let right_arrow = Rect::new(right - 9.0, cy - 7.0, 9.0, 14.0);
    p.shape(right_arrow, Shape::TriangleRight, vd::TEXT_SECONDARY);
    let x = p.text_right(value, right - 22.0, cy + 6.0, ty::LABEL, color, false);
    let left_arrow = Rect::new(x - 22.0, cy - 7.0, 9.0, 14.0);
    p.shape(left_arrow, Shape::TriangleLeft, vd::TEXT_SECONDARY);
    (left_arrow, right_arrow)
}

/// What a row that is only pressed shows, as the cap of a key.
fn pressable(p: &mut Painter, right: f32, cy: f32, value: &str, color: Rgba) -> Rect {
    let w = p.measure(value, ty::LABEL, false).max(20.0) + 28.0;
    let cap = Rect::new(right - w, cy - 16.0, w, 32.0);
    p.rect(cap, vd::SURFACE_RAISED, vd::RADIUS_M);
    p.border(cap, vd::BORDER_CONTROL, 1.0, vd::RADIUS_M, None);
    p.text_center(value, cap.x + w * 0.5, cy + 6.0, ty::LABEL, color);
    cap
}

fn slider(p: &mut Painter, right: f32, cy: f32, s: &Shown, color: Rgba) -> (Rect, f32) {
    let tw = p.measure(s.value, ty::LABEL, true);
    let value_x = right - tw.max(84.0);
    p.text(s.value, value_x, cy + 6.0, ty::LABEL, color, true);
    let w = 200.0;
    let x = value_x - 18.0 - w;
    let steps = f32::from(s.last.max(1));
    let f = f32::from(s.at) / steps;
    let d = f32::from(s.default) / steps;
    let track = Rect::new(x, cy - 3.0, w, 6.0);
    p.rect(track, vd::BORDER_CONTROL, vd::RADIUS_PILL);
    p.rect(Rect::new(x, cy - 3.0, w * f, 6.0), vd::ACCENT_CYAN, vd::RADIUS_PILL);
    p.rect(Rect::new(x + w * d - 1.0, cy - 9.0, 2.0, 18.0), vd::TEXT_TERTIARY, 1.0);
    let kx = x + w * f;
    p.rect(Rect::new(kx - 9.0, cy - 9.0, 18.0, 18.0), vd::TEXT_PRIMARY, vd::RADIUS_PILL);
    (track, kx)
}

fn conflict_card(p: &mut Painter, v: &View, r: Rect) {
    let Some(c) = v.conflicts.first() else {
        return;
    };
    p.rect(r, faded(vd::SURFACE_VOID, 0.55), vd::RADIUS_M);
    p.rect(r, faded(vd::STATUS_DANGER, 0.10), vd::RADIUS_M);
    p.border(r, faded(vd::STATUS_DANGER, 0.55), 1.0, vd::RADIUS_M, None);
    octagon(p, r.x + 18.0, r.y + 30.0, 24.0);
    let more = v.conflicts.count().saturating_sub(1);
    let title: Line<80> = if more > 0 {
        Line::format(format_args!("{} · +{more} more", c.title()))
    } else {
        Line::format(format_args!("{}", c.title()))
    };
    let y = p.wrap(title.as_str(), r.x + 54.0, r.y + 36.0, r.w - 70.0, ty::LABEL, vd::STATUS_DANGER_TEXT);
    p.wrap(c.why(), r.x + 18.0, y + 26.0, r.w - 36.0, ty::CAPTION, vd::TEXT_SECONDARY);

    let label = "Auto-Fix";
    let lw = p.measure(label, ty::LABEL, false);
    let pill = Rect::new(r.right() - 16.0 - lw - 32.0, r.bottom() - 48.0, lw + 32.0, 36.0);
    p.border(
        pill,
        faded(vd::ACCENT_CYAN, 0.0),
        1.0,
        vd::RADIUS_PILL,
        Some((faded(vd::ACCENT_CYAN, 0.45), 10.0)),
    );
    p.rect(pill, vd::ACCENT_CYAN, vd::RADIUS_PILL);
    p.text(
        label,
        pill.x + 16.0,
        pill.y + 24.0,
        ty::LABEL,
        vd::ON_ACCENT,
        false,
    );
    let gw = glyph_width(p, v.device, Cue::Fix);
    let gx = pill.x - 10.0 - gw;
    glyph(p, v.device, Cue::Fix, gx, pill.y + 18.0);
    p.hit(
        node::FIX,
        Part::Button,
        Rect::new(
            gx - 4.0,
            pill.y - 4.0,
            pill.right() - gx + 8.0,
            pill.h + 8.0,
        ),
    );
}

fn restart_banner(p: &mut Painter, v: &View, r: Rect) {
    p.rect(r, faded(vd::SURFACE_VOID, 0.62), vd::RADIUS_M);
    p.rect(r, faded(vd::STATUS_WARNING, 0.09), vd::RADIUS_M);
    p.border(r, faded(vd::STATUS_WARNING, 0.55), 1.0, vd::RADIUS_M, None);
    p.restart_icon(r.x + 30.0, r.y + 30.0, 11.0, vd::STATUS_WARNING);
    let (head, tail) = restart_banner_lines(v.pending.count());
    let x = r.x + 56.0;
    p.wrap(head.as_str(), x, r.y + 34.0, r.w - 70.0, ty::CAPTION, vd::TEXT_PRIMARY);
    let link = &tail[tail.len() - "Restart later".len()..];
    let (lx, ly) = (x, r.bottom() - 20.0);
    let kw = p.text(link, lx, ly, ty::CAPTION, vd::ACCENT_CYAN, false);
    p.rect(Rect::new(lx, ly + 4.0, kw, 1.5), vd::ACCENT_CYAN, 0.0);
    let link_r = Rect::new(lx - 8.0, ly - 18.0, kw + 16.0, 30.0);
    if v.sheet_open && v.focus == v.rows.len() {
        focus_frame(p, link_r);
    }
    p.hit(node::LATER, Part::Button, link_r);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Change,
    Back,
    Fix,
    Mode,
    Tabs,
}

const CUES: [Cue; 5] = [Cue::Change, Cue::Back, Cue::Fix, Cue::Mode, Cue::Tabs];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    A,
    B,
    X,
    Y,
    Cross,
    Circle,
    Square,
    Triangle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glyph {
    Face(Face),
    Caps(&'static str, Option<&'static str>),
}

fn glyph_for(device: Device, cue: Cue) -> Glyph {
    match (device, cue) {
        (Device::Xbox, Cue::Change) => Glyph::Face(Face::A),
        (Device::Xbox, Cue::Back) => Glyph::Face(Face::B),
        (Device::Xbox, Cue::Fix) => Glyph::Face(Face::X),
        (Device::Xbox, Cue::Mode) => Glyph::Face(Face::Y),
        (Device::Xbox, Cue::Tabs) => Glyph::Caps("LB", Some("RB")),
        (Device::PlayStation, Cue::Change) => Glyph::Face(Face::Cross),
        (Device::PlayStation, Cue::Back) => Glyph::Face(Face::Circle),
        (Device::PlayStation, Cue::Fix) => Glyph::Face(Face::Square),
        (Device::PlayStation, Cue::Mode) => Glyph::Face(Face::Triangle),
        (Device::PlayStation, Cue::Tabs) => Glyph::Caps("L1", Some("R1")),
        (Device::Keyboard, Cue::Change) => Glyph::Caps("Enter", None),
        (Device::Keyboard, Cue::Back) => Glyph::Caps("Esc", None),
        (Device::Keyboard, Cue::Fix) => Glyph::Caps("X", None),
        (Device::Keyboard, Cue::Mode) => Glyph::Caps("M", None),
        (Device::Keyboard, Cue::Tabs) => Glyph::Caps("Tab", None),
    }
}

const FACE: f32 = 24.0;

fn caps_width(p: &mut Painter, label: &str) -> f32 {
    (p.measure(label, ty::OVERLINE, false) + 14.0).max(26.0)
}

fn glyph_width(p: &mut Painter, device: Device, cue: Cue) -> f32 {
    match glyph_for(device, cue) {
        Glyph::Face(_) => FACE,
        Glyph::Caps(a, None) => caps_width(p, a),
        Glyph::Caps(a, Some(b)) => caps_width(p, a) + 4.0 + caps_width(p, b),
    }
}

fn glyph(p: &mut Painter, device: Device, cue: Cue, x: f32, cy: f32) -> f32 {
    match glyph_for(device, cue) {
        Glyph::Face(f) => {
            face(p, f, x, cy);
            FACE
        }
        Glyph::Caps(a, second) => {
            let mut w = p.keycap(a, x, cy, vd::TEXT_PRIMARY);
            if let Some(b) = second {
                w += 4.0 + p.keycap(b, x + w + 4.0, cy, vd::TEXT_PRIMARY);
            }
            w
        }
    }
}

fn face(p: &mut Painter, f: Face, x: f32, cy: f32) {
    let r = Rect::new(x, cy - FACE * 0.5, FACE, FACE);
    let (cx, s) = (x + FACE * 0.5, FACE * 0.22);
    let letter = |p: &mut Painter, fill: Rgba, c: &str| {
        p.rect(r, fill, vd::RADIUS_PILL);
        p.text_center(c, cx, cy + 5.0, ty::OVERLINE, vd::ON_ACCENT);
    };
    match f {
        Face::A => letter(p, vd::STATUS_SUCCESS, "A"),
        Face::B => letter(p, vd::STATUS_DANGER_TEXT, "B"),
        Face::X => letter(p, vd::STATUS_INFO, "X"),
        Face::Y => letter(p, vd::STATUS_WARNING, "Y"),
        _ => {
            p.rect(r, vd::SURFACE_HOVER, vd::RADIUS_PILL);
            p.border(r, vd::BORDER_CONTROL, 1.0, vd::RADIUS_PILL, None);
            match f {
                Face::Cross => {
                    p.segment([cx - s, cy - s], [cx + s, cy + s], 2.0, vd::STATUS_INFO);
                    p.segment([cx - s, cy + s], [cx + s, cy - s], 2.0, vd::STATUS_INFO);
                }
                Face::Circle => p.border(
                    Rect::new(cx - s, cy - s, s * 2.0, s * 2.0),
                    vd::STATUS_DANGER_TEXT,
                    2.0,
                    vd::RADIUS_PILL,
                    None,
                ),
                Face::Square => p.border(
                    Rect::new(cx - s, cy - s, s * 2.0, s * 2.0),
                    vd::ACCENT_MAGENTA,
                    2.0,
                    1.0,
                    None,
                ),
                _ => {
                    let (a, b, c) = (
                        [cx, cy - s * 1.1],
                        [cx + s * 1.1, cy + s * 0.8],
                        [cx - s * 1.1, cy + s * 0.8],
                    );
                    for (u, w) in [(a, b), (b, c), (c, a)] {
                        p.segment(u, w, 2.0, vd::STATUS_SUCCESS);
                    }
                }
            }
        }
    }
}

fn cue_label(v: &View, cue: Cue) -> &'static str {
    match cue {
        Cue::Change => "Change",
        Cue::Back => "Close",
        Cue::Fix if v.conflicts.is_empty() && v.undo_live => "Undo",
        Cue::Fix => "Auto-Fix",
        Cue::Mode => "Simple / Advanced",
        Cue::Tabs => "Tabs",
    }
}

fn glyph_bar(p: &mut Painter, v: &View, x: f32, cy: f32, end: f32) {
    let mut cx = x;
    for cue in CUES {
        if cue == Cue::Fix && v.conflicts.is_empty() && !v.undo_live {
            continue;
        }
        if cx + glyph_width(p, v.device, cue) + 8.0 + p.measure(cue_label(v, cue), ty::CAPTION, false) > end {
            break;
        }
        cx += glyph(p, v.device, cue, cx, cy) + 8.0;
        cx += p.text(
            cue_label(v, cue),
            cx,
            cy + 5.0,
            ty::CAPTION,
            vd::TEXT_SECONDARY,
            false,
        ) + 22.0;
    }
}

pub fn rate_line_with_status(stats: &PerfStats, status: &PerfStatus) -> Line<96> {
    use core::fmt::Write;
    let mut line = if stats.samples == 0 {
        Line::format(format_args!("-- FPS | -- ms"))
    } else if let Some((base, out)) = base_and_output_fps(stats, status) {
        Line::format(format_args!(
            "{:.0}->{:.0} FPS ({}x) | {:.1} ms",
            base, out, status.fg_factor, stats.frame_ms
        ))
    } else {
        Line::format(format_args!(
            "{:.0} FPS | {:.1} ms",
            stats.fps, stats.frame_ms
        ))
    };
    let (used, total) = (status.vram_used_gb, status.vram_total_gb);
    if used.is_finite() && used >= 0.0 && total.is_finite() && total > 0.0 {
        let whole = total.round();
        let _ = if (total - whole).abs() < 0.05 {
            write!(line, " | VRAM {used:.1}/{whole:.0}G")
        } else {
            write!(line, " | VRAM {used:.1}/{total:.1}G")
        };
    }
    let ram = status.ram_used_gb;
    if ram.is_finite() && ram > 0.0 {
        let _ = write!(line, " | RAM {ram:.1}G");
    }
    line
}

fn rate_line(stats: &PerfStats) -> Line<40> {
    if stats.samples == 0 {
        Line::format(format_args!("-- FPS · -- ms"))
    } else {
        Line::format(format_args!(
            "{:.0} FPS · {:.1} ms",
            stats.fps, stats.frame_ms
        ))
    }
}

// Performance HUD ported from larp-more-better v0.6.3 (glass pill + expanded card).
fn chip(p: &mut Painter, x: f32, y: f32, label: &str, fill: Option<Rgba>) -> f32 {
    // One quiet style: frame generation in the accent, the rest in grey.
    let w = p.measure(label, HUD_SMALL, false) + 14.0;
    let r = Rect::new(x, y, w, 18.0);
    let fg = fill.is_none();
    p.rect(r, if fg { faded(vd::ACCENT_CYAN, 0.16) } else { faded(WHITE, 0.07) }, vd::RADIUS_PILL);
    p.text(label, x + 7.0, y + 13.0, HUD_SMALL, if fg { vd::ACCENT_CYAN } else { vd::TEXT_SECONDARY }, false);
    w
}

struct Chips {
    fg: Line<24>,
    items: [(&'static str, Option<Rgba>); 3],
    len: usize,
}

fn chips(s: &PerfStatus) -> Chips {
    let name = if s.fg_name.is_empty() { "FG" } else { s.fg_name };
    let fg = if s.fg == FgHealth::Off {
        Line::new()
    } else {
        Line::format(format_args!("{name} {}×", s.fg_factor))
    };
    let mut out = Chips {
        fg,
        items: [("", None); 3],
        len: 0,
    };
    let mut push = |label: &'static str, c: Rgba| {
        out.items[out.len] = (label, Some(c));
        out.len += 1;
    };
    if !s.upscaler.is_empty() {
        push(s.upscaler, vd::ACCENT_CYAN);
    }
    if s.rt {
        push("RT", vd::STATUS_EXPERIMENTAL);
    }
    if s.hdr {
        push("HDR", vd::STATUS_INFO);
    }
    out
}

fn chips_width(p: &mut Painter, c: &Chips) -> f32 {
    let mut w = 0.0;
    if !c.fg.as_str().is_empty() {
        w += p.measure(c.fg.as_str(), HUD_SMALL, false) + 19.0;
    }
    for (label, _) in &c.items[..c.len] {
        w += p.measure(label, HUD_SMALL, false) + 19.0;
    }
    (w - 6.0).max(0.0)
}

fn draw_chips(p: &mut Painter, c: &Chips, x: f32, y: f32) {
    let mut cx = x;
    if !c.fg.as_str().is_empty() {
        cx += chip(p, cx, y, c.fg.as_str(), None) + 5.0;
    }
    for (label, fill) in &c.items[..c.len] {
        cx += chip(p, cx, y, label, *fill) + 5.0;
    }
}

/// The HUD's heading, top left, as the F10 sheet's overline.
pub const HUD_TITLE: &str = "HUATWENI'S LAUNCHER";
/// The HUD's sheet: the F10 overlay's liquid glass.
const HUD_SHEET: Rgba = vd::SURFACE_VOID.with_alpha(236);
const HUD_PAD: f32 = 12.0;
// The HUD's type: smaller than the F10 sheet's.
const HUD_SMALL: TypeToken = TypeToken { size: 11.5, line: 14.0, semibold: true };
const HUD_TEXT: TypeToken = TypeToken { size: 12.5, line: 16.0, semibold: false };
const HUD_VALUE: TypeToken = TypeToken { size: 13.5, line: 17.0, semibold: true };
const HUD_BIG: TypeToken = TypeToken { size: 20.0, line: 24.0, semibold: true };

/// The detailed HUD's height for the VRAM lines it lists.
fn expanded_height(st: &PerfStatus) -> f32 {
    324.0 + 16.0 * st.vram_parts_n.min(VRAM_PARTS) as f32
}

fn version_text(st: &PerfStatus) -> Line<24> {
    if st.version.is_empty() {
        Line::new()
    } else {
        Line::format(format_args!("v{}", st.version))
    }
}

/// The compact line: shown fps, then the native rate when frame generation multiplies it.
fn compact_rate(stats: &PerfStats, status: &PerfStatus) -> (Line<24>, Line<40>) {
    if stats.samples == 0 {
        return (Line::format(format_args!("-- FPS")), Line::new());
    }
    match base_and_output_fps(stats, status) {
        Some((base, out)) => (
            Line::format(format_args!("{out:.0} FPS")),
            Line::format(format_args!("{base:.0} native · {:.1} ms", stats.frame_ms * f32::from(status.fg_factor))),
        ),
        None => (
            Line::format(format_args!("{:.0} FPS", stats.fps)),
            Line::format(format_args!("{:.1} ms", stats.frame_ms)),
        ),
    }
}

// Read the launcher override once, outside the per-frame formatting path.
pub(crate) fn classic_counter() -> bool {
    static CLASSIC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIC.get_or_init(|| std::env::var("LARP_PERF_OVERLAY_STYLE")
        .is_ok_and(|s| s.trim().eq_ignore_ascii_case("classic")))
}

fn counter_rect(width: f32, drop: f32, panel: f32, height: f32, classic: bool) -> Rect {
    let x = if classic { (width - HUD_MARGIN - panel).max(0.0) } else { HUD_MARGIN };
    Rect::new(x, HUD_MARGIN + drop, panel, height)
}

fn hud_frames(p: &mut Painter, v: &View) -> (Rect, Rect) {
    let drop = (1.0 - v.hud_vis) * -14.0 * v.motion();
    if classic_counter() {
        let available = p.full_w();
        let w = p.measure(rate_line_with_status(&v.stats, &v.status).as_str(), HUD_TEXT, true);
        return (
            counter_rect(available, drop, w + 24.0 + HUD_PAD * 2.0, 32.0, true),
            counter_rect(available, drop, HUD_EXPANDED_W, expanded_height(&v.status), true),
        );
    }
    let (rate, sub) = compact_rate(&v.stats, &v.status);
    let rate_w = p.measure(rate.as_str(), HUD_VALUE, true);
    let sub_w = if sub.as_str().is_empty() { 0.0 } else { 7.0 + p.measure(sub.as_str(), HUD_TEXT, true) };
    let cw = chips_width(p, &chips(&v.status));
    let line_w = rate_w + sub_w + if cw > 0.0 { 9.0 + cw } else { 0.0 };
    let head_w = 24.0 + p.measure(HUD_TITLE, HUD_SMALL, false) + 14.0 + p.measure(version_text(&v.status).as_str(), HUD_SMALL, false);
    let compact_w = HUD_PAD * 2.0 + line_w.max(head_w);
    let compact = counter_rect(p.full_w(), drop, compact_w, HUD_COMPACT_H, false);
    let expanded = counter_rect(p.full_w(), drop, HUD_EXPANDED_W, expanded_height(&v.status), false);
    (compact, expanded)
}

fn hud_footprint(p: &mut Painter, v: &View) -> Option<Rect> {
    if v.hud_vis <= VISIBLE {
        return None;
    }
    let (compact, expanded) = hud_frames(p, v);
    Some(lerp_rect(compact, expanded, v.hud_morph.clamp(0.0, 1.0)))
}

/// The heading row both sizes share: the title top left, the version top right.
fn hud_heading(p: &mut Painter, st: &PerfStatus, x: f32, right: f32, y: f32) {
    p.logo(Rect::new(x, y - 15.0, 20.0, 20.0), 1.0);
    p.text(HUD_TITLE, x + 24.0, y, HUD_SMALL, vd::ACCENT_CYAN, false);
    let ver = version_text(st);
    if !ver.as_str().is_empty() {
        p.text_right(ver.as_str(), right, y, HUD_SMALL, vd::TEXT_TERTIARY, true);
    }
}

fn hud(p: &mut Painter, v: &View) {
    let vis = v.hud_vis;
    let morph = v.hud_morph.clamp(0.0, 1.0);
    let c = chips(&v.status);
    let (compact, expanded) = hud_frames(p, v);
    let r = lerp_rect(compact, expanded, morph);
    let radius = 10.0;
    p.set_opacity(vis);
    // The F10 sheet: dark glass, a hairline rim, light falling down the left edge.
    p.glass(r, HUD_SHEET, [radius; 4], 0.08);
    p.rect(r, HUD_SHEET, radius);
    p.border(r, vd::BORDER_HAIRLINE, 1.0, radius, None);
    p.push_clip(r);
    let compact_alpha = (1.0 - morph * 2.5).clamp(0.0, 1.0) * vis;
    if compact_alpha > VISIBLE && classic_counter() {
        p.set_opacity(compact_alpha);
        let line = rate_line_with_status(&v.stats, &v.status);
        p.logo(Rect::new(compact.x + HUD_PAD, compact.y + 6.0, 20.0, 20.0), 1.0);
        p.text(line.as_str(), compact.x + HUD_PAD + 24.0, compact.y + 21.0, HUD_TEXT, vd::TEXT_PRIMARY, true);
    } else if compact_alpha > VISIBLE {
        p.set_opacity(compact_alpha);
        let x = compact.x + HUD_PAD;
        hud_heading(p, &v.status, x, compact.right() - HUD_PAD, compact.y + 17.0);
        let base = compact.y + 38.0;
        let (rate, sub) = compact_rate(&v.stats, &v.status);
        let mut cx = x;
        cx += p.text(rate.as_str(), cx, base, HUD_VALUE, vd::TEXT_PRIMARY, true);
        if !sub.as_str().is_empty() {
            cx += 7.0;
            cx += p.text(sub.as_str(), cx, base, HUD_TEXT, vd::TEXT_SECONDARY, true);
        }
        draw_chips(p, &c, cx + 9.0, base - 13.0);
    }
    let expanded_alpha = ((morph - 0.35) / 0.65).clamp(0.0, 1.0) * vis;
    if expanded_alpha > VISIBLE {
        p.set_opacity(expanded_alpha);
        expanded_hud(p, v, Rect::new(r.x, r.y, HUD_EXPANDED_W, expanded_height(&v.status)));
    }
    p.pop_clip();
    p.set_opacity(1.0);
}

fn meter(p: &mut Painter, x: f32, y: f32, w: f32, label: &str, pct: Option<f32>) {
    p.text(label, x, y, HUD_SMALL, vd::TEXT_SECONDARY, false);
    let value: Line<12> = match pct {
        Some(v) => Line::format(format_args!("{:.0}%", v.clamp(0.0, 100.0))),
        None => Line::format(format_args!("-")),
    };
    p.text_right(value.as_str(), x + w, y, HUD_VALUE, vd::TEXT_PRIMARY, true);
    let bar = Rect::new(x, y + 6.0, w, 4.0);
    p.rect(bar, faded(WHITE, 0.08), vd::RADIUS_PILL);
    if let Some(v) = pct {
        let f = (v / 100.0).clamp(0.0, 1.0);
        let fill = if f > 0.97 { vd::STATUS_WARNING } else { vd::ACCENT_CYAN };
        p.rect(Rect::new(bar.x, bar.y, bar.w * f, bar.h), fill, vd::RADIUS_PILL);
    }
}

fn resolutions(st: &PerfStatus) -> Line<64> {
    let [w, h] = st.output;
    match st.render {
        Some([rw, rh]) => Line::format(format_args!("Render {rw}x{rh}  ->  Output {w}x{h}")),
        None => Line::format(format_args!("Render --  ->  Output {w}x{h}")),
    }
}

fn expanded_hud(p: &mut Painter, v: &View, r: Rect) {
    let x = r.x + 16.0;
    let inner = r.w - 32.0;
    let right = x + inner;
    let s = &v.stats;
    let st = &v.status;
    hud_heading(p, st, x, right, r.y + 20.0);
    if !st.gpu_name.is_empty() {
        p.text(st.gpu_name, x, r.y + 37.0, HUD_TEXT, vd::TEXT_SECONDARY, false);
    }
    p.rect(Rect::new(x, r.y + 45.0, inner, 1.0), vd::BORDER_HAIRLINE, 0.0);

    // Shown and native rates, side by side: the shown one in the accent.
    let half = inner / 2.0;
    let big = |p: &mut Painter, at: f32, value: &str, unit: &str, note: &str, accent: bool| {
        let w = p.text(value, at, r.y + 72.0, HUD_BIG, if accent { vd::ACCENT_CYAN } else { vd::TEXT_PRIMARY }, true);
        p.text(unit, at + w + 4.0, r.y + 72.0, HUD_SMALL, vd::TEXT_SECONDARY, false);
        p.text(note, at, r.y + 88.0, HUD_TEXT, vd::TEXT_SECONDARY, false);
    };
    if s.samples == 0 {
        big(p, x, "--", "FPS", "waiting for frames", false);
    } else if let Some((base, out)) = base_and_output_fps(s, st) {
        let shown: Line<12> = Line::format(format_args!("{out:.0}"));
        let native: Line<12> = Line::format(format_args!("{base:.0}"));
        let name = if st.fg_name.is_empty() { "Frame gen" } else { st.fg_name };
        let fg_note: Line<40> = Line::format(format_args!("{name} {}× · {:.1} ms", st.fg_factor, s.frame_ms));
        let native_note: Line<40> = Line::format(format_args!("Rendered · {:.1} ms", s.frame_ms * f32::from(st.fg_factor)));
        big(p, x, shown.as_str(), "FPS", fg_note.as_str(), true);
        big(p, x + half, native.as_str(), "NATIVE", native_note.as_str(), false);
    } else {
        let fps: Line<12> = Line::format(format_args!("{:.0}", s.fps));
        let note: Line<40> = Line::format(format_args!("Native · {:.1} ms", s.frame_ms));
        big(p, x, fps.as_str(), "FPS", note.as_str(), true);
    }
    let detail = chips(&PerfStatus { upscaler: st.live_upscaler, ..*st });
    draw_chips(p, &detail, x, r.y + 97.0);
    let line = resolutions(st);
    let y = r.y + 133.0;
    let used = p.text(line.as_str(), x, y, HUD_SMALL, vd::TEXT_PRIMARY, true);
    if !st.quality.is_empty() && used + 6.0 + p.measure(st.quality, HUD_SMALL, false) <= inner {
        p.text_right(st.quality, right, y, HUD_SMALL, vd::TEXT_SECONDARY, false);
    }
    let r = Rect::new(r.x, r.y + 20.0, r.w, r.h - 20.0);

    sparkline(p, v, Rect::new(x, r.y + 123.0, inner, 44.0));

    // How hard the CPU and the card work.
    let gap = 14.0;
    let mw = (inner - gap) / 2.0;
    meter(p, x, r.y + 188.0, mw, "CPU", st.cpu_pct);
    meter(p, x + mw + gap, r.y + 188.0, mw, "GPU", st.gpu_pct);

    let low = if s.low1_fps > 0.0 {
        Line::format(format_args!("{:.0} fps", s.low1_fps))
    } else {
        Line::format(format_args!("-"))
    };
    let cols = [
        ("GPU TIME", frame_time(s.gpu_ms)),
        ("CPU TIME", frame_time((s.cpu_ms > 0.0).then_some(s.cpu_ms))),
        ("1% LOW", low),
    ];
    // (A host that does not know how long the CPU took has two.)
    let known = |&&(label, _): &&(&str, _)| label != "CPU TIME" || s.cpu_ms > 0.0;
    let col_w = inner / cols.iter().filter(known).count() as f32;
    for (i, (label, text)) in cols.iter().filter(known).enumerate() {
        let cx = x + col_w * i as f32;
        p.text(label, cx, r.y + 218.0, HUD_SMALL, vd::TEXT_SECONDARY, false);
        p.text(text.as_str(), cx, r.y + 234.0, HUD_VALUE, vd::TEXT_PRIMARY, true);
    }

    // Video memory, and what holds it.
    let vy = r.y + 258.0;
    p.text("VRAM", x, vy, HUD_SMALL, vd::TEXT_SECONDARY, false);
    let vram: Line<32> = Line::format(format_args!("{:.1} / {:.1} GB", st.vram_used_gb, st.vram_total_gb));
    p.text_right(vram.as_str(), right, vy, HUD_VALUE, vd::TEXT_PRIMARY, true);
    let frac = st.vram_fraction();
    let bar = Rect::new(x, vy + 6.0, inner, 4.0);
    p.rect(bar, faded(WHITE, 0.08), vd::RADIUS_PILL);
    let fill = if frac > VRAM_CORAL { vd::STATUS_WARNING } else { vd::ACCENT_CYAN };
    p.rect(Rect::new(bar.x, bar.y, bar.w * frac, bar.h), fill, vd::RADIUS_PILL);
    for (i, (what, gb)) in st.vram_parts[..st.vram_parts_n.min(VRAM_PARTS)].iter().enumerate() {
        let ly = vy + 28.0 + i as f32 * 16.0;
        p.text(what, x, ly, HUD_TEXT, vd::TEXT_SECONDARY, false);
        let amount: Line<24> = if *gb >= 1.0 {
            Line::format(format_args!("{gb:.2} GB"))
        } else {
            Line::format(format_args!("{:.0} MB", gb * 1000.0))
        };
        p.text_right(amount.as_str(), right, ly, HUD_TEXT, vd::TEXT_PRIMARY, true);
    }

    // Frame generation's line: grey, or amber when something needs a look.
    let (line, warn) = fg_line(st);
    let fy = r.bottom() - 12.0;
    let color = if warn { vd::STATUS_WARNING } else { vd::TEXT_TERTIARY };
    p.text(line.as_str(), x, fy, HUD_TEXT, color, false);
}

fn spark_range(frame_ms: f32) -> f32 {
    if frame_ms > 20.0 { SPARK_MS_RANGE.max((frame_ms * 1.4).ceil()) } else { SPARK_MS_RANGE }
}

fn sparkline(p: &mut Painter, v: &View, g: Rect) {
    p.rect(g, faded(WHITE, 0.04), vd::RADIUS_S);
    let plot = g.inset(6.0, 6.0);
    let range = spark_range(v.stats.frame_ms);
    let to_y = |ms: f32| plot.bottom() - (ms.clamp(0.0, range) / range) * plot.h;
    for (ms, label) in [(16.6f32, "16.6")] {
        let y = to_y(ms);
        p.rect(
            Rect::new(plot.x + 30.0, y, plot.w - 30.0, 1.0),
            faded(WHITE, 0.08),
            0.0,
        );
        p.text(label, plot.x, y + 4.0, HUD_SMALL, vd::TEXT_TERTIARY, true);
    }
    let n = v.spark_n.min(SPARK_FRAMES);
    if n < 2 {
        return;
    }
    let data = &v.spark[..n];
    let spike_ms = (v.stats.frame_ms * 1.35).max(16.6);
    let x0 = plot.x + 32.0;
    let step = (plot.right() - x0) / (SPARK_FRAMES - 1) as f32;
    let start = SPARK_FRAMES - n;
    let at = |i: usize| [x0 + (start + i) as f32 * step, to_y(data[i])];
    for i in 0..n - 1 {
        let spike = data[i].max(data[i + 1]) > spike_ms;
        // Spikes stand out in white, not in another colour.
        let color = if spike { vd::TEXT_PRIMARY } else { vd::ACCENT_CYAN };
        p.segment(at(i), at(i + 1), if spike { 2.0 } else { 1.5 }, color);
    }
    for (i, &ms) in data.iter().enumerate() {
        if ms > spike_ms {
            let [px, py] = at(i);
            p.rect(Rect::new(px - 2.5, py - 2.5, 5.0, 5.0), vd::TEXT_PRIMARY, vd::RADIUS_PILL);
        }
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, t),
        lerp(a.y, b.y, t),
        lerp(a.w, b.w, t),
        lerp(a.h, b.h, t),
    )
}

fn frame_time(ms: Option<f32>) -> Line<16> {
    match ms {
        Some(ms) => Line::format(format_args!("{ms:.1} ms")),
        None => Line::format(format_args!("-")),
    }
}

pub fn fg_line(st: &PerfStatus) -> (Line<96>, bool) {
    let name = if st.fg_name.is_empty() { "FG" } else { st.fg_name };
    let mut cap: Line<32> = Line::new();
    if st.reflex_cap_fps > 0 {
        cap = Line::format(format_args!(" · Reflex {} fps cap", st.reflex_cap_fps));
    }
    match st.fg {
        FgHealth::Off => (
            Line::format(format_args!("Frame generation off{}", cap.as_str())),
            false,
        ),
        FgHealth::Active => (
            Line::format(format_args!("{name} {}×{}", st.fg_factor, cap.as_str())),
            false,
        ),
        FgHealth::Paused => (
            Line::format(format_args!(
                "{name} {}× paused{}",
                st.fg_factor,
                cap.as_str()
            )),
            true,
        ),
        FgHealth::Fallback => (
            Line::format(format_args!("{name} fell back to 1×{}", cap.as_str())),
            true,
        ),
    }
}

#[derive(Clone, Copy)]
struct ToastLane {
    center: f32,
    avoid: Option<Rect>,
}

const TOAST_TOP: f32 = 36.0;
const TOAST_H: f32 = 44.0;
const TOAST_GAP: f32 = 12.0;
const TOAST_RISE: f32 = 24.0;

fn toast_rect(lane: ToastLane, w: f32, level: f32, motion: f32) -> Rect {
    let x = lane.center - w * 0.5;
    let hidden = 1.0 - level.clamp(0.0, 1.0);
    let y = match lane.avoid {
        Some(h) if x < h.right() && x + w > h.x => {
            TOAST_TOP.max(h.bottom() + TOAST_GAP) + hidden * TOAST_RISE * motion
        }
        _ => TOAST_TOP - hidden * (TOAST_TOP + 60.0) * motion,
    };
    Rect::new(x, y, w, TOAST_H)
}

fn toast_shell(p: &mut Painter, r: Rect, level: f32) {
    p.set_opacity(level.clamp(0.0, 1.0));
    p.glass(r, vd::GLASS_TINT_FULL, [r.h * 0.5; 4], vd::SHEEN_MAX);
    p.rect(r, HUD_SHEET, r.h * 0.5);
    sheen_line(p, Rect::new(r.x + r.h * 0.5, r.y, r.w - r.h, 1.0), 0.40);
}

fn segments_width(p: &mut Painter, segments: &[(&str, Tone)], token: TypeToken) -> f32 {
    segments
        .iter()
        .map(|(s, _)| p.measure(s, token, false))
        .sum()
}

fn hint_toast(p: &mut Painter, v: &View, lane: ToastLane) {
    let segments = hint_segments(&v.settings);
    let tw = segments_width(p, &segments, ty::LABEL);
    let r = toast_rect(lane, tw + 64.0, v.hint, v.motion());
    toast_shell(p, r, v.hint);
    p.gradient(
        Rect::new(r.x + 22.0, r.y + 18.0, 8.0, 8.0),
        vd::SUNSET_STOPS,
        vd::SUNSET_ANGLE_DEG,
        vd::RADIUS_PILL,
    );
    let mut x = r.x + 42.0;
    for (s, tone) in segments {
        x += p.text(s, x, r.y + 28.0, ty::LABEL, tone.color(), false);
    }
    p.set_opacity(1.0);
}

fn notice_message(kind: ToastKind, first_fixed: Option<(SettingId, u8, u8)>, fixed_len: usize, settings: &Settings) -> Line<224> {
    match (kind, first_fixed, fixed_len) {
        (ToastKind::Screenshot(ScreenshotNotice::Saved(path)), _, _) =>
            Line::format(format_args!("Screenshot saved to {}", path.as_str())),
        (ToastKind::Screenshot(ScreenshotNotice::Failed(error)), _, _) =>
            Line::format(format_args!("Couldn't save screenshot: {}", error.as_str())),
        (ToastKind::SettingSaved(SettingId::FrameGen, When::Start), _, _) =>
            Line::format(format_args!("Saved — restart the game to start Streamline Frame Generation")),
        (ToastKind::SettingSaved(_, When::Start), _, _) => Line::format(format_args!("Saved — restart to apply")),
        (ToastKind::SettingSaved(_, When::Reset), _, _) => Line::format(format_args!("Saved — applies at the next frame reset")),
        (ToastKind::SettingSaved(_, When::Now), _, _) => Line::format(format_args!("Applied live")),
        (ToastKind::ExtraSaved(name, When::Start), _, _) =>
            Line::format(format_args!("{} saved — restart to apply", name.as_str())),
        (ToastKind::ExtraSaved(name, When::Reset), _, _) =>
            Line::format(format_args!("{} saved — applies at the next frame reset", name.as_str())),
        (ToastKind::ExtraSaved(name, When::Now), _, _) => Line::format(format_args!("{} applied live", name.as_str())),
        (ToastKind::ExtraFailed(name), _, _) => Line::format(format_args!("Couldn't change {}", name.as_str())),
        (ToastKind::Undone, _, _) => Line::format(format_args!("Auto-Fix undone")),
        (ToastKind::BundleCapturing, _, _) => Line::format(format_args!("Capturing bug bundle...")),
        (ToastKind::Bundle(n), _, _) if n.is_saved() && n.in_default_folder() => {
            Line::format(format_args!("Saved {}\\{} — Saved locally, nothing is uploaded automatically.", bundle::FOLDER, n.name()))
        }
        (ToastKind::Bundle(n), _, _) if n.is_saved() => {
            Line::format(format_args!("Saved {} — Saved locally, nothing is uploaded automatically.", n.name()))
        }
        (ToastKind::Bundle(_), _, _) => Line::format(format_args!("Couldn't save the bug bundle")),
        (ToastKind::Note(text, _), _, _) => Line::format(format_args!("{}", text.as_str())),
        (ToastKind::Achievement(n), _, _) => Line::format(format_args!("{}", n.title.as_str())),
        (ToastKind::ApplyFailed(id), _, _) => Line::format(format_args!(
            "Couldn't change {}, kept {}",
            id.spec().label,
            settings.label(id)
        )),
        (ToastKind::Cooling(id, left), _, _) => Line::format(format_args!(
            "Graphics still settling: wait {left} s before changing {} again",
            id.spec().label
        )),
        (ToastKind::SaveFailed(id), _, _) => Line::format(format_args!(
            "{} changed but couldn't be saved",
            id.spec().label
        )),
        (_, Some((id, _, new)), 1) => Line::format(format_args!(
            "Auto-Fix: {} turned {}",
            id.spec().label,
            id.spec().options.get(new as usize).copied().unwrap_or("")
        )),
        (_, _, n) => Line::format(format_args!("Auto-Fix changed {n} settings")),
    }
}

fn notice_toast(p: &mut Painter, v: &View, lane: ToastLane) {
    let msg = notice_message(v.notice_kind, v.fixed.get(0), v.fixed.len(), &v.settings);
    let mw = p.measure(msg.as_str(), ty::LABEL, false);
    let undo = v.undo_live && v.notice_kind == ToastKind::AutoFixed;
    let gw = glyph_width(p, v.device, Cue::Fix);
    let uw = p.measure("Undo", ty::LABEL, false);
    let tail = if undo { 24.0 + gw + 8.0 + uw } else { 0.0 };
    let r = toast_rect(lane, 42.0 + mw + tail + 22.0, v.notice, v.motion());
    toast_shell(p, r, v.notice);
    let cy = r.y + r.h * 0.5;
    if matches!(v.notice_kind, ToastKind::Undone | ToastKind::BundleCapturing) {
        p.restart_icon(r.x + 26.0, cy, 7.0, vd::TEXT_SECONDARY);
    } else if matches!(
        v.notice_kind,
        ToastKind::ApplyFailed(_)
            | ToastKind::Cooling(..)
            | ToastKind::SaveFailed(_)
            | ToastKind::ExtraFailed(_)
            | ToastKind::Note(_, false)
            | ToastKind::Screenshot(ScreenshotNotice::Failed(_))
    ) || matches!(v.notice_kind, ToastKind::Bundle(n) if !n.is_saved())
    {
        octagon(p, r.x + 17.0, cy, 16.0);
    } else {
        p.check(r.x + 18.0, cy - 7.0, 14.0, vd::ACCENT_CYAN);
    }
    p.text(
        msg.as_str(),
        r.x + 42.0,
        cy + 6.0,
        ty::LABEL,
        vd::TEXT_PRIMARY,
        false,
    );
    if undo {
        let ux = r.x + 42.0 + mw + 24.0;
        p.rect(
            Rect::new(ux - 12.0, cy - 12.0, 1.0, 24.0),
            vd::BORDER_STRONG,
            0.0,
        );
        glyph(p, v.device, Cue::Fix, ux, cy);
        p.text(
            "Undo",
            ux + gw + 8.0,
            cy + 6.0,
            ty::LABEL,
            vd::ACCENT_CYAN,
            false,
        );
        p.hit(
            node::UNDO,
            Part::Button,
            Rect::new(ux - 8.0, r.y, gw + uw + 24.0, r.h),
        );
    }
    p.set_opacity(1.0);
}

const ACH_GOLD: Rgba = Rgba::hex(0xF5C451);
const ACH_GOLD_LIGHT: Rgba = Rgba::hex(0xFFE58F);
const ACH_GOLD_DEEP: Rgba = Rgba::hex(0xC99326);
const ACH_EMERALD: Rgba = Rgba::hex(0x2ECC8F);
const ACH_SILVER: Rgba = Rgba::hex(0xD4DCE6);
const ACH_GRAPHITE: Rgba = Rgba::hex(0x11131A).with_alpha(242);

fn tier_accent(tier: AchievementTier) -> Rgba {
    match tier {
        AchievementTier::Gold => ACH_GOLD,
        AchievementTier::Mythic => ACH_GOLD_LIGHT,
        AchievementTier::Silver => ACH_SILVER,
        AchievementTier::Bronze => ACH_EMERALD,
    }
}

fn draw_trophy_emblem(
    p: &mut Painter,
    cx: f32,
    cy: f32,
    r: f32,
    tier: AchievementTier,
    unlocked: bool,
    secret_masked: bool,
) {
    let medallion = Rect::new(cx - r, cy - r, r * 2.0, r * 2.0);
    let accent = if unlocked {
        tier_accent(tier)
    } else {
        vd::TEXT_DISABLED
    };
    let fill = if !unlocked {
        faded(vd::SURFACE_BASE, 0.92)
    } else if tier.is_rare() {
        Rgba::hex(0x241C0E).with_alpha(244)
    } else if tier == AchievementTier::Silver {
        Rgba::hex(0x181E28).with_alpha(244)
    } else {
        Rgba::hex(0x0E211A).with_alpha(244)
    };
    let rim = if unlocked {
        faded(accent, 0.85)
    } else {
        vd::BORDER_HAIRLINE
    };
    p.rect(medallion, fill, r);
    p.border(medallion, rim, 1.5, r, None);

    let s = r / 20.0;
    if secret_masked {
        // Minimal SDF padlock silhouette for masked secret achievements.
        p.border(
            Rect::new(cx - 4.5 * s, cy - 8.5 * s, 9.0 * s, 9.0 * s),
            vd::TEXT_TERTIARY,
            2.0 * s,
            4.5 * s,
            None,
        );
        p.rect(
            Rect::new(cx - 6.5 * s, cy - 1.5 * s, 13.0 * s, 10.0 * s),
            vd::TEXT_TERTIARY,
            2.2 * s,
        );
        p.rect(
            Rect::new(cx - 1.4 * s, cy + 1.5 * s, 2.8 * s, 4.2 * s),
            vd::SURFACE_BASE,
            1.2 * s,
        );
        return;
    }

    // Left and right curved trophy handles.
    let handle_y = cy - 6.5 * s;
    let handle_w = 4.2 * s;
    let handle_h = 7.0 * s;
    p.border(
        Rect::new(cx - 9.4 * s, handle_y, handle_w, handle_h),
        accent,
        1.5 * s,
        2.2 * s,
        None,
    );
    p.border(
        Rect::new(cx + 5.2 * s, handle_y, handle_w, handle_h),
        accent,
        1.5 * s,
        2.2 * s,
        None,
    );
    // Trophy cup bowl (rounded bottom chalice).
    let cup = Rect::new(cx - 6.2 * s, cy - 8.2 * s, 12.4 * s, 10.2 * s);
    p.rect_corners(cup, accent, [1.8 * s, 1.8 * s, 6.2 * s, 6.2 * s]);
    // Top rim highlight.
    p.rect(
        Rect::new(cx - 6.8 * s, cy - 8.8 * s, 13.6 * s, 1.8 * s),
        if unlocked { faded(WHITE, 0.80) } else { accent },
        0.9 * s,
    );
    // Star/diamond center emblem on rare tiers.
    if unlocked && tier.is_rare() {
        p.shape(
            Rect::new(cx - 2.4 * s, cy - 5.2 * s, 4.8 * s, 4.8 * s),
            Shape::Octagon,
            Rgba::hex(0x241C0E).with_alpha(220),
        );
    }
    // Narrow stem + tiered pedestal base.
    p.rect(Rect::new(cx - 1.6 * s, cy + 1.4 * s, 3.2 * s, 5.2 * s), accent, 0.8 * s);
    p.rect(Rect::new(cx - 4.4 * s, cy + 5.8 * s, 8.8 * s, 2.0 * s), accent, 1.0 * s);
    p.rect(Rect::new(cx - 6.6 * s, cy + 7.6 * s, 13.2 * s, 2.4 * s), accent, 1.2 * s);
}

fn achievement_toast_rect(
    lane: ToastLane,
    fw: f32,
    fh: f32,
    sheet_w: f32,
    w: f32,
    h: f32,
    pos: AchievementToastPosition,
    level: f32,
    motion: f32,
    other_top_toast: bool,
) -> Rect {
    let hidden = 1.0 - level.clamp(0.0, 1.0);
    let top_pad = if other_top_toast { TOAST_H + TOAST_GAP } else { 0.0 };
    let margin = 28.0;
    match pos {
        AchievementToastPosition::TopCenter => {
            let x = (lane.center - w * 0.5).clamp(margin, (fw - w - margin).max(margin));
            let base_y = match lane.avoid {
                Some(hud) if x < hud.right() && x + w > hud.x => {
                    TOAST_TOP.max(hud.bottom() + TOAST_GAP)
                }
                _ => TOAST_TOP,
            } + top_pad;
            let y = base_y - hidden * (h + 48.0) * motion;
            Rect::new(x, y, w, h)
        }
        AchievementToastPosition::BottomCenter => {
            let x = (lane.center - w * 0.5).clamp(margin, (fw - w - margin).max(margin));
            let base_y = (fh - 36.0 - h).max(margin);
            let y = base_y + hidden * (h + 48.0) * motion;
            Rect::new(x, y, w, h)
        }
        AchievementToastPosition::TopRight => {
            let x = (fw - sheet_w - margin - w).max(margin);
            let base_y = match lane.avoid {
                Some(hud) if x < hud.right() && x + w > hud.x => {
                    TOAST_TOP.max(hud.bottom() + TOAST_GAP)
                }
                _ => TOAST_TOP,
            };
            let y = base_y - hidden * (h + 48.0) * motion;
            Rect::new(x, y, w, h)
        }
        AchievementToastPosition::BottomRight => {
            let x = (fw - sheet_w - margin - w).max(margin);
            let base_y = (fh - 36.0 - h).max(margin);
            let y = base_y + hidden * (h + 48.0) * motion;
            Rect::new(x, y, w, h)
        }
    }
}

fn achievement_toast(
    p: &mut Painter,
    v: &View,
    notice: AchievementNotice,
    lane: ToastLane,
    sheet_w: f32,
    other_top_toast: bool,
) {
    let badge_text = if notice.tier == AchievementTier::Mythic && notice.gamerscore == 0 {
        Line::<16>::format(format_args!("MYTHIC"))
    } else if notice.gamerscore > 0 {
        Line::<16>::format(format_args!("{}G", notice.gamerscore))
    } else {
        Line::<16>::new()
    };
    let badge_w = if badge_text.as_str().is_empty() {
        0.0
    } else {
        p.measure(badge_text.as_str(), ty::CAPTION, true) + 22.0
    };
    let title_w = p.measure(notice.title.as_str(), ty::LABEL, false);
    let sub_w = p.measure(notice.subtitle.as_str(), ty::CAPTION, false);
    let text_w = title_w.max(sub_w);
    let card_h = 68.0;
    let card_w = (76.0 + text_w + if badge_w > 0.0 { badge_w + 20.0 } else { 0.0 } + 22.0)
        .clamp(320.0, 520.0);

    let r = achievement_toast_rect(
        lane,
        p.full_w(),
        p.full_h(),
        sheet_w,
        card_w,
        card_h,
        notice.position,
        v.ach_toast_level,
        v.motion(),
        other_top_toast,
    );

    let level = v.ach_toast_level.clamp(0.0, 1.0);
    let accent = if notice.tier.is_rare() {
        ACH_GOLD
    } else {
        ACH_EMERALD
    };
    p.set_opacity(level);
    p.glass(r, ACH_GRAPHITE, [14.0; 4], vd::SHEEN_MAX);
    p.rect(r, HUD_SHEET, 14.0);
    p.border(r, faded(accent, 0.55), 1.0, 14.0, None);
    sheen_line(p, Rect::new(r.x + 14.0, r.y, r.w - 28.0, 1.0), 0.42);

    // Left vertical accent bar (gold for Gold/Mythic, emerald for Bronze/Silver).
    let bar = Rect::new(r.x + 7.0, r.y + 10.0, 4.0, r.h - 20.0);
    if notice.tier.is_rare() {
        p.gradient(bar, [ACH_GOLD_LIGHT, ACH_GOLD, ACH_GOLD_DEEP], 180.0, 2.0);
    } else {
        p.rect(bar, ACH_EMERALD, 2.0);
    }

    // Procedural SDF trophy medallion.
    draw_trophy_emblem(
        p,
        r.x + 39.0,
        r.y + r.h * 0.5,
        19.0,
        notice.tier,
        !notice.progress_only,
        false,
    );

    // Achievement title + unlock subtitle (clipped cleanly before badge).
    let text_x = r.x + 70.0;
    let text_right = if badge_w > 0.0 {
        r.right() - badge_w - 22.0
    } else {
        r.right() - 18.0
    };
    p.push_clip(Rect::new(text_x, r.y + 4.0, (text_right - text_x).max(0.0), r.h - 8.0));
    p.text(
        notice.title.as_str(),
        text_x,
        r.y + 30.0,
        ty::LABEL,
        vd::TEXT_PRIMARY,
        false,
    );
    p.text(
        notice.subtitle.as_str(),
        text_x,
        r.y + 51.0,
        ty::CAPTION,
        if notice.tier.is_rare() { ACH_GOLD_LIGHT } else { vd::TEXT_SECONDARY },
        false,
    );
    p.pop_clip();

    // Right Gamerscore / Mythic pill badge.
    if badge_w > 0.0 {
        let badge_r = Rect::new(r.right() - badge_w - 14.0, r.y + (r.h - 28.0) * 0.5, badge_w, 28.0);
        p.rect(badge_r, faded(vd::SURFACE_VOID, 0.90), vd::RADIUS_PILL);
        p.rect(badge_r, faded(accent, 0.14), vd::RADIUS_PILL);
        p.border(badge_r, faded(accent, 0.50), 1.0, vd::RADIUS_PILL, None);
        p.text_center(
            badge_text.as_str(),
            badge_r.x + badge_r.w * 0.5,
            badge_r.y + 19.0,
            ty::CAPTION,
            if notice.tier.is_rare() { ACH_GOLD_LIGHT } else { vd::TEXT_PRIMARY },
        );
    }

    p.set_opacity(1.0);
}

fn achievements_tab(
    p: &mut Painter,
    v: &View,
    achievements: Option<&AchievementsSnapshot>,
    sheet: Rect,
    x: f32,
    right: f32,
    top: f32,
    bottom: f32,
) {
    let default_snap = AchievementsSnapshot::default();
    let ach = achievements.unwrap_or(&default_snap);
    let inner = right - x;
    let card_x = x - 12.0;
    let card_w = inner + 24.0;

    // 1. Summary header card (+ optional external-mod coexistence pill).
    let has_ext = !ach.external_mod.as_str().is_empty();
    let summary_h = if has_ext { 92.0 } else { 66.0 };
    let summary_r = Rect::new(card_x, top, card_w, summary_h);
    p.rect(summary_r, faded(vd::SURFACE_BASE, 0.88), vd::RADIUS_M);
    p.border(summary_r, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_M, None);

    let count_line = Line::<48>::format(format_args!(
        "{} / {} Unlocked",
        ach.unlocked_base, ach.total_base
    ));
    let gs_line = Line::<48>::format(format_args!(
        "{} / {} G",
        ach.earned_gamerscore, ach.total_gamerscore
    ));
    p.text(count_line.as_str(), x, top + 28.0, ty::LABEL, vd::TEXT_PRIMARY, true);
    p.text_right(gs_line.as_str(), right, top + 28.0, ty::LABEL, ACH_GOLD_LIGHT, true);

    // Overall progress bar.
    let bar_y = top + 42.0;
    let bar_r = Rect::new(x, bar_y, inner, 8.0);
    p.rect(bar_r, vd::SURFACE_VOID, 4.0);
    let frac = if ach.total_base > 0 {
        (f32::from(ach.unlocked_base) / f32::from(ach.total_base)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if frac > 0.001 {
        let fill_w = (inner * frac).max(8.0);
        p.gradient(
            Rect::new(x, bar_y, fill_w, 8.0),
            [ACH_EMERALD, ACH_GOLD, ACH_GOLD_LIGHT],
            90.0,
            4.0,
        );
    }

    if has_ext {
        let pill_r = Rect::new(x, top + 58.0, inner, 24.0);
        p.rect(pill_r, faded(vd::STATUS_WARNING, 0.14), vd::RADIUS_PILL);
        p.border(pill_r, faded(vd::STATUS_WARNING, 0.45), 1.0, vd::RADIUS_PILL, None);
        let note = match ach.settings.toasts {
            AchievementToastsMode::Auto => Line::<96>::format(format_args!(
                "External mod active ({}) — LMB toasts paused (Auto)",
                ach.external_mod.as_str()
            )),
            AchievementToastsMode::On => Line::<96>::format(format_args!(
                "External mod active ({}) — LMB toasts forced On",
                ach.external_mod.as_str()
            )),
            AchievementToastsMode::Off => Line::<96>::format(format_args!(
                "External mod active ({}) — LMB toasts Off",
                ach.external_mod.as_str()
            )),
        };
        p.push_clip(pill_r);
        p.text(
            note.as_str(),
            pill_r.x + 12.0,
            pill_r.y + 16.0,
            ty::OVERLINE,
            vd::STATUS_WARNING,
            false,
        );
        p.pop_clip();
    }

    // 2. Filter chips row (focus slot 0).
    let filter_y = summary_r.bottom() + 10.0;
    let filter_h = 34.0;
    let chip_gap = 8.0;
    let chip_w = (card_w - chip_gap * 2.0) / 3.0;
    let filter_ring = v.sheet_open && v.focus_visible && v.focus == 0;
    if filter_ring {
        focus_frame(p, Rect::new(card_x - 3.0, filter_y - 3.0, card_w + 6.0, filter_h + 6.0));
    }
    let filter_specs = [
        (AchievementFilter::All, ach.rows().len(), node::ACH_FILTER_ALL),
        (AchievementFilter::Unlocked, ach.unlocked_count(), node::ACH_FILTER_UNLOCKED),
        (AchievementFilter::Locked, ach.locked_count(), node::ACH_FILTER_LOCKED),
    ];
    for (i, (filt, cnt, hit_node)) in filter_specs.iter().enumerate() {
        let cr = Rect::new(card_x + (chip_w + chip_gap) * i as f32, filter_y, chip_w, filter_h);
        let active = v.ach_filter == *filt;
        let bg = if active {
            vd::SURFACE_HOVER
        } else {
            faded(vd::SURFACE_BASE, 0.85)
        };
        let border = if active {
            vd::ACCENT_CYAN
        } else {
            vd::BORDER_HAIRLINE
        };
        p.rect(cr, bg, vd::RADIUS_PILL);
        p.border(cr, border, 1.0, vd::RADIUS_PILL, None);
        let lbl = Line::<32>::format(format_args!("{} ({cnt})", filt.label()));
        p.text_center(
            lbl.as_str(),
            cr.x + cr.w * 0.5,
            cr.y + 22.0,
            ty::CAPTION,
            if active { vd::TEXT_PRIMARY } else { vd::TEXT_SECONDARY },
        );
        p.hit(*hit_node, Part::Button, cr);
    }

    // 3. Settings & Test Strip pinned above footer buttons.
    let strip_h = 112.0;
    let strip_y = bottom - GAP - strip_h;
    let strip_r = Rect::new(card_x, strip_y, card_w, strip_h);
    p.rect(strip_r, faded(vd::SURFACE_BASE, 0.88), vd::RADIUS_M);
    p.border(strip_r, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_M, None);

    let filtered_count = ach.filtered_count(v.ach_filter);
    let ctrl_base = 1 + filtered_count;
    let pad_in = 10.0;
    let col_gap = 8.0;
    let row_gap = 8.0;
    let cell_w = (strip_r.w - pad_in * 2.0 - col_gap * 2.0) / 3.0;
    let cell_h = (strip_r.h - pad_in * 2.0 - row_gap) / 2.0;
    let cfg = ach.settings;

    let ctrl_labels = [
        (
            "TOASTS",
            Line::<24>::format(format_args!("{}", cfg.toasts.label())),
            node::ACH_CTRL_TOASTS,
            false,
            false,
        ),
        (
            "SOUND",
            Line::<24>::format(format_args!("{}", if cfg.sound { "On" } else { "Off" })),
            node::ACH_CTRL_SOUND,
            false,
            false,
        ),
        (
            "VOLUME",
            Line::<24>::format(format_args!("{}%", cfg.volume)),
            node::ACH_CTRL_VOLUME,
            true,
            false,
        ),
        (
            "POSITION",
            Line::<24>::format(format_args!("{}", cfg.position.short_label())),
            node::ACH_CTRL_POSITION,
            false,
            false,
        ),
        (
            "SECRETS",
            Line::<24>::format(format_args!("{}", if cfg.hide_secrets { "Hidden" } else { "Shown" })),
            node::ACH_CTRL_SECRETS,
            false,
            false,
        ),
        (
            "PREVIEW",
            Line::<24>::format(format_args!("Test Toast")),
            node::ACH_CTRL_TEST_TOAST,
            false,
            true,
        ),
    ];

    for (i, (k, val, hit_node, is_stepper, is_action)) in ctrl_labels.iter().enumerate() {
        let col = i % 3;
        let row = i / 3;
        let cr = Rect::new(
            strip_r.x + pad_in + (cell_w + col_gap) * col as f32,
            strip_r.y + pad_in + (cell_h + row_gap) * row as f32,
            cell_w,
            cell_h,
        );
        let focused = v.sheet_open && v.focus_visible && v.focus == ctrl_base + i;
        if focused {
            focus_frame(p, cr);
        } else if *is_action {
            p.rect(cr, faded(ACH_GOLD, 0.16), vd::RADIUS_M);
            p.border(cr, faded(ACH_GOLD, 0.55), 1.0, vd::RADIUS_M, None);
        } else {
            p.rect(cr, faded(vd::SURFACE_RAISED, 0.90), vd::RADIUS_M);
            p.border(cr, vd::BORDER_HAIRLINE, 1.0, vd::RADIUS_M, None);
        }
        p.push_clip(cr);
        if *is_action {
            p.text_center(
                val.as_str(),
                cr.x + cr.w * 0.5,
                cr.y + cr.h * 0.5 + 5.0,
                ty::CAPTION,
                ACH_GOLD_LIGHT,
            );
        } else {
            p.text(k, cr.x + 10.0, cr.y + 14.0, ty::OVERLINE, vd::TEXT_TERTIARY, false);
            p.text(val.as_str(), cr.x + 10.0, cr.y + 33.0, ty::CAPTION, vd::TEXT_PRIMARY, true);
        }
        p.pop_clip();
        if *is_stepper {
            p.hit_stepper(*hit_node, cr, cr.x + cr.w * 0.5);
        } else {
            p.hit(*hit_node, Part::Button, cr);
        }
    }

    // 4. Scrollable achievements list viewport.
    let list_top = filter_y + filter_h + 10.0;
    let list_h = (strip_y - 10.0 - list_top).max(ACH_ROW_H);
    let list_clip = Rect::new(sheet.x, list_top, sheet.w, list_h);
    p.push_clip(list_clip);

    if filtered_count == 0 {
        let empty = match v.ach_filter {
            AchievementFilter::Unlocked => "No achievements unlocked yet.",
            AchievementFilter::Locked => "All achievements unlocked!",
            AchievementFilter::All => "No achievements recorded for this title.",
        };
        p.text_center(
            empty,
            sheet.x + sheet.w * 0.5,
            list_top + list_h * 0.45,
            ty::LABEL,
            vd::TEXT_SECONDARY,
        );
    } else {
        let content_h = filtered_count as f32 * ACH_ROW_H - 6.0;
        let max_scroll = (content_h - list_h).max(0.0);
        let mut scroll = v.ach_scroll_px.clamp(0.0, max_scroll);
        if v.focus_visible && !v.ach_scroll_manual && v.focus >= 1 && v.focus <= filtered_count {
            let fy = (v.focus - 1) as f32 * ACH_ROW_H;
            if fy < scroll {
                scroll = fy;
            } else if fy + ACH_ROW_H - 6.0 > scroll + list_h {
                scroll = (fy + ACH_ROW_H - 6.0 - list_h).clamp(0.0, max_scroll);
            }
        }

        let mut visible_idx = 0usize;
        for row in ach.rows() {
            if !AchievementsSnapshot::matches_filter(row, v.ach_filter) {
                continue;
            }
            let row_idx = visible_idx;
            visible_idx += 1;
            let y = list_top + row_idx as f32 * ACH_ROW_H - scroll;
            if y + ACH_ROW_H < list_top || y > list_top + list_h {
                continue;
            }
            paint_achievement_row(
                p,
                v,
                row,
                row_idx,
                Rect::new(card_x, y, card_w - 6.0, ACH_ROW_H - 6.0),
                cfg.hide_secrets,
            );
        }

        // Thin scrollbar indicator on the right edge when content overflows.
        if max_scroll > 1.0 {
            let track = Rect::new(card_x + card_w - 3.0, list_top + 2.0, 3.0, list_h - 4.0);
            p.rect(track, faded(vd::BORDER_HAIRLINE, 0.5), 1.5);
            let thumb_h = (track.h * (list_h / content_h)).clamp(24.0, track.h);
            let thumb_y = track.y + (track.h - thumb_h) * (scroll / max_scroll);
            p.rect(Rect::new(track.x, thumb_y, track.w, thumb_h), vd::BORDER_CONTROL, 1.5);
        }
    }

    p.pop_clip();
}

fn paint_achievement_row(
    p: &mut Painter,
    v: &View,
    row: &AchievementRowView,
    row_idx: usize,
    r: Rect,
    hide_secrets: bool,
) {
    let focused = v.sheet_open && v.focus_visible && v.focus == 1 + row_idx;
    if focused {
        focus_frame(p, r);
    } else {
        p.rect(
            r,
            if row.unlocked() {
                faded(vd::SURFACE_RAISED, 0.85)
            } else {
                faded(vd::SURFACE_BASE, 0.72)
            },
            vd::RADIUS_M,
        );
        p.border(
            r,
            if row.unlocked() {
                faded(tier_accent(row.tier), 0.30)
            } else {
                faded(vd::BORDER_HAIRLINE, 0.65)
            },
            1.0,
            vd::RADIUS_M,
            None,
        );
    }

    let masked = row.masked(hide_secrets);
    draw_trophy_emblem(
        p,
        r.x + 26.0,
        r.y + r.h * 0.5,
        16.0,
        row.tier,
        row.unlocked(),
        masked,
    );

    let right_col_w = 88.0;
    let text_x = r.x + 52.0;
    let text_w = (r.w - 52.0 - right_col_w - 10.0).max(40.0);

    p.push_clip(Rect::new(text_x, r.y + 2.0, text_w, r.h - 4.0));
    let title = if masked {
        "Secret Achievement"
    } else {
        row.title.as_str()
    };
    p.text(
        title,
        text_x,
        r.y + 23.0,
        ty::LABEL,
        if row.unlocked() { vd::TEXT_PRIMARY } else { vd::TEXT_SECONDARY },
        false,
    );

    if masked {
        p.text(
            "Continue playing to unlock this secret achievement.",
            text_x,
            r.y + 44.0,
            ty::CAPTION,
            vd::TEXT_TERTIARY,
            false,
        );
    } else if !row.unlocked() && row.max_value > 1 {
        let cur = row.current_value();
        let prog = Line::<48>::format(format_args!(
            "{cur} / {} · {}%",
            row.max_value, row.percent
        ));
        let bar_w = (text_w * 0.44).clamp(60.0, 130.0);
        let bar_y = r.y + 38.0;
        p.rect(Rect::new(text_x, bar_y, bar_w, 6.0), vd::SURFACE_VOID, 3.0);
        if row.percent > 0 {
            let fill = (bar_w * (f32::from(row.percent) / 100.0)).max(6.0);
            p.rect(Rect::new(text_x, bar_y, fill, 6.0), tier_accent(row.tier), 3.0);
        }
        p.text(
            prog.as_str(),
            text_x + bar_w + 10.0,
            r.y + 45.0,
            ty::CAPTION,
            vd::TEXT_TERTIARY,
            true,
        );
    } else {
        p.text(
            row.description.as_str(),
            text_x,
            r.y + 44.0,
            ty::CAPTION,
            vd::TEXT_TERTIARY,
            false,
        );
    }
    p.pop_clip();

    // Right column: Gamerscore + local unlock date / Imported / Locked.
    let badge = if row.tier == AchievementTier::Mythic && row.gamerscore == 0 {
        Line::<16>::format(format_args!("MYTHIC"))
    } else if row.gamerscore > 0 {
        Line::<16>::format(format_args!("{}G", row.gamerscore))
    } else {
        Line::<16>::new()
    };
    if !badge.as_str().is_empty() {
        p.text_right(
            badge.as_str(),
            r.right() - 12.0,
            r.y + 23.0,
            ty::CAPTION,
            if row.unlocked() {
                tier_accent(row.tier)
            } else {
                vd::TEXT_TERTIARY
            },
            true,
        );
    }
    let status = if row.unlocked() {
        if row.unlocked_date.as_str().is_empty() {
            Line::<24>::format(format_args!("Unlocked"))
        } else {
            row.unlocked_date
        }
    } else if row.percent > 0 {
        Line::<24>::format(format_args!("{}%", row.percent))
    } else {
        Line::<24>::format(format_args!("Locked"))
    };
    p.text_right(
        status.as_str(),
        r.right() - 12.0,
        r.y + 44.0,
        ty::OVERLINE,
        if row.unlocked() {
            ACH_EMERALD
        } else {
            vd::TEXT_DISABLED
        },
        true,
    );

    p.hit(node::ACH_ROW_BASE + row_idx as u32, Part::Row, r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::FgHealth;

    #[test]
    fn classic_counter_keeps_the_right_margin_when_expanded() {
        for w in [300.0, HUD_EXPANDED_W] {
            assert_eq!(counter_rect(1920.0, 0.0, w, 32.0, true).right(), 1920.0 - HUD_MARGIN);
            assert_eq!(counter_rect(1920.0, 0.0, w, 32.0, false).x, HUD_MARGIN);
        }
    }

    #[test]
    fn detailed_resolution_waits_for_a_render_sample() {
        let mut st = PerfStatus { output: [2560, 1440], ..PerfStatus::default() };
        assert_eq!(resolutions(&st).as_str(), "Render --  ->  Output 2560x1440");
        st.render = Some([1488, 832]);
        assert_eq!(resolutions(&st).as_str(), "Render 1488x832  ->  Output 2560x1440");
    }

    #[test]
    fn expanded_hud_displays_unknown_and_measured_gpu_times() {
        assert_eq!(frame_time(None).as_str(), "-");
        assert_eq!(frame_time(Some(7.5)).as_str(), "7.5 ms");
    }

    #[test]
    fn a_saved_choice_reports_the_actual_apply_timing() {
        let message = |id, when| notice_message(ToastKind::SettingSaved(id, when), None, 0, &Settings::defaults());
        assert_eq!(message(SettingId::Vsync, When::Now).as_str(), "Applied live");
        assert_eq!(message(SettingId::Hdr, When::Start).as_str(), "Saved — restart to apply");
        assert!(message(SettingId::FrameGen, When::Start).as_str().contains("restart the game to start Streamline"));
    }

    #[test]
    fn the_hint_and_banner_copy_is_exact() {
        let chord = Settings::defaults();
        let solo = chord.with(SettingId::PadChord, crate::settings::value::OFF);
        assert_eq!(
            hint_text(&chord).as_str(),
            "Graphics: F10 / Start+Select  ·  Perf HUD: F9"
        );
        assert_eq!(
            hint_text(&solo).as_str(),
            "Graphics: F10  ·  Perf HUD: F9"
        );
        let (head, tail) = restart_banner_lines(2);
        assert_eq!(
            format!("{} — {tail}", head.as_str()),
            "2 settings need a game restart to apply — Keep playing or Restart later"
        );
        assert_eq!(
            restart_banner_lines(1).0.as_str(),
            "1 setting needs a game restart to apply"
        );
    }

    #[test]
    fn the_fg_health_line_reads_naturally_and_warns_on_trouble() {
        let st = PerfStatus {
            fg: FgHealth::Active,
            fg_factor: 2,
            fg_name: "Skodar",
            reflex_cap_fps: 118,
            ..PerfStatus::default()
        };
        let (l, warn) = fg_line(&st);
        assert_eq!(l.as_str(), "Skodar 2× · Reflex 118 fps cap");
        assert!(!warn);
        let (uncapped, uncapped_warn) = fg_line(&PerfStatus { reflex_cap_fps: 0, ..st });
        assert_eq!((uncapped.as_str(), uncapped_warn), ("Skodar 2×", false));
        for fg in [FgHealth::Paused, FgHealth::Fallback] {
            assert!(fg_line(&PerfStatus { fg, ..st }).1);
        }
        assert!(!fg_line(&PerfStatus { fg: FgHealth::Off, ..st }).1);
        for (fg_name, label) in [("DLSS", "DLSS"), ("XeSS", "XeSS"), ("Skodar", "Skodar"), ("", "FG")] {
            for fg in [FgHealth::Off, FgHealth::Active, FgHealth::Paused, FgHealth::Fallback] {
                let status = PerfStatus { fg_name, fg, ..st };
                let line = fg_line(&status).0;
                if fg != FgHealth::Off {
                    assert!(line.as_str().starts_with(label));
                }
                assert!(!line.as_str().contains("Smooth") && !line.as_str().contains("Uneven"), "{}", line.as_str());
            }
        }
    }

    fn linear(c: u8) -> f64 {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }

    fn luminance(c: Rgba) -> f64 {
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    fn over(top: Rgba, under: Rgba) -> Rgba {
        let a = f32::from(top.a) / 255.0;
        let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u8;
        Rgba { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 255 }
    }

    #[test]
    fn the_box_is_obsidian_glass_at_088_and_its_text_reads_over_a_white_scene() {
        assert_eq!(OBSIDIAN.a, (0.88f32 * 255.0).round() as u8);
        let worst = over(OBSIDIAN, WHITE);
        let card = over(faded(vd::SURFACE_BASE, 0.85), worst);
        for bg in [worst, card] {
            for fg in [
                vd::TEXT_PRIMARY,
                vd::TEXT_SECONDARY,
                vd::TEXT_TERTIARY,
                vd::ACCENT_CYAN,
                vd::ACCENT_CORAL,
                vd::STATUS_SUCCESS,
            ] {
                let (a, b) = (luminance(fg), luminance(bg));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{fg:?} on {bg:?}: {ratio:.2}");
            }
        }
    }

    fn to_linear(c: Rgba) -> [f64; 3] {
        [linear(c.r), linear(c.g), linear(c.b)]
    }

    fn blend_linear(top: Rgba, under: [f64; 3]) -> [f64; 3] {
        let a = f64::from(top.a) / 255.0;
        let t = to_linear(top);
        [0, 1, 2].map(|i| t[i] * a + under[i] * (1.0 - a))
    }

    fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
        let l = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let (a, b) = (l(a), l(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_boot_screen_reads_over_the_slate_boot_backdrop_in_sdr_and_hdr() {
        use crate::prewarm::{COUNT_INK, FILL, HEADING_INK, PERCENT_INK, TRACK};
        let slate = Rgba::hex(0x353643);
        for scene_over_paper in [1.0, 203.0 / 80.0, 203.0 / 300.0] {
            let bg = to_linear(slate).map(|c| c * scene_over_paper);
            for fg in [HEADING_INK, PERCENT_INK, COUNT_INK] {
                let ratio = contrast(blend_linear(fg, bg), bg);
                assert!(ratio >= 4.5, "{fg:?} with the scene at {scene_over_paper:.2}x paper white: {ratio:.2}");
            }
            let ratio = contrast(blend_linear(FILL, bg), blend_linear(TRACK, bg));
            assert!(ratio >= 3.0, "fill over track with the scene at {scene_over_paper:.2}x paper white: {ratio:.2}");
        }
    }

    #[test]
    fn the_gameplay_pill_reads_over_a_thousand_nit_sky() {
        use crate::prewarm::{HEADING_INK, PERCENT_INK, PILL_PLATE};
        assert!(PILL_PLATE.a >= 200);
        for paper in [80.0, 150.0, 203.0, 300.0] {
            let sky = [1000.0 / paper; 3];
            let plate = blend_linear(PILL_PLATE, sky);
            for fg in [HEADING_INK, PERCENT_INK] {
                let ratio = contrast(blend_linear(fg, plate), plate);
                assert!(ratio >= 4.5, "{fg:?} at {paper} nit paper white: {ratio:.2}");
            }
        }
    }

    #[test]
    fn hud_paper_white_reads_over_a_thousand_nit_sky() {
        for paper in [80.0, 150.0, 203.0, 300.0] {
            let sky = [1000.0 / paper; 3];
            assert!(contrast(to_linear(WHITE), blend_linear(HUD_GLASS, sky)) >= 4.5);
        }
    }

    #[test]
    fn the_frame_rate_pill_reads_at_4_5_to_1_once_composited_in_linear_light() {
        let glass = blend_linear(OBSIDIAN, to_linear(vd::GLASS_WORST_CASE));
        let scenes = [[0.0; 3], to_linear(vd::GLASS_WORST_CASE), glass];
        for delta in [12.0, -12.0] {
            let (_, ink) = delta_label(delta).expect("label");
            for scene in scenes {
                let plate = blend_linear(faded(vd::SURFACE_VOID, PILL_PLATE), scene);
                let pill = blend_linear(faded(ink, PILL_TINT), plate);
                let ratio = contrast(to_linear(ink), pill);
                assert!(ratio >= 4.5, "{ink:?} over {scene:?}: {ratio:.2}");
            }
            let old = blend_linear(faded(ink, 0.16), to_linear(vd::GLASS_WORST_CASE));
            assert!(contrast(to_linear(ink), old) < 4.5);
        }
    }

    #[test]
    fn the_window_stands_in_the_middle_and_never_leaves_the_screen() {
        for (fw, fh) in [(1920.0, 1080.0), (3440.0, 1440.0), (1280.0, 720.0), (1024.0, 768.0)] {
            let win = window(fw, fh);
            assert!(win.x >= WIN_MARGIN && win.y >= WIN_MARGIN, "{fw}x{fh}");
            assert!((win.x + win.w * 0.5 - fw * 0.5).abs() <= 1.0 && (win.y + win.h * 0.5 - fh * 0.5).abs() <= 1.0);
            let list = list_rect(win);
            assert!(list.w >= 400.0 && list.h >= 5.0 * ROW_H, "{fw}x{fh}: {list:?}");
            assert_eq!(list_view_h(fh), list.h);
            assert!(list.right() + COLUMN_GAP + side_w(win) <= win.right() - PAD + 0.5);
        }
        assert_eq!((window(1920.0, 1080.0).w, window(1920.0, 1080.0).h), (WIN_W, WIN_H));
    }

    #[test]
    fn the_frame_rate_delta_reads_plus_or_minus_in_mint_or_coral() {
        let (gain, mint) = delta_label(8.2).expect("gain");
        assert_eq!((gain.as_str(), mint), ("+8 FPS", vd::STATUS_SUCCESS));
        let (loss, coral) = delta_label(-4.6).expect("loss");
        assert_eq!((loss.as_str(), coral), ("-5 FPS", vd::ACCENT_CORAL));
        assert!(delta_label(0.4).is_none());
        assert!(delta_label(-0.4).is_none());
    }

    #[test]
    fn every_blurb_is_plain_and_wraps_into_a_few_lines() {
        use crate::settings::SettingId;
        use larp_ui::primitives::{FramePacket, OutputSpec};
        use larp_ui::text::TextSystem;
        let mut packet = FramePacket::with_capacity();
        let mut text = TextSystem::new();
        packet.reset(OutputSpec::new(1920, 1080, 1), 1);
        let mut p = Painter::new(&mut packet, &mut text);
        for id in SettingId::ALL {
            for line in id.spec().blurb {
                assert!(!line.is_empty() && !line.contains("LARP_"), "{id:?}: {line}");
                let h = p.wrapped_height(line, 260.0 - 36.0, ty::CAPTION);
                assert!(h <= 5.0 * ty::CAPTION.line, "{id:?}: {line}");
            }
        }
    }

    #[test]
    fn the_tab_labels_fit_the_narrowest_window() {
        use larp_ui::primitives::{FramePacket, OutputSpec};
        use larp_ui::text::TextSystem;
        let mut packet = FramePacket::with_capacity();
        let mut text = TextSystem::new();
        packet.reset(OutputSpec::new(1280, 720, 1), 1);
        let mut p = Painter::new(&mut packet, &mut text);
        let width: f32 = Tab::ALL.iter().map(|tab| p.measure(tab.label(), ty::CAPTION, false) + 12.0).sum();
        assert!(width <= window(1024.0, 720.0).w - 2.0 * PAD, "{width}");
    }

    #[test]
    fn the_footer_buttons_hold_their_labels() {
        use larp_ui::primitives::{FramePacket, OutputSpec};
        use larp_ui::text::TextSystem;
        let mut packet = FramePacket::with_capacity();
        let mut text = TextSystem::new();
        packet.reset(OutputSpec::new(1920, 1080, 1), 1);
        let mut p = Painter::new(&mut packet, &mut text);
        for label in [FULL_MENU_LABEL, "Bug Bundle", EXIT_GAME_LABEL] {
            let w = p.measure(label, FOOTER_TYPE, false);
            assert!(w + 18.0 <= BUTTON_W, "{label} is {w:.0} wide");
        }
        assert!(bundle::BUTTON_LABEL.contains(bundle::HOTKEY));
    }

    #[test]
    fn f9_hud_shows_base_to_output_fps_split_specs_strip_and_local_bug_toast() {
        use crate::bundle::BundleNotice;
        use crate::line::Line;
        use crate::telemetry::{FgHealth, PerfStats, PerfStatus};

        let mut status = PerfStatus::default();
        status.fg = FgHealth::Active;
        status.fg_factor = 4;
        status.fg_name = "Skodar";
        status.specs = Line::format(format_args!("RTX 5090 | drv 621.01 | v0.7.0 | 3840x2160 | DLSS + Skodar 4x"));

        let stats = PerfStats {
            samples: 60,
            fps: 240.0,
            low1_fps: 200.0,
            frame_ms: 4.16,
            cpu_ms: 3.0,
            gpu_ms: Some(3.5),
            jitter_ms: 0.2,
        };
        let line = rate_line_with_status(&stats, &status);
        assert_eq!(line.as_str(), "60->240 FPS (4x) | 4.2 ms");
        assert_eq!(rate_line_with_status(&stats, &PerfStatus::default()).as_str(), "240 FPS | 4.2 ms");
        assert!(status.specs.as_str().contains("Skodar 4x"), "got: {}", status.specs.as_str());

        let msg = notice_message(
            ToastKind::Bundle(BundleNotice::saved("bug-repro-20261216.zip")),
            None,
            0,
            &Settings::defaults(),
        );
        assert!(msg.as_str().contains("bug-repro-20261216.zip"), "got: {}", msg.as_str());
        assert!(msg.as_str().contains("nothing is uploaded automatically"), "got: {}", msg.as_str());
    }

    fn mini_status(vram_used_gb: f32, vram_total_gb: f32, ram_used_gb: f32) -> PerfStatus {
        PerfStatus { vram_used_gb, vram_total_gb, ram_used_gb, ..PerfStatus::default() }
    }

    fn mini_stats(fps: f32, frame_ms: f32) -> PerfStats {
        PerfStats { samples: 60, fps, frame_ms, ..PerfStats::default() }
    }

    #[test]
    fn the_mini_pill_appends_compact_vram_and_ram_to_the_rate() {
        let generated = PerfStatus { fg: FgHealth::Active, fg_factor: 2, ..mini_status(14.2, 32.0, 18.4) };
        assert_eq!(
            rate_line_with_status(&mini_stats(131.0, 7.6), &generated).as_str(),
            "66->131 FPS (2x) | 7.6 ms | VRAM 14.2/32G | RAM 18.4G"
        );
        assert_eq!(
            rate_line_with_status(&mini_stats(65.0, 15.4), &mini_status(8.4, 11.8, 12.0)).as_str(),
            "65 FPS | 15.4 ms | VRAM 8.4/11.8G | RAM 12.0G"
        );
        assert_eq!(
            rate_line_with_status(&PerfStats::default(), &mini_status(14.2, 32.0, 18.4)).as_str(),
            "-- FPS | -- ms | VRAM 14.2/32G | RAM 18.4G"
        );
        for (total, shown) in [
            (32.0, "32G"),
            (31.96, "32G"),
            (24.04, "24G"),
            (16.0, "16G"),
            (0.97, "1G"),
            (31.4, "31.4G"),
            (23.94, "23.9G"),
            (11.8, "11.8G"),
            (0.5, "0.5G"),
        ] {
            let line = rate_line_with_status(&mini_stats(65.0, 15.4), &mini_status(0.0, total, 0.0));
            assert_eq!(line.as_str(), format!("65 FPS | 15.4 ms | VRAM 0.0/{shown}"), "{total}");
        }
    }

    #[test]
    fn the_mini_pill_leaves_out_vram_and_ram_it_has_no_reading_for() {
        let stats = mini_stats(65.0, 15.4);
        let bare = "65 FPS | 15.4 ms";
        assert_eq!(rate_line_with_status(&stats, &PerfStatus::default()).as_str(), bare);
        for total in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(rate_line_with_status(&stats, &mini_status(14.2, total, 0.0)).as_str(), bare, "total {total}");
            assert_eq!(
                rate_line_with_status(&stats, &mini_status(14.2, total, 18.4)).as_str(),
                "65 FPS | 15.4 ms | RAM 18.4G",
                "total {total}"
            );
        }
        for used in [-0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(rate_line_with_status(&stats, &mini_status(used, 32.0, 0.0)).as_str(), bare, "used {used}");
        }
        for ram in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                rate_line_with_status(&stats, &mini_status(14.2, 32.0, ram)).as_str(),
                "65 FPS | 15.4 ms | VRAM 14.2/32G",
                "ram {ram}"
            );
            assert_eq!(rate_line_with_status(&stats, &mini_status(14.2, 0.0, ram)).as_str(), bare, "ram {ram}");
        }
    }

    #[test]
    fn the_mini_pill_holds_its_widest_line_unclipped_at_1080p_1440p_and_4k() {
        use crate::host::DisplayInfo;
        use crate::settings::value;
        use crate::shell::OverlayShell;
        use crate::showcase::display_4k;
        use larp_ui::primitives::{FramePacket, OutputSpec};
        use larp_ui::text::TextSystem;

        let widest = "240->960 FPS (4x) | 104.2 ms | VRAM 123.4/127.5G | RAM 255.9G";
        let status = PerfStatus { fg: FgHealth::Active, fg_factor: 4, ..mini_status(123.4, 127.5, 255.9) };
        let stats = mini_stats(960.0, 104.2);
        assert_eq!(rate_line_with_status(&stats, &status).as_str(), widest);
        let launch = "66->131 FPS (2x) | 7.6 ms | VRAM 14.2/32G | RAM 18.4G";
        let mut packet = FramePacket::with_capacity();
        let mut text = TextSystem::new();
        for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
            let display = DisplayInfo { width, height, ..display_4k() };
            let boot = Settings::defaults().with(SettingId::PerfHud, value::HUD_COMPACT);
            let mut v = OverlayShell::new(boot, display, 0.0).view();
            v.hud_vis = 1.0;
            v.hud_morph = 0.0;
            v.stats = stats;
            v.status = status;
            packet.reset(OutputSpec::new(width, height, 1), 1);
            let mut p = Painter::new(&mut packet, &mut text);
            let line = p.measure(widest, ty::CAPTION, true);
            assert!(line > p.measure(launch, ty::CAPTION, true), "{width}x{height}");
            let r = hud_footprint(&mut p, &v).expect("a shown pill has a footprint");
            let rate = rate_line(&stats);
            if classic_counter() {
                let text = rate_line_with_status(&stats, &status);
                assert!(r.w >= p.measure(text.as_str(), HUD_TEXT, true));
                assert_eq!(r.h, 32.0);
                assert_eq!(r.right(), p.full_w() - HUD_MARGIN);
            } else {
                assert!(r.w >= p.measure(rate.as_str(), ty::LABEL, true) + 36.0, "{width}x{height}: the pill is narrower than its line and padding");
                assert_eq!(r.h, HUD_COMPACT_H, "{width}x{height}: the line wrapped");
                assert_eq!((r.x, r.y), (HUD_MARGIN, HUD_MARGIN), "{width}x{height}");
            }
            assert!(r.right() <= p.full_w() - HUD_MARGIN, "{width}x{height}: {} of {}", r.right(), p.full_w());
            overlay(&mut p, &v);
            assert!(p.error().is_none(), "{width}x{height}");
        }
    }

    #[test]
    fn every_device_has_a_glyph_for_every_cue() {
        for d in [Device::Xbox, Device::PlayStation, Device::Keyboard] {
            let faces: Vec<_> = CUES.iter().map(|&c| glyph_for(d, c)).collect();
            for (i, a) in faces.iter().enumerate() {
                for b in &faces[i + 1..] {
                    assert_ne!(a, b, "{d:?}");
                }
            }
        }
    }
}
