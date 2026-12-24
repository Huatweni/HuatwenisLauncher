//! Curated offline catalog. Only a pinned release can supply install paths.
use crate::updater::HttpClient;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

pub struct Item {
    pub name: &'static str,
    pub detail: &'static str,
    file: &'static str,
    url: &'static str,
    hash: &'static str,
}
pub const CATALOG: &[Item] = &[
    Item {
        name: "VISE",
        detail: "0.9.5   /   letilav0     Script loader and Luau support",
        file: "xinput1_4.dll",
        url: "https://github.com/letilav0/VISE/releases/download/v0.9.5/VISE-Runner-Bundle-0.9.5-windows-x64.zip",
        hash: "d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e",
    },
    Item {
        name: "No Filter",
        detail: "1.2.0   /   keiranross     Remove the vignette and color tint",
        file: "scripts/nofilter.luau",
        url: "https://github.com/keiranross/nofilter/releases/download/v1.2.0/nofilter.luau",
        hash: "6e7ef3c4aba4f4e163f59cda0ee1a5ab49bef0a8e571a582aec1d8a4f8ce3494",
    },
    Item {
        name: "Sorry Officer",
        detail: "1.3.1   /   keiranross     Traffic stops for speeding and red lights",
        file: "scripts/sorryofficer.luau",
        url: "https://github.com/keiranross/SorryOfficer/releases/download/v1.3.1/sorryofficer.luau",
        hash: "5334f9b63d0ef4ef11836b89ca18b7af01ec395c2a5c3ca2df00a394530708a6",
    },
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Available,
    Enabled,
    Disabled,
    External,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Install,
    Enable,
    Disable,
    Remove,
    ViseMenu(bool),
}

const MENU: &str = "plugins/vise-menu.asi";

