use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u8, module: usize, flags: u32) -> i32;
}

const RATE: u32 = 24000;

// Dropping this sender wakes the worker when Start is pressed or the splash closes.
pub(super) struct Playback {
    _stop: Sender<()>,
}

/// Plays the whole intro from `age` seconds into the title animation. It is one buffer
/// because a second PlaySoundW call would cut the first one off.
pub(super) fn play(age: f32) -> Option<Playback> {
    let (stop, rx) = channel();
    std::thread::Builder::new()
        .name("intro".into())
        .spawn(move || {
            let wav = synthesize(age);
            let length = Duration::from_secs_f32((wav.len() - 44) as f32 / (2 * RATE) as f32 + 0.5);
            if rx
                .try_recv()
                .is_err_and(|e| e == std::sync::mpsc::TryRecvError::Disconnected)
            {
                return;
            }
            // SND_MEMORY | SND_NODEFAULT | SND_ASYNC. Keep the buffer alive until
            // WinMM has stopped reading it. No device or failed playback is silent.
            unsafe {
                if PlaySoundW(wav.as_ptr(), 0, 7) != 0 {
                    let _ = rx.recv_timeout(length);
                    PlaySoundW(std::ptr::null(), 0, 0);
                }
            }
        })
        .ok()?;
    Some(Playback { _stop: stop })
}

// White noise in -1..1.
fn noise(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed as i32 as f32 / 2147483648.
}

// Everything heard while the text types out, at `t` seconds. It fades out under the glare.
struct Titles {
    seed: u32,
    air: f32,
    floor: f32,
}

impl Titles {
    fn sample(&mut self, t: f32, glare: f32) -> f32 {
        use std::f32::consts::TAU;
        const TAIL: f32 = 0.4;
        let step = super::STEP_MS as f32 / 1000.;
        let white = noise(&mut self.seed);
        let grow = (t / glare).min(1.);
        self.air += (0.02 + 0.3 * grow * grow) * (white - self.air);
        self.floor += 0.03 * (self.air - self.floor);
        let release = (1. - (t - glare).max(0.) / TAIL).max(0.);
        if release == 0. {
            return 0.;
        }

        // A low drone and a rising breath of air build towards the glare.
        let drone = (TAU * 55. * t).sin() + 0.6 * (TAU * 82.5 * t).sin();
        let mut out = 0.024 * grow * drone + 0.11 * grow * grow * (self.air - self.floor);

        // The deep hit under the first letter: a falling boom with a short thud.
        let hit = t - step;
        if hit >= 0. {
            let phase = TAU * (44. * hit + 46. * 0.12 * (1. - (-hit / 0.12).exp()));
            let attack = (hit / 0.006).min(1.);
            out += attack * (0.15 * (-hit / 0.38).exp() * phase.sin());
            out += attack * 0.2 * (-hit / 0.05).exp() * self.floor;
        }

        // A soft key tick as each letter appears.
        for (i, c) in super::TITLE.chars().chain(super::VERSION.chars()).enumerate() {
            let age = t - (i + 1) as f32 * step;
            if c != ' ' && (0.0..0.03).contains(&age) {
                let env = (age / 0.001).min(1.) * (-age / 0.006).exp();
                out += env * (0.022 * (TAU * 2100. * age).sin() + 0.018 * white);
            }
        }

        // A quiet chime when the version starts.
        let chime = t - (super::TITLE.len() + 1) as f32 * step;
        if chime >= 0. {
            let tone = (TAU * 659.25 * chime).sin() + 0.6 * (TAU * 987.77 * chime).sin();
            out += 0.02 * (chime / 0.008).min(1.) * (-chime / 0.3).exp() * tone;
        }
        out * release * release
    }
}

fn synthesize(age: f32) -> Vec<u8> {
    use std::f32::consts::TAU;
    let glare = super::glare_start();
    let glare_frames = (super::GLARE_SECS * RATE as f32) as u32;
    let glare_from = (glare * RATE as f32) as u32;
    let frames = glare_from + glare_frames;
    let start = ((age.max(0.) * RATE as f32) as u32).min(frames);
    let bytes = (frames - start) * 2;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());

    let mut titles = Titles { seed: 0x5ea1, air: 0., floor: 0. };
    // The glare: filtered air opens towards the midpoint, over a descending low tone.
    // Two close bell partials leave a soft beating tail as the light recedes.
    let mut seed = 0x31a7u32;
    let (mut air, mut bass) = (0., 0.);
    // Run from the beginning so a late start sounds the same as the rest of the timeline.
    for i in 0..frames {
        let mut sample = titles.sample(i as f32 / RATE as f32, glare);
        if i >= glare_from {
            let x = (i - glare_from) as f32 / glare_frames as f32;
            let phase = TAU * x * super::GLARE_SECS;
            let window = 0.5 - 0.5 * (TAU * x).cos();
            air += (0.06 + 0.4 * x) * (noise(&mut seed) - air);
            bass += 0.055 * (air - bass);
            let low = (phase * (108. - 38. * x)).sin();
            let ring = (phase * 1318.5).sin() + (phase * 1321.).sin() + (phase * 1975.5).sin();
            sample += window * (window * (0.14 * (air - bass) + 0.045 * low) + 0.018 * x * ring);
        }
        if i >= start {
            // 10 ms fade-in, so starting part way through does not click.
            let fade = ((i - start) as f32 / 240.).min(1.);
            wav.extend(((sample * fade * 32767.) as i16).to_le_bytes());
        }
    }
    wav
}

#[cfg(test)]
fn pcm(wav: &[u8]) -> Vec<i16> {
    wav[44..].chunks_exact(2).map(|p| i16::from_le_bytes([p[0], p[1]])).collect()
}

#[test]
fn pcm_covers_typing_and_glare() {
    let full = (super::glare_start() * 24000.) as usize + (super::GLARE_SECS * 24000.) as usize;
    for age in [0., 0.5, 1.49] {
        let wav = synthesize(age);
        let samples = pcm(&wav);
        assert_eq!(samples.len(), full - (age * 24000.) as usize);
        assert_eq!(wav.len(), 44 + samples.len() * 2);
        assert!(samples.iter().all(|s| s.unsigned_abs() < 10000), "too loud at {age}");
        assert_eq!(samples[0], 0);
    }
    assert!(pcm(&synthesize(100.)).is_empty());

    let samples = pcm(&synthesize(0.));
    let peak = |from: f32, to: f32| {
        let range = (from * 24000.) as usize..(to * 24000.) as usize;
        samples[range].iter().map(|s| s.unsigned_abs()).max().unwrap()
    };
    let glare = super::glare_start();
    assert!(peak(0., 0.3) > 2000, "no opening hit");
    assert!(peak(0.9, glare) > 1000, "typing part too quiet");
    assert!(peak(glare + 0.4, glare + 1.1) > 1000, "no glare sound");
    // No step where the glare takes over.
    let at = (glare * 24000.) as usize;
    assert!(samples[at - 240..at + 240].windows(2).all(|w| w[0].abs_diff(w[1]) < 2500));
}

// Writes the intro to a file for listening: set INTRO_WAV to the path.
#[test]
fn export_intro_wav() {
    if let Some(path) = std::env::var_os("INTRO_WAV") {
        std::fs::write(path, synthesize(0.)).unwrap();
    }
}
