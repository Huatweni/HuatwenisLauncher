//! Shared sRGB colors (0xRRGGBB). Keep this module dependency-free for the engine.
//!
//! Built-in themes live in [`THEMES`]. User themes are small `*.theme` text files in the
//! launcher's `themes` folder (see [`parse_theme_file`]); the launcher registers them at start
//! with [`register`], after which [`palette`] finds them like any built-in.
use std::sync::RwLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    /// One short line under the name in the theme grid.
    pub blurb: &'static str,
    pub bg: u32,
    pub surface: u32,
    pub raised: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub secondary: u32,
    pub on_accent: u32,
    pub border: u32,
}

macro_rules! theme {
    ($id:literal, $name:literal, $blurb:literal, $bg:literal, $surface:literal, $raised:literal,
     $text:literal, $muted:literal, $accent:literal, $secondary:literal, $on:literal, $border:literal) => {
        Palette {
            id: $id,
            name: $name,
            blurb: $blurb,
            bg: $bg,
            surface: $surface,
            raised: $raised,
            text: $text,
            muted: $muted,
            accent: $accent,
            secondary: $secondary,
            on_accent: $on,
            border: $border,
        }
    };
}

/// `graphite` stays first: it is the default and the fallback for unknown ids. Its id is kept
/// for old configs; it is shown as "Onyx".
pub const THEMES: &[Palette] = &[
    theme!("graphite", "Onyx", "Deep black and clean white — the default",
        0x0b0b0d, 0x161619, 0x222227, 0xf4f4f6, 0x9c9ca6, 0xff5c8a, 0xffb36b, 0x0b0b0d, 0x34343b),
    theme!("mono", "Mono", "Pure black and white, no colour at all",
        0x080808, 0x151515, 0x232323, 0xfafafa, 0xa8a8a8, 0xffffff, 0xd1d1d1, 0x000000, 0x3c3c3c),
    theme!("midnight", "Midnight Blue", "Calm deep blue",
        0x0a1020, 0x121a30, 0x1c2742, 0xf2f6ff, 0xa3b1d3, 0x5b8cff, 0x8fb0ff, 0x081024, 0x2d3b60),
    theme!("ocean", "Ocean", "Teal water at night",
        0x041521, 0x072435, 0x0e3548, 0xecfcff, 0xa7d5e6, 0x50e3ff, 0x66f5bb, 0x03202a, 0x1f5670),
    theme!("royal", "Royal Purple", "Rich violet",
        0x110b22, 0x1b1236, 0x281b4b, 0xf7f3ff, 0xbdb0e0, 0x8d6bff, 0xc3a8ff, 0x110b22, 0x3d2d6b),
    theme!("amethyst", "Amethyst", "Soft orchid purple",
        0x160d1a, 0x22142a, 0x31203b, 0xfcf4ff, 0xcdb3d8, 0xc77dff, 0xf0a6ff, 0x1a0b22, 0x4a3157),
    theme!("forest", "Forest Green", "Pine and moss",
        0x0b130d, 0x131f16, 0x1d2d21, 0xf1fbf2, 0xa9c4ad, 0x4fd27a, 0xb5e07a, 0x07140b, 0x2c4532),
    theme!("mint", "Mint", "Fresh cool green",
        0x0a1513, 0x11211e, 0x1a302b, 0xeffdf9, 0xa3cfc4, 0x3fe0b4, 0x9cf1d8, 0x05201a, 0x295047),
    theme!("neon", "Neon", "Electric cyan and magenta",
        0x08071b, 0x16102e, 0x2e1b4e, 0xf9f6ff, 0xccbbee, 0x42ffe1, 0xff65d7, 0x100821, 0x4d3577),
    theme!("sunset", "Neon Sunset", "Warm 80s beach nights",
        0x1c0c16, 0x301321, 0x482133, 0xfff6ed, 0xebc0bb, 0xffa267, 0xff7899, 0x230c17, 0x6e3a4f),
    theme!("vapor", "Vaporwave", "Pastel neon dream",
        0x1a1030, 0x251845, 0x34225e, 0xfdf6ff, 0xd5c2ee, 0xff8bd8, 0x8be8ff, 0x1c0b2e, 0x4f3a7d),
    theme!("candy", "Candy", "Sweet pink and lilac",
        0x210e2b, 0x32163c, 0x492454, 0xfff5fd, 0xe9c4ec, 0xff90c9, 0xc4adff, 0x26092e, 0x6b3f70),
    theme!("ember", "Campfire", "Glowing embers under the stars",
        0x120d0a, 0x1e1611, 0x2c2019, 0xfff5ec, 0xd4b9a3, 0xff8a3d, 0xffc46b, 0x1a0c03, 0x4a3628),
    theme!("desert", "Desert", "Golden dunes and scarlet cloth",
        0x17100a, 0x251a10, 0x352617, 0xfff7e8, 0xd9c29c, 0xe8b14a, 0xe2553f, 0x1c1104, 0x564129),
    theme!("crimson", "Crimson", "Black with a red edge",
        0x0d0809, 0x1a1012, 0x281619, 0xfff3f3, 0xc9a7aa, 0xff3b4f, 0xff8a6b, 0x14040a, 0x45262a),
    theme!("terminal", "Terminal", "Green phosphor screen",
        0x020604, 0x07110a, 0x0d1d12, 0xd8ffe0, 0x7fcf8f, 0x39ff6a, 0xb7ff5c, 0x021006, 0x1d4a29),
    theme!("light", "Paper (light)", "Plain light theme",
        0xf4f5f8, 0xffffff, 0xe6e9ef, 0x14181f, 0x4a5262, 0x2f5fd0, 0x8a3677, 0xffffff, 0xb7bfcc),
];

