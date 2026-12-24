//! The startup sound, played once with the title animation: `sfx\bootup.mp3` in the launcher's
//! folder, or the built-in sound when that file is missing or can't be read. No sound device
//! means a silent start, never an error.
use anyhow::{Context as _, Result, ensure};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, s, w};

/// How long the sound takes to fade when Start is pressed: as long as the title's own exit.
const FADE: Duration = Duration::from_millis(super::OUT_MS as u64);
/// A longer file is cut here, so a wrong file can't fill the memory.
const MAX_SECS: usize = 30;

// Dropping this sender fades the sound out: when Start is pressed or the splash closes.
pub(super) struct Playback {
    _stop: Sender<()>,
}

/// The sound's place in the launcher's folder.
pub(super) fn file(root: &Path) -> PathBuf {
    root.join("sfx").join("bootup.mp3")
}

/// Plays `path` from where the title animation is, `age` seconds in, at `volume` percent.
pub(super) fn play(path: PathBuf, age: f32, volume: u8) -> Option<Playback> {
    let (stop, rx) = channel();
    let asked = Instant::now();
    std::thread::Builder::new()
        .name("intro".into())
        .spawn(move || {
            let mut pcm = load(&path);
            quieter(&mut pcm.samples, volume);
            // Getting the sound took a moment: skip that too, so sound and picture stay together.
            let _ = output(&pcm, age.max(0.) + asked.elapsed().as_secs_f32(), &rx);
        })
        .ok()?;
    Some(Playback { _stop: stop })
}

/// The player's own file, or the built-in sound without a usable one.
fn load(path: &Path) -> Pcm {
    if path.is_file()
        && let Ok(pcm) = decode(path)
    {
        return pcm;
    }
    synthesize()
}

/// The volume setting is shared with the loading screen song, whose file is about 7 dB louder.
/// The factor evens that out.
fn quieter(samples: &mut [i16], volume: u8) {
    let gain = (volume as f32 / 100. * 1.6).min(1.);
    for s in samples {
        *s = (*s as f32 * gain) as i16;
    }
}

/// 16-bit interleaved samples.
struct Pcm {
    rate: u32,
    channels: usize,
    samples: Vec<i16>,
}

/// Windows' own decoder. The DLLs are loaded here and not imported: Windows N editions don't
/// have them, and the launcher must start there too.
fn decode(path: &Path) -> Result<Pcm> {
    type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type Shutdown = unsafe extern "system" fn() -> HRESULT;
    type NewType = unsafe extern "system" fn(*mut *mut core::ffi::c_void) -> HRESULT;
    type NewReader =
        unsafe extern "system" fn(PCWSTR, *mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;
    // SAFETY: the signatures are Media Foundation's; every object is released before Shutdown.
    unsafe {
        let plat = LoadLibraryW(w!("mfplat.dll"))?;
        let read = LoadLibraryW(w!("mfreadwrite.dll"))?;
        let startup: Startup = std::mem::transmute(GetProcAddress(plat, s!("MFStartup")).context("MFStartup")?);
        let shutdown: Shutdown = std::mem::transmute(GetProcAddress(plat, s!("MFShutdown")).context("MFShutdown")?);
        let new_type: NewType =
            std::mem::transmute(GetProcAddress(plat, s!("MFCreateMediaType")).context("MFCreateMediaType")?);
        let new_reader: NewReader = std::mem::transmute(
            GetProcAddress(read, s!("MFCreateSourceReaderFromURL")).context("MFCreateSourceReaderFromURL")?,
        );
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let out = startup(MF_VERSION, MFSTARTUP_LITE).ok().map_err(Into::into).and_then(|()| {
            let pcm = read_all(path, new_type, new_reader);
            let _ = shutdown();
            pcm
        });
        CoUninitialize();
        out
    }
}

unsafe fn read_all(
    path: &Path,
    new_type: unsafe extern "system" fn(*mut *mut core::ffi::c_void) -> HRESULT,
    new_reader: unsafe extern "system" fn(PCWSTR, *mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT,
) -> Result<Pcm> {
    let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe {
        let url = HSTRING::from(path.as_os_str());
        let mut raw = std::ptr::null_mut();
        new_reader(PCWSTR(url.as_ptr()), std::ptr::null_mut(), &mut raw).ok()?;
        let reader = IMFSourceReader::from_raw(raw);
        let mut raw = std::ptr::null_mut();
        new_type(&mut raw).ok()?;
        let want = IMFMediaType::from_raw(raw);
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        want.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(stream, None, &want)?;
        let got = reader.GetCurrentMediaType(stream)?;
        let rate = got.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
        let channels = got.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize;
        ensure!((8000..=192_000).contains(&rate) && (1..=2).contains(&channels), "Unusual sound format");
        let limit = rate as usize * channels * MAX_SECS;
        let mut samples = Vec::new();
        while samples.len() < limit {
            let (mut flags, mut sample) = (0u32, None);
            reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
                buffer.Lock(&mut data, None, Some(&mut len))?;
                let bytes = std::slice::from_raw_parts(data, len as usize);
                samples.extend(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])));
                buffer.Unlock()?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        samples.truncate(samples.len().min(limit) / channels * channels);
        ensure!(!samples.is_empty(), "No sound in the file");
        Ok(Pcm { rate, channels, samples })
    }
}

