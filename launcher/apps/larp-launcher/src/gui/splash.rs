use super::kit::{bold, hatch, primary_fill};
use super::paint::{BASE, CYAN, DARK, SUB, WHITE};
use super::*;

mod sound;

// Seconds from the first splash frame until the glare runs over the title.
fn glare_start() -> f32 {
    total_chars() as f32 * STEP_MS as f32 / 1000. + 0.25
}

// The startup sound starts once, and not at all if the first glare is already over.
fn first_sound(age: f32, sounded: &mut bool) -> bool {
    (0.0..glare_start() + GLARE_SECS).contains(&age) && !std::mem::replace(sounded, true)
}

#[test]
fn sound_starts_once_and_only_with_the_intro() {
    let mut played = false;
    assert!(!first_sound(-0.01, &mut played));
    assert!(first_sound(0.0, &mut played));
    assert!(!first_sound(0.1, &mut played));
    assert!(!first_sound(glare_start() + GLARE_SECS, &mut false));
    assert!(!first_sound(GLARE_EVERY + glare_start(), &mut false));
}

const TITLE: &str = "Huatweni's Launcher";
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
pub(super) const START: u32 = 0x53544152;
// Milliseconds per typed character (title, then version).
const STEP_MS: u128 = 45;
// Short pause after typing, then the Start button fades in over FADE_MS.
const HOLD_MS: u128 = 150;
const FADE_MS: u128 = 750;
// Length of the fade/slide out after Start is pressed.
const OUT_MS: u128 = 450;
// The glare over the title: how long one pass takes and how often it comes.
const GLARE_SECS: f32 = 1.5;
const GLARE_EVERY: f32 = 5.;

#[derive(Default)]
pub(super) struct Splash {
    since: Option<Instant>,
    ready: bool,
    pressed: bool,
    sounded: bool,
    sound: Option<sound::Playback>,
    // Set when Start was pressed; the splash then animates out before it is removed.
    leaving: Option<(Instant, Duration)>,
}

impl Splash {
    /// A splash that started `ms` ago (for screenshots).
    pub(super) fn started_ago(ms: u64) -> Self {
        Splash { since: Some(Instant::now() - Duration::from_millis(ms)), ..Default::default() }
    }
}

// Smoothstep ease-in-out, input clamped to 0..1.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn total_chars() -> usize {
    TITLE.len() + VERSION.len()
}

// Returns the typed part of the title and of the version for the given time.
// Both are ASCII, so byte slicing is safe.
fn reveal_text(elapsed: Duration, reduced: bool) -> (&'static str, &'static str) {
    let total = total_chars();
    let n = if reduced {
        total
    } else {
        (elapsed.as_millis() / STEP_MS) as usize
    };
    let n = n.min(total);
    let title = &TITLE[..n.min(TITLE.len())];
    let version = &VERSION[..n.saturating_sub(TITLE.len())];
    (title, version)
}

// 0.0 while typing, then eases to 1.0 over FADE_MS.
fn fade_alpha(elapsed: Duration, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    let done = total_chars() as u128 * STEP_MS + HOLD_MS;
    ease(elapsed.as_millis().saturating_sub(done) as f32 / FADE_MS as f32)
}

