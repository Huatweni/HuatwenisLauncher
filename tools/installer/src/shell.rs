//! Small Windows helpers: known folders, shortcuts, registry, folder picker,
//! process wait and GPU list.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_QWORD, RRF_RT_REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
    IFileOpenDialog, IShellItem, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
    SHCreateItemFromParsingName, SHGetKnownFolderPath, SIGDN_FILESYSPATH, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR};

pub const APP_KEY: &str = "Software\\Huatweni\\Launcher";
pub const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\HuatwenisLauncher";

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

pub fn programs_dir() -> Option<PathBuf> {
    known(&FOLDERID_Programs)
}
pub fn desktop_dir() -> Option<PathBuf> {
    known(&FOLDERID_Desktop)
}
pub fn local_appdata() -> Option<PathBuf> {
    known(&FOLDERID_LocalAppData).or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
}

/// Writes a `.lnk` at `lnk` pointing to `target`.
pub fn make_shortcut(lnk: &Path, target: &Path, args: &str, desc: &str) -> windows::core::Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        if !args.is_empty() {
            link.SetArguments(&HSTRING::from(args))?;
        }
        link.SetDescription(&HSTRING::from(desc))?;
        link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
        let file: IPersistFile = link.cast()?;
        if let Some(dir) = lnk.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        file.Save(&HSTRING::from(lnk.as_os_str()), true)?;
    }
    Ok(())
}

pub fn notify_shell() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

pub enum RegVal<'a> {
    Str(&'a str),
    Dword(u32),
}

pub fn reg_write(subkey: &str, values: &[(&str, RegVal)]) -> bool {
    unsafe {
        let mut key = HKEY::default();
        let sk = wide(subkey);
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sk.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .is_err()
        {
            return false;
        }
        let mut ok = true;
        for (name, val) in values {
            let n = wide(name);
            let r = match val {
                RegVal::Str(s) => {
                    let w = wide(s);
                    let bytes = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
                    RegSetValueExW(key, PCWSTR(n.as_ptr()), None, REG_SZ, Some(bytes))
                }
                RegVal::Dword(d) => RegSetValueExW(key, PCWSTR(n.as_ptr()), None, REG_DWORD, Some(&d.to_le_bytes())),
            };
            ok &= r.is_ok();
        }
        let _ = RegCloseKey(key);
        ok
    }
}

pub fn reg_read(subkey: &str, value: &str) -> Option<String> {
    unsafe {
        let sk = wide(subkey);
        let vn = wide(value);
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sk.as_ptr()),
            PCWSTR(vn.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as _),
            Some(&mut len),
        )
        .ok()
        .ok()?;
        let n = (len as usize / 2).saturating_sub(1);
        let s = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        (!s.is_empty()).then_some(s)
    }
}

pub fn reg_delete(subkey: &str) {
    unsafe {
        let sk = wide(subkey);
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sk.as_ptr()));
    }
}

/// Opens the system folder picker; returns the chosen folder.
pub fn pick_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let mut s = start.to_path_buf();
        while !s.is_dir() {
            if !s.pop() {
                break;
            }
        }
        if s.is_dir()
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(s.as_os_str()), None)
        {
            let _ = dlg.SetFolder(&item);
        }
        dlg.Show(Some(owner)).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        out.map(PathBuf::from)
    }
}

/// Waits up to `ms` for process `pid` to exit. True when it is gone.
pub fn wait_pid(pid: u32, ms: u32) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return true; // already gone (or not ours to see)
        };
        let r = WaitForSingleObject(h, ms);
        let _ = CloseHandle(h);
        r.0 == 0
    }
}

pub fn delete_on_reboot(p: &Path) {
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let _ = MoveFileExW(PCWSTR(w.as_ptr()), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
    }
}

#[derive(Clone, Debug)]
pub struct Gpu {
    pub name: String,
    pub vendor: u32,
    pub vram_mb: u64,
}

fn utf16z(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    OsString::from_wide(&b[..n]).to_string_lossy().trim().to_owned()
}

fn vram_mb(device_key: &str) -> u64 {
    // "\Registry\Machine\System\..." -> HKLM "System\..."
    let low = device_key.to_ascii_lowercase();
    let Some(i) = low.find("\\registry\\machine\\") else { return 0 };
    let sub = wide(&device_key[i + "\\registry\\machine\\".len()..]);
    let name = wide("HardwareInformation.qwMemorySize");
    let mut v: u64 = 0;
    let mut len = 8u32;
    unsafe {
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sub.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_QWORD,
            None,
            Some(&mut v as *mut u64 as _),
            Some(&mut len),
        );
        if r.is_err() {
            return 0;
        }
    }
    v / (1024 * 1024)
}

fn vendor_of(device_id: &str) -> u32 {
    let up = device_id.to_ascii_uppercase();
    up.find("VEN_")
        .and_then(|i| u32::from_str_radix(up.get(i + 4..i + 8)?, 16).ok())
        .unwrap_or(0)
}

/// Display adapters that are present (no graphics driver is loaded for this),
/// biggest VRAM first.
pub fn gpus() -> Vec<Gpu> {
    let mut out: Vec<Gpu> = Vec::new();
    unsafe {
        let mut i = 0;
        loop {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            if !EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0).as_bool() {
                break;
            }
            i += 1;
            let name = utf16z(&d.DeviceString);
            let id = utf16z(&d.DeviceID);
            let vendor = vendor_of(&id);
            if vendor == 0 || vendor == 0x1414 || out.iter().any(|g| g.name == name) {
                continue; // virtual / Microsoft Basic Display / duplicate output of the same card
            }
            out.push(Gpu { name, vendor, vram_mb: vram_mb(&utf16z(&d.DeviceKey)) });
        }
    }
    out.sort_by(|a, b| b.vram_mb.cmp(&a.vram_mb));
    out
}
