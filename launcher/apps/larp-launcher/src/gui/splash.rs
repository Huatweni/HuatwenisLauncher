use super::paint::{BASE, CYAN, DARK, SUB, WHITE, ty};
use super::*;

const TITLE: &str = "Huatweni's Launcher";
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
const START: u32 = 0x53544152;
// Milliseconds per typed character (title, then version).
const STEP_MS: u128 = 45;
// Short pause after typing, then the Start button fades in over FADE_MS.
const HOLD_MS: u128 = 150;
const FADE_MS: u128 = 750;
// Length of the fade/slide out after Start is pressed.
const OUT_MS: u128 = 450;

#[derive(Default)]
pub(super) struct Splash {
    since: Option<Instant>,
    ready: bool,
    pressed: bool,
    // Set when Start was pressed; the splash then animates out before it is removed.
    leaving: Option<(Instant, Duration)>,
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

        // Everything fades out and drifts up a little while the background is revealed.
        let keep = 1.0 - out;
        let lift = -14. * out;
        let (cx, cy) = (width / 2., height / 2.);
        p.rect(Rect::new(0., 0., width, height), BASE.with_alpha((keep * 255.) as u8), 0.);

        // Title: full width is measured first so the layout does not shift while typing.
        let font = ty(44.);
        let left = cx - p.measure(TITLE, font, false) / 2.;
        p.text(title, left, cy - 25. + lift, font, WHITE.alpha(keep), false);

        // Version: same idea, centred on its full width.
        let vfont = ty(18.);
        let vleft = cx - p.measure(VERSION, vfont, false) / 2.;
        if !version.is_empty() {
            p.text(version, vleft, cy + 14. + lift, vfont, SUB.alpha(keep), false);
        }

        if !typing_done {
            let (x, y, h) = if version.is_empty() {
                (left + p.measure(title, font, false) + 3., cy - 60., 40.)
            } else {
                (vleft + p.measure(version, vfont, false) + 3., cy + 2., 24.)
            };
            p.rect(Rect::new(x, y, 3., h), CYAN, 1.);
        } else if alpha * 255. >= 1.0 {
            // Start rises a few pixels into place while it fades in, and fades out with the rest.
            let a = alpha * keep;
            let r = Rect::new(cx - 92., cy + 52. + (1.0 - alpha) * 12. + lift, 184., 52.);
            p.rect(r, CYAN.alpha(a), 12.);
            p.text_center(
                "Start",
                r.x + r.w * 0.5,
                r.y + r.h * 0.5 + 16. * 0.35,
                ty(16.),
                DARK.alpha(a),
            );
            if ready {
                p.hit(START, Part::Button, r);
                self.mark(p, START, r);
            }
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