impl AppState {
    pub(super) fn paint_splash(&mut self, p: &mut Painter, width: f32, height: f32) {
        // Only the launcher's own reduce-motion setting skips the animation.
        // The Windows "animation effects" flag no longer hides the typing.
        let reduced = self.cfg.ui.reduce_motion;
        let splash = self.splash.as_mut().unwrap();
        let mut elapsed = splash.since.get_or_insert_with(Instant::now).elapsed();
        // Freeze the entrance where it was when Start was pressed.
        if let Some((_, at)) = splash.leaving {
            elapsed = at;
        }
        // Exit progress 0..1 (eased) once Start was pressed.
        let leaving = splash.leaving.is_some();
        let out = splash.leaving.map(|(t, _)| ease(t.elapsed().as_millis() as f32 / OUT_MS as f32));
        if out.is_some_and(|o| o >= 1.0) {
            // Exit finished: the caller paints the page in this same frame.
            self.finish_splash();
            return;
        }
        let out = out.unwrap_or(0.0);
        let (title, version) = reveal_text(elapsed, reduced);
        let typing_done = title.len() + version.len() == total_chars();
        let alpha = fade_alpha(elapsed, reduced);
        // Start is only live once it is visible (alpha > 0), so it cannot be clicked while invisible.
        splash.ready = typing_done && alpha * 255. >= 1.0 && !leaving;
        let ready = splash.ready;
        self.animate = leaving || !(typing_done && alpha >= 1.0);
        let t = elapsed.as_secs_f32();
        if self.cfg.ui.intro_sound && !self.smoke && !reduced && !leaving && first_sound(t, &mut splash.sounded) {
            splash.sound = sound::play(sound::file(&self.root), t, rows::music_volume(&self.cfg));
        }

        // Cinematic titles: letterbox bars slide in, the name types out in wide capitals over a
        // rule that grows from the centre, a light sweeps across, then START fades up.
        let keep = 1.0 - out;
        let lift = -10. * out;
        let (cx, cy) = (width / 2., height / 2.);
        p.rect(Rect::new(0., 0., width, height), BASE.with_alpha((keep * 255.) as u8), 0.);
        // Letterbox bars.
        let bars = if reduced { 1.0 } else { ease(t / 0.6) } * (1.0 - out);
        let bh = height * 0.11 * bars;
        p.rect(Rect::new(0., 0., width, bh), Rgba::hex(0x000000).alpha(keep), 0.);
        p.rect(Rect::new(0., height - bh, width, bh), Rgba::hex(0x000000).alpha(keep), 0.);

        // Title in tracked capitals; the full width is measured first so nothing shifts.
        let font = bold(46.);
        let track = 9.;
        let upper: Vec<String> = TITLE.chars().map(|c| c.to_uppercase().collect()).collect();
        let widths: Vec<f32> = upper.iter().map(|c| p.measure(c, font, false) + track).collect();
        let full: f32 = widths.iter().sum::<f32>() - track;
        let left = cx - full / 2.;
        let base_y = cy - 18. + lift;
        let mut x = left;
        let mut glyphs = Vec::with_capacity(upper.len());
        for (i, c) in upper.iter().enumerate().take(title.len()) {
            // Each letter settles from slightly below as it is typed.
            let age = if reduced { 1.0 } else { ((t * 1000. - (i as f32 * STEP_MS as f32)) / 160.).clamp(0., 1.) };
            let dy = (1. - ease(age)) * 6.;
            p.text(c, x, base_y + dy, font, WHITE.alpha(keep * (0.35 + 0.33 * ease(age))), false);
            glyphs.push((c.as_str(), x));
            x += widths[i];
        }
        // The rule under the title grows with the typing.
        let typed = (title.len() + version.len()) as f32 / total_chars() as f32;
        let rw = (full + 40.) * ease(typed);
        p.rect(Rect::new(cx - rw / 2., base_y + 22., rw, 1.), WHITE.alpha(0.35 * keep), 0.);
        // Version, small and tracked, centred under the rule.
        let vfont = bold(13.);
        let vchars: Vec<String> = VERSION.chars().map(|c| c.to_uppercase().collect()).collect();
        let vw: Vec<f32> = vchars.iter().map(|c| p.measure(c, vfont, false) + 4.).collect();
        let vfull: f32 = vw.iter().sum::<f32>() - 4.;
        let mut vx = cx - vfull / 2.;
        for (i, c) in vchars.iter().enumerate().take(version.len()) {
            p.text(c, vx, base_y + 50., vfont, SUB.alpha(keep), false);
            vx += vw[i];
        }

        if !typing_done {
            // A blinking caret after the last typed character.
            let on = (t * 2.2).fract() < 0.6;
            let (x, y, h) = if version.is_empty() {
                (x + 2., base_y - 40., 44.)
            } else {
                (vx + 1., base_y + 37., 16.)
            };
            if on {
                p.rect(Rect::new(x, y, 3., h), WHITE, 1.);
            }
        } else if !reduced && !leaving {
            // A glare runs over the letters (and only them), then again every few seconds.
            self.animate = true;
            let done = glare_start();
            let sweep = ((t - done).max(0.) % GLARE_EVERY / GLARE_SECS).min(1.);
            if t > done && sweep < 1. {
                let at = left - 140. + (full + 280.) * ease(sweep);
                for (c, x) in &glyphs {
                    p.text_glare(c, *x, base_y, font, at, 130., CYAN.alpha(0.22));
                    p.text_glare(c, *x, base_y, font, at, 64., Rgba::hex(0xffffff));
                }
            }
        }
        if typing_done && alpha * 255. >= 1.0 {
            // START rises a few pixels into place while it fades in, and fades out with the rest.
            let a = alpha * keep;
            let r = Rect::new(cx - 100., cy + 74. + (1.0 - alpha) * 12. + lift, 200., 50.);
            // Pointing at START (or having it focused without a mouse) makes it glow.
            let glow = self.hover_t(START);
            let breath = if glow > 0.01 && !reduced { 0.85 + 0.15 * (t * 3.2).sin() } else { 1. };
            if a >= 0.999 {
                primary_fill(p, r, glow * breath);
            } else {
                p.slant(r, super::kit::lean(r.h), WHITE.alpha(a));
            }
            hatch(p, r, DARK, 0.6, 0.14 * a);
            p.heavy = true;
            let label = "START";
            let w = p.measure(label, bold(17.), false) + 3. * 4.;
            let mut lx = r.x + (r.w - w) / 2.;
            for c in label.chars() {
                let s = c.to_string();
                p.text(&s, lx, r.y + 32., bold(17.), DARK.alpha(a), false);
                lx += p.measure(&s, bold(17.), false) + 3.;
            }
            p.heavy = false;
            p.text_center("Press Enter", cx, r.bottom() + 28., bold(11.5), SUB.alpha(0.6 * a));
            if ready {
                p.hit(START, Part::Button, r);
            }
        }
        if !typing_done {
            self.animate = true;
        }
    }

