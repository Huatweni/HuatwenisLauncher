use super::paint::{BASE, CYAN, SUB, WHITE, ty};
use super::*;

const TITLE: &str = "Huatweni's Launcher";
const START: u32 = 0x53544152;

#[derive(Default)]
pub(super) struct Splash {
    since: Option<Instant>,
    ready: bool,
    pressed: bool,
}

fn prefix(elapsed: Duration, reduced: bool) -> &'static str {
    // TITLE is ASCII. Use time since first paint, independent of display refresh rate.
    let count = if reduced {
        TITLE.len()
    } else {
        (elapsed.as_millis() / 62) as usize
    };
    &TITLE[..count.min(TITLE.len())]
}

impl AppState {
    pub(super) fn paint_splash(&mut self, p: &mut Painter, width: f32, height: f32) {
        let reduced = self.cfg.ui.reduce_motion || self.os_reduce;
        let splash = self.splash.as_mut().unwrap();
        let title = prefix(
            splash.since.get_or_insert_with(Instant::now).elapsed(),
            reduced,
        );
        splash.ready = title == TITLE;
        self.animate = !splash.ready;
        let (cx, cy) = (width / 2., height / 2.);
        p.rect(Rect::new(0., 0., width, height), BASE, 0.);
        let font = ty(44.);
        let left = cx - p.measure(TITLE, font, false) / 2.;
        p.text(title, left, cy - 25., font, WHITE, false);
        p.text_center(
            concat!("v", env!("CARGO_PKG_VERSION")),
            cx,
            cy + 14.,
            ty(18.),
            SUB,
        );
        if splash.ready {
            self.button(
                p,
                START,
                Rect::new(cx - 92., cy + 52., 184., 52.),
                "Start",
                true,
            );
        } else {
            let cursor = left + p.measure(title, font, false) + 3.;
            p.rect(Rect::new(cursor, cy - 60., 3., 40.), CYAN, 1.);
        }
    }

    pub(super) fn splash_input(&mut self, input: Input) -> Action {
        if matches!(input, Input::Key(27)) {
            return Action::Quit;
        }
        let splash = self.splash.as_mut().unwrap();
        if !splash.ready {
            return Action::None;
        }
        let start = match input {
            Input::Key(13 | 32) | Input::Pad(4096) => true,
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
            self.splash = None;
            self.hover = None;
            self.reset_focus();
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

#[test]
fn title_reveal_is_timed_and_respects_reduced_motion() {
    assert_eq!(prefix(Duration::ZERO, false), "");
    assert_eq!(prefix(Duration::from_millis(124), false), "Hu");
    assert_eq!(prefix(Duration::from_secs(2), false), TITLE);
    assert_eq!(prefix(Duration::ZERO, true), TITLE);
}
