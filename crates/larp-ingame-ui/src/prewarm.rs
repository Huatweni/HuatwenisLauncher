use core::fmt::Write;

use larp_ui::primitives::Rect;
use larp_ui::theme::{Rgba, TypeToken, vd};
use larp_ui::views::Painter;

use crate::line::Line;

pub const COMPILING: &str = "COMPILING SHADERS";
pub const LOADING: &str = "COMPILING SHADERS";
pub const FADE_S: f64 = 0.22;
/// Each progress update glides the bar from where it is to the new value over
/// this long, easing out, so frequent small updates read as one continuous motion.
pub const FILL_GLIDE_S: f64 = 0.85;
/// The last stretch to 100% is quicker so the screen does not linger.
const FILL_FINISH_S: f64 = 0.35;
const PULSE_S: f64 = 1.4;
const WARM: &str = "0123456789,/% ";

/// Set in Montserrat ([`Painter::set_display_font`]).
pub const HEADING: TypeToken = TypeToken { size: 26.0, line: 32.0, semibold: true };
pub const PERCENT: TypeToken = TypeToken { size: 14.0, line: 18.0, semibold: true };
pub const PILL_TEXT: TypeToken = TypeToken { size: 12.0, line: 16.0, semibold: true };

pub const BAR_W: f32 = 540.0;
pub const BAR_H: f32 = 6.0;
pub const BAR_RADIUS: f32 = 3.0;
pub const SIDE_MARGIN: f32 = 48.0;
pub const HEADING_GAP: f32 = 62.0;
pub const READOUT_GAP: f32 = 14.0;
pub const BAR_CENTER_Y: f32 = 0.5;

pub const HEADING_INK: Rgba = Rgba::hex(0xFFFFFF).with_alpha(245);
pub const SHADOW: Rgba = Rgba::hex(0x000000).with_alpha(71);
pub const TRACK: Rgba = Rgba::hex(0xFFFFFF).with_alpha(22);
pub const TRACK_EDGE: Rgba = Rgba::hex(0xFFFFFF).with_alpha(30);
/// Huatweni teal into sakura pink, the launcher's colours.
pub const FILL: Rgba = Rgba::hex(0x5EF0E2);
pub const FILL_MID: Rgba = Rgba::hex(0xA9E4EC);
pub const FILL_END: Rgba = Rgba::hex(0xFFB3CF);
pub const PERCENT_INK: Rgba = Rgba::hex(0xFFFFFF).with_alpha(230);
pub const COUNT_INK: Rgba = Rgba::hex(0xFFFFFF).with_alpha(173);
pub const PULSE: Rgba = Rgba::hex(0xFFFFFF).with_alpha(200);
pub const PILL_PLATE: Rgba = Rgba::hex(0x101318).with_alpha(252);

