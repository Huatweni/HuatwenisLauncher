//! The stable update prompt: a panel inside the launcher over a blurred picture of the page.
//! It is opened only once the START screen is gone, and takes all input while it is up.

use super::kit::{Ink, SURFACE, Size, TEXT, Tone, bold, tok};
use super::paint::{BASE, CANVAS_H, LINE, SUB, canvas};
use super::*;

const UPDATE: u32 = 0x5550_4401;
const LATER: u32 = 0x5550_4402;
const SKIP: u32 = 0x5550_4403;
const BUTTONS: [(u32, StableAnswer); 3] =
    [(UPDATE, StableAnswer::UpdateNow), (LATER, StableAnswer::Later), (SKIP, StableAnswer::Skip)];
/// Keys and pad buttons held over from START must not answer the question.
const ARM: Duration = Duration::from_millis(400);

pub(super) struct UpdatePanel {
    version: String,
    opened: Instant,
    selected: usize,
    pressed: Option<u32>,
    /// Size and theme the blurred page was made for.
    shot: Option<(u32, u32, String)>,
}

impl AppState {
    pub(super) fn open_update_panel(&mut self, version: String) {
        self.update_panel = Some(UpdatePanel {
            version,
            opened: Instant::now(),
            selected: 0,
            pressed: None,
            shot: None,
        });
        self.hover = None;
        self.down = None;
        self.focus = UPDATE;
        self.animate = true;
    }

    /// The version the update panel is offering, while it is open.
    pub fn update_offer(&self) -> Option<&str> {
        self.update_panel.as_ref().map(|u| u.version.as_str())
    }

    fn close_update_panel(&mut self) {
        self.update_panel = None;
        // A different size makes the next page paint its plain background again.
        self.backdrop = Image::new(0, 0);
        self.hover = None;
        self.down = None;
        self.reset_focus();
        self.animate = true;
    }