const RATE: u32 = 24000;
/// Brings the built-in sound to the loudness of the usual `bootup.mp3`, so the volume setting
/// means the same for both.
const LEVEL: f32 = 1.9;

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

/// The built-in sound: a deep hit and a rising build as the text types out, then a shimmer with
/// the first sweep of light.
fn synthesize() -> Pcm {
    use std::f32::consts::TAU;
    let glare = super::glare_start();
    let glare_frames = (super::GLARE_SECS * RATE as f32) as u32;
    let glare_from = (glare * RATE as f32) as u32;
    let mut titles = Titles { seed: 0x5ea1, air: 0., floor: 0. };
    // The glare: filtered air opens towards the midpoint, over a descending low tone.
    // Two close bell partials leave a soft beating tail as the light recedes.
    let mut seed = 0x31a7u32;
    let (mut air, mut bass) = (0., 0.);
    let samples = (0..glare_from + glare_frames).map(|i| {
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
        (sample * LEVEL * 32767.) as i16
    });
    Pcm { rate: RATE, channels: 1, samples: samples.collect() }
}

/// The samples from `from` on with their volume: a short fade in when starting part way through,
/// so it doesn't click, and [`FADE`] out once `stopping`.
struct Feed<'a> {
    pcm: &'a Pcm,
    from: usize,
    at: usize,
    left: Option<usize>,
}

impl<'a> Feed<'a> {
    fn new(pcm: &'a Pcm, age: f32) -> Self {
        let from = (age * pcm.rate as f32) as usize;
        Feed { pcm, from, at: from, left: None }
    }
    fn fade_frames(&self) -> usize {
        (self.pcm.rate as u128 * FADE.as_millis() / 1000) as usize
    }
    fn stop(&mut self) {
        self.left.get_or_insert(self.fade_frames());
    }
    /// Fills `out` and returns whether anything was left to play.
    fn fill(&mut self, out: &mut [i16]) -> bool {
        out.fill(0);
        let n = self.pcm.channels;
        let rise = (self.pcm.rate / 100) as usize;
        let mut any = false;
        for frame in out.chunks_exact_mut(n) {
            let Some(src) = self.pcm.samples.get(self.at * n..(self.at + 1) * n) else { break };
            let mut gain = 1f32;
            if self.from > 0 {
                gain = ((self.at - self.from) as f32 / rise as f32).min(1.);
            }
            if let Some(left) = &mut self.left {
                if *left == 0 {
                    break;
                }
                gain *= *left as f32 / (self.pcm.rate as u128 * FADE.as_millis() / 1000) as f32;
                *left -= 1;
            }
            for (o, s) in frame.iter_mut().zip(src) {
                *o = (*s as f32 * gain) as i16;
            }
            self.at += 1;
            any = true;
        }
        any
    }
}

