use super::*;
use image::{
    DynamicImage,
    imageops::{self, FilterType},
};
use larp_launcher::preflight::HealthSeverity;

pub(crate) const WHITE: Rgba = Rgba::hex(0xf7f5ff);
pub(crate) const SUB: Rgba = Rgba::hex(0xb3b8d6);
pub(crate) const CYAN: Rgba = Rgba::hex(0x45e0ff);
pub(crate) const PINK: Rgba = Rgba::hex(0xff5c9e);
pub(crate) const AMBER: Rgba = Rgba::hex(0xffb454);
pub(super) const BASE: Rgba = Rgba::hex(0x0a0d1a);
pub(crate) const PANEL: Rgba = Rgba::hex(0x141a2e);
pub(crate) const LINE: Rgba = Rgba::hex(0x2b3554);
pub(crate) const DARK: Rgba = Rgba::hex(0x1a0812);
pub(super) const ALERT: Rgba = Rgba::hex(0x4a1730);
/// Leonida sunset: the play button and the brand mark.
pub(crate) const GRAD: [Rgba; 3] = [
    Rgba::hex(0xffb454),
    Rgba::hex(0xff6f8e),
    Rgba::hex(0xd65cff),
];
/// The navigation sidebar's width; the pages keep their 1280-wide canvas beside it.
pub(crate) const RAIL: f32 = 216.;
pub(crate) const LIST_TOP: f32 = 176.;
/// How far the inner pages move up (they were laid out under a top bar).
const PAGE_LIFT: f32 = 72.;
/// The settings lists end 48 px above the window's bottom edge (the pages are lifted by PAGE_LIFT).
pub(crate) const LIST_BOTTOM: f32 = 752. + PAGE_LIFT;
const LIST_X: f32 = 48.;
const LIST_W: f32 = 764.;
const ROW_H: f32 = 60.;
const ROW_STRIDE: f32 = 66.;
const HEAD_H: f32 = 44.;
const WARP_H: f32 = 112.;
const SIDE_X: f32 = 844.;
const SIDE_W: f32 = 388.;