pub const PILL_TOP: f32 = 6.0;
pub const PILL_H: f32 = 26.0;
const PILL_PAD: f32 = 12.0;
const PILL_GAP: f32 = 10.0;
const PILL_BAR_W: f32 = 120.0;
const PILL_BAR_H: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrewarmLook {
    Boot,
    Banner,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrewarmReport {
    pub made: u64,
    pub of: u64,
    pub loading_cache: bool,
    pub look: Option<PrewarmLook>,
}

impl PrewarmReport {
    pub const IDLE: PrewarmReport = PrewarmReport { made: 0, of: 0, loading_cache: false, look: None };

    pub fn active(made: u64, of: u64, loading_cache: bool, look: PrewarmLook) -> Self {
        Self { made, of, loading_cache, look: Some(look) }
    }
}

pub fn percent(made: u64, of: u64) -> Option<u8> {
    if of == 0 {
        return None;
    }
    if made >= of {
        return Some(100);
    }
    let rounded = (u128::from(made) * 100 + u128::from(of) / 2) / u128::from(of);
    Some(rounded.min(99) as u8)
}

pub fn fraction(made: u64, of: u64) -> f32 {
    if of == 0 { 0.0 } else { (made.min(of) as f64 / of as f64) as f32 }
}

pub fn grouped(n: u64) -> Line<32> {
    let mut digits = [0u8; 20];
    let mut len = 0;
    let mut rest = n;
    loop {
        digits[len] = b'0' + (rest % 10) as u8;
        len += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let mut out = Line::new();
    for i in (0..len).rev() {
        let _ = out.write_char(digits[i] as char);
        if i > 0 && i % 3 == 0 {
            let _ = out.write_char(',');
        }
    }
    out
}

pub fn count_line(made: u64, of: u64) -> Line<48> {
    if of == 0 {
        return Line::new();
    }
    let (made, of) = (grouped(made.min(of)), grouped(of));
    Line::format(format_args!("{} / {}", made.as_str(), of.as_str()))
}

pub fn percent_line(made: u64, of: u64) -> Line<8> {
    match percent(made, of) {
        Some(p) => Line::format(format_args!("{p}%")),
        None => Line::new(),
    }
}

pub fn upper(s: &str) -> Line<96> {
    let mut out = Line::new();
    for c in s.chars().flat_map(char::to_uppercase) {
        if out.write_char(c).is_err() {
            break;
        }
    }
    out
}

fn smoothstep(k: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

#[derive(Clone, Copy, Debug)]
pub struct Prewarm {
    latest: PrewarmReport,
    latched: PrewarmReport,
    level_from: f32,
    level_to: f32,
    level_at: f64,
    fill_from: f32,
    fill_to: f32,
    fill_at: f64,
    fill_dur: f64,
    titles: [Line<96>; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct PrewarmView {
    pub t: f64,
    pub level: f32,
    pub look: PrewarmLook,
    pub made: u64,
    pub of: u64,
    pub fill: f32,
    pub finished_for: f64,
    pub title: Line<96>,
    pub reduce_motion: bool,
}

impl Prewarm {
    pub fn new(t: f64) -> Self {
        Self {
            latest: PrewarmReport::IDLE,
            latched: PrewarmReport::IDLE,
            level_from: 0.0,
            level_to: 0.0,
            level_at: t,
            fill_from: 0.0,
            fill_to: 0.0,
            fill_at: t,
            fill_dur: FILL_GLIDE_S,
            titles: [upper(COMPILING), upper(LOADING)],
        }
    }

    pub fn set_titles(&mut self, compiling: &str, loading: &str) {
        self.titles = [upper(compiling), upper(loading)];
    }

    pub fn latest(&self) -> PrewarmReport {
        self.latest
    }

    pub fn level(&self, t: f64) -> f32 {
        if self.level_from == self.level_to {
            return self.level_to;
        }
        let span = FADE_S * f64::from((self.level_to - self.level_from).abs());
        let k = smoothstep((t - self.level_at) / span.max(1e-6));
        self.level_from + (self.level_to - self.level_from) * k as f32
    }

    pub fn fill(&self, t: f64) -> f32 {
        let k = ((t - self.fill_at) / self.fill_dur.max(1e-6)).clamp(0.0, 1.0);
        if self.fill_from == self.fill_to || k >= 1.0 {
            return self.fill_to;
        }
        // Ease-out cubic: starts moving at once, settles softly.
        let e = 1.0 - (1.0 - k).powi(3);
        self.fill_from + (self.fill_to - self.fill_from) * e as f32
    }

    fn glide_fill(&mut self, target: f32, t: f64, dur: f64) {
        self.fill_from = self.fill(t);
        self.fill_to = target;
        self.fill_at = t;
        self.fill_dur = dur;
    }

    fn fade(&mut self, target: f32, t: f64, instant: bool) {
        if instant {
            self.level_from = target;
            self.level_to = target;
            self.level_at = t;
        } else if self.level_to != target {
            self.level_from = self.level(t);
            self.level_to = target;
            self.level_at = t;
        }
    }

    fn snap_fill(&mut self, value: f32, t: f64) {
        self.fill_dur = 0.0;
        self.fill_from = value;
        self.fill_to = value;
        self.fill_at = t;
    }

    pub fn set(&mut self, report: PrewarmReport, t: f64, instant: bool) {
        self.latest = report;
        let Some(look) = report.look else {
            self.fade(0.0, t, instant);
            return;
        };
        let level = self.level(t);
        let switching = self.latched.look != Some(look);
        if switching && level > 0.0 {
            self.fade(0.0, t, instant);
            if self.level(t) > 0.0 {
                return;
            }
        }
        let target = fraction(report.made, report.of);
        let fresh = switching || (self.level_to == 0.0 && self.level(t) == 0.0);
        // A new batch: the made count went back.
        let restarted = report.made < self.latched.made;
        if fresh || instant || restarted {
            self.snap_fill(target, t);
        } else if target > self.fill_to {
            // Reach the endpoint before even an immediate fade-out completes.
            self.glide_fill(target, t, if target == 1.0 { FADE_S * 0.4 } else { FILL_GLIDE_S });
        } else if target < self.fill_to {
            // A grown total: follow the real fraction down, quickly and smoothly,
            // so the bar never shows more done than is done.
            self.glide_fill(target, t, FILL_FINISH_S);
        }
        self.latched = report;
        self.fade(1.0, t, instant);
    }

    pub fn idle(&self, t: f64) -> bool {
        self.latest.look.is_none() && self.level_to == 0.0 && self.level(t) <= 0.0
    }

    pub fn view(&self, t: f64, reduce_motion: bool) -> Option<PrewarmView> {
        let level = self.level(t);
        let look = self.latched.look?;
        if level <= 0.0 {
            return None;
        }
        Some(PrewarmView {
            t,
            level,
            look,
            made: self.latched.made,
            of: self.latched.of,
            fill: self.fill(t),
            finished_for: (t - self.fill_at - self.fill_dur).max(0.0),
            title: self.titles[usize::from(self.latched.loading_cache)],
            reduce_motion,
        })
    }
}

pub fn bar_width(full_w: f32) -> f32 {
    BAR_W.min(full_w - 2.0 * SIDE_MARGIN).max(1.0)
}

pub fn boot_bar(full_w: f32, full_h: f32) -> Rect {
    let w = bar_width(full_w);
    Rect::new((full_w - w) * 0.5, (full_h * BAR_CENTER_Y - BAR_H * 0.5).round(), w, BAR_H)
}

fn pulse(v: &PrewarmView, bar: Rect) -> Rect {
    let w = bar.w * 0.28;
    let phase = if v.reduce_motion { 0.5 } else { ((v.t / PULSE_S).fract()) as f32 };
    Rect::new(bar.x - w + (bar.w + w) * phase, bar.y, w, bar.h)
}

fn track_and_fill(p: &mut Painter, v: &PrewarmView, bar: Rect, radius: f32) {
    p.rect(bar, TRACK, radius);
    p.border(bar, TRACK_EDGE, 1.0, radius, None);
    if v.of == 0 {
        let edge = PULSE.with_alpha(0);
        p.push_clip(bar);
        p.gradient(pulse(v, bar), [edge, FILL_MID, edge], 90.0, radius);
        p.pop_clip();
        return;
    }
    if v.fill > 0.0 {
        p.rect(Rect::new(bar.x, bar.y, bar.w*v.fill, bar.h), FILL, radius);
    }
}

fn complete(v: &PrewarmView) -> bool {
    v.of > 0 && v.made >= v.of && v.fill >= 1.0
}

// Coordinates relative to the paws. Mirror the leading cat as it turns.
fn cat(p: &mut Painter, x: f32, floor: f32, facing: f32, phase: f32, sit: f32, black: bool) {
    let coat = Rgba::hex(if black { 0x141421 } else { 0xfffcf8 });
    let far = Rgba::hex(if black { 0x474658 } else { 0xb9c2d6 });
    let eye = Rgba::hex(if black { 0xffdb79 } else { 0x202136 });
    let mut draw = |dx: f32, dy: f32, w: f32, h: f32, color| {
        let w = w * facing.abs();
        p.rect(Rect::new(x + dx * facing - w * 0.5, floor + dy, w, h), color, 0.5 * w.min(h));
    };
    let walk = 1.0 - sit;
    let back = -14.0 - 1.7 * phase.sin().abs() * walk;
    for i in 0..15 {
        let k = i as f32 / 14.0;
        let y = back + 2.0 - 13.0 * k * walk + 9.0 * k * sit;
        draw(-9.0 - 13.0 * k + (phase * 0.5 - k * 3.0).sin() * k * 3.0, y, 4.0, 4.0, coat);
    }
    for (side, color) in [(-1.0, far), (1.0, coat)] {
        for leg in [-1.0, 1.0] {
            let stride = side * leg * walk;
            let lift = (stride * phase.cos()).max(0.0) * 4.0;
            for i in 0..6 {
                let t = i as f32 / 5.0;
                let dx = leg * 7.0 + side + stride * t * phase.sin() * 6.0;
                draw(dx, (back + 4.0) * (1.0 - t) - (4.0 + lift) * t, 4.5, 4.0, color);
            }
        }
    }
    draw(-1.0 - 3.0 * sit, back, 23.0 - sit * 7.0, 12.0 + sit * 6.0, coat);
    draw(5.0, back - sit * 4.0, 12.0, 12.0 + sit * 4.0, coat);
    let head = back - 6.0 - sit * 4.0;
    draw(11.0, head, 17.0, 14.0, coat);
    for ear in [5.0, 16.0] {
        for i in 0..4 {
            draw(ear, head - 4.0 + i as f32, 2.0 + 1.4 * i as f32, 4.0, coat);
        }
        draw(ear, head - 2.0, 2.2, 3.0, Rgba::hex(0xf19aa7));
    }
    draw(14.5, head + 4.0, 2.6 + sit * 1.6, 3.6 - sit * 2.0, eye);
    draw(19.0, head + 7.0, 3.0, 2.6, Rgba::hex(0xff889a));
    draw(8.0, head + 12.0, 10.0, 2.0, if black { FILL } else { FILL_END });
}

fn cats(p: &mut Painter, v: &PrewarmView, bar: Rect) {
    let progress = if !complete(v) { 0.0 } else if v.reduce_motion { 1.0 } else { v.finished_for as f32 };
    let sit = (progress / 0.45).min(1.0);
    let phase = if v.reduce_motion { 0.0 } else { (v.t * 12.0) as f32 };
    let center = bar.x + 48.0 + (bar.w - 96.0) * v.fill;
    let gap = 24.0 - 3.5 * sit;
    cat(p, center - gap, bar.y, 1.0, phase, sit, true);
    cat(p, center + gap, bar.y, (sit * std::f32::consts::PI).cos(), phase + 1.6, sit, false);
    if sit == 1.0 {
        let red = Rgba::hex(0xff334f);
        let y = bar.y - 46.0 + 4.0 * (1.0 - (progress - 0.45) / 0.25).max(0.0);
        for side in [-1.0, 1.0] {
            p.rect(Rect::new(center + 3.0 * side - 4.0, y, 8.0, 8.0), red, 4.0);
        }
        for i in 0..7 {
            let half = 7.0 - i as f32;
            p.rect(Rect::new(center - half, y + 4.0 + i as f32, half * 2.0, 2.0), red, 1.0);
        }
    }
}

pub fn paint_boot(p: &mut Painter, v: &PrewarmView) {
    let (fw, fh) = (p.full_w(), p.full_h());
    p.set_display_font(true);
    p.measure(WARM, PERCENT, true);
    p.set_display_font(false);
    p.set_opacity(v.level);
    let bar = boot_bar(fw, fh);
    let cx = fw * 0.5;
    p.set_display_font(true);
    let heading = v.title.as_str();
    let baseline = bar.y - HEADING_GAP;
    let ink = if v.reduce_motion { 245 } else { (215.0 + 40.0 * (0.5 + 0.5 * (v.t * 2.2).sin())) as u8 };
    p.text_center(heading, cx + 1.0, baseline + 1.0, HEADING, SHADOW);
    p.text_center(heading, cx, baseline, HEADING, HEADING_INK.with_alpha(ink));
    track_and_fill(p, v, bar, BAR_RADIUS);
    cats(p, v, bar);
    if v.of > 0 {
        let readout = bar.bottom() + READOUT_GAP + PERCENT.size * 0.72;
        let n = if complete(v) { 100 } else { ((v.fill * 100.0).floor() as u64).min(99) };
        let pct = percent_line(n,100);
        p.text_center(pct.as_str(), cx, readout, PERCENT, PERCENT_INK);
    }
    p.set_display_font(false);
    p.set_opacity(1.0);
}

pub fn pill_rect(p: &mut Painter, v: &PrewarmView) -> Rect {
    let title = p.measure(v.title.as_str(), PILL_TEXT, false);
    let pct = p.measure("100%", PILL_TEXT, true);
    let w = (PILL_PAD * 2.0 + title + PILL_GAP + PILL_BAR_W + PILL_GAP + pct).min(p.full_w() - 2.0 * PILL_PAD);
    Rect::new((p.full_w() - w) * 0.5, PILL_TOP, w, PILL_H)
}

pub fn paint_banner(p: &mut Painter, v: &PrewarmView) {
    p.set_display_font(true);
    p.measure(WARM, PILL_TEXT, true);
    let r = pill_rect(p, v);
    p.set_opacity(v.level);
    p.rect(r, PILL_PLATE, r.h * 0.5);
    p.border(r, vd::BORDER_CONTROL, 1.0, r.h * 0.5, None);
    p.push_clip(r);
    let baseline = r.y + r.h * 0.5 + PILL_TEXT.size * 0.36;
    let x = r.x + PILL_PAD;
    let title_w = p.text(v.title.as_str(), x, baseline, PILL_TEXT, HEADING_INK, false);
    let bar = Rect::new(x + title_w + PILL_GAP, (r.y + (r.h - PILL_BAR_H) * 0.5).round(), PILL_BAR_W, PILL_BAR_H);
    track_and_fill(p, v, bar, PILL_BAR_H * 0.5);
    let pct = percent_line(v.made, v.of);
    p.text(pct.as_str(), bar.right() + PILL_GAP, baseline, PILL_TEXT, PERCENT_INK, true);
    p.pop_clip();
    p.set_display_font(false);
    p.set_opacity(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_round_to_nearest_and_never_claim_done_early() {
        assert_eq!(percent(58_565, 60_620), Some(97));
        assert_eq!(percent(25_460, 60_620), Some(42));
        assert_eq!(percent(60_619, 60_620), Some(99));
        assert_eq!(percent(60_620, 60_620), Some(100));
        assert_eq!(percent(70_000, 60_620), Some(100));
        assert_eq!(percent(0, 60_620), Some(0));
        assert_eq!(percent(0, 0), None);
        assert_eq!(percent(u64::MAX - 1, u64::MAX), Some(99));
        assert_eq!(fraction(5, 0), 0.0);
        assert_eq!(fraction(9, 3), 1.0);
    }

    #[test]
    fn counts_are_grouped_by_thousands_in_a_fixed_buffer() {
        assert_eq!(grouped(0).as_str(), "0");
        assert_eq!(grouped(999).as_str(), "999");
        assert_eq!(grouped(1_000).as_str(), "1,000");
        assert_eq!(grouped(58_565).as_str(), "58,565");
        assert_eq!(grouped(1_234_567).as_str(), "1,234,567");
        assert_eq!(grouped(u64::MAX).as_str(), "18,446,744,073,709,551,615");
        assert_eq!(count_line(58_565, 60_620).as_str(), "58,565 / 60,620");
        assert_eq!(count_line(70_000, 60_620).as_str(), "60,620 / 60,620");
        assert_eq!(percent_line(58_565, 60_620).as_str(), "97%");
        assert_eq!(count_line(0, 0).as_str(), "");
        assert_eq!(percent_line(0, 0).as_str(), "");
    }

    #[test]
    fn headings_are_uppercased_without_allocating_and_keep_their_translation() {
        assert_eq!(upper("Compiling pipelines").as_str(), "COMPILING PIPELINES");
        assert_eq!(upper("Компиляция шейдеров").as_str(), "КОМПИЛЯЦИЯ ШЕЙДЕРОВ");
        assert_eq!(upper("Kompilacja shaderów").as_str(), "KOMPILACJA SHADERÓW");
        let p = Prewarm::new(0.0);
        assert_eq!(p.titles[0].as_str(), COMPILING);
        assert_eq!(p.titles[1].as_str(), LOADING);
    }

    fn boot(made: u64, of: u64) -> PrewarmReport {
        PrewarmReport::active(made, of, false, PrewarmLook::Boot)
    }

    #[test]
    fn only_a_finished_batch_can_sit_and_restart_resets_the_pose() {
        let mut p = Prewarm::new(0.0);
        for n in [0, 48, 99, 100, 0] {
            p.set(boot(n, 100), 0.0, true);
            let v = p.view(1.0, true).unwrap();
            assert_eq!(complete(&v), n == 100);
        }
        p.set(boot(u64::MAX - 1, u64::MAX), 2.0, true);
        assert!(!complete(&p.view(3.0, true).unwrap()));
    }

    #[test]
    fn the_screen_fades_in_and_out_over_220_ms_and_then_rests_idle() {
        let mut p = Prewarm::new(0.0);
        assert!(p.idle(0.0) && p.view(0.0, false).is_none());
        p.set(boot(100, 1_000), 1.0, false);
        assert!(!p.idle(1.0));
        let mid = p.level(1.0 + FADE_S * 0.5);
        assert!(mid > 0.2 && mid < 0.8, "{mid}");
        assert_eq!(p.level(1.0 + FADE_S + 1e-3), 1.0);
        p.set(PrewarmReport::IDLE, 2.0, false);
        assert!(!p.idle(2.0 + FADE_S * 0.5));
        let fading = p.view(2.0 + FADE_S * 0.5, false).expect("still fading");
        assert_eq!((fading.made, fading.of, fading.look), (100, 1_000, PrewarmLook::Boot), "the fade keeps the last layout");
        assert!(p.idle(2.0 + FADE_S + 1e-3));
        assert!(p.view(2.0 + FADE_S + 1e-3, false).is_none());
    }

    #[test]
    fn reduce_motion_snaps_both_the_fade_and_the_fill() {
        let mut p = Prewarm::new(0.0);
        p.set(boot(100, 1_000), 1.0, true);
        assert_eq!(p.level(1.0), 1.0);
        p.set(boot(900, 1_000), 1.1, true);
        assert_eq!(p.fill(1.1), 0.9);
        p.set(PrewarmReport::IDLE, 1.2, true);
        assert!(p.idle(1.2));
    }

    #[test]
    fn the_fill_eases_toward_progress_and_snaps_when_done_or_restarted() {
        let mut p = Prewarm::new(0.0);
        p.set(boot(0, 1_000), 0.0, false);
        assert_eq!(p.fill(0.0), 0.0);
        p.set(boot(500, 1_000), 1.0, false);
        let eased = p.fill(1.0 + FILL_GLIDE_S * 0.25);
        assert!(eased > 0.15 && eased < 0.45, "{eased}");
        assert_eq!(p.fill(3.0), 0.5);
        p.set(boot(600, 2_000), 3.0, false);
        assert!(p.fill(3.1) < 0.5 && p.fill(3.1) > 0.3, "a grown total glides down, never snaps");
        assert_eq!(p.fill(3.5), 0.3, "and never shows more done than is done");
        p.set(boot(1_400, 2_000), 4.0, false);
        assert!(p.fill(4.1) > 0.3 && p.fill(4.1) < 0.7);
        p.set(boot(2_000, 2_000), 5.0, false);
        assert!(p.fill(5.0) < 1.0, "the finish glides");
        p.set(PrewarmReport::IDLE, 5.0, false);
        assert_eq!(p.view(5.0 + FADE_S * 0.5, false).unwrap().fill, 1.0, "full before fade-out");
        assert_eq!(p.fill(6.0), 1.0, "and lands on full");
        p.set(boot(10, 2_000), 7.0, false);
        assert_eq!(p.fill(7.0), 0.005, "a new batch restarts the bar");
    }

    #[test]
    fn a_look_change_fades_the_boot_screen_out_before_the_banner_comes_in() {
        let mut p = Prewarm::new(0.0);
        p.set(boot(10, 100), 0.0, true);
        p.set(PrewarmReport::active(50, 100, false, PrewarmLook::Banner), 1.0, false);
        let v = p.view(1.0 + FADE_S * 0.5, false).expect("fading boot screen");
        assert_eq!(v.look, PrewarmLook::Boot);
        p.set(PrewarmReport::active(50, 100, false, PrewarmLook::Banner), 1.0 + FADE_S + 1e-3, false);
        p.set(PrewarmReport::active(50, 100, false, PrewarmLook::Banner), 1.0 + 3.0 * FADE_S, false);
        let v = p.view(1.0 + 3.0 * FADE_S, false).expect("banner");
        assert_eq!(v.look, PrewarmLook::Banner);
        assert_eq!(v.level, 1.0);
    }

    #[test]
    fn the_bar_stays_on_screen_on_narrow_and_ultrawide_outputs() {
        for (w, h) in [(1920.0, 1080.0), (2560.0 * 1080.0 / 1440.0, 1080.0), (3440.0 * 1080.0 / 1440.0, 1080.0), (480.0, 1080.0)] {
            let bar = boot_bar(w, h);
            assert!(bar.x >= SIDE_MARGIN - 0.01 && bar.right() <= w - SIDE_MARGIN + 0.01, "{w}: {bar:?}");
            assert!((bar.x + bar.w * 0.5 - w * 0.5).abs() < 0.01);
            assert!(bar.w <= BAR_W);
            assert_eq!(bar.y + bar.h * 0.5, h * 0.5);
        }
    }
}