/// Plays until the end, or until the fade after `stop` closes is over.
fn output(pcm: &Pcm, age: f32, stop: &Receiver<()>) -> Result<()> {
    const SIZE: u32 = size_of::<WAVEHDR>() as u32;
    let align = (pcm.channels * 2) as u16;
    let format = WAVEFORMATEX {
        wFormatTag: 1, // PCM
        nChannels: pcm.channels as u16,
        nSamplesPerSec: pcm.rate,
        nAvgBytesPerSec: pcm.rate * align as u32,
        nBlockAlign: align,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut feed = Feed::new(pcm, age);
    // Four blocks of 20 ms: short enough that the fade follows the key, long enough not to stutter.
    let block = pcm.rate as usize / 50 * pcm.channels;
    let mut data = vec![vec![0i16; block]; 4];
    let mut heads = vec![WAVEHDR::default(); 4];
    // SAFETY: `data` and `heads` keep their place until waveOutReset has given every block back.
    unsafe {
        let mut out = HWAVEOUT::default();
        ensure!(waveOutOpen(Some(&mut out), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) == 0, "No sound device");
        let mut open = true;
        'play: for i in (0..heads.len()).cycle() {
            let since = Instant::now();
            while heads[i].dwFlags & WHDR_PREPARED != 0
                && std::ptr::read_volatile(&raw const heads[i].dwFlags) & WHDR_DONE == 0
            {
                if since.elapsed() > Duration::from_secs(1) {
                    break 'play; // the device went away
                }
                let wait = Duration::from_millis(4);
                if !open {
                    std::thread::sleep(wait);
                } else if stop.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected) {
                    open = false;
                    feed.stop();
                }
            }
            if heads[i].dwFlags & WHDR_PREPARED != 0 {
                waveOutUnprepareHeader(out, &mut heads[i], SIZE);
            }
            if !feed.fill(&mut data[i]) {
                break;
            }
            heads[i] = WAVEHDR {
                lpData: windows::core::PSTR(data[i].as_mut_ptr().cast()),
                dwBufferLength: (block * 2) as u32,
                ..Default::default()
            };
            if waveOutPrepareHeader(out, &mut heads[i], SIZE) != 0 || waveOutWrite(out, &mut heads[i], SIZE) != 0 {
                break;
            }
        }
        // Let the last blocks finish.
        let since = Instant::now();
        while since.elapsed() < Duration::from_millis(200)
            && heads.iter().any(|h| h.dwFlags & WHDR_PREPARED != 0 && std::ptr::read_volatile(&raw const h.dwFlags) & WHDR_DONE == 0)
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        waveOutReset(out);
        for h in heads.iter_mut().filter(|h| h.dwFlags & WHDR_PREPARED != 0) {
            waveOutUnprepareHeader(out, h, SIZE);
        }
        waveOutClose(out);
    }
    Ok(())
}

#[cfg(test)]
fn tone(rate: u32, channels: usize, secs: f32) -> Pcm {
    let frames = (rate as f32 * secs) as usize;
    let samples = (0..frames).flat_map(|i| {
        let v = ((i as f32 * 440. * std::f32::consts::TAU / rate as f32).sin() * 9000.) as i16;
        std::iter::repeat_n(v, channels)
    });
    Pcm { rate, channels, samples: samples.collect() }
}

#[cfg(test)]
fn wav(pcm: &Pcm) -> Vec<u8> {
    let bytes: Vec<u8> = pcm.samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let align = pcm.channels as u16 * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend((pcm.channels as u16).to_le_bytes());
    wav.extend(pcm.rate.to_le_bytes());
    wav.extend((pcm.rate * align as u32).to_le_bytes());
    wav.extend(align.to_le_bytes());
    wav.extend(b"\x10\0data");
    wav.extend((bytes.len() as u32).to_le_bytes());
    wav.extend(&bytes);
    wav
}

#[test]
fn missing_or_broken_files_play_the_built_in_sound() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path());
    assert!(path.ends_with("sfx/bootup.mp3"));
    let own = synthesize();
    let same = |got: Pcm| got.rate == own.rate && got.channels == own.channels && got.samples == own.samples;
    assert!(same(load(&path)), "no file");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not a sound").unwrap();
    assert!(decode(&path).is_err());
    assert!(same(load(&path)), "broken file");
}

#[test]
fn a_usable_file_replaces_the_built_in_sound() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let pcm = tone(44100, 2, 0.5);
    std::fs::write(&path, wav(&pcm)).unwrap();
    let got = load(&path);
    assert_eq!((got.rate, got.channels), (44100, 2));
    assert_eq!(got.samples, pcm.samples);
}

#[test]
fn built_in_sound_covers_typing_and_glare() {
    let Pcm { rate, channels, samples } = synthesize();
    assert_eq!((rate, channels), (RATE, 1));
    let at = |secs: f32| (secs * RATE as f32) as usize;
    let glare = super::glare_start();
    assert_eq!(samples.len(), at(glare) + at(super::GLARE_SECS));
    assert_eq!(samples[0], 0);
    let limit = (10_000. * LEVEL) as u16;
    assert!(samples.iter().all(|s| s.unsigned_abs() < limit), "too loud");
    let peak = |from: f32, to: f32| {
        samples[at(from)..at(to)].iter().map(|s| s.unsigned_abs()).max().unwrap() as f32 / LEVEL
    };
    assert!(peak(0., 0.3) > 2000., "no opening hit");
    assert!(peak(0.9, glare) > 1000., "typing part too quiet");
    assert!(peak(glare + 0.4, glare + 1.1) > 1000., "no glare sound");
    // No step where the glare takes over.
    let step = (2500. * LEVEL) as u16;
    assert!(samples[at(glare) - 240..at(glare) + 240].windows(2).all(|w| w[0].abs_diff(w[1]) < step));
}

