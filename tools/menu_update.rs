//! Shared by Setup and the staged ZIP updater.
use std::path::Path;

pub const ON: &str = "mods/HuatweniMenu.asi";
pub const OFF: &str = "mods/HuatweniMenu.asi.disabled";
pub const HOOK: &str = "mods/ViceHook.dll";

pub fn destination<'a>(root: &Path, key: &'a str) -> std::io::Result<&'a str> {
    if key.eq_ignore_ascii_case(ON) && root.join(OFF).try_exists()? {
        return Ok(OFF);
    }
    Ok(key)
}

pub fn keep_settings(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
    low.starts_with("mods/") && (low.ends_with(".ini") || low.ends_with(".ini.original"))
}

pub fn keep_hook(current: &Path, incoming: &Path) -> bool {
    // An unversioned incoming file cannot supersede a known newer build.
    version(current) > version(incoming)
}

#[cfg(not(windows))]
fn version(_: &Path) -> Option<(u32, u32)> {
    None
}

#[cfg(windows)]
fn version(path: &Path) -> Option<(u32, u32)> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(path: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(path: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
        fn VerQueryValueW(
            data: *const c_void,
            key: *const u16,
            value: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: NUL-terminated inputs, sized buffer kept alive through the query.
    // The root value starts with signature, structure version and two file version words.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut());
        if size == 0 || size > 16 << 20 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        let mut value = std::ptr::null_mut();
        let mut len = 0;
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0
            || VerQueryValueW(data.as_ptr().cast(), [92, 0].as_ptr(), &mut value, &mut len) == 0
            || len < 16
            || value.is_null()
        {
            return None;
        }
        let words = value.cast::<[u32; 4]>().read_unaligned();
        (words[0] == 0xfeef04bd).then_some((words[2], words[3]))
    }
}

#[cfg(all(test, windows))]
#[test]
fn versioned_hook_survives_unversioned_payload() {
    let dll = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/kernel32.dll");
    assert!(keep_hook(&dll, Path::new("missing.setup-new")));
    assert!(!keep_hook(&dll, &dll));
}