    pub(super) fn paint_update_panel(&mut self, spec: OutputSpec) -> Result<()> {
        let key = (spec.width, spec.height, self.cfg.ui.ui_theme.clone());
        if self.update_panel.as_ref().is_some_and(|u| u.shot.as_ref() != Some(&key)) {
            // Draw the page as it is, keep a picture of it, and blur that.
            self.backdrop = Image::new(0, 0);
            self.paint_page(spec)?;
            let shot = self.software();
            self.backdrop = blurred(&shot);
            self.bg_revision += 1;
            if let Some(u) = &mut self.update_panel {
                u.shot = Some(key);
                // Count from when it can be seen, not from before the blur was made.
                u.opened = Instant::now();
            }
        }
        let Some((version, selected)) =
            self.update_panel.as_ref().map(|u| (u.version.clone(), u.selected))
        else {
            return self.paint_page(spec);
        };
        let (s, _, _) = canvas(spec.width, spec.height);
        self.seq += 1;
        self.animate = false;
        let mut packet = std::mem::take(&mut self.packet);
        let mut text = self.text.take().unwrap();
        if text.overflowed() {
            text.start_generation();
        }
        text.set_scale(s);
        packet.reset(spec, self.seq);
        let mut p = Painter::new(&mut packet, &mut text);
        p.s = s;
        p.begin_slot(SLOT_MIDDLE);
        let (fw, fh) = (spec.width as f32 / s, spec.height as f32 / s);
        p.rect(Rect::new(0., 0., fw, fh), BASE.alpha(0.55), 0.);
        let (w, h) = (560., 340_f32.min(CANVAS_H));
        let lift = self.spring(902, 18., 0., SPRING_PAGE);
        let card = Rect::new((fw - w) / 2., (fh - h) / 2. + lift, w, h);
        p.rect(Rect::new(card.x, card.y + 10., card.w, card.h), BASE.alpha(0.5), 18.);
        p.rect(card, SURFACE, 18.);
        p.border(card, LINE, 1.5, 18., None);
        let cx = card.x + card.w / 2.;
        p.text_center("Update available", cx, card.y + 58., bold(26.), TEXT);
        p.text_center(
            &format!("Huatweni's Launcher {version}"),
            cx,
            card.y + 96.,
            bold(16.),
            TEXT,
        );
        p.text_center(
            &format!("You have v{}. Do you want to update now?", env!("CARGO_PKG_VERSION")),
            cx,
            card.y + 132.,
            tok(Size::Body),
            SUB,
        );
        p.text_center(
            "Your saves and settings are kept. The download is checked first.",
            cx,
            card.y + 158.,
            tok(Size::Small),
            SUB,
        );
        let inner = card.w - 72.;
        let update = Rect::new(card.x + 36., card.y + 188., inner, 52.);
        let half = (inner - 14.) / 2.;
        let later = Rect::new(update.x, update.bottom() + 14., half, 44.);
        let skip = Rect::new(later.right() + 14., later.y, half, 44.);
        self.btn_on(&mut p, UPDATE, update, "Update now", Tone::Primary, SURFACE);
        self.btn_on(&mut p, LATER, later, "Later", Tone::Secondary, SURFACE);
        self.btn_on(&mut p, SKIP, skip, "Skip this version", Tone::Ghost, SURFACE);
        if self.mode != InputMode::Pointer {
            self.focus = BUTTONS[selected].0;
            let r = [update, later, skip][selected];
            self.mark(&mut p, self.focus, r);
        }
        let hint = "Esc: ask again next time";
        let width = p.measure(hint, tok(Size::Small), false);
        self.text(&mut p, hint, cx - width / 2., card.bottom() - 14., Size::Small, Ink::Mute);
        let err = p.error();
        self.animate |= text.overflowed();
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

    fn answer_panel(&mut self, at: usize) -> Result<Action> {
        self.close_update_panel();
        self.answer_stable_prompt(BUTTONS[at].1)?;
        Ok(Action::None)
    }

    pub(super) fn update_panel_input(&mut self, input: Input) -> Result<Action> {
        let under = |a: &Self, x, y| {
            a.hits
                .test(x, y, a.displayed, a.mask)
                .map(|h| h.node)
                .filter(|n| BUTTONS.iter().any(|(id, _)| id == n))
        };
        let Some(panel) = &self.update_panel else {
            return Ok(Action::None);
        };
        let (mut selected, armed) = (panel.selected, panel.opened.elapsed() >= ARM);
        let pressed = panel.pressed;
        match input {
            Input::Move(x, y) => {
                self.mode = InputMode::Pointer;
                self.hover = under(self, x, y);
                if let Some(at) = BUTTONS.iter().position(|(id, _)| Some(*id) == self.hover) {
                    selected = at;
                }
            }
            Input::Down(x, y) => {
                self.mode = InputMode::Pointer;
                self.hover = under(self, x, y);
                let id = self.hover;
                self.down = id.map(|id| (id, Part::Button));
                if let Some(u) = &mut self.update_panel {
                    u.pressed = id;
                }
            }
            Input::Up(x, y) => {
                self.down = None;
                if let Some(u) = &mut self.update_panel {
                    u.pressed = None;
                }
                let over = under(self, x, y).filter(|id| Some(*id) == pressed);
                if let Some(at) = BUTTONS.iter().position(|(id, _)| Some(*id) == over) {
                    return self.answer_panel(at);
                }
            }
            Input::Key(27) | Input::Pad(8192) => return self.answer_panel(1),
            Input::Key(13 | 32) | Input::Char(' ') | Input::Pad(4096) => {
                if armed {
                    return self.answer_panel(selected);
                }
            }
            Input::Key(37 | 38) | Input::Pad(1 | 4) => {
                self.mode = InputMode::Keyboard;
                selected = (selected + 2) % 3;
            }
            Input::Key(9 | 39 | 40) | Input::Pad(2 | 8) => {
                self.mode = InputMode::Keyboard;
                selected = (selected + 1) % 3;
            }
            _ => {}
        }
        if let Some(u) = &mut self.update_panel {
            u.selected = selected;
        }
        self.animate = true;
        Ok(Action::None)
    }
}

/// A soft blur made at a quarter of the size, so it costs little even at 4K.
fn blurred(src: &Image) -> Image {
    const STEP: usize = 4;
    const RADIUS: usize = 2;
    let (w, h) = (src.width as usize, src.height as usize);
    if w == 0 || h == 0 {
        return Image::new(src.width, src.height);
    }
    let (sw, sh) = (w.div_ceil(STEP), h.div_ceil(STEP));
    let mut small = vec![[0u32; 3]; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for yy in y * STEP..((y + 1) * STEP).min(h) {
                for xx in x * STEP..((x + 1) * STEP).min(w) {
                    let at = (yy * w + xx) * 4;
                    for c in 0..3 {
                        sum[c] += u32::from(src.rgba[at + c]);
                    }
                    n += 1;
                }
            }
            small[y * sw + x] = sum.map(|v| v / n);
        }
    }
    // Three box passes each way are close to a gaussian.
    let mut other = small.clone();
    for _ in 0..3 {
        for (across, len, lines) in [(true, sw, sh), (false, sh, sw)] {
            for line in 0..lines {
                let at = |i: usize| if across { line * sw + i } else { i * sw + line };
                for i in 0..len {
                    let mut sum = [0u32; 3];
                    for k in 0..=RADIUS * 2 {
                        let j = (i + k).saturating_sub(RADIUS).min(len - 1);
                        for c in 0..3 {
                            sum[c] += small[at(j)][c];
                        }
                    }
                    other[at(i)] = sum.map(|v| v / (RADIUS as u32 * 2 + 1));
                }
            }
            std::mem::swap(&mut small, &mut other);
        }
    }
    // Back to full size, blending between the small pixels.
    let near = |v: usize, max: usize| {
        let f = ((v as f32 + 0.5) / STEP as f32 - 0.5).max(0.);
        let a = (f as usize).min(max - 1);
        (a, (a + 1).min(max - 1), f.fract())
    };
    let mut out = Image::new(src.width, src.height);
    for y in 0..h {
        let (y0, y1, ty) = near(y, sh);
        for x in 0..w {
            let (x0, x1, tx) = near(x, sw);
            let at = (y * w + x) * 4;
            for c in 0..3 {
                let row = |y: usize| {
                    small[y * sw + x0][c] as f32 * (1. - tx) + small[y * sw + x1][c] as f32 * tx
                };
                out.rgba[at + c] = (row(y0) * (1. - ty) + row(y1) * ty).round() as u8;
            }
            out.rgba[at + 3] = 255;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (1408, 814);

    fn app(dir: &Path) -> Result<AppState> {
        let mut app = smoke::fixture(dir, None, dir.join("art"))?;
        app.cfg.ui.reduce_motion = true;
        app.goto(Page::Home);
        app.update = Some(updater::ReleaseInfo {
            tag: "v9.9.9".into(),
            version: "9.9.9".into(),
            notes: String::new(),
            asset_name: None,
            asset_url: None,
            asset_sha256: None,
        });
        app.stable_prompt = true;
        Ok(app)
    }

    fn frame(app: &mut AppState) -> Result<()> {
        app.paint(OutputSpec::new(SIZE.0, SIZE.1, 1))?;
        app.soft_publish();
        Ok(())
    }

    fn click(app: &mut AppState, id: u32) -> Result<Action> {
        let r = app.hits.iter().find(|h| h.node == id).context("button")?.rect;
        let (x, y) = (r.x + r.w / 2., r.y + r.h / 2.);
        app.input(Input::Down(x, y))?;
        app.input(Input::Up(x, y))
    }

    #[test]
    fn the_panel_waits_for_start_and_takes_all_input() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = app(dir.path())?;
        app.splash = Some(splash::Splash::default());
        app.poll()?;
        assert!(app.update_offer().is_none(), "not before START");
        frame(&mut app)?;
        app.input(Input::Key(13))?;
        app.poll()?;
        assert!(app.splash.is_none());
        assert_eq!(app.update_offer(), Some("9.9.9"));
        frame(&mut app)?;
        assert!(app.hits.iter().all(|h| BUTTONS.iter().any(|(id, _)| *id == h.node)));
        // A held Enter does not answer at once, and tab buttons do nothing.
        app.input(Input::Key(13))?;
        app.input(Input::Pad(512))?;
        assert!(app.update_offer().is_some());
        assert_eq!(app.page, Page::Home);
        app.input(Input::Key(27))?;
        assert!(app.update_offer().is_none());
        assert!(app.update.is_some(), "Later keeps the offer");
        frame(&mut app)?;
        assert!(app.backdrop.rgba.chunks_exact(4).all(|p| p == [16, 14, 32, 255]));
        Ok(())
    }

    #[test]
    fn later_and_skip_answer_by_mouse_and_keys() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = app(dir.path())?;
        app.poll()?;
        frame(&mut app)?;
        click(&mut app, LATER)?;
        assert!(app.update_offer().is_none() && app.update.is_some());
        app.stable_prompt = true;
        app.poll()?;
        frame(&mut app)?;
        app.update_panel.as_mut().unwrap().opened = Instant::now() - ARM;
        app.input(Input::Key(38))?;
        app.input(Input::Key(13))?;
        assert!(app.update_offer().is_none());
        assert!(app.update.is_none(), "Skip drops the offer");
        Ok(())
    }

    /// Set `LARP_SHOTS` to a folder for pictures of the panel in dark, light and custom colours.
    #[test]
    fn pictures_of_the_panel() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = app(dir.path())?;
        app.poll()?;
        let out = std::env::var_os("LARP_SHOTS").map(PathBuf::from);
        let themes = larp_settings::theme::all();
        #[cfg(windows)]
        let mut surface = crate::window::Surface::new(true)?;
        for theme in &themes {
            app.cfg.ui.ui_theme = theme.id.to_string();
            frame(&mut app)?;
            #[cfg(windows)]
            let img = surface.draw(&mut app, true)?.context("frame")?;
            #[cfg(not(windows))]
            let img = app.software();
            if let Some(out) = &out {
                larp_ui::soft::write_png(&img, &out.join(format!("update-{}.png", theme.id)))?;
            }
        }
        Ok(())
    }
}
