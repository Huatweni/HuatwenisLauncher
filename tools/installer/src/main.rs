//! Huatweni's Launcher setup: installs, updates in place, uninstalls.
//!
//! Command line (case-insensitive, `/X` or `--x`):
//!   /DIR="<folder>"   install folder (default: existing install, else %LOCALAPPDATA%\Programs\Huatweni Launcher)
//!   /WAITPID=<pid>    wait for this process (the launcher) to exit before writing files
//!   /UPDATE           skip the first page, start at once, start the launcher when done
//!   /UNINSTALL        remove the install in /DIR (or the folder this exe is in)
//!   /SILENT           no window: install with defaults, exit code 0 = ok (for tests/scripts)
//!   /NOFG             do not download the frame generation component
//!   /INFO             print setup info (version, payload, GPU plan) and exit
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod fg;
mod install;
mod payload;
mod shell;
mod ui;

use std::path::PathBuf;

use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW,
};
use windows::core::PCWSTR;

#[derive(Default, Debug)]
struct Args {
    dir: Option<PathBuf>,
    wait_pid: Option<u32>,
    update: bool,
    uninstall: bool,
    from_temp: bool,
    silent: bool,
    no_fg: bool,
    info: bool,
}

fn parse_args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1).peekable();
    while let Some(raw) = it.next() {
        let body = raw.trim_start_matches('/').trim_start_matches("--");
        let (key, val) = match body.split_once('=') {
            Some((k, v)) => (k.to_ascii_lowercase(), Some(v.trim_matches('"').to_owned())),
            None => (body.to_ascii_lowercase(), None),
        };
        let mut value = |v: Option<String>| v.or_else(|| it.next().map(|s| s.trim_matches('"').to_owned()));
        match key.as_str() {
            "dir" | "d" => a.dir = value(val).filter(|s| !s.is_empty()).map(PathBuf::from),
            "waitpid" | "wait-pid" => a.wait_pid = value(val).and_then(|s| s.parse().ok()),
            "update" => a.update = true,
            "uninstall" => a.uninstall = true,
            "fromtemp" => a.from_temp = true,
            "silent" | "quiet" => a.silent = true,
            "nofg" => a.no_fg = true,
            "info" => a.info = true,
            _ => {}
        }
    }
    a
}

fn msg(text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> bool {
    let t = shell::wide(text);
    let c = shell::wide(install::APP_NAME);
    unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), flags) == IDYES }
}

fn attach_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn log_line(s: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("huatweni-setup.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{s}");
    }
    println!("{s}");
}

fn uninstall(args: &Args, me: &std::path::Path) -> i32 {
    let dir = args
        .dir
        .clone()
        .or_else(|| me.parent().filter(|p| p.join(install::LAUNCHER_EXE).is_file()).map(PathBuf::from))
        .or_else(|| shell::reg_read(shell::APP_KEY, "InstallDir").map(PathBuf::from));
    let Some(dir) = dir else {
        msg("No installed copy was found.", MB_OK | MB_ICONINFORMATION);
        return 1;
    };
    // Running from inside the folder: continue from a temp copy so this file can be removed.
    if !args.from_temp && me.parent() == Some(dir.as_path()) {
        let tmp = std::env::temp_dir().join(format!("huatweni-uninstall-{}.exe", std::process::id()));
        if std::fs::copy(me, &tmp).is_ok() {
            let mut cmd = std::process::Command::new(&tmp);
            cmd.arg("/UNINSTALL").arg(format!("/DIR={}", dir.display())).arg("/FROMTEMP");
            if args.silent {
                cmd.arg("/SILENT");
            }
            if cmd.spawn().is_ok() {
                return 0;
            }
        }
    }
    let ask = format!(
        "Remove {} from\n{}?\n\nYour game progress stays: it is in %APPDATA%\\HuatwenisLauncher (and in the data folder here).\nYour settings (lmb.toml), logs, mod settings and backups stay in this folder.",
        install::APP_NAME,
        dir.display()
    );
    if !args.silent && !msg(&ask, MB_YESNO | MB_ICONQUESTION) {
        return 1;
    }
    shell::com_init();
    let code = match install::uninstall(&dir) {
        Ok(left) if left.is_empty() => {
            if !args.silent {
                msg(&format!("{} was removed.", install::APP_NAME), MB_OK | MB_ICONINFORMATION);
            }
            0
        }
        Ok(left) => {
            if !args.silent {
                msg(&format!("Removed, but these files could not be deleted:\n{}", left.join("\n")), MB_OK | MB_ICONINFORMATION);
            }
            0
        }
        Err(e) => {
            if !args.silent {
                msg(&e, MB_OK | MB_ICONERROR);
            }
            1
        }
    };
    if args.from_temp {
        shell::delete_on_reboot(me);
    }
    code
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        log_line(&format!("setup crashed: {info}\n{bt}"));
    }));
    let args = parse_args();
    let me = std::env::current_exe().unwrap_or_default();
    if args.uninstall {
        std::process::exit(uninstall(&args, &me));
    }
    let payload = match payload::Payload::open(&me) {
        Ok(Some(p)) => p,
        Ok(None) => {
            // The uninstaller copy (no payload) opened without /UNINSTALL.
            if me.file_name().is_some_and(|n| n.eq_ignore_ascii_case(install::UNINSTALL_EXE)) {
                std::process::exit(uninstall(&args, &me));
            }
            msg("This setup has no files inside. Download the setup again from the releases page.", MB_OK | MB_ICONERROR);
            std::process::exit(2);
        }
        Err(e) => {
            msg(&format!("This setup file is damaged ({e}). Download it again."), MB_OK | MB_ICONERROR);
            std::process::exit(2);
        }
    };

    if args.info || args.silent {
        attach_console();
    }
    if args.info {
        let gpus = shell::gpus();
        let plan = fg::plan_for(&gpus);
        let m = &payload.meta;
        println!("{} {} ({}) payload {} bytes sha256 {}", m.title, m.version, m.channel, payload.zip_len, m.payload_sha256);
        for g in &gpus {
            println!("gpu: {} vendor {:04X} {} MB", g.name, g.vendor, g.vram_mb);
        }
        println!("fg path: {:?} (default on: {}) {}", plan.path, plan.default_on, plan.summary);
        println!("default dir: {}", args.dir.clone().unwrap_or_else(install::default_dir).display());
        std::process::exit(0);
    }

    if args.silent {
        shell::com_init();
        if let Some(pid) = args.wait_pid {
            shell::wait_pid(pid, 60_000);
        }
        let dir = args.dir.clone().unwrap_or_else(install::default_dir);
        let plan = fg::plan_for(&shell::gpus());
        let opts = install::Options {
            game_dir: install::detect_game(&dir),
            dir,
            desktop_shortcut: false,
            fg_download: !args.no_fg && plan.default_on,
            fg_path: plan.path,
        };
        log_line(&format!("silent install {} -> {}", payload.meta.version, opts.dir.display()));
        let code = match install::install(&payload, &opts, |_| {}) {
            Ok(s) => {
                log_line(&format!("ok: {} files, upgraded from {:?}, kept {:?}", s.files, s.upgraded_from, s.kept));
                log_line(&format!("fg: {}", s.fg));
                for w in &s.warnings {
                    log_line(&format!("warning: {w}"));
                }
                0
            }
            Err(e) => {
                log_line(&format!("error: {e}"));
                1
            }
        };
        std::process::exit(code);
    }

    shell::com_init();
    let code = ui::run(ui::Config { payload, dir: args.dir, wait_pid: args.wait_pid, update_mode: args.update });
    std::process::exit(code);
}