pub fn vise_menu_present(root: &Path) -> bool {
    root.join("bin").join(MENU).is_file()
}
/// Huatweni's Menu ships with the launcher. The file name is its switch.
/// `mods/ViceHook.dll` stays either way: Discord presence uses it too.
const HUATWENI: &str = "mods/HuatweniMenu.asi";
/// The last choice made, so that an update cannot switch the menu back on.
const CHOICE: &str = "mods/.managed/huatweni-menu";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Menu {
    /// Not part of this install.
    #[default]
    Missing,
    On,
    Off,
}
pub fn menu_state(root: &Path) -> Menu {
    let path = root.join(HUATWENI);
    if off(&path).is_file() {
        Menu::Off
    } else if path.is_file() {
        Menu::On
    } else {
        Menu::Missing
    }
}
/// VISE's menu only opens while VISE itself is loaded.
pub fn vise_menu_active(root: &Path) -> bool {
    vise_menu_present(root) && entry(root, &CATALOG[0]).is_file()
}
fn record(root: &Path, on: bool) -> Result<()> {
    let path = root.join(CHOICE);
    check(root, &path)?;
    fs::create_dir_all(path.parent().unwrap())?;
    crate::atomic(&path, if on { b"on" } else { b"off" })
}
// Never replaces an existing destination.
fn move_new(src: &Path, dest: &Path) -> Result<()> {
    fs::hard_link(src, dest)?;
    if let Err(e) = fs::remove_file(src) {
        let _ = fs::remove_file(dest);
        return Err(e.into());
    }
    Ok(())
}
/// Brings the files in line with the recorded choice. Runs at launcher start
/// and before Play.
pub fn reconcile_menu(root: &Path) -> Result<()> {
    let path = root.join(HUATWENI);
    let parked = off(&path);
    let choice_path = root.join(CHOICE);
    for p in [&path, &parked, &choice_path] {
        check(root, p)?;
    }
    if path.is_file() && parked.is_file() {
        // An update was unpacked over a switched-off menu: stay off and keep
        // the newer file.
        fs::rename(&path, &parked)?;
        return record(root, false);
    }
    let choice = fs::read_to_string(&choice_path).ok();
    match choice.as_deref().map(str::trim) {
        Some("off") if path.is_file() => move_new(&path, &parked),
        Some("on" | "off") => Ok(()),
        _ if parked.is_file() => record(root, false),
        _ if !path.is_file() => Ok(()),
        _ => {
            // First run with the menu. Neither of these files is shipped, so
            // either one means the player already had it, and nothing changes.
            // Otherwise it has just arrived and a VISE menu in use keeps F4.
            let had_it = root.join("mods/ViceHook.log").exists()
                || root
                    .join("mods/HuatweniMenu/themes/huatweni.ini.original")
                    .exists();
            if !had_it && vise_menu_active(root) {
                move_new(&path, &parked)?;
                return record(root, false);
            }
            record(root, true)
        }
    }
}
/// The VISE menu file if it can be taken out safely (it comes back from the
/// verified bundle). A changed or hand-installed one is never touched.
fn removable_vise_menu(root: &Path) -> Result<Option<PathBuf>> {
    let path = root.join("bin").join(MENU);
    check(root, &path)?;
    if !path.is_file() {
        return Ok(None);
    }
    let cached = cache(root, &CATALOG[0]);
    check(root, &cached)?;
    if cached.is_file() {
        let files = payload(&CATALOG[0], fs::read(cached)?)?;
        let data = fs::read(&path)?;
        if files.iter().any(|(rel, d)| rel == Path::new(MENU) && *d == data) {
            return Ok(Some(path));
        }
    }
    ensure!(
        !vise_menu_active(root),
        "The VISE menu was changed or installed by hand. Remove bin/{MENU} first"
    );
    Ok(None)
}
/// Switches Huatweni's Menu. Returns true if that switched the VISE menu off.
pub fn set_menu(root: &Path, on: bool) -> Result<bool> {
    reconcile_menu(root)?;
    let path = root.join(HUATWENI);
    let parked = off(&path);
    ensure!(
        menu_state(root) != Menu::Missing,
        "Huatweni's Menu files are missing. Reinstall the launcher"
    );
    if !on {
        if path.is_file() {
            move_new(&path, &parked)?;
        }
        record(root, false)?;
        return Ok(false);
    }
    let vise = removable_vise_menu(root)?;
    if parked.is_file() {
        move_new(&parked, &path)?;
    }
    record(root, true)?;
    if let Some(vise) = &vise
        && let Err(e) = fs::remove_file(vise)
    {
        set_menu(root, false)?;
        return Err(e).context("Could not switch off the VISE menu");
    }
    Ok(vise.is_some())
}
fn cache(root: &Path, item: &Item) -> PathBuf {
    root.join("mods/.managed").join(item.hash)
}
fn entry(root: &Path, item: &Item) -> PathBuf {
    root.join("bin").join(item.file)
}
fn off(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.disabled",
        path.file_name().unwrap().to_string_lossy()
    ))
}
pub fn state(root: &Path, item: &Item) -> State {
    let path = entry(root, item);
    if cache(root, item).is_file() {
        if path.exists() {
            State::Enabled
        } else {
            State::Disabled
        }
    } else if path.exists() || off(&path).exists() {
        State::External
    } else {
        State::Available
    }
}

pub fn local(root: &Path) -> Vec<String> {
    let mut files = vec![];
    let managed_vise = cache(root, &CATALOG[0]).is_file();
    for folder in ["mods", "bin/mods", "bin/plugins", "bin/scripts"] {
        for e in fs::read_dir(root.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if managed_vise
                && folder == "bin/plugins"
                && matches!(
                    name.as_str(),
                    "vise-menu.asi"
                        | "vise-luau.asi"
                        | "vise-textures.asi"
                        | "vise-mnk.asi"
                        | "vise-vfs.asi"
                )
            {
                continue;
            }
            // Listed as Huatweni's Menu.
            if folder == "mods" && matches!(name.as_str(), "huatwenimenu.asi" | "vicehook.dll") {
                continue;
            }
            if path.is_file()
                && [".dll", ".asi", ".luau"].iter().any(|s| name.ends_with(s))
                && !CATALOG.iter().any(|i| entry(root, i) == path)
            {
                files.push(format!("{folder}/{}", e.file_name().to_string_lossy()));
            }
        }
    }
    files.sort();
    files
}

