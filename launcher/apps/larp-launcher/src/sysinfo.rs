//! Cached hardware facts shared by Home and System.
use crate::discover;
use std::sync::OnceLock;
pub struct Specs {
    pub cpu: String,
    pub gpu: String,
    pub ram_gb: u32,
    pub vram_mb: u32,
    pub threads: u32,
    pub os: String,
    pub hw: discover::Hardware,
}
pub fn probe() -> &'static Specs {
    static VALUE: OnceLock<Specs> = OnceLock::new();
    VALUE.get_or_init(|| {
        let hw = discover::hardware();
        let mut sys = ::sysinfo::System::new();
        sys.refresh_cpu_list(::sysinfo::CpuRefreshKind::nothing());
        Specs {
            cpu: sys
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_owned())
                .unwrap_or_default(),
            threads: sys.cpus().len() as u32,
            gpu: hw.gpu.clone().unwrap_or_else(|| "Unknown".into()),
            ram_gb: hw.ram_mib.div_ceil(1024) as u32,
            vram_mb: hw.dedicated_mib.unwrap_or_default() as u32,
            os: ::sysinfo::System::long_os_version().unwrap_or_else(|| "Unknown".into()),
            hw,
        }
    })
}
#[cfg(windows)]
pub fn game_mode() -> Option<bool> {
    use windows::{Win32::System::Registry::*, core::w};
    let mut data = 0u32;
    let mut len = 4;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\GameBar"),
            w!("AutoGameModeEnabled"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut len),
        )
    };
    (status.0 == 0).then_some(data != 0)
}
#[cfg(not(windows))]
pub fn game_mode() -> Option<bool> {
    None
}
pub use ::sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
