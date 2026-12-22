use std::sync::mpsc::{Sender, channel};

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u8, module: usize, flags: u32) -> i32;
}

// Dropping this sender wakes the worker when Start is pressed or the splash closes.
pub(super) struct Playback {
    _stop: Sender<()>,
}

pub(super) fn play(age: f32) -> Option<Playback> {
    let (stop, rx) = channel();
    std::thread::Builder::new()
        .name("intro".into())
        .spawn(move || {
            let wav = synthesize(age);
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
                    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
                    PlaySoundW(std::ptr::null(), 0, 0);
                }
            }
        })
        .ok()?;
    Some(Playback { _stop: stop })
}

fn synthesize(age: f32) -> Vec<u8> {
    use std::f32::consts::TAU;
    const RATE: u32 = 24000;
    let frames = (super::GLARE_SECS * RATE as f32) as u32;
    let start = (age * RATE as f32) as u32;
    let bytes = (frames - start) * 2;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());

    // Filtered air opens towards the midpoint, over a descending low tone.
    // Two close bell partials leave a soft beating tail as the light recedes.
    let mut seed = 0x31a7u32;
    let (mut air, mut bass) = (0., 0.);
    for i in start..frames {
        let x = i as f32 / frames as f32;
        let phase = TAU * x * super::GLARE_SECS;
        let window = (0.5 - 0.5 * (TAU * x).cos()) * ((i - start) as f32 / 240.).min(1.);
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        air += (0.06 + 0.4 * x) * ((seed as i32 as f32 / 2147483648.) - air);
        bass += 0.055 * (air - bass);
        let low = (phase * (108. - 38. * x)).sin();
        let ring = (phase * 1318.5).sin() + (phase * 1321.).sin() + (phase * 1975.5).sin();
        let sample = window * (window * (0.14 * (air - bass) + 0.045 * low) + 0.018 * x * ring);
        wav.extend(((sample * 32767.) as i16).to_le_bytes());
    }
    wav
}

#[test]
fn pcm_tracks_remaining_glare() {
    for age in [0., 0.5, 1.49] {
        let wav = synthesize(age);
        assert_eq!(
            wav.len(),
            44 + ((super::GLARE_SECS - age) * 24000.).round() as usize * 2
        );
        let peak = wav[44..]
            .chunks_exact(2)
            .map(|p| i16::from_le_bytes([p[0], p[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(peak < 8192);
        if age == 0. {
            assert!(peak > 1000);
        }
    }
}