// Reject symlinks and NTFS junctions including parent directories.
fn check(root: &Path, path: &Path) -> Result<()> {
    let mut p = root.to_owned();
    for part in path.strip_prefix(root)?.components() {
        ensure!(matches!(part, std::path::Component::Normal(_)));
        p.push(part);
        match p.symlink_metadata() {
            Ok(m) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(m.file_attributes() & 0x400 == 0, "Linked mod path");
                }
                ensure!(!m.is_symlink(), "Linked mod path");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn payload(item: &Item, bytes: Vec<u8>) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == item.hash,
        "SHA-256 mismatch"
    );
    if !item.url.ends_with(".zip") {
        return Ok(vec![(item.file.into(), bytes)]);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut files = vec![];
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let path = f.enclosed_name().context("Unsafe archive path")?;
        let rel = path.strip_prefix("VISE-Runner-Bundle-0.9.5-windows-x64")?;
        if !(matches!(
            rel.to_str(),
            Some(
                "xinput1_4.dll"
                    | "vise_core.dll"
                    | "ViceHook.dll"
                    | "vise.ini"
                    | "vise-bundle.json"
            )
        ) || rel.starts_with("profiles")
            || rel.starts_with("plugins") && !rel.starts_with("plugins/.disabled"))
        {
            continue;
        }
        let mut data = vec![];
        f.read_to_end(&mut data)?;
        files.push((rel.to_owned(), data));
    }
    ensure!(files.iter().any(|(p, _)| p == Path::new(item.file)));
    files.sort_by_key(|(p, _)| p == Path::new(item.file));
    Ok(files)
}

