//! The 2.0 widget kit: slanted textured buttons, switches, steppers, sliders, segmented
//! choices, cards, menus and status marks. Every widget registers its own hit and focus ring.
//!
//! Colours: use only the tokens below. The active theme recolours them after layout
//! (`theme_picker::apply`), so a page painted with them follows every theme.
use super::paint::*;
use super::*;

pub(crate) use super::paint::LINE;
pub(crate) const BG: Rgba = BASE;
pub(crate) const SURFACE: Rgba = PANEL;
/// Maps to the theme's "raised" colour.
pub(crate) const SURFACE_HI: Rgba = Rgba::hex(0x232c4a);
pub(crate) const TEXT: Rgba = WHITE;
pub(crate) const TEXT_DIM: Rgba = SUB;
pub(crate) const TEXT_MUTE: Rgba = SUB.with_alpha(150);
pub(crate) const ACCENT: Rgba = CYAN;
pub(crate) const ON_ACCENT: Rgba = DARK;
pub(crate) const OK: Rgba = Rgba::hex(0x5be49b);
pub(crate) const WARN: Rgba = AMBER;
pub(crate) const BAD: Rgba = PINK;

/// How far a slanted edge leans, as a share of the height.
const SLANT: f32 = 0.24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tone {
    /// Solid light fill, dark label: the one action that matters on a page.
    Primary,
    /// Raised fill.
    Secondary,
    /// Outline only.
    Ghost,
    /// Red-tinted, for removing or resetting things.
    Danger,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Size {
    Display,
    Title,
    H,
    Body,
    Small,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ink {
    Main,
    Dim,
    Mute,
    Accent,
    Ok,
    Warn,
    Bad,
    OnAccent,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Check {
    Ok,
    Warn,
    Bad,
    Pending,
}

pub(crate) fn tok(size: Size) -> TypeToken {
    let (size, semibold) = match size {
        Size::Display => (34., true),
        Size::Title => (26., true),
        Size::H => (18., true),
        Size::Body => (15., false),
        Size::Small => (12.5, false),
    };
    TypeToken {
        size,
        line: size * 1.4,
        semibold,
    }
}
pub(crate) fn bold(size: f32) -> TypeToken {
    TypeToken {
        size,
        line: size * 1.4,
        semibold: true,
    }
}
pub(crate) fn ink(i: Ink) -> Rgba {
    match i {
        Ink::Main => TEXT,
        Ink::Dim => TEXT_DIM,
        Ink::Mute => TEXT_MUTE,
        Ink::Accent => ACCENT,
        Ink::Ok => OK,
        Ink::Warn => WARN,
        Ink::Bad => BAD,
        Ink::OnAccent => ON_ACCENT,
    }
}
/// Cut `s` with an ellipsis so it fits `w`.
pub(crate) fn clip_text(p: &mut Painter, s: &str, w: f32, token: TypeToken) -> String {
    if p.measure(s, token, false) <= w {
        return s.to_string();
    }
    let mut t: String = s.chars().take(200).collect();
    while !t.is_empty() && p.measure(&t, token, false) > w - 12. {
        t.pop();
    }
    t.push('…');
    t
}

/// A parallelogram leaning right ("/" edges). `under` is the colour behind it: the cut
/// corners are painted with it, so it must match what is drawn there.
pub(crate) fn slant(p: &mut Painter, r: Rect, color: Rgba, under: Rgba) {
    p.rect(r, color, 0.);
    cut(p, r, under);
}
/// Cut a rectangle's top-left and bottom-right corners into slants, painting `under`.
pub(crate) fn cut(p: &mut Painter, r: Rect, under: Rgba) {
    let k = (r.h * SLANT).round();
    // Top-left corner: the inner half of a down-pointing triangle centred on the left edge.
    p.shape(Rect::new(r.x - k, r.y, 2. * k, r.h), Shape::TriangleDown, under);
    // Bottom-right corner: the inner half of an up-pointing triangle on the right edge.
    p.shape(Rect::new(r.right() - k, r.y, 2. * k, r.h), Shape::TriangleUp, under);
    // The triangles' tips leave the rectangle's soft edge showing at the two kept corners.
    p.rect(Rect::new(r.x - 2., r.bottom() - 5., 2., 6.), under, 0.);
    p.rect(Rect::new(r.right(), r.y - 1., 2., 6.), under, 0.);
}
/// The fine diagonal hatch that gives buttons their texture, parallel to the slanted edges.
/// `from` is where (0..1 across the width) the hatch starts; it fades in towards the right.
pub(crate) fn hatch(p: &mut Painter, r: Rect, color: Rgba, from: f32, strength: f32) {
    let k = (r.h * SLANT).round();
    let pitch = 4.;
    let start = r.x + r.w * from;
    let mut x = start;
    while x + k < r.right() - k * 0.5 {
        let t = ((x - start) / (r.right() - start)).clamp(0., 1.);
        let a = strength * (0.25 + 0.75 * t);
        p.segment([x, r.bottom() - 1.], [x + k, r.y + 1.], 1., color.alpha(a));
        x += pitch;
    }
}
fn sheen(p: &mut Painter, r: Rect, a: f32) {
    p.gradient(
        Rect::new(r.x, r.y, r.w, r.h * 0.55),
        [
            Rgba::hex(0xffffff).alpha(a),
            Rgba::hex(0xffffff).alpha(a * 0.35),
            Rgba::hex(0xffffff).alpha(0.),
        ],
        90.,
        0.,
    );
}

impl AppState {
    fn kspring(&mut self, id: u32, ch: u32, target: f32, token: SpringToken) -> f32 {
        let key = 0x4000_0000 + (ch << 24) + (id & 0x00ff_ffff);
        self.spring(key, target, target, token)
    }
    pub(crate) fn hot(&self, id: u32) -> bool {
        self.highlighted(id)
    }
    fn pressed(&self, id: u32) -> bool {
        self.down.is_some_and(|(d, _)| d == id)
    }
    /// 0..1 hover amount, eased.
    pub(crate) fn hover_t(&mut self, id: u32) -> f32 {
        let on = if self.highlighted(id) { 1. } else { 0. };
        self.kspring(id, 1, on, SPRING_FOCUS)
    }
    pub(crate) fn text(&mut self, p: &mut Painter, s: &str, x: f32, y: f32, size: Size, i: Ink) {
        p.text(s, x, y, tok(size), ink(i), false);
    }
    pub(crate) fn heading(&mut self, p: &mut Painter, x: f32, y: f32, s: &str) {
        p.text(s, x, y, tok(Size::Title), TEXT, false);
    }
    /// A slanted, textured button over `under` (BG unless it sits on a card).
    pub(crate) fn btn(&mut self, p: &mut Painter, id: u32, r: Rect, label: &str, tone: Tone) {
        self.btn_on(p, id, r, label, tone, BG)
    }
    pub(crate) fn btn_on(
        &mut self,
        p: &mut Painter,
        id: u32,
        r: Rect,
        label: &str,
        tone: Tone,
        under: Rgba,
    ) {
        let h = self.hover_t(id);
        let r = if self.pressed(id) { r.inset(1., 1.) } else { r };
        let text = match tone {
            Tone::Primary => {
                p.rect(r, TEXT, 0.);
                p.rect(r, ACCENT.alpha(0.14 * h), 0.);
                ON_ACCENT
            }
            Tone::Secondary => {
                p.rect(r, SURFACE_HI, 0.);
                p.rect(r, TEXT.alpha(0.05 + 0.08 * h), 0.);
                TEXT
            }
            Tone::Ghost => {
                p.rect(r, LINE, 0.);
                p.rect(r, TEXT.alpha(0.25 * h), 0.);
                TEXT
            }
            Tone::Danger => {
                p.rect(r, BAD.alpha(0.20 + 0.12 * h), 0.);
                BAD
            }
        };
        if tone == Tone::Ghost {
            // The inner fill, cut with the outline colour, leaves a slanted 1.5 px outline.
            let inner = r.inset(1.5, 1.5);
            p.rect(inner, under, 0.);
            p.rect(inner, TEXT.alpha(0.04 * h), 0.);
            cut(p, inner, LINE);
        } else {
            sheen(p, r, if tone == Tone::Primary { 0.16 } else { 0.07 });
            let hatch_c = if tone == Tone::Primary { ON_ACCENT } else { TEXT };
            if r.w >= 90. {
                hatch(p, r, hatch_c, 0.62, 0.10 + 0.06 * h);
            }
        }
        cut(p, r, under);
        let size = (r.h * 0.36).clamp(13., 24.);
        let token = bold(size);
        let t = clip_text(p, label, r.w - r.h * 0.9, token);
        p.text_center(&t, r.x + r.w * 0.5, r.y + r.h * 0.5 + size * 0.36, token, text);
        if id != 0 {
            p.hit(id, Part::Button, r);
            self.ring(p, id, r);
        }
    }
    /// A plain rounded button for dense rows (menus, list actions).
    pub(crate) fn chip(&mut self, p: &mut Painter, id: u32, r: Rect, label: &str, on: bool) {
        let h = self.hover_t(id);
        p.rect(r, if on { TEXT } else { SURFACE_HI }, 6.);
        if !on {
            p.rect(r, TEXT.alpha(0.05 + 0.07 * h), 6.);
        }
        let token = bold(13.5);
        let t = clip_text(p, label, r.w - 16., token);
        p.text_center(&t, r.x + r.w * 0.5, r.y + r.h * 0.5 + 5., token, if on { ON_ACCENT } else { TEXT });
        if id != 0 {
            p.hit(id, Part::Button, r);
            self.ring(p, id, r);
        }
    }
    /// Keyboard and gamepad focus ring (pointer hover is shown by the widgets themselves).
    pub(crate) fn ring(&mut self, p: &mut Painter, id: u32, r: Rect) {
        if self.mode == InputMode::Pointer || !self.highlighted(id) {
            return;
        }
        p.border(r.inset(-3., -3.), ACCENT, 2., 8., Some((ACCENT.alpha(0.22), 6.)));
    }
    /// An on/off switch, 46 x 24.
    pub(crate) fn switch(&mut self, p: &mut Painter, id: u32, x: f32, y: f32, on: bool) {
        self.switch_draw(p, id, x, y, on);
        if id != 0 {
            let r = Rect::new(x, y, 46., 24.);
            p.hit(id, Part::Toggle, r.inset(-4., -6.));
            self.ring(p, id, r);
        }
    }
    /// The switch without its hit (for rows that register the whole row).
    pub(crate) fn switch_draw(&mut self, p: &mut Painter, id: u32, x: f32, y: f32, on: bool) {
        let t = self.kspring(id, 2, if on { 1. } else { 0. }, SPRING_TOGGLE);
        let h = self.hover_t(id);
        let r = Rect::new(x, y, 46., 24.);
        p.rect(r, SURFACE_HI, 12.);
        p.rect(r, TEXT.alpha(0.08 * h * (1. - t)), 12.);
        p.border(r, LINE, 1., 12., None);
        p.rect(r, TEXT.alpha(t), 12.);
        let kx = x + 3. + t * 22.;
        let knob = Rect::new(kx, y + 3., 18., 18.);
        p.rect(knob, TEXT_DIM.alpha(1. - t), 9.);
        p.rect(knob, BG.alpha(t), 9.);
    }
    /// `‹ value ›` with one dot per choice under the value; the click's `dir` is -1 or +1.
    pub(crate) fn stepper(
        &mut self,
        p: &mut Painter,
        id: u32,
        r: Rect,
        value: &str,
        idx: usize,
        count: usize,
    ) {
        let h = self.hover_t(id);
        p.rect(r, SURFACE, 6.);
        p.rect(r, TEXT.alpha(0.03 + 0.04 * h), 6.);
        let cy = r.y + r.h * 0.5;
        let dim = |on: bool| if on { TEXT_DIM } else { TEXT_MUTE.alpha(0.35) };
        p.text("‹", r.x + 14., cy + 6., bold(17.), dim(idx > 0 || count > 2), false);
        p.text_right("›", r.right() - 14., cy + 6., bold(17.), dim(idx + 1 < count || count > 2), false);
        let token = bold(14.5);
        let t = clip_text(p, value, r.w - 64., token);
        let slide = self.kspring(id, 3, idx as f32, SPRING_SNAP);
        let off = (slide - idx as f32).clamp(-1., 1.) * 10.;
        p.text_center(&t, r.x + r.w * 0.5 - off, cy + if count > 1 { 2. } else { 5. }, token, TEXT);
        if count > 1 && count <= 12 {
            let dw = 7.;
            let gap = 3.;
            let total = count as f32 * dw + (count - 1) as f32 * gap;
            let x0 = r.x + (r.w - total) * 0.5;
            let pos = slide.clamp(0., (count - 1) as f32);
            for i in 0..count {
                p.rect(Rect::new(x0 + i as f32 * (dw + gap), r.bottom() - 9., dw, 2.), TEXT_MUTE.alpha(0.45), 1.);
            }
            p.rect(Rect::new(x0 + pos * (dw + gap), r.bottom() - 9., dw, 2.), TEXT, 1.);
        }
        if id != 0 {
            p.hit_stepper(id, r, r.x + r.w * 0.5);
            self.ring(p, id, r);
        }
    }
    /// A slider: `t` in 0..1, the value text to the right of the track.
    pub(crate) fn slider(&mut self, p: &mut Painter, id: u32, track: Rect, t: f32, value: &str) {
        let t = self.kspring(id, 4, t.clamp(0., 1.), SPRING_SNAP);
        let h = self.hover_t(id);
        let cy = track.y + track.h * 0.5;
        p.rect(Rect::new(track.x, cy - 2., track.w, 4.), SURFACE_HI, 2.);
        p.rect(Rect::new(track.x, cy - 2., track.w * t, 4.), TEXT, 2.);
        let kx = track.x + track.w * t;
        let kr = 8. + 1.5 * h;
        p.rect(Rect::new(kx - kr, cy - kr, kr * 2., kr * 2.), TEXT, kr);
        p.text(value, track.right() + 16., cy + 5., bold(14.5), TEXT, true);
        if id != 0 {
            p.hit_slider(id, track.inset(0., -8.), kx);
            self.ring(p, id, track.inset(-6., -8.));
        }
    }
    /// Joined choices; the selected one is filled. Clicks arrive as `base_id + i`.
    pub(crate) fn segmented(&mut self, p: &mut Painter, base_id: u32, r: Rect, items: &[&str], sel: usize) {
        if items.is_empty() {
            return;
        }
        let w = r.w / items.len() as f32;
        let pos = self.kspring(base_id, 5, sel as f32, SPRING_SNAP);
        p.rect(r, SURFACE, 6.);
        p.rect(Rect::new(r.x + pos * w + 2., r.y + 2., w - 4., r.h - 4.), TEXT, 5.);
        for (i, s) in items.iter().enumerate() {
            let cell = Rect::new(r.x + i as f32 * w, r.y, w, r.h);
            let id = base_id + i as u32;
            let h = self.hover_t(id);
            let on = (pos - i as f32).abs() < 0.5;
            let token = bold(14.);
            let t = clip_text(p, s, w - 12., token);
            let c = if on { ON_ACCENT } else if h > 0.5 { TEXT } else { TEXT_DIM };
            p.text_center(&t, cell.x + w * 0.5, cell.y + cell.h * 0.5 + 5., token, c);
            p.hit(id, Part::Button, cell);
            self.ring(p, id, cell);
        }
    }
    /// A panel. `selected` draws it light with a bright edge.
    pub(crate) fn card(&mut self, p: &mut Painter, r: Rect, selected: bool) {
        p.rect(r, SURFACE, 10.);
        p.border(r, if selected { TEXT } else { LINE }, if selected { 1.5 } else { 1. }, 10., None);
    }
    /// A label and description on the left; returns the control rectangle on the right.
    pub(crate) fn setting_row(&mut self, p: &mut Painter, area: Rect, y: f32, label: &str, desc: &str) -> Rect {
        let control_w = 300.;
        p.text(label, area.x + 16., y + 24., bold(15.5), TEXT, false);
        if !desc.is_empty() {
            let d = clip_text(p, desc, area.w - control_w - 60., tok(Size::Small));
            p.text(&d, area.x + 16., y + 44., tok(Size::Small), TEXT_MUTE, false);
        }
        Rect::new(area.right() - control_w - 16., y + 8., control_w, 40.)
    }
    /// A round status mark: tick, warning, cross or a pulsing dot while checking.
    pub(crate) fn status(&mut self, p: &mut Painter, x: f32, y: f32, c: Check) {
        let r = Rect::new(x, y, 20., 20.);
        match c {
            Check::Ok => {
                p.rect(r, OK.alpha(0.18), 10.);
                p.check(x + 4., y + 4., 12., OK);
            }
            Check::Warn => {
                p.rect(r, WARN.alpha(0.18), 10.);
                p.text_center("!", x + 10., y + 15., bold(14.), WARN);
            }
            Check::Bad => {
                p.rect(r, BAD.alpha(0.18), 10.);
                p.segment([x + 6., y + 6.], [x + 14., y + 14.], 2., BAD);
                p.segment([x + 14., y + 6.], [x + 6., y + 14.], 2., BAD);
            }
            Check::Pending => {
                let t = (self.now() * 2.).sin() as f32 * 0.5 + 0.5;
                self.animate = true;
                p.rect(Rect::new(x + 6., y + 6., 8., 8.), TEXT_DIM.alpha(0.3 + 0.5 * t), 4.);
            }
        }
    }
    /// A thin progress bar; `t` in 0..1, or negative for an indeterminate sweep.
    pub(crate) fn progress(&mut self, p: &mut Painter, r: Rect, t: f32) {
        p.rect(r, SURFACE_HI, r.h * 0.5);
        if t < 0. {
            self.animate = true;
            let ph = (self.now() * 0.7).fract() as f32;
            let w = r.w * 0.28;
            let x = r.x - w + (r.w + w) * ph;
            p.push_clip(r);
            p.rect(Rect::new(x, r.y, w, r.h), TEXT, r.h * 0.5);
            p.pop_clip();
        } else {
            let t = t.clamp(0., 1.);
            p.rect(Rect::new(r.x, r.y, r.w * t, r.h), TEXT, r.h * 0.5);
        }
    }
    /// A pop-up list under (or above, near the bottom) `anchor`. Clicks arrive as `base_id + i`.
    /// Draw it last so it sits on top.
    pub(crate) fn menu(&mut self, p: &mut Painter, base_id: u32, anchor: Rect, items: &[&str]) -> Rect {
        let row = 38.;
        let w = anchor.w.max(220.);
        let h = items.len() as f32 * row + 12.;
        let open = self.kspring(base_id, 6, 1., SPRING_TOAST).clamp(0., 1.);
        let below = anchor.bottom() + 6. + h < 870.;
        let y = if below { anchor.bottom() + 6. } else { anchor.y - 6. - h };
        let drift = (1. - open) * if below { -8. } else { 8. };
        let r = Rect::new(anchor.x, y + drift, w, h);
        p.rect(Rect::new(r.x - 1., r.y + 3., r.w + 2., r.h + 2.), BG.alpha(0.5), 12.);
        p.rect(r, SURFACE_HI, 10.);
        p.border(r, LINE, 1., 10., None);
        for (i, s) in items.iter().enumerate() {
            let id = base_id + i as u32;
            let cell = Rect::new(r.x + 6., r.y + 6. + i as f32 * row, w - 12., row);
            let h = self.hover_t(id);
            if h > 0.01 {
                p.rect(cell, TEXT.alpha(0.08 * h), 6.);
            }
            p.text(s, cell.x + 12., cell.y + 25., bold(14.5), TEXT, false);
            p.hit(id, Part::Button, cell);
            self.ring(p, id, cell);
        }
        r
    }
}
