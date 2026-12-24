//! Hitting and picking up on separate keys in truekeys' `truekeys.ini` (game folder).
//!
//! With empty hands truekeys' stock file puts two things on R: the punches (`[foot] R = key:F23`)
//! and the game's X prompt, which picks things up (`[native] R = ... CONTEXT_X`). Left click
//! punches there too (`[melee] Mouse1 = key:F23`), so R doesn't have to. `R =` in `[melee]`, the
//! section in front while no firearm is in hand, leaves R to the game: pick up, reload, grab.
//! With a gun out nothing changes. R also kicked doors in with empty hands; that moves to K.
use crate::atomic;
use anyhow::{Context, Result};
use std::{fs, path::Path};

pub const FILE: &str = "truekeys.ini";
/// The launcher's override for it: on unless "0".
pub const OVERRIDE: &str = "LARP_SPLIT_HIT";
const BACKUP: &str = "truekeys.ini.before-split";
/// Marks the lines added here, so that switching it off takes out exactly those.
const MARK: &str = "# Huatweni (hit / pick up):";
const PUNCH: &str = "key:F23";
const KICK: &str = "K";

/// The `(section, key, words)` of a line; no key on a section's own line, comments and blanks.
fn lines(text: &str) -> Vec<(String, Option<(&str, Vec<&str>)>)> {
    let mut section = String::new();
    text.lines()
        .map(|l| {
            let code = l.split('#').next().unwrap_or("").trim();
            if let Some(name) = code.strip_prefix('[').and_then(|s| s.split([']', ':']).next()) {
                section = name.trim().to_ascii_lowercase();
                return (section.clone(), None);
            }
            let bind = code.split_once('=').map(|(k, v)| (k.trim(), v.split_whitespace().collect()));
            (section.clone(), bind.filter(|(k, _): &(&str, Vec<&str>)| !k.is_empty() && !k.starts_with(';')))
        })
        .collect()
}

/// `text` with hitting and picking up on separate keys (`on`) or as they were, or `None` when
/// there is nothing to do. Only the stock arrangement is changed: a file where someone moved
/// either of them keeps every key.
pub fn split(text: &str, on: bool) -> Option<String> {
    let mut out: Vec<&str> = text.lines().collect();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let marked = out.iter().any(|l| l.trim_start().starts_with(MARK));
    let (kick, note);
    if on {
        if marked {
            return None;
        }
        let all = lines(text);
        let words = |section: &str, key: &str| {
            all.iter()
                .filter(|(s, _)| s == section)
                .filter_map(|(_, b)| b.as_ref())
                .filter(|(k, _)| k.eq_ignore_ascii_case(key))
                .flat_map(|(_, w)| w.iter().copied())
                .collect::<Vec<_>>()
        };
        let named = |section: Option<&str>, key: &str| {
            all.iter().any(|(s, b)| {
                section.is_none_or(|x| x == s) && b.as_ref().is_some_and(|(k, _)| k.eq_ignore_ascii_case(key))
            })
        };
        let stock = words("foot", "R") == [PUNCH]
            && words("native", "R").contains(&"CONTEXT_X")
            && words("native", "F23").contains(&"MELEE_ATTACK")
            && words("melee", "Mouse1").contains(&PUNCH)
            && !named(Some("melee"), "R");
        if !stock {
            return None;
        }
        let at = all.iter().rposition(|(s, b)| {
            s == "melee" && b.as_ref().is_some_and(|(k, _)| k.eq_ignore_ascii_case("Mouse1"))
        })? + 1;
        let free = !named(None, KICK);
        note = format!(
            "{MARK} with empty hands R picks up and left click hits{}.",
            if free { "; K hits too and kicks doors in" } else { "" }
        );
        kick = format!("{KICK} = {PUNCH}");
        let mut add = vec![note.as_str(), "R ="];
        if free {
            add.push(&kick);
        }
        out.splice(at..at, add);
    } else {
        if !marked {
            return None;
        }
        let mut i = 0;
        while i < out.len() {
            if !out[i].trim_start().starts_with(MARK) {
                i += 1;
                continue;
            }
            out.remove(i);
            for ours in ["R =".to_string(), format!("{KICK} = {PUNCH}")] {
                if out.get(i).is_some_and(|l| l.trim() == ours) {
                    out.remove(i);
                }
            }
        }
    }
    let mut new = out.join(eol);
    if text.ends_with('\n') {
        new.push_str(eol);
    }
    Some(new)
}