    // Removes the splash and leaves the page ready for input, with one more frame requested.
    fn finish_splash(&mut self) {
        self.splash = None;
        self.hover = None;
        self.down = None;
        self.reset_focus();
        self.animate = true;
    }

    pub(super) fn splash_input(&mut self, input: Input) -> Action {
        if matches!(input, Input::Key(27)) {
            return Action::Quit;
        }
        let reduced = self.cfg.ui.reduce_motion;
        let splash = self.splash.as_mut().unwrap();
        // Safety net: if the exit time has passed but no frame ended it, end it now.
        // The event is consumed so it cannot also press something on the page.
        if splash
            .leaving
            .is_some_and(|(t, _)| t.elapsed().as_millis() >= OUT_MS)
        {
            self.finish_splash();
            return Action::None;
        }
        // Ignore everything while Start is not visible yet or the exit is already running.
        if !splash.ready || splash.leaving.is_some() {
            return Action::None;
        }
        let start = match input {
            // Space arrives as a character, not a key code.
            Input::Key(13 | 32) | Input::Char(' ') | Input::Pad(4096) => true,
            Input::Move(x, y) | Input::Down(x, y) | Input::Up(x, y) => {
                self.mode = InputMode::Pointer;
                let over = self
                    .hits
                    .test(x, y, self.displayed, self.mask)
                    .is_some_and(|h| h.node == START);
                self.hover = over.then_some(START);
                match input {
                    Input::Down(..) => {
                        splash.pressed = over;
                        false
                    }
                    Input::Up(..) => std::mem::take(&mut splash.pressed) && over,
                    _ => false,
                }
            }
            _ => false,
        };
        if start {
            splash.sound = None;
            if reduced {
                self.finish_splash();
            } else {
                let at = splash.since.map_or(Duration::ZERO, |t| t.elapsed());
                splash.leaving = Some((Instant::now(), at));
                splash.ready = false;
                splash.pressed = false;
                self.animate = true;
            }
            self.hover = None;
        }
        Action::None
    }
}