pub(super) fn ty(size: f32) -> TypeToken {
    let size = size.max(16.5);
    TypeToken {
        size,
        line: size * 1.43,
        semibold: true,
    }
}
pub(crate) fn label(p: &mut Painter, s: &str, x: f32, y: f32, size: f32, c: Rgba) {
    p.text(s, x, y, ty(size), c, false);
}
pub(crate) fn fit(p: &mut Painter, s: &str, w: f32, size: f32) -> String {
    let mut t = s.chars().take(150).collect::<String>();
    if p.measure(&t, ty(size), false) > w {
        while p.measure(&t, ty(size), false) > w - 22. && !t.is_empty() {
            t.pop();
        }
        t.push('…')
    }
    t
}
pub(crate) fn boxy(p: &mut Painter, r: Rect, c: Rgba) {
    p.rect(r, c, 16.);
    p.border(r, LINE, 1., 16., None);
}
fn load_artwork(
    root: &Path,
    game: Option<&Path>,
    state_art: &Path,
    stem: &str,
) -> Option<DynamicImage> {
    let dirs = core::art::search_dirs(root, game.and_then(|g| g.parent()), Some(state_art));
    core::art::load_custom_image(&dirs, stem)
}
fn shade(img: &mut image::RgbaImage, s: f32, x: f32, y: f32, left: f32, floor: f32) {
    for (u, v, p) in img.enumerate_pixels_mut() {
        let a = ((u as f32 / s - x - left) / 530.).clamp(0., 1.);
        let b = ((v as f32 / s - y - 310.) / 237.).clamp(0., 1.);
        let f = (floor + (1. - floor) * a) * (1. - b * b * (3. - 2. * b));
        for (c, k) in p.0[..3].iter_mut().zip([16., 14., 32.]) {
            *c = (k + (*c as f32 - k) * f) as u8
        }
        p.0[3] = 255;
    }
}
/// The sidebar's navigation items, under the title; the sidebar is at the window's left edge.
pub(crate) fn tab_rects() -> [Rect; 6] {
    std::array::from_fn(|i| Rect::new(16., 116. + i as f32 * 54., RAIL - 32., 46.))
}
/// Scale and the pages' origin for a window: `(s, content_x, content_y)` in canvas units.
/// The sidebar runs down the window's left edge; the pages start beside it at the top.
pub(crate) fn canvas(w: u32, h: u32) -> (f32, f32, f32) {
    let s = (w as f32 / (1280. + RAIL)).min(h as f32 / 800.);
    (s, RAIL, 0.)
}
fn readable_mib(mib: usize) -> String {
    format!("{:.0} GB", mib as f64 / 1024.)
}
impl AppState {
    fn background(&mut self, w: u32, h: u32, s: f32, x: f32, y: f32) {
        let home = self.page == Page::Home;
        let cheap = self.live_resize;
        if (self.backdrop.width, self.backdrop.height) == (w, h) && (self.resampled || cheap) {
            if self.home_bg != home
                && let Some(other) = &mut self.alternate
            {
                std::mem::swap(&mut self.backdrop, other);
                self.home_bg = home;
            }
            return;
        }
        self.resampled = !cheap;
        let filter = if cheap {
            FilterType::Nearest
        } else {
            FilterType::Triangle
        };
        self.alternate = None;
        self.home_bg = home;
        let root = self.root.clone();
        let game = self.game.clone();
        let art_dir = self.art.clone();
        let (logo, hero) = self.sources.get_or_insert_with(|| {
            (
                load_artwork(&root, game.as_deref(), &art_dir, "logo"),
                load_artwork(&root, game.as_deref(), &art_dir, "launcher_hero"),
            )
        });
        let (logo, hero) = (logo.as_ref(), hero.as_ref());
        self.custom_art = hero.is_some();
        self.logo_art = logo.is_some();
        let mut img = if let Some(hero) = hero {
            let mut out = image::RgbaImage::from_pixel(w, h, image::Rgba([16, 14, 32, 255]));
            let height = (w as f32 * 9. / 16.).round() as u32;
            let resized = hero.resize_exact(w, height.max(1), filter);
            imageops::overlay(&mut out, &resized, 0, 0);
            out
        } else {
            let dusk = larp_ui::backdrop::dusk(w, h);
            image::RgbaImage::from_raw(w, h, dusk.rgba).unwrap()
        };
        let mut plain = img.clone();
        shade(&mut img, s, x, y, 70., 0.22);
        if let Some(logo) = logo {
            shade(&mut plain, s, x, y, 440., 0.09);
            let mark = logo.resize_exact((356. * s) as u32, (200. * s) as u32, filter);
            imageops::overlay(
                &mut img,
                &mark,
                ((x + 40.) * s) as i64,
                ((y + 104.) * s) as i64,
            );
            if !home {
                std::mem::swap(&mut img, &mut plain)
            }
            self.alternate = Some(Image {
                width: w,
                height: h,
                rgba: plain.into_raw(),
            });
        }
        self.backdrop = Image {
            width: w,
            height: h,
            rgba: img.into_raw(),
        };
        self.bg_revision += 1;
    }
    fn reduced(&self) -> bool {
        self.cfg.ui.reduce_motion || self.os_reduce || self.smoke
    }
    fn spring(&mut self, id: u32, start: f32, target: f32, token: SpringToken) -> f32 {
        let now = self.now();
        let reduced = self.reduced();
        let sp = self
            .springs
            .entry(id)
            .or_insert_with(|| Spring::at_rest(start as f64, token, now));
        if reduced {
            *sp = Spring::at_rest(target as f64, token, now)
        }
        if sp.target != target as f64 {
            sp.retarget(target as f64, now)
        }
        self.animate |= !sp.is_settled(now);
        sp.sample(now, None) as f32
    }
    pub(crate) fn mark(&mut self, p: &mut Painter, id: u32, r: Rect) {
        if !self.highlighted(id) {
            return;
        }
        if self.mode == InputMode::Pointer {
            p.border(r, WHITE.alpha(0.48), 1.5, 12., None);
            return;
        }
        let a = [r.x, r.y, r.w, r.h];
        let [x, y, w, h] = std::array::from_fn(|i| {
            self.spring(
                920 + i as u32,
                a[i],
                a[i],
                SpringToken {
                    k: 5200.,
                    ..SPRING_FOCUS
                },
            )
        });
        p.border(
            Rect::new(x, y, w, h).inset(-3., -3.),
            CYAN,
            2.,
            14.,
            Some((CYAN.alpha(0.22), 6.)),
        );
    }
    pub(crate) fn button(&mut self, p: &mut Painter, id: u32, r: Rect, s: &str, active: bool) {
        let hot = id == PLAY || id == NEXT;
        if hot {
            p.gradient(r, GRAD, 12., 13.)
        } else {
            p.rect(
                r,
                if active {
                    CYAN
                } else if self.highlighted(id) {
                    Rgba::hex(0x36314c)
                } else {
                    PANEL
                },
                12.,
            );
            if !active {
                p.border(r, LINE, 1., 12., None)
            }
        }
        let size = if id == PLAY { 25. } else { 16. };
        let t = fit(p, s, r.w - 16., size);
        p.text_center(
            &t,
            r.x + r.w * 0.5 + if id == PLAY { 12. } else { 0. },
            r.y + r.h * 0.5 + size * 0.35,
            ty(size),
            if hot || active { DARK } else { WHITE },
        );
        if id == PLAY {
            p.shape(
                Rect::new(r.x + r.w * 0.5 - 53., r.y + r.h * 0.5 - 10., 17., 20.),
                Shape::TriangleRight,
                DARK,
            );
        }
        if id != 0 {
            p.hit(id, Part::Button, r);
            self.mark(p, id, r)
        }
    }
    fn toggle(&mut self, p: &mut Painter, id: u32, x: f32, y: f32, on: bool) {
        let t = if on { 24. } else { 0. };
        let dx = self.spring(1000 + id, t, t, SPRING_TOGGLE);
        let (track, knob) = if on { (CYAN, BASE) } else { (LINE, WHITE) };
        p.rect(Rect::new(x, y, 54., 30.), track, 15.);
        p.rect(Rect::new(x + 4. + dx, y + 4., 22., 22.), knob, 11.)
    }
    /// A three-stop switch (off, game only, everything): a knob slides between the stops,
    /// and each stop can be clicked.
    fn toggle3(&mut self, p: &mut Painter, x: f32, y: f32, w: f32, stop: usize) {
        let step = w / 3.;
        let t = stop as f32 * step;
        let dx = self.spring(1000 + PRESENCE, t, t, SPRING_TOGGLE);
        p.rect(Rect::new(x, y, w, 30.), LINE, 15.);
        let knob = if stop == 0 { SUB.alpha(0.55) } else { CYAN };
        p.rect(Rect::new(x + 3. + dx, y + 3., step - 6., 24.), knob, 12.);
        for (i, name) in ["Off", "Game", "Full"].iter().enumerate() {
            let cx = x + step * (i as f32 + 0.5);
            let w = p.measure(name, ty(12.), false);
            let c = if i != stop { SUB } else if stop == 0 { WHITE } else { BASE };
            p.text(name, cx - w / 2., y + 20., ty(12.), c, false);
            p.hit(PRESENCE_STOP + i as u32, Part::Button, Rect::new(x + step * i as f32, y - 4., step, 38.));
        }
    }
    pub(crate) fn back(&mut self, p: &mut Painter, x: f32, y: f32, title: &str) {
        self.button(p, BACK, Rect::new(x + 48., y + 100., 110., 42.), "‹ Back", false);
        label(p, title, x + 180., y + 131., 26., WHITE);
    }
    fn cards(&mut self, p: &mut Painter, x: f32, y: f32, enabled: bool) {
        let selected = self.selected();
        let recommended = self.recommended();
        for (i, (_, name, subtitle)) in PRESETS.iter().enumerate() {
            let pitch = 1200. / PRESETS.len() as f32;
            let r = Rect::new(x + i as f32 * pitch, y, pitch - 14., 110.);
            let on = selected == Some(i);
            let rec = recommended == i;
            p.rect(r, if on { Rgba::hex(0x14353e) } else { PANEL }, 16.);
            p.border(
                r,
                if on {
                    CYAN
                } else if rec {
                    AMBER.alpha(0.7)
                } else {
                    LINE
                },
                if on || rec { 2. } else { 1. },
                16.,
                None,
            );
            if rec {
                label(p, "RECOMMENDED", r.x + 17., y + 26., 12., AMBER);
            }
            if on {
                p.rect(Rect::new(r.right() - 28., y + 15., 11., 11.), CYAN, 6.);
            }
            label(p, name, r.x + 17., y + 59., 20., WHITE);
            let mut token = ty(16.5);
            while token.size > 12. && p.measure(subtitle, token, false) > r.w - 26. {
                token.size -= 0.5;
            }
            p.text(subtitle, r.x + 17., y + 88., token, SUB, false);
            if enabled {
                p.hit(PRESET + i as u32, Part::Button, r);
                self.mark(p, PRESET + i as u32, r);
            }
        }
    }
    pub fn paint(&mut self, spec: OutputSpec) -> Result<()> {
        let (w, h) = (spec.width, spec.height);
        let (s, x, y) = canvas(w, h);
        self.background(w, h, s, x, y);
        self.seq += 1;
        self.animate = false;
        let mut packet = std::mem::take(&mut self.packet);
        let mut text = self.text.take().unwrap();
        text.set_scale(s);
        packet.reset(spec, self.seq);
        let mut p = Painter::new(&mut packet, &mut text);
        p.s = s;
        p.begin_slot(SLOT_MIDDLE);
        if self.splash.is_some() {
            self.paint_splash(&mut p, w as f32 / s, h as f32 / s);
        }
        // Not `else`: when the splash exit ends during this frame the page is painted at once,
        // so no blank frame is shown and no extra redraw is needed.
        if self.splash.is_none() {
            if self.page != Page::Home {
                p.rect(
                    Rect::new(0., 0., w as f32 / s, h as f32 / s),
                    BASE.with_alpha(if matches!(self.page, Page::Setup(_)) {
                        155
                    } else {
                        251
                    }),
                    0.,
                );
            }
            let slide = self.spring(900, 19., 0., SPRING_PAGE);
            if let Page::Setup(n) = self.page {
                // First-run setup has no sidebar: centred in the window.
                let sx = (w as f32 / s - 1280.) / 2.;
                let sy = (h as f32 / s - 800.) / 2.;
                self.setup(&mut p, sx + slide, sy, n)
            } else {
                self.rail(&mut p, h as f32 / s);
                // The inner pages were laid out under a top bar the sidebar replaced: start them
                // at the top, level with the sidebar's title.
                let py = y - PAGE_LIFT;
                match self.page {
                    Page::Home => self.home(&mut p, x + slide, y),
                    Page::Graphics | Page::Display | Page::Controls | Page::Audio | Page::Overlay => {
                        self.list(&mut p, x + slide, py)
                    }
                    Page::Tools => self.tools(&mut p, x + slide, py),
                    Page::Hotkeys => self.hotkeys(&mut p, x + slide, y),
                    Page::Changelog => self.changelog(&mut p, x + slide, y),
                    Page::Shader => self.shader(&mut p, x + slide, py),
                    Page::Saves => self.saves(&mut p, x + slide, py),
                    Page::Snapshots => self.history(&mut p, x + slide, py),
                    Page::Performance => self.performance(&mut p, x + slide, py),
                    Page::Launching => self.launching_view(&mut p, x, y),
                    Page::Crash => self.crash_view(&mut p, x + slide, y),
                    Page::Setup(_) => {}
                }
            }
            if let Some(error) = self.save_error.clone()
                && !self.external
            {
                let top = if matches!(self.page, Page::Setup(_)) {
                    24.
                } else {
                    81.
                };
                let error = fit(&mut p, &error, 1186., 17.);
                p.rect(Rect::new(x + 35., y + top, 1210., 30.), ALERT, 6.);
                p.text_center(&error, x + 640., y + top + 21., ty(17.), PINK);
            }
            if self.now() >= self.until {
                self.until = 0.;
            }
            if self.until > 0. || self.task.is_some() {
                let off = self.spring(901, 45., 0., SPRING_TOAST);
                let r = Rect::new(x + 350., y + 732. + off, 580., 54.);
                boxy(&mut p, r, Rgba::hex(0x193846));
                let msg = if let Some(t) = &self.task {
                    let n = t.progress.load(Ordering::Relaxed);
                    if n == 0 {
                        format!("{}…", t.label)
                    } else {
                        format!("{} · {n}", t.label)
                    }
                } else {
                    self.message.clone()
                };
                let undo = self.undo.is_some() && self.task.is_none();
                let t = fit(&mut p, &msg, if undo { 435. } else { 540. }, 16.);
                label(&mut p, &t, r.x + 17., r.y + 33., 16., WHITE);
                if undo {
                    self.button(
                        &mut p,
                        UNDO,
                        Rect::new(r.right() - 108., r.y + 8., 98., 38.),
                        "Undo",
                        true,
                    )
                }
            }
        }
        let err = p.error();
        packet.finish();
        theme_picker::apply(&mut packet, &self.cfg.ui.ui_theme);
        packet.require_atlas(text.atlas());
        self.packet = packet;
        self.text = Some(text);
        ensure!(err.is_none(), "Paint failed {err:?}");
        self.packet
            .validate(spec)
            .map_err(|e| anyhow::anyhow!("Packet {e:?}"))?;
        Ok(())
    }
    /// The sidebar, pinned to the window's left edge: the title in the top-left corner, the
    /// pages under it, the version in the bottom-left corner.
    fn rail(&mut self, p: &mut Painter, full_h: f32) {
        p.rect(Rect::new(0., 0., RAIL, full_h), BASE.with_alpha(246), 0.);
        p.rect(Rect::new(RAIL - 1., 0., 1., full_h), LINE, 0.);
        label(p, "HUATWENI'S", 24., 46., 21., WHITE);
        label(p, "LAUNCHER", 24., 70., 13., PINK);
        p.gradient(Rect::new(24., 82., 64., 3.), GRAD, 0., 2.);
        label(
            p,
            &format!("v{} · GTA VI", super::changelog::VERSION.replace('-', " ")),
            24.,
            full_h - 24.,
            12.,
            SUB.alpha(0.6),
        );
        if matches!(self.page, Page::Launching | Page::Crash) {
            return;
        }
        // The changelog sits right above the version, in the bottom-left corner.
        {
            let id = super::changelog::CHANGELOG;
            let r = Rect::new(16., full_h - 92., RAIL - 32., 42.);
            let on = self.page == Page::Changelog;
            if on {
                p.rect(r, CYAN, 12.);
            } else if self.highlighted(id) {
                p.rect(r, PANEL, 12.);
            } else {
                p.border(r, LINE, 1., 12., None);
            }
            p.rect(
                Rect::new(r.x + 16., r.y + 17., 8., 8.),
                if on { DARK } else { AMBER },
                4.,
            );
            label(p, "Changelog", r.x + 38., r.y + 28., 16., if on { DARK } else { WHITE });
            p.hit(id, Part::Button, r);
            self.mark(p, id, r);
        }
        let current = self.page.tab();
        for (i, (t, r)) in TABS.iter().zip(tab_rects()).enumerate() {
            let id = NAV + i as u32;
            let on = current == Some(i);
            if on {
                p.rect(r, CYAN, 12.);
            } else if self.highlighted(id) {
                p.rect(r, PANEL, 12.);
            }
            p.rect(
                Rect::new(r.x + 16., r.y + 19., 8., 8.),
                if on { DARK } else { LINE },
                4.,
            );
            label(p, t, r.x + 38., r.y + 30., 16., if on { DARK } else { WHITE });
            p.hit(id, Part::Button, r);
            self.mark(p, id, r);
        }
        if self.external && self.page != Page::Home {
            let (x, y) = (RAIL, 0.);
            let r = Rect::new(x + 35., y + 82., 1210., 36.);
            p.rect(r, ALERT, 8.);
            label(
                p,
                "lmb.toml changed outside the launcher",
                r.x + 16.,
                r.y + 25.,
                16.,
                PINK,
            );
            self.button(
                p,
                EXT_RELOAD,
                Rect::new(r.right() - 262., r.y + 3., 120., 30.),
                "Reload",
                false,
            );
            self.button(
                p,
                EXT_KEEP,
                Rect::new(r.right() - 134., r.y + 3., 130., 30.),
                "Keep mine",
                false,
            );
        }
    }
    fn banner_strip(&mut self, p: &mut Painter, r: Rect, b: &Banner) {
        p.rect(r, if b.alert { ALERT } else { Rgba::hex(0x173040) }, 10.);
        p.border(
            r,
            if b.alert {
                PINK.alpha(0.5)
            } else {
                CYAN.alpha(0.4)
            },
            1.,
            10.,
            None,
        );
        let mut right = r.right() - 4.;
        for (id, text) in b.buttons.iter().rev() {
            let bw = (p.measure(text, ty(15.), false) + 28.).min(330.);
            right -= bw;
            self.button(p, *id, Rect::new(right, r.y + 4., bw, 30.), text, false);
            right -= 6.;
        }
        let room = right - r.x - 24.;
        if r.h > 38. {
            p.wrap(&b.text, r.x + 14., r.y + 25., room, ty(14.), WHITE);
            return;
        }
        let t = fit(p, &b.text, room, 15.);
        label(
            p,
            &t,
            r.x + 14.,
            r.y + r.h * 0.5 + 6.,
            15.,
            if b.alert { PINK } else { WHITE },
        );
    }
    pub(crate) fn subtitle(&self) -> String {
        let name = match self.selected() {
            Some(i) => PRESETS[i].1.to_string(),
            None => "Custom settings".to_string(),
        };
        let custom = if self.customized() {
            " · custom changes"
        } else {
            ""
        };
        format!("{name}{custom}")
    }
    /// What the current settings do, as short chips under the play button.
    fn spec_chips(&self) -> Vec<String> {
        let g = &self.cfg.graphics;
        let mut out = Vec::new();
        if !g.upscaler.is_empty() && g.upscaler != "off" {
            let mode = if g.upscaler_mode.is_empty() { String::new() } else { format!(" {}", g.upscaler_mode) };
            out.push(format!("{}{mode}", g.upscaler.to_uppercase()));
        }
        match g.frame_generation.as_str() {
            "" | "off" => {}
            fg => out.push(format!("{} frame gen", fg.replace('x', "×"))),
        }
        match self.cfg.overrides.get("LARP_FRAME_CAP").map(String::as_str) {
            Some(cap) if cap != "0" => out.push(format!("{cap} fps lock")),
            _ if self.cfg.display.frame_rate > 0 => out.push(format!("{} fps", self.cfg.display.frame_rate)),
            _ => {}
        }
        out
    }
    /// Home: a 2 x 2 grid (48 px margins, a 40 px gutter, 16 px between rows).
    /// Top: the play card beside the quality presets (notices above them).
    /// Bottom: the PC's health beside the library (game folder, Steam, cleanup).
    fn home(&mut self, p: &mut Painter, x: f32, y: f32) {
        const TOP: f32 = 48.;
        const ROW1_H: f32 = 428.;
        const BOTTOM: f32 = 752.;
        const LEFT_X: f32 = 48.;
        const LEFT_W: f32 = 564.;
        const RIGHT_X: f32 = 652.;
        const RIGHT_W: f32 = 580.;
        const GAP: f32 = 16.;
        let row2 = y + TOP + ROW1_H + GAP;

        // Play card.
        let card = Rect::new(x + LEFT_X, y + TOP, LEFT_W, ROW1_H);
        boxy(p, card, PANEL.with_alpha(228));
        let cx = card.x + 32.;
        let inner = card.w - 64.;
        label(p, "READY TO EXPLORE LEONIDA", cx, card.y + 54., 13., AMBER);
        label(p, "Grand Theft", cx - 2., card.y + 120., 50., WHITE);
        label(p, "Auto VI", cx - 2., card.y + 180., 58., PINK);
        self.button(p, PLAY, Rect::new(cx, card.y + 214., inner, 84.), "PLAY", false);
        let sub = fit(p, &self.subtitle(), inner, 17.);
        label(p, &sub, cx, card.y + 336., 17., WHITE);
        let mut left = cx;
        for chip in self.spec_chips() {
            let cw = p.measure(&chip, ty(14.), false) + 28.;
            if left + cw > cx + inner {
                break;
            }
            let r = Rect::new(left, card.y + 360., cw, 32.);
            p.rect(r, BASE.with_alpha(200), 16.);
            p.border(r, CYAN.alpha(0.45), 1., 16., None);
            p.text_center(&chip, r.x + cw * 0.5, r.y + 22., ty(14.), CYAN);
            left += cw + 8.;
        }

        // Notices, then the presets, in the top row's right half.
        let mut top = y + TOP;
        let mut slots = 0.;
        for b in self.banners() {
            let rows = if b.buttons.iter().any(|(id, _)| *id == UPDATE_DISMISS) {
                2.
            } else {
                1.
            };
            if slots + rows > 3. {
                break;
            }
            let h = 38. + (rows - 1.) * 24.;
            self.banner_strip(p, Rect::new(x + RIGHT_X, top, RIGHT_W, h), &b);
            top += h + 8.;
            slots += rows;
        }
        let enabled = self.writable();
        let presets = Rect::new(x + RIGHT_X, top, RIGHT_W, y + TOP + ROW1_H - top);
        self.preset_list(p, presets, enabled);

        // Bottom row.
        self.health_panel(p, Rect::new(x + LEFT_X, row2, LEFT_W, y + BOTTOM - row2));
        self.library(p, Rect::new(x + RIGHT_X, row2, RIGHT_W, y + BOTTOM - row2));
    }
    /// Where the game lives and how it's started: one line each, its button on the right.
    fn library(&mut self, p: &mut Painter, r: Rect) {
        boxy(p, r, PANEL.with_alpha(228));
        label(p, "Library", r.x + 22., r.y + 34., 19., WHITE);
        let folder = self
            .game
            .as_ref()
            .and_then(|g| g.parent())
            .map(|d| d.display().to_string())
            .unwrap_or_else(|| "No game chosen yet".to_owned());
        let mut lines: Vec<(&str, String, u32, String, bool)> = vec![
            (
                "Game folder",
                folder,
                GAME,
                if self.game.is_some() { "Change" } else { "Choose" }.to_owned(),
                false,
            ),
            (
                "Steam",
                if self.installed { "In your Steam library" } else { "Not in your Steam library" }.to_owned(),
                STEAM,
                if self.installed { "Add again" } else { "Add to Steam" }.to_owned(),
                false,
            ),
        ];
        if let Some(clean) = self.cleanup.label(true) {
            let armed = self.cleanup.armed();
            lines.push((
                "Old caches",
                if armed { "Click again to confirm".to_owned() } else { "Left over from earlier versions".to_owned() },
                if armed { CONFIRM_CLEAN } else { CLEAN },
                clean,
                armed,
            ));
        }
        let step = ((r.h - 56.) / lines.len() as f32).min(64.);
        for (i, (title, detail, id, button, active)) in lines.into_iter().enumerate() {
            let top = r.y + 52. + i as f32 * step;
            if i > 0 {
                p.rect(Rect::new(r.x + 22., top - 2., r.w - 44., 1.), LINE.alpha(0.7), 0.);
            }
            let bw = (p.measure(&button, ty(15.), false) + 32.).clamp(120., 300.);
            let room = r.w - 44. - bw - 16.;
            label(p, title, r.x + 22., top + 24., 15., WHITE);
            let d = fit(p, &detail, room, 13.);
            p.text(&d, r.x + 22., top + 44., ty(13.), SUB, false);
            self.button(p, id, Rect::new(r.right() - 22. - bw, top + 10., bw, 38.), &button, active);
        }
    }
    /// The quality presets as a list: a radio dot, the name and, under it, what it does.
    fn preset_list(&mut self, p: &mut Painter, r: Rect, enabled: bool) {
        boxy(p, r, PANEL.with_alpha(228));
        label(p, "Quality preset", r.x + 22., r.y + 38., 19., WHITE);
        let selected = self.selected();
        let recommended = self.recommended();
        let row_h = ((r.h - 64.) / PRESETS.len() as f32).max(44.);
        for (i, (_, name, subtitle)) in PRESETS.iter().enumerate() {
            let row = Rect::new(r.x + 12., r.y + 56. + i as f32 * row_h, r.w - 24., row_h - 6.);
            let on = selected == Some(i);
            if on {
                p.rect(row, CYAN.alpha(0.14), 10.);
                p.border(row, CYAN.alpha(0.8), 1.5, 10., None);
            } else if enabled && self.highlighted(PRESET + i as u32) {
                p.rect(row, LINE.alpha(0.5), 10.);
            }
            let mid = row.y + row.h * 0.5;
            let two = row.h >= 50.;
            let name_y = if two { mid - 3. } else { mid + 6. };
            p.border(Rect::new(row.x + 14., mid - 9., 18., 18.), if on { CYAN } else { SUB.alpha(0.6) }, 2., 9., None);
            if on {
                p.rect(Rect::new(row.x + 19., mid - 4., 8., 8.), CYAN, 4.);
            }
            label(p, name, row.x + 46., name_y, 17., WHITE);
            if recommended == i {
                let tag = "RECOMMENDED";
                let tw = p.measure(tag, ty(11.), false) + 16.;
                let t = Rect::new(row.right() - tw - 12., name_y - 15., tw, 20.);
                p.rect(t, AMBER.alpha(0.2), 10.);
                p.text_center(tag, t.x + tw * 0.5, t.y + 15., ty(11.), AMBER);
            }
            if two {
                let d = fit(p, subtitle, row.w - 60., 14.);
                p.text(&d, row.x + 46., mid + 18., ty(14.), SUB, false);
            }
            if enabled {
                p.hit(PRESET + i as u32, Part::Button, row);
                self.mark(p, PRESET + i as u32, row);
            }
        }
    }
    fn health_panel(&mut self, p: &mut Painter, r: Rect) {
        boxy(p, r, PANEL.with_alpha(235));
        label(p, "System health", r.x + 20., r.y + 34., 19., WHITE);
        let Some(report) = &self.health else {
            let t = if self.smoke {
                "Health checks run when the launcher opens"
            } else {
                "Checking your PC…"
            };
            label(p, t, r.x + 20., r.y + 74., 16., SUB);
            return;
        };
        let mut checks: Vec<_> = report.checks.clone();
        checks.sort_by_key(|c| match c.severity {
            HealthSeverity::Critical => 0,
            HealthSeverity::Warning => 1,
            HealthSeverity::Ok => 2,
        });
        let issues = checks
            .iter()
            .filter(|c| c.severity != HealthSeverity::Ok)
            .count();
        let (pill, color) = match issues {
            0 => ("All good".to_string(), CYAN),
            1 => ("1 issue".to_string(), AMBER),
            n => (format!("{n} issues"), AMBER),
        };
        let pw = p.measure(&pill, ty(14.), false) + 24.;
        let pr = Rect::new(r.right() - pw - 18., r.y + 14., pw, 28.);
        p.rect(pr, color.alpha(0.2), 14.);
        p.text_center(&pill, pr.x + pw * 0.5, pr.y + 20., ty(14.), color);
        let room_for = (((r.h - 58.) / 44.).floor() as usize).max(1);
        for (i, c) in checks.iter().take(room_for).enumerate() {
            let top = r.y + 58. + i as f32 * 44.;
            let dot = match c.severity {
                HealthSeverity::Critical => PINK,
                HealthSeverity::Warning => AMBER,
                HealthSeverity::Ok => CYAN,
            };
            p.rect(Rect::new(r.x + 20., top + 12., 10., 10.), dot, 5.);
            let fix = match (c.id.as_str(), c.severity) {
                (_, HealthSeverity::Ok) => None,
                ("nvidia.shader_heap", _) => Some((HEAP, "Fix")),
                ("windows.developer_mode", _) => Some((DEVELOPER, "Open settings")),
                _ => None,
            };
            let room = if fix.is_some() { 390. } else { 530. };
            let t = fit(p, &c.title, room, 15.);
            label(p, &t, r.x + 40., top + 21., 15., WHITE);
            let d = fit(p, &c.detail, room, 13.);
            p.text(&d, r.x + 40., top + 39., ty(13.), SUB, false);
            if let Some((id, text)) = fix {
                self.button(
                    p,
                    id,
                    Rect::new(r.right() - 150., top + 4., 132., 34.),
                    text,
                    false,
                );
            }
        }
    }
    fn consent(&mut self, p: &mut Painter, r: Rect) {
        boxy(p, r, PANEL);
        label(p, "Close Steam for me", r.x + 16., r.y + 29., 17., WHITE);
        let on = self.close_steam;
        self.toggle(p, CONSENT, r.right() - 72., r.y + 8., on);
        p.hit(CONSENT, Part::Toggle, r);
        self.mark(p, CONSENT, r);
    }
    fn hardware(&self) -> [(&'static str, String); 3] {
        let hw = &self.hw;
        [
            (
                "GRAPHICS",
                hw.gpu.clone().unwrap_or("System adapter".into()),
            ),
            (
                "VIDEO MEMORY",
                hw.dedicated_mib
                    .map(|n| format!("{:.1} GB", n as f64 / 1024.))
                    .unwrap_or("Unknown".into()),
            ),
            (
                "DISPLAY",
                hw.resolution
                    .clone()
                    .zip(hw.refresh)
                    .map(|(r, h)| format!("{r}  ·  {h} Hz"))
                    .unwrap_or("No active display".into()),
            ),
        ]
    }
    fn setup(&mut self, p: &mut Painter, x: f32, y: f32, n: u8) {
        let left = x + 96.;
        label(p, "HUATWENI'S LAUNCHER · SETUP", left, y + 113., 17., PINK);
        for i in 0..3 {
            p.rect(
                Rect::new(left + i as f32 * 83., y + 145., 73., 5.),
                if i < n { CYAN } else { LINE },
                3.,
            );
        }
        let back = if n == 1 && !self.cfg.meta.setup_done {
            "Quit"
        } else {
            "‹ Back"
        };
        self.button(p, BACK, Rect::new(left, y + 690., 150., 56.), back, false);
        match n {
            1 => {
                label(p, "Choose your game", left, y + 210., 40., WHITE);
                for (i, (k, v)) in self.hardware().iter().enumerate() {
                    let hx = left + i as f32 * 362.;
                    label(p, k, hx, y + 252., 12., SUB);
                    let t = fit(p, v, 340., 16.);
                    label(p, &t, hx, y + 276., 16., WHITE);
                }
                let current = self
                    .game
                    .as_ref()
                    .and_then(|g| g.parent())
                    .map(Path::to_path_buf);
                let titles = self.titles.clone();
                for (i, dir) in titles.iter().take(3).enumerate() {
                    let r = Rect::new(left, y + 300. + i as f32 * 78., 1088., 66.);
                    let on = current.as_deref() == Some(dir.as_path());
                    p.rect(r, if on { Rgba::hex(0x14353e) } else { PANEL }, 14.);
                    p.border(
                        r,
                        if on { CYAN } else { LINE },
                        if on { 2. } else { 1. },
                        14.,
                        None,
                    );
                    let name = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    label(p, &name, r.x + 20., r.y + 28., 19., WHITE);
                    let path = fit(p, &dir.display().to_string(), 1040., 13.);
                    p.text(&path, r.x + 20., r.y + 52., ty(13.), SUB, false);
                    let id = TITLE + i as u32;
                    p.hit(id, Part::Button, r);
                    self.mark(p, id, r);
                }
                let below = y + 300. + titles.len().min(3) as f32 * 78.;
                if titles.is_empty() {
                    label(
                        p,
                        "No game found automatically. Browse to the folder that holds the game.",
                        left,
                        below + 24.,
                        16.,
                        SUB,
                    );
                }
                let by = if titles.is_empty() {
                    below + 44.
                } else {
                    below
                };
                self.button(
                    p,
                    BROWSE,
                    Rect::new(left, by, 240., 50.),
                    "Browse folder…",
                    false,
                );
                if let Some(dir) = current.filter(|c| !titles.contains(c)) {
                    let t = fit(p, &format!("Selected · {}", dir.display()), 820., 15.);
                    label(p, &t, left + 260., by + 32., 15., CYAN);
                }
                self.button(
                    p,
                    NEXT,
                    Rect::new(left + 904., y + 690., 184., 56.),
                    "NEXT",
                    false,
                );
            }
            2 => {
                label(p, "Pick a quality preset", left, y + 210., 40., WHITE);
                let gb = self
                    .hw
                    .dedicated_mib
                    .map_or("your".to_string(), readable_mib);
                label(
                    p,
                    &format!(
                        "Recommended for your {gb} GPU: {}",
                        PRESETS[self.recommended()].1
                    ),
                    left,
                    y + 256.,
                    18.,
                    AMBER,
                );
                label(
                    p,
                    "You can change this any time on Home.",
                    left,
                    y + 290.,
                    16.,
                    SUB,
                );
                self.cards(p, x + 48., y + 330., true);
                self.button(
                    p,
                    NEXT,
                    Rect::new(left + 904., y + 690., 184., 56.),
                    "NEXT",
                    false,
                );
            }
            _ => {
                label(p, "Ready to play", left, y + 210., 40., WHITE);
                let sub = fit(p, &self.subtitle(), 1000., 18.);
                label(p, &sub, left, y + 256., 18., SUB);
                if !self.steam.is_empty() && !self.installed {
                    let r = Rect::new(left, y + 300., 560., 46.);
                    boxy(p, r, PANEL);
                    label(p, "Add to Steam", r.x + 16., r.y + 29., 17., WHITE);
                    let on = self.first_steam;
                    self.toggle(p, STEAM, r.right() - 72., r.y + 8., on);
                    p.hit(STEAM, Part::Toggle, r);
                    self.mark(p, STEAM, r);
                    if self.first_steam {
                        self.consent(p, Rect::new(left, y + 358., 560., 46.));
                    }
                }
                self.button(
                    p,
                    DONE,
                    Rect::new(left + 680., y + 690., 200., 56.),
                    "Finish",
                    false,
                );
                self.button(
                    p,
                    PLAY,
                    Rect::new(left + 896., y + 690., 192., 56.),
                    "PLAY",
                    false,
                );
            }
        }
    }
    fn item_height(item: Item) -> f32 {
        match item {
            Item::Head(_) => HEAD_H,
            Item::Row(_) => ROW_STRIDE,
            Item::Warp => WARP_H,
        }
    }
    fn list(&mut self, p: &mut Painter, x: f32, y: f32) {
        let title = match self.page {
            Page::Graphics => "Graphics",
            Page::Display => "Display & HDR",
            Page::Controls => "Controller & options",
            Page::Audio => "Audio",
            _ => "Overlay & UI",
        };
        if matches!(self.page, Page::Overlay | Page::Controls) {
            self.back(p, x, y, title);
        } else {
            label(p, title, x + LIST_X, y + 140., 30., WHITE);
        }
        let items = self.items();
        let total: f32 = items.iter().map(|i| Self::item_height(*i)).sum();
        let view = LIST_BOTTOM - LIST_TOP;
        self.scroll_max = (total - view).max(0.);
        if std::mem::take(&mut self.reveal) {
            let mut top = 0.;
            for item in &items {
                let hh = Self::item_height(*item);
                let id = match item {
                    Item::Row(i) => ROW + *i as u32,
                    Item::Head(Section::Advanced) => ADV_TOGGLE,
                    Item::Warp => WARP_FG_OFF,
                    Item::Head(_) => 0,
                };
                if id == self.focus || (*item == Item::Warp && self.focus == WARP_BYPASS) {
                    if top < self.scroll {
                        self.scroll = top;
                    } else if top + hh > self.scroll + view {
                        self.scroll = top + hh - view;
                    }
                    break;
                }
                top += hh;
            }
        }
        self.scroll = self.scroll.clamp(0., self.scroll_max);
        let target = self.scroll;
        let sc = self.spring(902, target, target, SPRING_GENTLE);
        let clip = Rect::new(x + LIST_X - 8., y + LIST_TOP, LIST_W + 16., view);
        p.push_clip(clip);
        let mut top = y + LIST_TOP - sc;
        for item in items {
            let hh = Self::item_height(item);
            if top + hh >= y + LIST_TOP && top <= y + LIST_BOTTOM {
                match item {
                    Item::Head(section) => self.section_head(p, x, top, section),
                    Item::Row(i) => self.row(p, x, top, i),
                    Item::Warp => self.warp(p, x, top),
                }
            }
            top += hh;
        }
        p.pop_clip();
        if self.scroll_max > 0. {
            let bar = view * view / (view + self.scroll_max);
            let at = (view - bar) * (sc / self.scroll_max).clamp(0., 1.);
            p.rect(
                Rect::new(x + LIST_X + LIST_W + 10., y + LIST_TOP + at, 4., bar),
                LINE,
                2.,
            );
        }
        self.side(p, x, y);
    }
    fn section_head(&mut self, p: &mut Painter, x: f32, top: f32, section: Section) {
        if section != Section::Advanced {
            label(p, section.title(), x + LIST_X + 4., top + 30., 17., PINK);
            return;
        }
        let r = Rect::new(x + LIST_X, top + 4., LIST_W, HEAD_H - 8.);
        p.rect(r, PANEL.with_alpha(200), 10.);
        let (w, h, shape) = if self.advanced {
            (12., 8., Shape::TriangleDown)
        } else {
            (8., 12., Shape::TriangleRight)
        };
        p.shape(
            Rect::new(r.x + 20. - w * 0.5, r.y + 18. - h * 0.5, w, h),
            shape,
            PINK,
        );
        label(
            p,
            section.title(),
            r.x + 34.,
            r.y + 25.,
            17.,
            PINK,
        );
        let n = self.advanced_changes();
        if n > 0 {
            let badge = format!("{n} changed");
            let bw = p.measure(&badge, ty(13.), false) + 20.;
            let br = Rect::new(r.right() - bw - 12., r.y + 6., bw, 24.);
            p.rect(br, AMBER.alpha(0.22), 12.);
            p.text_center(&badge, br.x + bw * 0.5, br.y + 17., ty(13.), AMBER);
        }
        p.hit(ADV_TOGGLE, Part::Button, r);
        self.mark(p, ADV_TOGGLE, r);
    }
    fn warp(&mut self, p: &mut Painter, x: f32, top: f32) {
        let r = Rect::new(x + LIST_X, top + 4., LIST_W, WARP_H - 10.);
        p.rect(r, ALERT, 12.);
        p.border(r, PINK.alpha(0.6), 1., 12., None);
        label(
            p,
            "Frame Warp conflicts with frame generation",
            r.x + 16.,
            r.y + 28.,
            17.,
            PINK,
        );
        let detail = "Turn frame generation off, or allow both with the experimental bypass.";
        let d = fit(p, detail, LIST_W - 32., 14.);
        p.text(&d, r.x + 16., r.y + 52., ty(14.), WHITE, false);
        self.button(
            p,
            WARP_FG_OFF,
            Rect::new(r.x + 16., r.y + 62., 170., 34.),
            "Disable FG",
            false,
        );
        self.button(
            p,
            WARP_BYPASS,
            Rect::new(r.x + 198., r.y + 62., 280., 34.),
            "Allow experimental bypass",
            false,
        );
    }
    fn row(&mut self, p: &mut Painter, x: f32, top: f32, i: usize) {
        let row = ROWS[i];
        let id = ROW + i as u32;
        let r = Rect::new(x + LIST_X, top, LIST_W, ROW_H);
        let enabled = self.enabled(i);
        let a = if enabled { 1. } else { 0.42 };
        p.rect(
            r,
            PANEL.with_alpha(if self.highlighted(id) { 255 } else { 220 }),
            12.,
        );
        let t = fit(p, row.title, 380., 17.);
        label(p, &t, r.x + 18., r.y + 37., 17., WHITE.alpha(a));
        if !enabled {
            p.hit(id, Part::Label, r);
            self.mark(p, id, r);
            let v = fit(p, &self.value_label(i), 300., 16.);
            p.text_right(&v, r.right() - 20., r.y + 37., ty(16.), SUB.alpha(a), false);
            return;
        }
        let typing = self
            .typing
            .as_ref()
            .filter(|(t, _)| *t == i)
            .map(|(_, s)| s.clone());
        match row.kind {
            Kind::Toggle => {
                let on = (row.get)(&self.cfg) == "on";
                p.hit(id, Part::Toggle, r);
                self.toggle(p, id, r.right() - 74., r.y + 15., on);
            }
            Kind::Slider { min, max, .. } => {
                let raw = (row.get)(&self.cfg);
                let v = raw.parse::<i32>().unwrap_or(min);
                let track = Rect::new(r.right() - 330., r.y + 27., 200., 6.);
                let f = ((v - min) as f32 / (max - min).max(1) as f32).clamp(0., 1.);
                p.hit(id, Part::Row, r);
                p.rect(track, LINE, 3.);
                p.rect(Rect::new(track.x, track.y, track.w * f, 6.), CYAN, 3.);
                p.rect(
                    Rect::new(track.x + track.w * f - 9., r.y + 21., 18., 18.),
                    WHITE,
                    9.,
                );
                p.hit(id, Part::SliderTrack, track);
                p.text_right(
                    &row.label(&raw),
                    r.right() - 20.,
                    r.y + 37.,
                    ty(16.),
                    WHITE,
                    true,
                );
            }
            Kind::Text => {
                let shown = match &typing {
                    Some(s) => format!("{s}|"),
                    None => {
                        let v = (row.get)(&self.cfg);
                        if v.is_empty() { "None".into() } else { v }
                    }
                };
                let field = Rect::new(r.right() - 340., r.y + 10., 320., 40.);
                p.rect(field, BASE, 8.);
                p.border(
                    field,
                    if typing.is_some() { CYAN } else { LINE },
                    1.,
                    8.,
                    None,
                );
                let v = fit(p, &shown, 296., 15.);
                label(p, &v, field.x + 12., field.y + 27., 15., WHITE);
                p.hit(id, Part::Row, r);
                p.hit(id, Part::Value, field);
            }
            _ => {
                let shown = match &typing {
                    Some(s) => format!("{s}| fps · Enter"),
                    None => self.value_label(i),
                };
                p.hit(id, Part::Row, r);
                let left = Rect::new(r.right() - 330., r.y + 10., 40., 40.);
                let right = Rect::new(r.right() - 56., r.y + 10., 40., 40.);
                p.shape(left.inset(13., 12.), Shape::TriangleLeft, SUB);
                p.shape(right.inset(13., 12.), Shape::TriangleRight, SUB);
                let v = fit(p, &shown, 220., 16.);
                p.text_center(
                    &v,
                    r.right() - 173.,
                    r.y + 37.,
                    ty(16.),
                    if typing.is_some() { CYAN } else { WHITE },
                );
                p.hit(id, Part::StepLeft, left);
                p.hit(id, Part::StepRight, right);
            }
        }
        self.mark(p, id, r);
    }
    fn side(&mut self, p: &mut Painter, x: f32, y: f32) {
        let focus = if self.mode == InputMode::Pointer {
            self.hover.unwrap_or(self.focus)
        } else {
            self.focus
        };
        let r = Rect::new(x + SIDE_X, y + LIST_TOP + 22., SIDE_W, 240.);
        boxy(p, r, PANEL.with_alpha(235));
        let row = (ROW..TITLE)
            .contains(&focus)
            .then(|| (focus - ROW) as usize)
            .and_then(|i| ROWS.get(i));
        if let Some(row) = row {
            let t = fit(p, row.title, SIDE_W - 40., 19.);
            label(p, &t, r.x + 20., r.y + 36., 19., WHITE);
            p.wrap(row.help, r.x + 20., r.y + 68., SIDE_W - 40., ty(15.), SUB);
            if HDR_DETAIL.contains(&row.key) && !self.cfg.display.hdr {
                label(
                    p,
                    "Turn on HDR to change this.",
                    r.x + 20.,
                    r.bottom() - 22.,
                    14.,
                    AMBER,
                );
            }
        } else {
            label(p, "Settings", r.x + 20., r.y + 36., 19., WHITE);
            p.wrap(
                "Changes save automatically. Use Undo in the message at the bottom to go back.",
                r.x + 20.,
                r.y + 68.,
                SIDE_W - 40.,
                ty(15.),
                SUB,
            );
        }
        if self.page != Page::Graphics {
            return;
        }
        let mut top = r.bottom() + 16.;
        let guards = self.guardrails.clone();
        for (g, guard) in guards.iter().enumerate() {
            let color = match guard.severity {
                frontier::GuardrailSeverity::Conflict => PINK,
                frontier::GuardrailSeverity::Warning => AMBER,
                frontier::GuardrailSeverity::Info => CYAN,
            };
            let width = SIDE_W - 32.;
            let title_type = TypeToken {
                line: 21.,
                ..ty(17.)
            };
            let detail_type = TypeToken {
                line: 20.,
                ..ty(16.)
            };
            let title_h = p.wrapped_height(&guard.title, width, title_type);
            let detail_h = p.wrapped_height(&guard.detail, width, detail_type);
            let buttons_top = title_h + detail_h + 15.;
            let height = buttons_top + guard.fixes.len() as f32 * 40. + 10.;
            if top + height > y + LIST_BOTTOM {
                break;
            }
            let gr = Rect::new(x + SIDE_X, top, SIDE_W, height);
            p.rect(gr, PANEL.with_alpha(235), 12.);
            p.border(gr, color.alpha(0.5), 1., 12., None);
            let left = gr.x + 16.;
            p.wrap(&guard.title, left, top + 25., width, title_type, color);
            p.wrap(
                &guard.detail,
                left,
                top + 28. + title_h,
                width,
                detail_type,
                SUB,
            );
            for (f, fix) in guard.fixes.iter().enumerate() {
                self.button(
                    p,
                    GUARD + g as u32 * 4 + f as u32,
                    Rect::new(left, top + buttons_top + f as f32 * 40., width, 34.),
                    &fix.label,
                    false,
                );
            }
            top += height + 10.;
        }
    }
    fn tile(&mut self, p: &mut Painter, id: u32, r: Rect, title: &str, sub: &str) {
        p.rect(
            r,
            if self.highlighted(id) {
                Rgba::hex(0x2a2542)
            } else {
                PANEL.with_alpha(235)
            },
            16.,
        );
        p.border(r, LINE, 1., 16., None);
        // Room for the switch only on the tiles that have one.
        let switch = matches!(id, INCLUDE_SAVE | INTRO);
        let (tw, sw) = match id {
            _ if switch => (r.w - 110., r.w - 36.),
            _ => (r.w - 40., r.w - 36.),
        };
        let t = fit(p, title, tw, 19.);
        label(p, &t, r.x + 20., r.y + 40., 19., WHITE);
        if id != PRESENCE {
            let s = fit(p, sub, sw, 13.);
            p.text(&s, r.x + 20., r.y + 70., ty(13.), SUB, false);
        }
        p.hit(id, Part::Button, r);
        self.mark(p, id, r);
    }
    fn heap_line(&self) -> String {
        match &self.heap {
            Some(r) => match r.state {
                nv_heap::State::Offer => format!(
                    "Raise to {} MB{}",
                    r.target,
                    r.last_read
                        .map_or(String::new(), |v| format!(" · now {v} MB"))
                ),
                nv_heap::State::Adequate | nv_heap::State::Verified => {
                    format!("OK · {} MB", r.last_read.unwrap_or(r.target))
                }
                state => format!("{state:?} · Retry"),
            },
            None => self.heap_status.clone(),
        }
    }
    fn tools(&mut self, p: &mut Painter, x: f32, y: f32) {
        label(p, "Tools", x + 48., y + 140., 30., WHITE);
        let cache = self.cache_dir().display().to_string();
        let overrides = self.cfg.overrides.len();
        let steam = if self.installed {
            "Already in Steam · Add again".to_string()
        } else if self.steam.is_empty() {
            "Sign into Steam once first".to_string()
        } else {
            "Shortcut with artwork".to_string()
        };
        let report = if self.include_save {
            "Zip of logs · includes latest save"
        } else {
            "Zip of logs for a bug report"
        };
        let intro = if self.intro_plays() { "Off · the Rockstar intro plays" } else { "On · starts at the game's menu" };
        let presence = presence_label(&self.presence_mode()).to_string();
        let test_builds = match (self.cfg.ui.test_builds, self.cfg.ui.update_feed.trim().is_empty()) {
            (_, true) => "Set update_feed in lmb.toml first".to_string(),
            (true, false) => "On · Offer TEST builds for manual update".to_string(),
            (false, false) => "Off · stable updates only".to_string(),
        };
        let tiles: [(u32, &str, String); 16] = [
            (SHADERS, "Shader cache", cache),
            (
                SAVES,
                "Save manager",
                "Import, back up and restore saves".into(),
            ),
            (HISTORY, "Snapshots", "Restore earlier settings".into()),
            (
                OVERLAY_PAGE,
                "Overlay & UI",
                "Performance overlay, HUD, updates".into(),
            ),
            (STEAM, "Add to Steam", steam),
            (
                DESKTOP,
                "Desktop shortcut",
                "Start the game from your desktop".into(),
            ),
            (HEAP, "NVIDIA shader heap", self.heap_line()),
            (REPORT, "Bug report", report.into()),
            (LOGS, "Open logs folder", "Launcher and game logs".into()),
            (
                LMB_FILE,
                "Open lmb.toml",
                "All launcher settings in one file".into(),
            ),
            (
                OVERRIDES,
                "Developer overrides",
                format!("{overrides} active · edit [overrides] in lmb.toml"),
            ),
            (
                INCLUDE_SAVE,
                "Include latest save",
                "Attach your newest save to bug reports".into(),
            ),
            (INTRO, "Skip the intro", intro.into()),
            (PRESENCE, "Discord status", presence),
            (
                super::performance::PERF_PAGE,
                "Performance",
                "Last session: fps, stutter, memory".into(),
            ),
            (TEST_BUILDS, "Test builds", test_builds),
        ];
        for (n, (id, title, sub)) in tiles.iter().enumerate() {
            let (col, row) = ((n % 4) as f32, (n / 4) as f32);
            let r = Rect::new(x + 48. + col * 298., y + 164. + row * 118., 286., 104.);
            self.tile(p, *id, r, title, sub);
            let on = match *id {
                INCLUDE_SAVE => Some(self.include_save),
                INTRO => Some(!self.intro_plays()),
                TEST_BUILDS => Some(self.cfg.ui.test_builds),
                _ => None,
            };
            if *id == PRESENCE {
                let mode = self.presence_mode();
                let stop = PRESENCE_MODES.iter().position(|m| *m == mode).unwrap_or(2);
                self.toggle3(p, r.x + 16., r.y + 56., r.w - 32., stop);
            }
            if let Some(on) = on {
                self.toggle(p, *id, r.right() - 76., r.y + 18., on);
            }
        }
        let below = y + 164. + 4. * 118.;
        if self.steam.len() > 1 {
            let name = format!(
                "Steam account {} of {}",
                self.account + 1,
                self.steam.len()
            );
            self.button(p, ACCOUNT, Rect::new(x + 48., below, 300., 44.), &name, false);
        }
        self.consent(p, Rect::new(x + 446., below, 382., 46.));
        let check = match &self.update {
            Some(u) => format!("Update to {}", u.version),
            None if self.update_job.is_some() => "Checking for updates…".to_string(),
            None => format!("Check for updates · {}", env!("CARGO_PKG_VERSION")),
        };
        let id = if self.update.is_some() { UPDATE_APPLY } else { UPDATE_CHECK };
        self.button(p, id, Rect::new(x + 848., below, 384., 44.), &check, self.update.is_some());
        if let Some(path) = self.last_report.clone() {
            let t = fit(p, &format!("Last report · {}", path.display()), 860., 15.);
            label(p, &t, x + 48., below + 76., 15., SUB);
            self.button(
                p,
                REPORT_REVEAL,
                Rect::new(x + 1064., below + 50., 168., 40.),
                "Show file",
                false,
            );
        }
    }
    fn shader(&mut self, p: &mut Painter, x: f32, y: f32) {
        self.back(p, x, y, "Shader cache");
        let dir = self.cache_dir();
        let r = Rect::new(x + 48., y + 170., 1184., 92.);
        boxy(p, r, PANEL.with_alpha(235));
        let custom = !self.cfg.meta.cache_dir.trim().is_empty();
        label(
            p,
            if custom {
                "Custom folder"
            } else {
                "Default folder"
            },
            r.x + 20.,
            r.y + 32.,
            15.,
            SUB,
        );
        let t = fit(p, &dir.display().to_string(), r.w - 40., 18.);
        label(p, &t, r.x + 20., r.y + 66., 18., WHITE);
        let buttons = [
            (CACHE_PICK, "Choose folder…"),
            (CACHE_OPEN, "Open folder"),
            (CACHE_CLEAR, "Clear cache"),
            (CACHE_RESET, "Reset to default"),
        ];
        for (i, (id, text)) in buttons.iter().enumerate() {
            self.button(
                p,
                *id,
                Rect::new(x + 48. + i as f32 * 248., y + 286., 236., 50.),
                text,
                false,
            );
        }
        p.wrap(
            "Clearing the cache makes the next launch compile shaders again. The game must be closed.",
            x + 48.,
            y + 380.,
            1184.,
            ty(15.),
            SUB,
        );
        if let Some(clean) = self.cleanup.label(false) {
            let armed = self.cleanup.armed();
            self.button(
                p,
                if armed { CONFIRM_CLEAN } else { CLEAN },
                Rect::new(x + 48., y + 430., 560., 50.),
                &clean,
                armed,
            );
        } else if let Some(old) = self.old_cache() {
            let name = old
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.button(
                p,
                OLD_CACHE,
                Rect::new(x + 48., y + 430., 560., 50.),
                &format!("Delete old shader cache · {name}"),
                false,
            );
        }
    }
    fn saves(&mut self, p: &mut Painter, x: f32, y: f32) {
        self.back(p, x, y, "Save manager");
        label(p, "Found save folders", x + 48., y + 190., 17., PINK);
        let sources = self.save_sources.clone();
        if sources.is_empty() {
            label(
                p,
                "No other saves found. Use Import from folder…",
                x + 48.,
                y + 230.,
                16.,
                SUB,
            );
        }
        for (i, src) in sources.iter().take(4).enumerate() {
            let r = Rect::new(x + 48., y + 204. + i as f32 * 60., 1184., 52.);
            boxy(p, r, PANEL.with_alpha(235));
            let line = format!(
                "{} · {} saves · {}",
                src.label,
                src.slot_count,
                legacy_cache::readable(src.total_bytes)
            );
            let t = fit(p, &line, 980., 16.);
            label(p, &t, r.x + 18., r.y + 32., 16., WHITE);
            self.button(
                p,
                SAVE_SOURCE + i as u32,
                Rect::new(r.right() - 150., r.y + 7., 140., 38.),
                "Import",
                false,
            );
        }
        let mid = y + 204. + sources.len().clamp(1, 4) as f32 * 60. + 16.;
        self.button(
            p,
            SAVE_BACKUP,
            Rect::new(x + 48., mid, 236., 48.),
            "Back up now",
            false,
        );
        self.button(
            p,
            SAVE_PICK,
            Rect::new(x + 296., mid, 260., 48.),
            "Import from folder…",
            false,
        );
        label(p, "Backups", x + 48., mid + 90., 17., PINK);
        let backups = self.backups.clone();
        if backups.is_empty() {
            label(p, "No backups yet", x + 48., mid + 124., 16., SUB);
        }
        for (i, dir) in backups.iter().take(4).enumerate() {
            let r = Rect::new(x + 48., mid + 104. + i as f32 * 56., 1184., 48.);
            boxy(p, r, PANEL.with_alpha(235));
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let t = fit(p, &name, 980., 15.);
            label(p, &t, r.x + 18., r.y + 30., 15., WHITE);
            self.button(
                p,
                BACKUP + i as u32,
                Rect::new(r.right() - 150., r.y + 6., 140., 36.),
                "Restore",
                false,
            );
        }
    }
    fn history(&mut self, p: &mut Painter, x: f32, y: f32) {
        self.back(p, x, y, "Snapshots");
        let rows: Vec<_> = self
            .snapshots
            .iter()
            .skip(self.offset)
            .take(PAGE_SIZE)
            .cloned()
            .collect();
        if rows.is_empty() {
            label(p, "No saved settings yet", x + 48., y + 200., 17., SUB);
        }
        for (i, snap) in rows.iter().enumerate() {
            let r = Rect::new(x + 48., y + 168. + i as f32 * 70., 1184., 60.);
            boxy(p, r, PANEL.with_alpha(235));
            let pin = if snap.pinned { "★ " } else { "" };
            label(
                p,
                &format!("{pin}{}", snap.display_time),
                r.x + 18.,
                r.y + 26.,
                15.,
                CYAN,
            );
            let summary = if snap.summary.is_empty() {
                "Settings saved"
            } else {
                snap.summary.as_str()
            };
            let t = fit(p, summary, 980., 15.);
            label(p, &t, r.x + 18., r.y + 48., 15., WHITE);
            self.button(
                p,
                RESTORE + i as u32,
                Rect::new(r.right() - 150., r.y + 10., 140., 40.),
                "Restore",
                false,
            );
        }
        if self.offset > 0 {
            self.button(p, PREV, Rect::new(x + 48., y + 668., 160., 44.), "Newer", false);
        }
        if self.offset + PAGE_SIZE < self.snapshots.len() {
            self.button(
                p,
                MORE,
                Rect::new(x + 1072., y + 668., 160., 44.),
                "Older",
                false,
            );
        }
    }
    fn launching_view(&mut self, p: &mut Painter, x: f32, y: f32) {
        let r = Rect::new(x + 290., y + 210., 700., 340.);
        boxy(p, r, PANEL.with_alpha(240));
        label(p, "Starting the game", r.x + 40., r.y + 64., 30., WHITE);
        let (phase, fraction, message) = match &self.launch {
            Some(l) => (
                l.phase(),
                l.fraction(),
                l.progress
                    .as_ref()
                    .map(|p| p.message.clone())
                    .unwrap_or_default(),
            ),
            None => ("Finishing".into(), Some(1.), String::new()),
        };
        label(p, &phase, r.x + 40., r.y + 118., 19., CYAN);
        let bar = Rect::new(r.x + 40., r.y + 150., r.w - 80., 12.);
        p.rect(bar, LINE, 6.);
        match fraction {
            Some(f) => p.rect(
                Rect::new(bar.x, bar.y, (bar.w * f).max(12.), 12.),
                CYAN,
                6.,
            ),
            None => {
                let t = if self.reduced() {
                    0.35
                } else {
                    self.animate = true;
                    (self.now() * 0.6).fract() as f32
                };
                let w = bar.w * 0.25;
                p.rect(Rect::new(bar.x + (bar.w - w) * t, bar.y, w, 12.), CYAN, 6.);
            }
        }
        if let Some(f) = fraction {
            p.text_right(
                &format!("{:.0}%", f * 100.),
                bar.right(),
                r.y + 196.,
                ty(16.),
                SUB,
                true,
            );
        }
        let m = fit(p, &message, r.w - 160., 16.);
        label(p, &m, r.x + 40., r.y + 196., 16., SUB);
        p.wrap(
            "The launcher minimizes when the game window opens and comes back when you quit.",
            r.x + 40.,
            r.y + 240.,
            r.w - 80.,
            ty(14.),
            SUB,
        );
        self.button(
            p,
            CANCEL,
            Rect::new(r.right() - 200., r.bottom() - 70., 160., 48.),
            "Cancel",
            false,
        );
    }
    fn crash_view(&mut self, p: &mut Painter, x: f32, y: f32) {
        let Some(diag) = self.crash.clone() else {
            return;
        };
        label(p, "The game closed unexpectedly", x + 48., y + 134., 17., PINK);
        let t = fit(p, &diag.title, 1184., 32.);
        label(p, &t, x + 48., y + 180., 32., WHITE);
        label(
            p,
            &format!("Exit code {}", diag.code_hex),
            x + 48.,
            y + 214.,
            16.,
            SUB,
        );
        let bottom = p.wrap(&diag.summary, x + 48., y + 254., 1184., ty(16.), WHITE);
        let mut top = bottom + 30.;
        if !diag.faulting_pipelines.is_empty() {
            label(p, "Shaders in flight", x + 48., top, 15., AMBER);
            let mut shown = diag
                .faulting_pipelines
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join("  ");
            if diag.faulting_pipelines.len() > 4 {
                shown.push_str(&format!("  +{} more", diag.faulting_pipelines.len() - 4));
            }
            p.text(&shown, x + 48., top + 26., ty(15.), WHITE, true);
            top += 56.;
        }
        let fixes = self.crash_fixes();
        for (i, fix) in fixes.iter().enumerate() {
            let (col, row) = ((i % 3) as f32, (i / 3) as f32);
            let r = Rect::new(x + 48. + col * 398., top + row * 62., 382., 50.);
            self.button(p, CRASH + i as u32, r, fix.label(), fix.recommended(&diag));
        }
    }
}