/// Applies [`split`] to the game folder's file, keeping a copy of the file from before.
/// Returns whether it changed. No truekeys, nothing to do.
pub fn apply(game_dir: &Path, on: bool) -> Result<bool> {
    let path = game_dir.join(FILE);
    if !path.is_file() {
        return Ok(false);
    }
    let text = fs::read_to_string(&path).context("Could not read truekeys.ini")?;
    let Some(new) = split(&text, on) else { return Ok(false) };
    let backup = game_dir.join(BACKUP);
    if !backup.exists() {
        fs::copy(&path, &backup).context("Could not back up truekeys.ini")?;
    }
    atomic(&path, new.as_bytes()).context("Could not save truekeys.ini")?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = "[native]\r\nSpace = JUMP DROP   # jump\r\nR = RELOAD MELEE_FIRE   # grab\r\nR = THROW_CANCEL CONTEXT_X\r\nF21 = PICKUP\r\nF23 = MELEE_ATTACK MELEE_ATTACK_LIGHT\r\n\r\n[foot]\r\nE = short:key:F21 hold:key:F22\r\nR = key:F23\r\n\r\n[melee : -]\r\n# left click punches\r\nMouse1 = key:F23\r\n\r\n[wheel : -]\r\nR = tap:PILLS\r\n";

    #[test]
    fn r_stops_punching_and_switching_off_restores_the_file() {
        let on = split(STOCK, true).unwrap();
        let melee = on.split("[melee : -]").nth(1).unwrap().split("[wheel").next().unwrap();
        assert!(melee.contains("Mouse1 = key:F23\r\n"), "left click still hits");
        assert!(melee.contains("\r\nR =\r\nK = key:F23\r\n"));
        // Everything that was there is still there, in order.
        let mut left = on.lines();
        assert!(STOCK.lines().all(|l| left.any(|x| x == l)));
        assert_eq!(on.matches("\r\n").count(), on.matches('\n').count());
        assert_eq!(split(&on, true), None, "once is enough");
        assert_eq!(split(&on, false).as_deref(), Some(STOCK));
        assert_eq!(split(STOCK, false), None);
    }

    #[test]
    fn chosen_keys_are_kept() {
        for (from, to) in [
            ("[foot]\r\nE = short:key:F21 hold:key:F22\r\nR = key:F23", "[foot]\r\nJ = key:F23"),
            ("R = key:F23\r\n\r\n[melee", "R = key:F23 tap:SHOVE\r\n\r\n[melee"),
            ("R = THROW_CANCEL CONTEXT_X", "J = THROW_CANCEL CONTEXT_X"),
            ("Mouse1 = key:F23", "Mouse1 = key:F23\r\nR = tap:SHOVE"),
            ("Mouse1 = key:F23", "Mouse4 = key:F23"),
            ("[melee : -]", "[other]"),
        ] {
            let text = STOCK.replace(from, to);
            assert_ne!(text, STOCK);
            assert_eq!(split(&text, true), None, "{to}");
        }
        // K in use anywhere: it stays with what it does.
        let taken = STOCK.replace("F21 = PICKUP", "F21 = PICKUP\r\nK = PHONE");
        let on = split(&taken, true).unwrap();
        assert!(on.contains("\r\nR =\r\n") && !on.contains("K = key:F23") && !on.contains("K hits"));
        assert_eq!(split(&on, false).as_deref(), Some(taken.as_str()));
        assert_eq!(split("", true), None);
    }

    #[test]
    fn apply_backs_up_and_needs_truekeys() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(!apply(dir.path(), true)?);
        let path = dir.path().join(FILE);
        fs::write(&path, STOCK)?;
        assert!(apply(dir.path(), true)?);
        assert!(!apply(dir.path(), true)?);
        assert_eq!(fs::read_to_string(dir.path().join(BACKUP))?, STOCK);
        assert!(apply(dir.path(), false)?);
        assert_eq!(fs::read_to_string(&path)?, STOCK);
        Ok(())
    }

    // The real files, when TRUEKEYS_INI names one: only the marked lines may be new.
    #[test]
    fn real_file() -> Result<()> {
        let Some(path) = std::env::var_os("TRUEKEYS_INI") else { return Ok(()) };
        let text = fs::read_to_string(path)?;
        let on = split(&text, true).context("not the stock arrangement")?;
        assert_eq!(on.lines().count(), text.lines().count() + 3);
        assert_eq!(split(&on, false).as_deref(), Some(text.as_str()));
        Ok(())
    }
}