#[test]
fn start_gates_input_and_preserves_destination() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = smoke::fixture(dir.path(), None, dir.path().join("art"))?;
    for page in [Page::Setup(1), Page::Home] {
        app.goto(page);
        app.splash = Some(Splash::default());
        app.input(Input::Key(13))?;
        assert!(app.splash.is_some());
        app.cfg.ui.reduce_motion = true;
        smoke::frame(&mut app)?;
        assert_eq!(app.hits.iter().count(), 1);
        if page == Page::Home {
            smoke::click(&mut app, START)?;
        } else {
            app.input(Input::Pad(4096))?;
        }
        assert!(app.splash.is_none());
        assert_eq!(app.page, page);
        smoke::frame(&mut app)?;
        assert!(app.hits.iter().all(|h| h.node != START));
    }
    Ok(())
}

// Full animated exit for every way of pressing Start: after OUT_MS the page must be painted
// in the very frame the splash ends, and a late input must also finish a stalled exit.
#[test]
fn animated_exit_reaches_the_page_for_every_input() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = smoke::fixture(dir.path(), None, dir.path().join("art"))?;
    app.cfg.ui.reduce_motion = false;
    let ago = |ms: u64| Instant::now() - Duration::from_millis(ms);
    for (case, press) in ["enter", "space", "pad", "mouse"].into_iter().enumerate() {
        app.goto(Page::Home);
        app.splash = Some(Splash { since: Some(ago(10_000)), ..Default::default() });
        smoke::frame(&mut app)?;
        assert!(app.splash.as_ref().unwrap().ready, "{press}: Start not ready");
        match press {
            "enter" => drop(app.input(Input::Key(13))?),
            "space" => drop(app.input(Input::Char(' '))?),
            "pad" => drop(app.input(Input::Pad(4096))?),
            _ => drop(smoke::click(&mut app, START)?),
        }
        let leaving = app.splash.as_mut().unwrap().leaving.as_mut();
        let (t, _) = leaving.unwrap_or_else(|| panic!("{press}: Start press ignored"));
        *t = ago(OUT_MS as u64 + 50);
        if case % 2 == 0 {
            // Normal path: the next frame ends the exit and already shows the page.
            smoke::frame(&mut app)?;
        } else {
            // Stalled path: no frame came, any input finishes the exit and is consumed.
            assert_eq!(app.input(Input::Key(13))?, Action::None);
            smoke::frame(&mut app)?;
        }
        assert!(app.splash.is_none(), "{press}: splash still up");
        assert_eq!(app.page, Page::Home);
        assert!(app.hits.iter().any(|h| h.node != START), "{press}: page not painted");
        assert!(app.hits.iter().all(|h| h.node != START));
    }
    Ok(())
}

#[test]
fn title_reveal_is_timed_and_respects_reduced_motion() {
    assert_eq!(reveal_text(Duration::ZERO, false), ("", ""));
    assert_eq!(reveal_text(Duration::from_millis(45 * 3), false), ("Hua", ""));
    let typing_title = TITLE.len() as u128 * STEP_MS;
    let (t, v) = reveal_text(Duration::from_millis((typing_title + 45 * 2) as u64), false);
    assert_eq!((t, v), (TITLE, &VERSION[..2]));
    assert_eq!(reveal_text(Duration::from_secs(2), false), (TITLE, VERSION));
    assert_eq!(reveal_text(Duration::ZERO, true), (TITLE, VERSION));
}

#[test]
fn start_fades_in_after_typing() {
    let done = Duration::from_millis(total_chars() as u64 * STEP_MS as u64);
    assert_eq!(fade_alpha(done, false), 0.0);
    assert_eq!(fade_alpha(Duration::ZERO, false), 0.0);
    assert_eq!(fade_alpha(Duration::from_secs(4), false), 1.0);
    assert_eq!(fade_alpha(Duration::ZERO, true), 1.0);
}