pub fn change(
    root: &Path,
    index: usize,
    op: Change,
    http: &dyn HttpClient,
    progress: impl Fn(u8),
) -> Result<()> {
    use Change::*;
    let item = CATALOG.get(index).context("Unknown mod")?;
    let cached = cache(root, item);
    check(root, &cached)?;
    let main = entry(root, item);
    check(root, &main)?;
    let disabled = off(&main);
    check(root, &disabled)?;
    if index != 0 && matches!(op, Install | Enable) {
        ensure!(
            state(root, &CATALOG[0]) == State::Enabled,
            "Install and enable VISE first"
        );
    }
    let install = op == Install;
    let dir = cached.parent().unwrap();
    fs::create_dir_all(dir)?;
    let quarantine = tempfile::Builder::new()
        .prefix("quarantine-")
        .tempdir_in(dir)?;
    let staged = quarantine.path().join("download");
    progress(10);
    let source = if install {
        ensure!(state(root, item) == State::Available, "Already installed");
        ensure!(item.url.starts_with("https://"));
        fs::write(&staged, http.get_bytes(item.url, 64 * 1024 * 1024)?)?;
        &staged
    } else {
        &cached
    };
    progress(55);
    let files = payload(item, fs::read(source)?)?;
    progress(75);
    if let ViseMenu(on) = op {
        ensure!(index == 0, "Invalid VISE menu request");
        let (_, data) = files
            .iter()
            .find(|(rel, _)| rel == Path::new(MENU))
            .context("Missing VISE menu in bundle")?;
        let path = root.join("bin").join(MENU);
        check(root, &path)?;
        if on {
            fs::create_dir_all(path.parent().unwrap())?;
            let mut file = tempfile::NamedTempFile::new_in(quarantine.path())?;
            file.write_all(data)?;
            file.persist_noclobber(&path)?;
            // Both menus use F4.
            if menu_state(root) == Menu::On
                && let Err(e) = set_menu(root, false)
            {
                let _ = fs::remove_file(&path);
                return Err(e);
            }
        } else {
            ensure!(
                fs::read(&path)? == *data,
                "VISE menu changed. Remove it manually"
            );
            fs::remove_file(path)?;
        }
    } else if install {
        let mut pending = Vec::new();
        // Keep a user-edited VISE configuration left by an earlier removal.
        let original_ini = root.join("bin/vise.ini");
        for (rel, data) in files {
            // Older installs already have this plugin. Its presence is the switch state.
            if rel == Path::new(MENU) {
                continue;
            }
            let dest = root.join("bin").join(&rel);
            check(root, &dest)?;
            if dest == original_ini && dest.is_file() && fs::read(&dest)? != data {
                continue;
            }
            ensure!(!dest.try_exists()?, "Existing file: {}", rel.display());
            fs::create_dir_all(dest.parent().unwrap())?;
            let mut file = tempfile::NamedTempFile::new_in(quarantine.path())?;
            file.write_all(&data)?;
            pending.push((file, dest));
        }
        let mut installed = vec![];
        let result = (|| -> Result<()> {
            fs::hard_link(&staged, &cached)?;
            installed.push(cached);
            for (file, dest) in pending {
                file.persist_noclobber(&dest)?;
                installed.push(dest);
            }
            Ok(())
        })();
        if result.is_err() {
            for path in installed.iter().rev() {
                let _ = fs::remove_file(path);
            }
        }
        result?;
    } else if op == Remove {
        let mut remove = vec![];
        for (rel, data) in files.into_iter().rev() {
            let mut path = root.join("bin").join(rel);
            if path == root.join("bin/ViceHook.dll") && !path.exists() {
                path = root.join("bin/ViceHook.dll.huatweni-off");
            }
            if path == main && !main.exists() {
                path = disabled.clone()
            }
            check(root, &path)?;
            if !path.try_exists()? {
                continue;
            }
            if fs::read(&path)? == data {
                remove.push(path)
            } else {
                ensure!(
                    path != main && path != disabled,
                    "Entry file changed. Remove it manually"
                );
            }
        }
        for path in remove {
            fs::remove_file(path)?;
        }
        fs::remove_file(cached)?;
    } else {
        let (src, dest) = if op == Enable {
            (&disabled, &main)
        } else {
            (&main, &disabled)
        };
        ensure!(
            fs::read(src)? == files.last().unwrap().1,
            "Entry file changed"
        );
        // Turning VISE back on brings its menu with it.
        if op == Enable
            && index == 0
            && vise_menu_present(root)
            && menu_state(root) == Menu::On
        {
            set_menu(root, false)?;
        }
        move_new(src, dest)?;
    }
    progress(100);
    Ok(())
}

// VISE preloads its optional bridge before the standalone loader in mods/.
// Two DLLs with this basename cause the second to skip every sibling ASI,
// whether the launcher or the player put VISE there. Only the exact pinned
// bridge is ever renamed.
fn reconcile_bridge(root: &Path) -> Result<()> {
    if !cache(root, &CATALOG[0]).is_file() && !root.join("bin/vise_core.dll").is_file() {
        return Ok(());
    }
    let bridge = root.join("bin/ViceHook.dll");
    let parked = root.join("bin/ViceHook.dll.huatweni-off");
    let external = root.join("mods/ViceHook.dll");
    for path in [&bridge, &parked, &external] {
        check(root, path)?;
    }
    let (src, dst) = if external.is_file() {
        (&bridge, &parked)
    } else {
        (&parked, &bridge)
    };
    if src.is_file() && !dst.try_exists()? {
        let data = fs::read(src)?;
        if format!("{:X}", Sha256::digest(data))
            == "4DCA0B91E0B6816043AE2F21292849BA566F6AFBCFDD2FFD352B56145A00DE35"
        {
            fs::rename(src, dst)?;
        }
    }
    Ok(())
}

