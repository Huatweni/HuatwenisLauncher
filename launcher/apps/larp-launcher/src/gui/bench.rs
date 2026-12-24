use super::kit::{Ink, Size, Tone};
use super::*;
use larp_launcher::bench as runner;

const TRACK: u32 = 21000;
const RUN: u32 = 21010;
const FILES: u32 = 21011;
const PAGE: u32 = 21012;
const COUNT: usize = 6;

impl AppState {
    pub(super) fn benchmark_page(&mut self, p: &mut Painter, a: Rect) {
        let index = self.system.track;
        let active = self.system.running();
        self.heading(p, a.x, a.y + 31., "VIrage   /   0.7.3");
        self.btn(
            p,
            FILES,
            Rect::new(a.right() - 384., a.y, 178., 44.),
            "Benchmark files",
            Tone::Secondary,
        );
        self.btn(
            p,
            RUN,
            Rect::new(a.right() - 194., a.y, 194., 44.),
            if active {
                "Running…"
            } else {
                "Run benchmark"
            },
            if active { Tone::Ghost } else { Tone::Primary },
        );
        self.segmented(
            p,
            TRACK,
            Rect::new(a.x, a.y + 68., a.w, 48.),
            &["Reference", "Atlantic", "Atlantic · day and night"],
            index,
        );
        self.text(p,"Use the same route to compare builds. Disable trainers and script hooks before starting.",a.x,a.y+139.,Size::Body,Ink::Main);
        self.text(
            p,
            "The first run downloads VIrage. The runner starts and closes the game automatically.",
            a.x,
            a.y + 170.,
            Size::Small,
            Ink::Dim,
        );
        for (x, label) in [
            (18., "Started · UTC"),
            (205., "Launcher"),
            (324., "Engine"),
            (453., "Settings"),
            (862., "Mean FPS"),
            (995., "Result"),
        ] {
            self.text(p, label, a.x + x, a.y + 219., Size::Small, Ink::Dim);
        }
        let rows: Vec<_> = self
            .system
            .runs
            .iter()
            .filter(|r| r.track == runner::TRACKS[index])
            .map(|r| {
                [
                    r.date.clone(),
                    r.build.clone(),
                    r.engine.chars().take(10).collect(),
                    format!(
                        "{}  {}",
                        r.settings.chars().take(7).collect::<String>(),
                        r.graphics
                    ),
                    r.fps.map_or("—".into(), |fps| format!("{fps:.2}")),
                    r.status.clone(),
                ]
            })
            .collect();
        if rows.is_empty() {
            self.text(
                p,
                "No results for this route yet.",
                a.x + 18.,
                a.y + 272.,
                Size::Body,
                Ink::Dim,
            );
        }
        for (i, row) in rows
            .iter()
            .skip(self.system.run_page * COUNT)
            .take(COUNT)
            .enumerate()
        {
            let y = a.y + 250. + i as f32 * 47.;
            self.card(p, Rect::new(a.x, y, a.w, 42.), false);
            for (x, label) in [18., 205., 324., 453., 862., 995.].into_iter().zip(row) {
                let value = kit::clip_text(
                    p,
                    label,
                    if x == 453. {
                        393.
                    } else if x == 18. {
                        180.
                    } else {
                        115.
                    },
                    kit::tok(Size::Small),
                );
                self.text(
                    p,
                    &value,
                    a.x + x,
                    y + 27.,
                    Size::Small,
                    if x == 995. && label != "complete" {
                        Ink::Warn
                    } else {
                        Ink::Main
                    },
                );
            }
        }
        let pages = rows.len().div_ceil(COUNT);
        if pages > 1 {
            self.stepper(
                p,
                PAGE,
                Rect::new(a.right() - 200., a.bottom() - 46., 200., 42.),
                &format!("{} / {pages}", self.system.run_page + 1),
                self.system.run_page,
                pages,
            );
        }
    }
    pub(super) fn benchmark_click(&mut self, id: u32, dir: i32) -> Result<Action> {
        match id {
            TRACK..=21002 => {
                self.system.track = (id - TRACK) as usize;
                self.system.run_page = 0;
            }
            RUN => {
                ensure!(
                    !self.busy() && !self.system.running() && self.launch.is_none(),
                    "Close the game and finish other tasks first"
                );
                self.flush()?;
                let root = self.root.clone();
                let http = self.http.clone();
                let index = self.system.track;
                self.system.worker = Some(
                    std::thread::Builder::new()
                        .name("VIrage".into())
                        .spawn(move || runner::run(&root, http.as_ref(), index))?,
                );
            }
            FILES => {
                let path = self.root.join("logs/benchmarks");
                core::clean(&path)?;
                fs::create_dir_all(&path)?;
                return Ok(Action::Open(path));
            }
            PAGE => {
                let pages = self
                    .system
                    .runs
                    .iter()
                    .filter(|r| r.track == runner::TRACKS[self.system.track])
                    .count()
                    .div_ceil(COUNT);
                self.system.run_page = self
                    .system
                    .run_page
                    .saturating_add_signed(dir as isize)
                    .min(pages.saturating_sub(1));
            }
            _ => {}
        }
        Ok(Action::None)
    }
}
