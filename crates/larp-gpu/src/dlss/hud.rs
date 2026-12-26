//! Detailed counter only. Keep the actual dispatch together: live_sizes()
//! expands the render rectangle to the allocation size for other users.
use super::{DITTO, DLSS, DLSS_RR, FSR, XESS};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

#[derive(Clone, Copy, Default)]
struct Sample {
    frame: u64,
    render: [u32; 2],
    output: [u32; 2],
    engine: u32,
}

static DISPATCH: Mutex<Option<Sample>> = Mutex::new(None);
static SCENE: Mutex<Option<Sample>> = Mutex::new(None);
static MODE: AtomicU32 = AtomicU32::new(0);
static NEED_SCENE: AtomicBool = AtomicBool::new(false);

pub(super) fn mode(answered: u32) {
    MODE.store(answered, Relaxed);
}

pub(super) fn clear() {
    *DISPATCH.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SCENE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) fn dispatched(engine: u32, render: [u32; 2], output: [u32; 2]) {
    if !render.contains(&0) && !output.contains(&0) {
        let sample = Sample {
            frame: crate::frame::current(),
            render,
            output,
            engine,
        };
        *DISPATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(sample);
    }
}

pub(crate) fn need_scene() -> bool {
    NEED_SCENE.load(Relaxed)
}

// The title's TAA2 and unhooked paths do not call dispatch. Read the
// largest scene buffer of this frame without turning on RR guide tracking.
pub(crate) fn scene(resource: usize) {
    let Some(texture) = crate::resource::host_resource(resource as super::This) else {
        return;
    };
    // SAFETY: this is the live colour target being bound by the caller.
    let desc = unsafe { texture.GetDesc() };
    let render = [desc.Width as u32, desc.Height];
    let frame = crate::frame::current();
    let mut slot = SCENE.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none_or(|old| frame > old.frame || (frame == old.frame && render[0] > old.render[0]))
    {
        *slot = Some(Sample {
            frame,
            render,
            ..Sample::default()
        });
    }
}

type Reading = (Option<[u32; 2]>, [u32; 2], &'static str, &'static str);

pub(crate) fn read(expanded: bool, output: [u32; 2]) -> Reading {
    let now = crate::frame::current();
    let recent = |slot: &Mutex<Option<Sample>>| {
        slot.lock()
            .unwrap_or_else(|e| e.into_inner())
            .filter(|s| now.saturating_sub(s.frame) <= 3)
    };
    let dispatch = recent(&DISPATCH);
    NEED_SCENE.store(expanded && dispatch.is_none(), Relaxed);
    reading(dispatch, recent(&SCENE), MODE.load(Relaxed), output)
}

fn reading(
    dispatch: Option<Sample>,
    scene: Option<Sample>,
    mode: u32,
    output: [u32; 2],
) -> Reading {
    let Some(s) = dispatch else {
        let render = scene.map(|s| s.render);
        let name = match (mode, render) {
            (6, _) => "TAA2",
            (_, Some(size)) if size == output => "Native",
            (_, Some(_)) => "Game",
            _ => "",
        };
        return (render, output, name, "");
    };
    let quality = quality(s.render, s.output);
    let name = match s.engine {
        DLSS if quality == "Native" => "DLAA",
        DLSS => "DLSS",
        DLSS_RR => "DLSS RR",
        FSR => "FSR",
        DITTO => "DittoSR",
        XESS => "XeSS",
        _ => "",
    };
    (Some(s.render), s.output, name, quality)
}

// Compare both dimensions on the game's grid. Never label an arbitrary
// dynamic subrectangle with the quality requested in the settings.
fn quality(render: [u32; 2], output: [u32; 2]) -> &'static str {
    if render == output {
        return "Native";
    }
    for (scale, label) in [
        (1.0, "Native"),
        (0.77, "Ultra quality"),
        (2.0 / 3.0, "Quality"),
        (0.58, "Balanced"),
        (0.5, "Performance"),
        (1.0 / 3.0, "Ultra perf."),
    ] {
        let (w, h) = super::scaled_size(output[0] as i32, output[1] as i32, scale);
        if render == [w as u32, h as u32] || (scale == 1.0 / 3.0 && {
            let (w, h) = super::exact_size(super::DLSS, output[0] as i32, output[1] as i32, scale);
            render == [w as u32, h as u32]
        }) {
            return label;
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_dispatch_wins_over_scene_and_present_target() {
        for (engine, name) in [
            (DLSS, "DLSS"),
            (DLSS_RR, "DLSS RR"),
            (FSR, "FSR"),
            (XESS, "XeSS"),
            (DITTO, "DittoSR"),
        ] {
            let s = Sample {
                engine,
                render: [1488, 832],
                output: [2560, 1440],
                frame: 1,
            };
            assert_eq!(
                reading(Some(s), Some(Sample::default()), 6, [3840, 2160]),
                (Some(s.render), s.output, name, "Balanced")
            );
        }
    }

    #[test]
    fn live_change_and_dlaa_use_the_new_rectangle() {
        let mut s = Sample {
            engine: DLSS,
            render: [1485, 835],
            output: [2560, 1440],
            frame: 1,
        };
        assert_eq!(
            reading(Some(s), None, 7, s.output),
            (Some(s.render), s.output, "DLSS", "")
        );
        s.render = s.output;
        assert_eq!(
            reading(Some(s), None, 7, s.output),
            (Some(s.render), s.output, "DLAA", "Native")
        );
        assert_eq!(quality([1920, 1072], [1920, 1080]), "Native");
        assert_eq!(quality([1280, 720], [2560, 1440]), "Performance");
    }

    #[test]
    fn built_in_and_unscaled_paths_wait_for_real_scene_dimensions() {
        let out = [2560, 1440];
        let scene = Sample {
            render: [1712, 960],
            ..Sample::default()
        };
        assert_eq!(reading(None, None, 0, out), (None, out, "", ""));
        assert_eq!(
            reading(None, Some(scene), 6, out),
            (Some(scene.render), out, "TAA2", "")
        );
        let native = Sample {
            render: out,
            ..scene
        };
        assert_eq!(
            reading(None, Some(native), 0, out),
            (Some(out), out, "Native", "")
        );
    }
}