pub const CHOICES: &[(&str, &str)] = &{
    let mut out = [("", ""); THEMES.len()];
    let mut i = 0;
    while i < THEMES.len() {
        out[i] = (THEMES[i].id, THEMES[i].name);
        i += 1;
    }
    out
};

static USER: RwLock<Vec<&'static Palette>> = RwLock::new(Vec::new());

/// Make a user theme known to [`palette`] and [`all`]. A theme with the id of an existing user
/// theme replaces it; built-in ids cannot be replaced.
pub fn register(p: Palette) -> &'static Palette {
    let leaked: &'static Palette = Box::leak(Box::new(p));
    let mut user = USER.write().unwrap_or_else(|e| e.into_inner());
    user.retain(|t| !t.id.eq_ignore_ascii_case(p.id));
    user.push(leaked);
    leaked
}

/// Forget every registered user theme (used before re-reading the themes folder).
pub fn clear_user() {
    USER.write().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Built-in themes first, then user themes, in registration order.
pub fn all() -> Vec<&'static Palette> {
    let mut out: Vec<&'static Palette> = THEMES.iter().collect();
    out.extend(USER.read().unwrap_or_else(|e| e.into_inner()).iter().copied());
    out
}

pub fn is_builtin(id: &str) -> bool {
    THEMES.iter().any(|p| p.id.eq_ignore_ascii_case(id.trim()))
}

pub fn palette(id: &str) -> &'static Palette {
    let id = id.trim();
    if let Some(p) = THEMES.iter().find(|p| p.id.eq_ignore_ascii_case(id)) {
        return p;
    }
    USER.read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .copied()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .unwrap_or(&THEMES[0])
}

/// Register every `*.theme.ini` in `dir`; returns one message per file that could not be read.
/// Each process that resolves a user theme (the window, and `--play`) has to do this once.
pub fn load_dir(dir: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().to_ascii_lowercase().ends_with(FILE_EXT))
        .collect();
    files.sort();
    let mut errors = Vec::new();
    for f in files.into_iter().take(40) {
        match std::fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_theme_file(&t, &THEMES[0]))
        {
            Ok(p) => {
                register(p);
            }
            Err(e) => errors.push(format!("Theme {}: {e}", f.display())),
        }
    }
    errors
}

