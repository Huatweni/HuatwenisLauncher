//! The files carried by setup.exe.
//!
//! `build-setup.ps1` appends the release `-full.zip` to the setup stub, then a
//! small JSON block and a fixed footer:
//!
//! ```text
//! [stub exe][zip bytes][meta json][meta_len u64 LE][zip_len u64 LE][b"HUATSET1"]
//! ```
//!
//! `meta` holds `title`, `version`, `channel`, `payload_sha256` (of the zip
//! bytes, upper-case hex) and `stub_len`.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const MAGIC: &[u8; 8] = b"HUATSET1";
const FOOTER: u64 = 24;

#[derive(Clone, Debug)]
pub struct Meta {
    pub title: String,
    pub version: String,
    pub channel: String,
    pub payload_sha256: String,
    pub stub_len: u64,
}

#[derive(Clone, Debug)]
pub struct Payload {
    pub exe: PathBuf,
    pub zip_start: u64,
    pub zip_len: u64,
    pub meta: Meta,
}

fn read_u64(b: &[u8]) -> u64 {
    u64::from_le_bytes(b.try_into().unwrap_or([0; 8]))
}

impl Payload {
    /// Reads the footer of `exe`; `None` when there is no payload (uninstaller copy).
    pub fn open(exe: &Path) -> io::Result<Option<Payload>> {
        let mut f = File::open(exe)?;
        let total = f.metadata()?.len();
        if total < FOOTER {
            return Ok(None);
        }
        f.seek(SeekFrom::Start(total - FOOTER))?;
        let mut foot = [0u8; 24];
        f.read_exact(&mut foot)?;
        if &foot[16..24] != MAGIC {
            return Ok(None);
        }
        let meta_len = read_u64(&foot[0..8]);
        let zip_len = read_u64(&foot[8..16]);
        if meta_len > 1 << 20 || meta_len + zip_len + FOOTER > total {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "setup footer is damaged"));
        }
        let meta_start = total - FOOTER - meta_len;
        f.seek(SeekFrom::Start(meta_start))?;
        let mut mbytes = vec![0u8; meta_len as usize];
        f.read_exact(&mut mbytes)?;
        let v: serde_json::Value = serde_json::from_slice(&mbytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("setup info is damaged: {e}")))?;
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
        let zip_start = meta_start - zip_len;
        let meta = Meta {
            title: s("title"),
            version: s("version"),
            channel: s("channel"),
            payload_sha256: s("payload_sha256").to_ascii_uppercase(),
            stub_len: v.get("stub_len").and_then(|x| x.as_u64()).unwrap_or(zip_start),
        };
        Ok(Some(Payload { exe: exe.to_path_buf(), zip_start, zip_len, meta }))
    }

    pub fn reader(&self) -> io::Result<SubFile> {
        SubFile::new(File::open(&self.exe)?, self.zip_start, self.zip_len)
    }

    /// SHA-256 of the zip bytes, reporting progress as 0.0..=1.0.
    pub fn verify(&self, mut progress: impl FnMut(f32)) -> io::Result<bool> {
        let mut r = self.reader()?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            done += n as u64;
            progress(done as f32 / self.zip_len.max(1) as f32);
        }
        Ok(hex(&h.finalize()) == self.meta.payload_sha256)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

pub fn sha256_file(p: &Path) -> io::Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h)?;
    Ok(hex(&h.finalize()))
}

pub fn sha256_bytes(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

/// A window `[start, start+len)` of a file, seen as its own file.
pub struct SubFile {
    f: File,
    start: u64,
    len: u64,
    pos: u64,
}

impl SubFile {
    fn new(mut f: File, start: u64, len: u64) -> io::Result<Self> {
        f.seek(SeekFrom::Start(start))?;
        Ok(SubFile { f, start, len, pos: 0 })
    }
}

impl Read for SubFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.pos);
        if left == 0 {
            return Ok(0);
        }
        let want = buf.len().min(left as usize);
        let n = self.f.read(&mut buf[..want])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for SubFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let new = match to {
            SeekFrom::Start(o) => o as i128,
            SeekFrom::End(o) => self.len as i128 + o as i128,
            SeekFrom::Current(o) => self.pos as i128 + o as i128,
        };
        if new < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = new as u64;
        self.f.seek(SeekFrom::Start(self.start + self.pos))?;
        Ok(self.pos)
    }
}