fn menu_skin(template: &str, p: &larp_settings::theme::Palette) -> String {
    let mut skin = template
        .replace("Inter-SemiBold.ttf", "Montserrat-SemiBold.ttf")
        .replace("Inter-Regular.ttf", "Montserrat-Medium.ttf")
        .replace("header.png", "launcher-logo.png")
        .replace("menu_radius       = 22", "menu_radius       = 10")
        .replace("select_radius       = 12", "select_radius       = 10")
        .replace("corner_radius     = 12", "corner_radius     = 10")
        .replace("desc_radius       = 16", "desc_radius       = 10")
        .replace("notify_radius     = 16", "notify_radius     = 10")
        .replace("select_shadow_size  = 12", "select_shadow_size  = 4")
        .replace("#2E7C8A80", "#2E7C8A38")
        .replace("#1C1E25DE", "#1C1E25F2")
        .replace("slider_fill_color = #FFFFFF40", "slider_fill_color = $blue");
    // Resolve through placeholders so a custom color matching a stock token
    // can't be replaced a second time. Preserve each original alpha suffix.
    let colors = [
        ("1C1E25", p.surface),
        ("16181E", p.bg),
        ("45E0FF", p.accent),
        ("FF5C9E", p.secondary),
        ("F4F5F8", p.text),
        ("A3A8B8", p.muted),
        ("6E7385", p.muted),
        ("3A3D48", p.raised),
        ("FFFFFF", p.text),
        ("24646F", p.accent),
        ("2E7C8A", p.accent),
        ("3A8E9C", p.accent),
    ];
    for (key, _) in colors {
        skin = skin.replace(&format!("#{key}"), &format!("@{key}@"));
    }
    for (key, value) in colors {
        skin = skin.replace(&format!("@{key}@"), &format!("#{value:06X}"));
    }
    skin
}