#[test]
fn decodes_a_file_to_its_own_format() {
    // Media Foundation reads WAV and MP3 through the same path; a WAV can be written here.
    let pcm = tone(44100, 2, 0.5);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tone.wav");
    std::fs::write(&path, wav(&pcm)).unwrap();
    let got = decode(&path).unwrap();
    assert_eq!((got.rate, got.channels), (44100, 2));
    assert_eq!(got.samples, pcm.samples);
}

#[test]
fn volume_only_ever_lowers() {
    let mut s = [10_000i16, i16::MIN, i16::MAX];
    quieter(&mut s, 100);
    assert_eq!(s, [10_000, i16::MIN, i16::MAX]);
    quieter(&mut s, 25);
    assert_eq!(s, [4000, -13107, 13106]);
    quieter(&mut s, 0);
    assert_eq!(s, [0; 3]);
}

#[test]
fn start_fades_the_sound_out_and_a_late_start_skips_ahead() {
    let pcm = Pcm { rate: 1000, channels: 2, samples: vec![10_000; 6000] };
    let mut feed = Feed::new(&pcm, 0.);
    let mut out = vec![0i16; 200];
    assert!(feed.fill(&mut out));
    assert!(out.iter().all(|s| *s == 10_000), "full volume from the first sample");
    feed.stop();
    let mut faded = vec![];
    while feed.fill(&mut out) {
        faded.extend_from_slice(&out);
        feed.stop(); // asking again must not start the fade over
    }
    assert!(faded.windows(2).all(|w| w[1] <= w[0]), "only gets quieter");
    let heard = faded.iter().filter(|s| **s != 0).count() / 2;
    assert!(heard.abs_diff(super::OUT_MS as usize) < 5, "{heard} ms");

    let mut late = Feed::new(&pcm, 2.95);
    let mut out = vec![0i16; 200];
    assert!(late.fill(&mut out));
    assert_eq!(out[0], 0, "a start part way through rises from silence");
    assert_eq!(out[60], 10_000);
    assert_eq!(out[100..], [0; 100], "the file's end is silence");
    assert!(!late.fill(&mut out));
    assert!(!Feed::new(&pcm, 100.).fill(&mut out));
}

// The real file, when BOOTUP_MP3 names it. BOOTUP_PLAY=1 also plays it, with a fade after 2 s.
#[test]
fn bootup_file_fits_the_animation() {
    let Some(path) = std::env::var_os("BOOTUP_MP3").map(PathBuf::from) else { return };
    let pcm = decode(&path).unwrap();
    let secs = (pcm.samples.len() / pcm.channels) as f32 / pcm.rate as f32;
    let peak = pcm.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
    println!("{secs:.2} s, {} Hz, {} channels, peak {peak}", pcm.rate, pcm.channels);
    assert!(secs > 1. && peak > 1000);
    if std::env::var_os("BOOTUP_PLAY").is_some() {
        let (stop, rx) = channel();
        let since = Instant::now();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            drop(stop);
        });
        output(&pcm, 0., &rx).unwrap();
        let took = since.elapsed().as_secs_f32();
        assert!((2.3..3.0).contains(&took), "{took} s");
    }
}

// Compares the built-in sound with the file BOOTUP_MP3 names, for LEVEL. INTRO_WAV writes the
// built-in sound to a file for listening.
#[test]
fn built_in_sound_is_as_loud_as_the_file() {
    let own = synthesize();
    if let Some(path) = std::env::var_os("INTRO_WAV") {
        std::fs::write(path, wav(&own)).unwrap();
    }
    let Some(path) = std::env::var_os("BOOTUP_MP3").map(PathBuf::from) else { return };
    // Mean and loudest 400 ms, both channels together, and the peak.
    let measure = |pcm: &Pcm| {
        let rms = |s: &[i16]| (s.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
        let block = pcm.rate as usize * 2 / 5 * pcm.channels;
        let loudest = pcm.samples.windows(block).step_by(block / 8).map(rms).fold(0., f64::max);
        (rms(&pcm.samples), loudest, pcm.samples.iter().map(|s| s.unsigned_abs()).max().unwrap())
    };
    let (file, own) = (measure(&decode(&path).unwrap()), measure(&own));
    println!("file {file:.0?}, built-in {own:.0?} (mean, loudest 400 ms, peak)");
    assert!((0.7..1.3).contains(&(own.1 / file.1)), "loudness differs");
}
