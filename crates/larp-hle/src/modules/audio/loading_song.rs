//! One boot per process. Only this worker touches the decoder and song stream.
use larp_ingame_ui::GamePauseState;
use std::sync::{
    Once, OnceLock,
    atomic::{AtomicU8, AtomicU64, Ordering::Relaxed},
};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::{Audio::*, MediaFoundation::*},
        System::Com::*,
    },
    core::{HSTRING, Result},
};

static SCREEN: AtomicU8 = AtomicU8::new(0);
const LOADING: u8 = 1;
const PLAY: u8 = 2;
const LIMIT: u64 = 20 * 60_000;
const FADE: u64 = 450;

pub(crate) fn note_screen(state: GamePauseState) {
    SCREEN.store(
        match state {
            GamePauseState::Frontend | GamePauseState::Loading => LOADING,
            _ => PLAY,
        },
        Relaxed,
    );
}

pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_LOADING_SONG").as_deref() != Ok("0"))
}

/// `LARP_LOADING_SONG_VOLUME` in percent. Only the song gets quieter: the game stays muted
/// under it however low this is.
fn volume_from(value: Option<&str>) -> f32 {
    value.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(15.0).clamp(0.0, 100.0) / 100.0
}

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

// A stalled device call cannot leave the spatial output muted. Pack the
// last successful write and attenuation into one atomic snapshot.
static MUTE: AtomicU64 = AtomicU64::new(0);
fn gain(snapshot: u64, ms: u64) -> f32 {
    if ms.saturating_sub(snapshot >> 8) >= 500 {
        return 1.0;
    }
    1.0 - (snapshot & 255) as f32 / 255.0
}
pub(super) fn game_gain() -> f32 {
    let v = MUTE.load(Relaxed);
    if v == 0 { 1.0 } else { gain(v, now()) }
}
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        MUTE.store(0, Relaxed);
    }
}

#[derive(Default)]
struct Boot {
    started: bool,
    playing_since: Option<u64>,
    fade: Option<u64>,
}
impl Boot {
    // None ends the worker permanently, including on a later save reload.
    //
    // `world`: the game has drawn a real 3D frame. The pause state alone ends too early: it
    // says play for the intro movie and the loading pictures after the shader screen.
    fn tick(&mut self, ms: u64, compiling: bool, screen: u8, world: bool) -> Option<f32> {
        if ms >= LIMIT {
            return None;
        }
        if compiling || screen == LOADING {
            self.started = true;
            self.playing_since = None;
        } else if screen == PLAY && world {
            // Ignore momentary state changes between loading pictures.
            let elapsed = ms - *self.playing_since.get_or_insert(ms);
            if self.started && elapsed >= 150 {
                self.fade.get_or_insert(ms);
            }
            if !self.started && elapsed >= 3000 {
                return None;
            }
        }
        if let Some(t) = self.fade {
            let elapsed = ms - t;
            return (elapsed < FADE).then_some(1.0 - elapsed as f32 / FADE as f32);
        }
        Some(if self.started { 1.0 } else { 0.0 })
    }
}

pub(super) fn install() {
    static ONCE: Once = Once::new();
    if !enabled() {
        return;
    }
    ONCE.call_once(|| {
        if let Err(e) = std::thread::Builder::new()
            .name("loading song".into())
            .spawn(|| {
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let Some(root) = exe.parent().and_then(|p| p.parent()) else {
                    return;
                };
                let path = root.join("sfx/loadingscreen.mp3");
                if let Err(e) = worker(&path) {
                    tracing::warn!(%e, "loading song unavailable");
                }
            })
        {
            tracing::warn!(%e, "loading song thread unavailable");
        }
    });
}

// Original Sound instrumental. Raw stereo PCM keeps playback independent of
// optional Windows codecs and avoids extracting files into the install.
fn loading_audio(path: &std::path::Path) -> (Vec<i16>, WAVEFORMATEX) {
    if path.is_file() {
        match load_song(&HSTRING::from(path)) {
            Ok(song) => return song,
            Err(e) => tracing::warn!(%e, "using built-in music after custom song decode failed"),
        }
    }
    const RATE: u32 = 24_000;
    let format = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let pcm = include_bytes!("loading.pcm")
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    (pcm, format)
}