pub(crate) fn prepare_menu(root: &Path, id: &str) -> Result<()> {
    reconcile_menu(root)?;
    reconcile_bridge(root)?;
    let dir = root.join("mods/HuatweniMenu/themes");
    let ini = dir.join("huatweni.ini");
    if !root.join(HUATWENI).is_file() {
        return Ok(());
    }
    // Updates ship the theme as .stock so that they never replace a custom one.
    let stock = dir.join("huatweni.ini.stock");
    if !ini.try_exists()? && stock.is_file() {
        check(root, &stock)?;
        check(root, &ini)?;
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        file.write_all(&fs::read(stock)?)?;
        file.persist_noclobber(&ini)?;
    }
    if !ini.is_file() {
        return Ok(());
    }
    check(root, &ini)?;
    let backup = dir.join("huatweni.ini.original");
    check(root, &backup)?;
    let current = fs::read_to_string(&ini)?;
    if !backup.exists() {
        if !current.contains(r"huatweni\Inter-SemiBold.ttf") {
            return Ok(());
        }
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        file.write_all(current.as_bytes())?;
        file.persist_noclobber(&backup)?;
    }
    let template = fs::read_to_string(backup)?;
    // Keep later hand edits intact, including a replacement from a menu update.
    if current != template {
        let Some((stamp, body)) = current.split_once('\n') else {
            return Ok(());
        };
        if stamp != format!("# Launcher skin {:x}", Sha256::digest(body.as_bytes())) {
            return Ok(());
        }
    }
    let body = menu_skin(&template, larp_settings::theme::palette(id));
    let skin = format!(
        "# Launcher skin {:x}\n{body}",
        Sha256::digest(body.as_bytes())
    );
    let assets: [(&str, &[u8]); 4] = [
        (
            "Montserrat-SemiBold.ttf",
            include_bytes!("../../../assets/fonts/Montserrat-SemiBold.ttf"),
        ),
        (
            "Montserrat-Medium.ttf",
            include_bytes!("../../../assets/fonts/Montserrat-Medium.ttf"),
        ),
        (
            "launcher-logo.png",
            include_bytes!("../assets/huatweni.png"),
        ),
        ("huatweni.ini", skin.as_bytes()),
    ];
    for (name, data) in assets {
        let dest = if name == "huatweni.ini" {
            ini.clone()
        } else {
            dir.join("huatweni").join(name)
        };
        check(root, &dest)?;
        if fs::read(&dest).ok().as_deref() != Some(data) {
            let mut file = tempfile::NamedTempFile::new_in(dest.parent().unwrap())?;
            file.write_all(data)?;
            file.persist(dest)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn files(root: &Path, list: &[&str]) -> Result<()> {
        for file in list {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, file.as_bytes())?;
        }
        Ok(())
    }
    const OURS: &str = "mods/HuatweniMenu.asi";
    const PARKED: &str = "mods/HuatweniMenu.asi.disabled";

    #[test]
    fn huatweni_menu_switch_survives_updates() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        reconcile_menu(root)?;
        assert_eq!(menu_state(root), Menu::Missing);
        assert!(set_menu(root, true).is_err());
        assert!(!root.join(CHOICE).exists());
        files(root, &[OURS, "mods/ViceHook.dll"])?;
        reconcile_menu(root)?;
        assert_eq!(menu_state(root), Menu::On);
        assert!(local(root).is_empty());
        assert!(!set_menu(root, false)?);
        assert_eq!(menu_state(root), Menu::Off);
        assert!(!root.join(OURS).exists());
        assert!(root.join("mods/ViceHook.dll").is_file());
        // A ZIP unpacked over it: the newer file is kept, still off.
        fs::write(root.join(OURS), b"newer")?;
        reconcile_menu(root)?;
        assert!(!root.join(OURS).exists());
        assert_eq!(fs::read(root.join(PARKED))?, b"newer");
        // An update that restores only the .asi stays off too.
        fs::rename(root.join(PARKED), root.join(OURS))?;
        reconcile_menu(root)?;
        assert_eq!(menu_state(root), Menu::Off);
        set_menu(root, true)?;
        reconcile_menu(root)?;
        assert_eq!(menu_state(root), Menu::On);
        assert!(!root.join(PARKED).exists());
        Ok(())
    }

    #[test]
    fn huatweni_menu_first_run_respects_vise() -> Result<()> {
        let vise = ["bin/xinput1_4.dll", "bin/plugins/vise-menu.asi"];
        // Just arrived: VISE's menu stays, ours is off.
        let temp = tempfile::tempdir()?;
        files(temp.path(), &vise)?;
        files(temp.path(), &[OURS])?;
        reconcile_menu(temp.path())?;
        assert_eq!(menu_state(temp.path()), Menu::Off);
        // A hand-installed VISE menu is never removed to make room for ours.
        assert!(set_menu(temp.path(), true).is_err());
        assert_eq!(menu_state(temp.path()), Menu::Off);
        assert!(temp.path().join(vise[1]).is_file());
        // With VISE itself switched off there is nothing to clash with.
        fs::remove_file(temp.path().join(vise[0]))?;
        assert!(!set_menu(temp.path(), true)?);
        assert_eq!(menu_state(temp.path()), Menu::On);
        // The player already had both: left alone, the page shows the clash.
        let temp = tempfile::tempdir()?;
        files(temp.path(), &vise)?;
        files(temp.path(), &[OURS, "mods/ViceHook.log"])?;
        reconcile_menu(temp.path())?;
        assert_eq!(menu_state(temp.path()), Menu::On);
        assert!(vise_menu_active(temp.path()));
        Ok(())
    }

    #[test]
    #[ignore = "downloads the pinned VISE release"]
    fn menus_are_exclusive() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let http = crate::updater::WinHttpClient;
        files(root, &[OURS])?;
        reconcile_menu(root)?;
        change(root, 0, Change::Install, &http, |_| {})?;
        change(root, 0, Change::ViseMenu(true), &http, |_| {})?;
        assert_eq!(menu_state(root), Menu::Off);
        assert!(set_menu(root, true)?);
        assert!(!vise_menu_present(root));
        assert_eq!(menu_state(root), Menu::On);
        change(root, 0, Change::ViseMenu(true), &http, |_| {})?;
        change(root, 0, Change::Disable, &http, |_| {})?;
        set_menu(root, false)?;
        fs::rename(root.join(PARKED), root.join(OURS))?;
        record(root, true)?;
        change(root, 0, Change::Enable, &http, |_| {})?;
        assert_eq!(menu_state(root), Menu::Off);
        Ok(())
    }

    #[test]
    fn missing_menu_theme_comes_from_stock() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let ini = root.join("mods/HuatweniMenu/themes/huatweni.ini");
        files(root, &[OURS, "mods/HuatweniMenu/themes/huatweni.ini.stock"])?;
        prepare_menu(root, "")?;
        assert_eq!(fs::read(&ini)?, fs::read(ini.with_extension("ini.stock"))?);
        fs::write(&ini, b"custom")?;
        prepare_menu(root, "")?;
        assert_eq!(fs::read(&ini)?, b"custom");
        Ok(())
    }

    #[test]
    fn menu_preserves_skin_and_unknown_bridge() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join("mods/HuatweniMenu/themes");
        fs::create_dir_all(dir.join("huatweni"))?;
        fs::create_dir_all(root.join("bin"))?;
        fs::create_dir_all(root.join("mods/.managed"))?;
        for file in [
            cache(root, &CATALOG[0]),
            root.join("mods/ViceHook.dll"),
            root.join("bin/ViceHook.dll"),
            root.join("mods/HuatweniMenu.asi"),
        ] {
            fs::write(file, b"fixture")?;
        }
        let stock = r"huatweni\Inter-SemiBold.ttf #45E0FF55";
        fs::write(dir.join("huatweni.ini"), stock)?;
        prepare_menu(root, "light")?;
        prepare_menu(root, "light")?;
        assert_eq!(
            fs::read_to_string(dir.join("huatweni.ini.original"))?,
            stock
        );
        assert!(fs::read_to_string(dir.join("huatweni.ini"))?.contains("Montserrat-SemiBold.ttf"));
        assert!(root.join("bin/ViceHook.dll").exists());
        fs::write(dir.join("huatweni.ini"), "hand edit")?;
        prepare_menu(root, "graphite")?;
        assert_eq!(fs::read_to_string(dir.join("huatweni.ini"))?, "hand edit");
        Ok(())
    }
    #[test]
    #[ignore = "requires an existing VISE 0.9.5 and HuatweniMenu fixture"]
    fn hand_installed_bridge_is_parked() -> Result<()> {
        let src = PathBuf::from(std::env::var_os("MENU_FIXTURE").context("MENU_FIXTURE")?);
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir_all(root.join("mods"))?;
        fs::create_dir_all(root.join("bin"))?;
        fs::write(root.join("bin/vise_core.dll"), b"hand installed")?;
        for file in ["mods/ViceHook.dll", "bin/ViceHook.dll"] {
            fs::copy(src.join(file), root.join(file))?;
        }
        prepare_menu(root, "")?;
        assert!(root.join("bin/ViceHook.dll.huatweni-off").is_file());
        assert!(!root.join("bin/ViceHook.dll").exists());
        Ok(())
    }
    #[test]
    #[ignore = "requires an existing VISE 0.9.5 and HuatweniMenu fixture"]
    fn installed_menu_bridge_round_trip() -> Result<()> {
        let src = PathBuf::from(std::env::var_os("MENU_FIXTURE").context("MENU_FIXTURE")?);
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join("mods/HuatweniMenu/themes");
        fs::create_dir_all(dir.join("huatweni"))?;
        fs::create_dir_all(root.join("bin"))?;
        fs::create_dir_all(root.join("mods/.managed"))?;
        fs::write(cache(root, &CATALOG[0]), [])?;
        for file in [
            "mods/ViceHook.dll",
            "mods/HuatweniMenu.asi",
            "bin/ViceHook.dll",
            "mods/HuatweniMenu/themes/huatweni.ini",
        ] {
            fs::copy(src.join(file), root.join(file))?;
        }
        prepare_menu(root, "light")?;
        assert!(!root.join("bin/ViceHook.dll").exists());
        assert!(dir.join("huatweni/launcher-logo.png").is_file());
        let light = fs::read_to_string(dir.join("huatweni.ini"))?;
        assert!(light.contains("Montserrat-SemiBold.ttf"));
        fs::remove_file(root.join("mods/ViceHook.dll"))?;
        prepare_menu(root, "")?;
        assert_ne!(light, fs::read_to_string(dir.join("huatweni.ini"))?);
        assert_eq!(
            fs::read(root.join("bin/ViceHook.dll"))?,
            fs::read(src.join("bin/ViceHook.dll"))?
        );
        Ok(())
    }
    #[test]
    #[ignore = "requires a pinned VISE bundle"]
    fn optional_menu_round_trip() -> Result<()> {
        struct Bundle;
        impl HttpClient for Bundle {
            fn get_bytes(&self, _: &str, _: usize) -> Result<Vec<u8>> {
                Ok(fs::read(
                    std::env::var_os("VISE_ARCHIVE").context("VISE_ARCHIVE")?,
                )?)
            }
        }
        let d = tempfile::tempdir()?;
        let root = d.path();
        change(root, 0, Change::Install, &Bundle, |_| {})?;
        let apply = |op| change(root, 0, op, &Bad, |_| {});
        assert!(!vise_menu_present(root));
        assert!(root.join("bin/plugins/vise-luau.asi").is_file());
        apply(Change::ViseMenu(true))?;
        let menu = root.join("bin").join(MENU);
        let original = fs::read(&menu)?;
        apply(Change::Disable)?;
        apply(Change::Enable)?;
        assert!(vise_menu_present(root));
        fs::write(&menu, b"custom")?;
        assert!(apply(Change::ViseMenu(false)).is_err());
        assert!(apply(Change::ViseMenu(true)).is_err());
        assert_eq!(fs::read(&menu)?, b"custom");
        fs::write(&menu, &original)?;
        apply(Change::ViseMenu(false))?;
        assert!(!vise_menu_present(root));
        assert_eq!(state(root, &CATALOG[0]), State::Enabled);
        apply(Change::ViseMenu(true))?;
        assert_eq!(fs::read(&menu)?, original);
        apply(Change::Remove)?;
        assert!(!vise_menu_present(root));
        Ok(())
    }

    struct Bad;
    impl HttpClient for Bad {
        fn get_bytes(&self, _: &str, _: usize) -> Result<Vec<u8>> {
            Ok(vec![1])
        }
    }
    #[test]
    fn wrong_digest_never_installs() -> Result<()> {
        let d = tempfile::tempdir()?;
        assert!(change(d.path(), 0, Change::Install, &Bad, |_| {}).is_err());
        assert!(!d.path().join("bin").exists());
        assert_eq!(fs::read_dir(d.path().join("mods/.managed"))?.count(), 0);
        Ok(())
    }
    #[test]
    #[ignore = "downloads pinned releases into an isolated temporary directory"]
    fn live_catalog() -> Result<()> {
        let d = tempfile::tempdir_in(std::env::current_dir()?)?;
        let root = d.path();
        for (i, item) in CATALOG.iter().enumerate() {
            for (op, expected) in [
                (Change::Install, State::Enabled),
                (Change::Disable, State::Disabled),
                (Change::Enable, State::Enabled),
            ] {
                change(root, i, op, &crate::updater::WinHttpClient, |_| {})?;
                assert_eq!(state(root, item), expected);
            }
        }
        assert!(local(root).is_empty());
        let ini = root.join("bin/vise.ini");
        fs::write(&ini, b"custom")?;
        for i in (0..CATALOG.len()).rev() {
            change(root, i, Change::Remove, &Bad, |_| {})?;
            assert_eq!(state(root, &CATALOG[i]), State::Available);
        }
        assert_eq!(fs::read(ini)?, b"custom");
        Ok(())
    }
}