/// User themes are `*.theme.ini` files (the `.ini` lets the file picker show them).
pub const FILE_EXT: &str = ".theme.ini";

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// Write a palette as a `.theme` file (plain `key = value` lines).
pub fn to_theme_file(p: &Palette) -> String {
    let c = |v: u32| format!("#{v:06x}");
    format!(
        "# Huatweni's Launcher theme\nid = {}\nname = {}\nblurb = {}\nbg = {}\nsurface = {}\nraised = {}\ntext = {}\nmuted = {}\naccent = {}\nsecondary = {}\non_accent = {}\nborder = {}\n",
        p.id,
        p.name,
        p.blurb,
        c(p.bg),
        c(p.surface),
        c(p.raised),
        c(p.text),
        c(p.muted),
        c(p.accent),
        c(p.secondary),
        c(p.on_accent),
        c(p.border)
    )
}

/// Read a `.theme` file. Missing colours come from `base`; the id is made safe
/// (lowercase letters, digits and `-`) and must not be a built-in id.
pub fn parse_theme_file(text: &str, base: &Palette) -> Result<Palette, String> {
    let mut p = *base;
    let mut id = String::new();
    let mut name = String::new();
    let mut blurb = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("Not a `key = value` line: {line}"));
        };
        let (k, v) = (k.trim(), v.trim().trim_matches('"'));
        let color = || -> Result<u32, String> {
            let hex = v.trim_start_matches('#').trim_start_matches("0x");
            u32::from_str_radix(hex, 16)
                .ok()
                .filter(|c| hex.len() == 6 && *c <= 0xffffff)
                .ok_or_else(|| format!("{k}: expected a colour like #1a2b3c, got {v}"))
        };
        match k {
            "id" => id = v.into(),
            "name" => name = v.into(),
            "blurb" => blurb = v.into(),
            "bg" => p.bg = color()?,
            "surface" => p.surface = color()?,
            "raised" => p.raised = color()?,
            "text" => p.text = color()?,
            "muted" => p.muted = color()?,
            "accent" => p.accent = color()?,
            "secondary" => p.secondary = color()?,
            "on_accent" => p.on_accent = color()?,
            "border" => p.border = color()?,
            _ => {}
        }
    }
    let safe: String = id
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(40)
        .collect();
    if safe.is_empty() {
        return Err("The theme needs an id".into());
    }
    if is_builtin(&safe) {
        return Err(format!("`{safe}` is a built-in theme id; pick another"));
    }
    if name.is_empty() {
        name = safe.clone();
    }
    p.id = leak(&safe);
    p.name = leak(name.chars().take(40).collect::<String>().as_str());
    p.blurb = leak(blurb.chars().take(60).collect::<String>().as_str());
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_default_first() {
        assert_eq!(THEMES[0].id, "graphite");
        for (i, a) in THEMES.iter().enumerate() {
            assert!(THEMES[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
        }
        assert_eq!(CHOICES.len(), THEMES.len());
        assert_eq!(palette("nope").id, "graphite");
    }

    #[test]
    fn user_themes_load_from_a_folder() {
        let dir = std::env::temp_dir().join(format!("larp-themes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.theme.ini"), "id = from-folder\naccent = #123456\n").unwrap();
        std::fs::write(dir.join("b.theme.ini"), "not a theme").unwrap();
        let errors = load_dir(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(errors.len(), 1);
        assert_eq!(palette("from-folder").accent, 0x123456);
    }

    #[test]
    fn theme_files_round_trip_and_register() {
        let mut p = *palette("ocean");
        p.id = "my-sea";
        p.name = "My sea";
        let text = to_theme_file(&p);
        let back = parse_theme_file(&text, &THEMES[0]).unwrap();
        assert_eq!(back, p);
        assert!(parse_theme_file("id = ocean", &THEMES[0]).is_err());
        assert!(parse_theme_file("id = x\nbg = #12", &THEMES[0]).is_err());
        register(back);
        assert_eq!(palette("my-sea").accent, p.accent);
        assert!(all().iter().any(|t| t.id == "my-sea"));
    }
}