fn worker(path: &std::path::Path) -> Result<()> {
    // SAFETY: fresh worker thread, release all COM objects before shutdown.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let (pcm, format) = loading_audio(path);
        let result = (|| {
            let mut boot = Boot::default();
            let start = now();
            let mut tick = || {
                boot.tick(
                    now() - start,
                    larp_gpu::overlay::ingame::boot_compile_active(),
                    SCREEN.load(Relaxed),
                    larp_gpu::world_entered(),
                )
            };
            loop {
                match tick() {
                    None => return Ok(()),
                    Some(v) if v > 0.0 => break,
                    _ => std::thread::sleep(Duration::from_millis(15)),
                }
            }
            play(&pcm, &format, tick)
        })();
        CoUninitialize();
        result
    }
}

type Object = *mut std::ffi::c_void;
type Reader = unsafe extern "system" fn(*const u16, Object, *mut Object) -> windows::core::HRESULT;
type MediaType = unsafe extern "system" fn(*mut Object) -> windows::core::HRESULT;

// Keep MF optional on Windows N. Load once, retaining the system DLLs for
// process lifetime so outstanding MF callbacks can safely return.
fn load_song(path: &HSTRING) -> Result<(Vec<i16>, WAVEFORMATEX)> {
    use windows::core::HRESULT;
    use windows_sys::Win32::System::LibraryLoader::*;
    // SAFETY: resolve only SDK exports with their exact ABI from System32.
    unsafe {
        let plat = LoadLibraryExA(
            c"mfplat.dll".as_ptr().cast(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        let rw = LoadLibraryExA(
            c"mfreadwrite.dll".as_ptr().cast(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if plat.is_null() || rw.is_null() {
            return Err(E_FAIL.into());
        }
        macro_rules! export {
            ($dll:expr,$name:expr,$ty:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(
                    GetProcAddress($dll, $name.as_ptr().cast()).ok_or(E_FAIL)?,
                )
            };
        }
        let start = export!(
            plat,
            c"MFStartup",
            unsafe extern "system" fn(u32, u32) -> HRESULT
        );
        let stop = export!(plat, c"MFShutdown", unsafe extern "system" fn() -> HRESULT);
        let media = export!(plat, c"MFCreateMediaType", MediaType);
        let reader = export!(rw, c"MFCreateSourceReaderFromURL", Reader);
        start(MF_VERSION, MFSTARTUP_FULL).ok()?;
        let song = decode(path, reader, media);
        stop().ok()?;
        song
    }
}

fn decode(path: &HSTRING, open: Reader, media: MediaType) -> Result<(Vec<i16>, WAVEFORMATEX)> {
    // SAFETY: Media Foundation is active, each locked buffer is copied
    // within its reported current length before unlocking.
    unsafe {
        use windows::core::Interface;
        let mut raw = std::ptr::null_mut();
        open(path.as_ptr(), std::ptr::null_mut(), &mut raw).ok()?;
        let reader = IMFSourceReader::from_raw(raw);
        let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        media(&mut raw).ok()?;
        let ty = IMFMediaType::from_raw(raw);
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        reader.SetCurrentMediaType(stream, None, &ty)?;
        let actual = reader.GetCurrentMediaType(stream)?;
        let rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
        let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
        if !(1..=2).contains(&channels)
            || !(8000..=96000).contains(&rate)
            || actual.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? != 16
        {
            return Err(E_FAIL.into());
        }
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: channels as u16,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * channels * 2,
            nBlockAlign: channels as u16 * 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut pcm = Vec::new();
        let start = now();
        loop {
            let mut flags = 0;
            let mut sample = None;
            reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if flags
                & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0) as u32
                != 0
                || now() - start > 15000
            {
                return Err(E_FAIL.into());
            }
            if let Some(sample) = sample {
                let buf = sample.ConvertToContiguousBuffer()?;
                let mut ptr = std::ptr::null_mut();
                let mut len = 0;
                buf.Lock(&mut ptr, None, Some(&mut len))?;
                if ptr.is_null()
                    || len % (channels * 2) != 0
                    || pcm.len() + len as usize / 2 > 64 * 1024 * 1024
                {
                    buf.Unlock()?;
                    return Err(E_FAIL.into());
                }
                pcm.extend(
                    std::slice::from_raw_parts(ptr, len as usize)
                        .chunks_exact(2)
                        .map(|p| i16::from_le_bytes([p[0], p[1]])),
                );
                buf.Unlock()?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        if pcm.is_empty() {
            return Err(E_FAIL.into());
        }
        Ok((pcm, format))
    }
}

fn play(pcm: &[i16], format: &WAVEFORMATEX, mut tick: impl FnMut() -> Option<f32>) -> Result<()> {
    // SAFETY: shared PCM stream. Write exactly the requested interleaved frames
    // and release each packet before any other operation on the client.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            600_000,
            0,
            format,
            None,
        )?;
        let capacity = client.GetBufferSize()?;
        let render: IAudioRenderClient = client.GetService()?;
        let mut samples = pcm.iter().cycle();
        let mut running = false;
        let mut last = now();
        let restore = Restore;
        let volume = volume_from(std::env::var("LARP_LOADING_SONG_VOLUME").ok().as_deref());
        while let Some(level) = tick() {
            if now() - last >= 500 {
                return Err(E_FAIL.into());
            }
            let frames = capacity.saturating_sub(client.GetCurrentPadding()?);
            if frames != 0 {
                let ptr = render.GetBuffer(frames)?;
                let dst = std::slice::from_raw_parts_mut(
                    ptr.cast::<i16>(),
                    frames as usize * format.nChannels as usize,
                );
                for (out, sample) in dst.iter_mut().zip(&mut samples) {
                    *out = (*sample as f32 * level * volume) as i16;
                }
                render.ReleaseBuffer(frames, 0)?;
                if !running {
                    client.Start()?;
                    running = true;
                    tracing::info!("loading song started");
                }
                last = now();
                MUTE.store((last << 8) | (level * 255.0) as u64, Relaxed);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        drop(restore);
        tracing::info!("loading song finished");
        client.Stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_song_uses_a_minute_of_stereo_music() {
        let (pcm, fmt) = loading_audio(std::path::Path::new(""));
        assert_eq!(fmt.nChannels as usize, 2);
        assert_eq!(pcm.len(), fmt.nSamplesPerSec as usize * 2 * 60);
        assert!(pcm.chunks_exact(48_000).all(|s| s.iter().any(|v| v.unsigned_abs() > 100)));
    }

    #[test]
    fn supplied_mp3() {
        let Some(path) = std::env::var_os("LARP_TEST_MP3") else {
            return;
        };
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let song = load_song(&HSTRING::from(path.as_os_str()));
            let (pcm, fmt) = song.unwrap();
            if std::env::var_os("LARP_TEST_OUTPUT").is_some() {
                let start = now();
                play(&[0, 0], &fmt, || (now() - start < 200).then_some(1.0)).unwrap();
                assert_eq!(game_gain(), 1.0);
            }
            CoUninitialize();
            assert!(pcm.len() > fmt.nSamplesPerSec as usize);
        }
    }
    #[test]
    fn compile_then_pictures_then_play() {
        let mut b = Boot::default();
        assert_eq!(b.tick(0, false, 0, false), Some(0.0));
        assert_eq!(b.tick(1, true, PLAY, false), Some(1.0));
        // The intro movie and the pictures: "play" without a world.
        assert_eq!(b.tick(1000, false, PLAY, false), Some(1.0));
        assert_eq!(b.tick(1900, false, PLAY, false), Some(1.0));
        assert_eq!(b.tick(2000, false, LOADING, false), Some(1.0));
        // The world is drawn behind the last picture.
        assert_eq!(b.tick(2500, false, LOADING, true), Some(1.0));
        assert_eq!(b.tick(3000, false, PLAY, true), Some(1.0));
        assert_eq!(b.tick(3150, false, PLAY, true), Some(1.0));
        assert_eq!(b.tick(3375, false, PLAY, true), Some(0.5));
        assert_eq!(b.tick(3600, false, PLAY, true), None);
        assert_eq!(b.tick(4000, false, LOADING, true), None);
    }
    #[test]
    fn volume_is_quiet_by_default_and_bounded() {
        assert_eq!(volume_from(None), 0.15);
        assert_eq!(volume_from(Some(" 60 ")), 0.6);
        assert_eq!(volume_from(Some("loud")), 0.15);
        assert_eq!(volume_from(Some("NaN")), 0.15);
        assert_eq!(volume_from(Some("400")), 1.0);
        assert_eq!(volume_from(Some("-5")), 0.0);
    }
    #[test]
    fn cached_boot_and_timeout() {
        let mut b = Boot::default();
        assert_eq!(b.tick(1, false, LOADING, false), Some(1.0));
        assert_eq!(b.tick(LIMIT, false, LOADING, false), None);
        // Never started, already in the game: nothing to play.
        let mut b = Boot::default();
        assert_eq!(b.tick(1, false, PLAY, true), Some(0.0));
        assert_eq!(b.tick(3001, false, PLAY, true), None);
    }
    #[test]
    fn errors_and_stalled_writes_restore_gain() {
        assert_eq!(gain(0, 0), 1.0);
        assert_eq!(gain(255, 1), 0.0);
        assert_eq!(gain(255, 500), 1.0);
        {
            let _guard = Restore;
            MUTE.store(255, Relaxed);
        }
        assert_eq!(MUTE.load(Relaxed), 0);
    }
}
