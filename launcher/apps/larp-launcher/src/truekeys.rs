//! Hitting and picking up on separate keys in truekeys' `truekeys.ini` (game folder).
//!
//! With empty hands truekeys' stock file puts two things on R: the punches (`[foot] R = key:F23`)
//! and the game's X prompt, which picks things up (`[native] R = ... CONTEXT_X`). Left click
//! punches there too (`[melee] Mouse1 = key:F23`), so R doesn't have to. `R =` in `[melee]`, the
//! section in front while no firearm is in hand, leaves R to the game: pick up, reload, grab.
//! R also kicked doors in with empty hands; that moves to K.
//!
//! truekeys draws the key pictures from the state's own section and never looks in `[melee]`, so
//! K goes into `[foot]`, above R: of two keys that do the same, the first one is drawn. With a
//! gun out R does what it did, and K hits too.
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
/// Where the kick goes: the first of these the file has nothing on.
const KICKS: [&str; 6] = ["K", "J", "L", "O", "U", "I"];
/// Ends the lines [`settle`] adds; with [`WAS`] in front, a line it replaced.
const KEYS: &str = "# Huatweni (keys)";
const WAS: &str = "# Huatweni (keys) was: ";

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

/// `<one of KICKS> = key:F23`, as [`split`] writes it.
fn kick_line(line: &str) -> bool {
    line.trim().split_once(" = ").is_some_and(|(k, v)| v == PUNCH && KICKS.contains(&k))
}

/// The lines [`settle`] changed, as they were.
fn unsettle(text: &str) -> Vec<String> {
    // The same two lines as an earlier version of our file carried them.
    const EARLIER: &str = "# Huatweni: V is the horn while driving";
    let mut earlier = 0;
    text.lines()
        .filter(|l| {
            if l.starts_with(EARLIER) {
                earlier = 2;
                return false;
            }
            let ours = std::mem::take(&mut earlier);
            earlier = if ours == 2 { 1 } else { 0 };
            !(ours > 0 && matches!(l.trim(), "V =" | "G = key:F20"))
        })
        .filter(|l| l.starts_with('#') || !l.trim_end().ends_with(KEYS))
        .map(|l| l.strip_prefix(WAS).unwrap_or(l).to_string())
        .collect()
}

/// `text` with the keys of the vehicle sections following those of `[native]`, or `None` when
/// they already do.
///
/// The game reads a `[native]` key itself, whatever the sections in front put on it. So with the
/// horn moved to V, V also switched the camera (`[common] V = key:F20`), and with the lock-on moved
/// off E, E still opened its replies. The camera gets a free key while driving (a passenger keeps
/// it: the horn is the driver's), and the replies follow the lock-on. Lines the player wrote stay.
pub fn settle(text: &str) -> Option<String> {
    const VEHICLES: [&str; 8] = ["vehicle", "car", "motorbike", "bicycle", "boat", "heli", "plane", "passenger"];
    const CAMERA: &str = "key:F20";
    let mut out = unsettle(text);
    let clean = out.join("\n");
    let all = lines(&clean);
    let on = |section: &str, key: &str| {
        all.iter().any(|(s, b)| s == section && b.as_ref().is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))
    };
    // The key a player presses for a native action: truekeys' own helper keys (F13 to F24) are not one.
    let native = |token: &str| {
        all.iter().filter(|(s, _)| s == "native").filter_map(|(_, b)| b.as_ref()).find_map(|(k, w)| {
            let helper = k.strip_prefix(['F', 'f']).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| n > 12);
            (!helper && w.contains(&token)).then_some(*k)
        })
    };
    let drives = |key: &str| {
        all.iter().filter(|(s, _)| s == "native").filter_map(|(_, b)| b.as_ref()).any(|(k, w)| {
            k.eq_ignore_ascii_case(key) && w.iter().any(|t| t.starts_with("VEH") || *t == "INTERACT_LOCKON_VEH")
        })
    };
    // (section, line to add), and the lines to put out of use.
    let mut add: Vec<(&str, String)> = vec![];
    let mut old: Vec<usize> = vec![];

    let lock = native("INTERACT_LOCKON_VEH");
    let talk = all.iter().position(|(s, b)| s == "vehicle" && b.as_ref().is_some_and(|(_, w)| w.contains(&"layer:talk")));
    if let (Some(lock), Some(i)) = (lock, talk)
        && let Some((key, words)) = &all[i].1
        && !key.eq_ignore_ascii_case(lock)
        && !VEHICLES.iter().any(|s| on(s, lock))
    {
        old.push(i);
        add.push(("vehicle", format!("{key} =")));
        add.push(("vehicle", format!("{lock} = {}", words.join(" "))));
        for (i, (s, b)) in all.iter().enumerate() {
            if matches!(s.as_str(), "heli" | "plane")
                && let Some((k, words)) = b
                && k.eq_ignore_ascii_case(key)
                && !words.is_empty()
            {
                old.push(i);
                add.push((if s == "heli" { "heli" } else { "plane" }, format!("{lock} = {}", words.join(" "))));
            }
        }
    }

    let camera = all.iter().find_map(|(s, b)| {
        b.as_ref().filter(|(_, w)| s == "common" && w.as_slice() == [CAMERA]).map(|(k, _)| *k)
    });
    if let Some(cam) = camera.filter(|cam| drives(cam)) {
        let talks = add.iter().any(|(_, l)| l.starts_with(&format!("{cam} = ")));
        let free = |key: &&&str| {
            !drives(key)
                && !(talks && on("passenger", key))
                && !VEHICLES[..7].iter().any(|s| on(s, key))
                && !on("common", key)
                && !add.iter().any(|(_, l)| l.starts_with(&format!("{key} =")))
        };
        let key = ["G", "J", "L", "O", "U", "I", "K"].iter().find(|key| free(key)).copied();
        if !on("vehicle", cam)
            && let Some(key) = key
        {
            if !talks {
                add.push(("vehicle", format!("{cam} =")));
            }
            add.push(("vehicle", format!("{key} = {CAMERA}")));
        }
        if !talks && !on("passenger", cam) {
            add.push(("passenger", format!("{cam} = {CAMERA}")));
        }
    }

    for i in old {
        out[i] = format!("{WAS}{}", out[i]);
    }
    for (section, line) in add.into_iter().rev() {
        let at = out.iter().position(|l| {
            let head = l.trim().strip_prefix('[').and_then(|l| l.split([']', ':']).next());
            head.is_some_and(|h| h.trim().eq_ignore_ascii_case(section))
        });
        if let Some(at) = at {
            out.insert(at + 1, format!("{line}   {KEYS}"));
        }
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = out.join(eol);
    if text.ends_with('\n') {
        new.push_str(eol);
    }
    (new != text).then_some(new)
}

/// Ends the lines [`walk`] adds; with [`WALKED`] in front, a line it replaced.
const WALK: &str = "# Huatweni (walk)";
const WALKED: &str = "# Huatweni (walk) was: ";

/// `text` with a walk key (`Some((key, how far the stick goes))`) or without, or `None` when it
/// is so already.
///
/// truekeys moves the player itself, so the engine's own walk key has no stick to shorten. While
/// the key is held a layer stands in front in which the movement keys go only part of the way.
pub fn walk(text: &str, chosen: Option<(&str, f32)>) -> Option<String> {
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with('#') || !l.trim_end().ends_with(WALK))
        .map(|l| l.strip_prefix(WALKED).unwrap_or(l).to_string())
        .collect();
    if let Some((key, share)) = chosen {
        const MOVES: [(&str, &str, &str); 4] = [
            ("@LS_UP", "MOVE_UD*-", "MOVE_UP_ONLY*"),
            ("@LS_DOWN", "MOVE_UD*", "MOVE_DOWN_ONLY*"),
            ("@LS_LEFT", "MOVE_LR*-", "MOVE_LEFT_ONLY*"),
            ("@LS_RIGHT", "MOVE_LR*", "MOVE_RIGHT_ONLY*"),
        ];
        let clean = out.join("\n");
        let all = lines(&clean);
        let in_foot = |(i, (s, b)): (usize, &(String, Option<(&str, Vec<&str>)>))| {
            b.as_ref().filter(|_| s == "foot").map(|(k, w)| (i, (*k).to_string(), w.join(" ")))
        };
        let foot: Vec<_> = all.iter().enumerate().filter_map(in_foot).collect();
        let layer: Vec<String> = MOVES
            .iter()
            .flat_map(|(group, both, one)| {
                foot.iter()
                    .filter(move |(_, _, w)| w.split(' ').any(|w| w == *group))
                    .map(move |(_, k, _)| format!("{k} = {both}{share} {one}{share}   {WALK}"))
            })
            .collect();
        let head = out.iter().position(|l| l.trim().strip_prefix("[foot").is_some_and(|l| l.starts_with([']', ' ', ':'])));
        if let (4.., Some(head)) = (layer.len(), head) {
            // What the key does already, here or in the section behind, it keeps doing.
            let own = foot.iter().rev().find(|(_, k, _)| k.eq_ignore_ascii_case(key));
            let behind = all.iter().filter(|(s, _)| s == "common").filter_map(|(_, b)| b.as_ref()).find(|(k, _)| k.eq_ignore_ascii_case(key));
            let does = own.map(|(_, _, w)| w.clone()).or_else(|| behind.map(|(_, w)| w.join(" "))).filter(|w| !w.is_empty());
            let line = format!("{key} = {}layer:walk   {WALK}", does.map(|w| w + " ").unwrap_or_default());
            // The meter for the triggers gives way.
            let meter = all.iter().position(|(s, b)| {
                s == "options" && b.as_ref().is_some_and(|(k, w)| *k == "pressure_key" && w.iter().any(|w| w.eq_ignore_ascii_case(key)))
            });
            let mut add = vec![(head + 1, vec![line])];
            if let Some((i, _, _)) = own {
                out[*i] = format!("{WALKED}{}", out[*i]);
            }
            if let Some(i) = meter {
                out[i] = format!("{WALKED}{}", out[i]);
                add.push((i + 1, vec![format!("pressure_key = RAlt   {WALK}")]));
            }
            add.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
            for (at, text) in add {
                out.splice(at..at, text);
            }
            out.push(format!("[walk : -]   {WALK}"));
            out.extend(layer);
        }
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = out.join(eol);
    if text.ends_with('\n') {
        new.push_str(eol);
    }
    (new != text).then_some(new)
}

/// `text` with hitting and picking up on separate keys (`on`) or as they were, or `None` when
/// there is nothing to do. Only the stock arrangement is changed: a file where someone moved
/// either of them keeps every key.
pub fn split(text: &str, on: bool) -> Option<String> {
    let mut out: Vec<&str> = text.lines().collect();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let marked = out.iter().any(|l| l.trim_start().starts_with(MARK));
    let (kick, hint, note);
    if on {
        let all = lines(text);
        if marked {
            // 2.1.7 to 2.2.0 put K into [melee], where the pictures don't see it: made anew.
            let old = all.iter().zip(&out).any(|((s, _), l)| s == "melee" && kick_line(l));
            return if old { split(&split(text, false)?, true) } else { None };
        }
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
        let at = |section: &str, key: &str| {
            all.iter()
                .rposition(|(s, b)| s == section && b.as_ref().is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))
        };
        let (foot, melee) = (at("foot", "R")?, at("melee", "Mouse1")? + 1);
        note = format!("{MARK} with empty hands R picks up and left click hits.");
        let mut add = vec![(melee, vec![note.as_str(), "R ="])];
        if let Some(key) = KICKS.iter().find(|key| !named(None, key)) {
            hint = format!("{MARK} {key} hits too and kicks doors in. It stands above R so that the game shows {key}.");
            kick = format!("{key} = {PUNCH}");
            add.push((foot, vec![hint.as_str(), kick.as_str()]));
        }
        // From the end of the file up, so that the places stay right.
        add.sort_by_key(|(line, _)| std::cmp::Reverse(*line));
        for (line, text) in add {
            out.splice(line..line, text);
        }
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
            // 2.1.7 to 2.2.0 put both lines under one mark.
            for _ in 0..2 {
                if out.get(i).is_some_and(|l| l.trim() == "R =" || kick_line(l)) {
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

/// The launcher's override for [`pickup`]: off unless "1".
pub const PICKUP: &str = "LARP_SPLIT_PICKUP";
/// Ends the lines [`pickup`] adds; with [`TAKEN`] in front, a line it replaced.
const PICK: &str = "# Huatweni (weapons)";
const TAKEN: &str = "# Huatweni (weapons) was: ";
const WEAPON: &str = "key:F21";
const WEAPON_KEYS: [&str; 7] = ["J", "U", "I", "L", "O", "B", "N"];
const USE: &str = "key:F22";

/// `text` with weapons on the ground on a key of their own (`on`) or as it was, or `None` when it
/// is so already.
///
/// On a pad a weapon is LB and what one takes or uses is Y. truekeys puts both on E and a short
/// press does the weapon first, so with a gun beside a bundle of money E swaps guns. Here E only
/// takes and uses, and the weapon gets the first free of [`WEAPON_KEYS`]. Only a key that does both is
/// changed; one somebody arranged otherwise stays.
pub fn pickup(text: &str, on: bool) -> Option<String> {
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with('#') || !l.trim_end().ends_with(PICK))
        .map(|l| l.strip_prefix(TAKEN).unwrap_or(l).to_string())
        .collect();
    if on {
        let clean = out.join("\n");
        let all = lines(&clean);
        let does = |words: &[&str], what: &str| words.iter().any(|w| *w == what || w.ends_with(&format!(":{what}")));
        let both = all.iter().enumerate().find_map(|(i, (s, b))| {
            b.as_ref().filter(|(_, w)| s == "foot" && does(w, WEAPON) && does(w, USE)).map(|(k, _)| (i, *k))
        });
        let free = |key: &&&str| !all.iter().any(|(_, b)| b.as_ref().is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)));
        if let (Some((i, key)), Some(weapon)) = (both, WEAPON_KEYS.iter().find(free)) {
            let new = [format!("{key} = {USE}   {PICK}"), format!("{weapon} = {WEAPON}   {PICK}")];
            out[i] = format!("{TAKEN}{}", out[i]);
            out.splice(i + 1..i + 1, new);
        }
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = out.join(eol);
    if text.ends_with('\n') {
        new.push_str(eol);
    }
    (new != text).then_some(new)
}

/// The walk key of the launcher's overrides, for [`walk`].
pub fn chosen_walk(env: &std::collections::BTreeMap<String, String>) -> Option<(&str, f32)> {
    let key = env.get("LARP_WALK_KEY").map(|k| k.trim()).filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case("off"))?;
    let share = env.get("LARP_WALK_SCALE").and_then(|v| v.trim().parse().ok()).unwrap_or(0.4_f32);
    Some((key, share.clamp(0.1, 0.95)))
}

/// Applies [`split`], [`pickup`], [`settle`] and [`walk`] to the game folder's file, keeping a copy of the
/// file from before. Returns whether it changed. No truekeys, nothing to do.
pub fn apply(game_dir: &Path, on: bool, weapons: bool, walk_key: Option<(&str, f32)>) -> Result<bool> {
    let path = game_dir.join(FILE);
    if !path.is_file() {
        return Ok(false);
    }
    let text = fs::read_to_string(&path).context("Could not read truekeys.ini")?;
    let mut new = text.clone();
    for step in [&|t: &str| split(t, on) as Option<String>, &|t: &str| pickup(t, weapons), &settle, &|t: &str| walk(t, walk_key)] as [&dyn Fn(&str) -> Option<String>; 4] {
        new = step(&new).unwrap_or(new);
    }
    if new == text {
        return Ok(false);
    }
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
    fn money_beside_a_gun_is_taken_with_its_own_key_and_goes_back() {
        const INI: &str = "[native]\r\nF21 = PICKUP\r\nF22 = CONTEXT LOOT\r\nJ = PHONE\r\n[foot]\r\n# note\r\nE = short(0-80):key:F21 short(115-195):key:F22 hold:key:F22\r\nX = tap:key:Tab\r\n[vehicle]\r\nE = key:F22 layer:talk\r\n";
        let new = pickup(INI, true).unwrap();
        assert!(new.contains("\r\nE = key:F22   # Huatweni (weapons)\r\nU = key:F21   # Huatweni (weapons)\r\nX = tap:key:Tab\r\n"), "{new}");
        assert!(new.contains("# Huatweni (weapons) was: E = short(0-80):key:F21"));
        assert_eq!(pickup(&new, true), None);
        assert_eq!(pickup(&new, false).as_deref(), Some(INI));
        assert_eq!(pickup(INI, false), None);
        // The other steps leave it, and a file arranged otherwise stays.
        assert_eq!(settle(&new), None);
        assert_eq!(pickup("[foot]\nE = key:F22\nJ = key:F21\n", true), None);
    }

    #[test]
    fn r_stops_punching_and_switching_off_restores_the_file() {
        let on = split(STOCK, true).unwrap();
        let melee = on.split("[melee : -]").nth(1).unwrap().split("[wheel").next().unwrap();
        assert!(melee.contains("Mouse1 = key:F23\r\n"), "left click still hits");
        assert!(melee.contains("\r\nR =\r\n") && !melee.contains("K ="));
        // The key pictures come from [foot]: the first key that hits there is K.
        let foot = on.split("[foot]").nth(1).unwrap().split("[melee").next().unwrap();
        assert!(foot.contains("\r\nK = key:F23\r\nR = key:F23\r\n"));
        // Everything that was there is still there, in order.
        let mut left = on.lines();
        assert!(STOCK.lines().all(|l| left.any(|x| x == l)));
        assert_eq!(on.matches("\r\n").count(), on.matches('\n').count());
        assert_eq!(split(&on, true), None, "once is enough");
        assert_eq!(split(&on, false).as_deref(), Some(STOCK));
        assert_eq!(split(STOCK, false), None);
    }

    /// As 2.1.7 to 2.2.0 wrote it, with K in [melee].
    #[test]
    fn a_taken_k_gives_the_kick_the_next_free_key() {
        let text = STOCK.replace("[native]\r\n", "[native]\r\nK = PHONE\r\n").replace("[foot]\r\n", "[foot]\r\nJ = weapon:1\r\n");
        let on = split(&text, true).expect("split");
        assert!(on.contains("\r\nL = key:F23\r\nR = key:F23\r\n") && on.contains("shows L."));
        assert_eq!(split(&on, false).as_deref(), Some(text.as_str()));
    }

    const CARS: &str = "[native]\nV = FRONTEND_RS\nE = INTERACT_LOCKON_VEH\nG = VEH_HORN\nF20 = NEXT_CAMERA\n\n[common]\nV = key:F20\nE = key:F22\n\n\
        [vehicle]\nE = key:F22 layer:talk\nQ = toggle:layer:radio\n\n[heli : vehicle]\nE = key:F22   # up\n\n[passenger : vehicle]\nG = INTERACT_POS\n";

    /// What a key does in a section's chain (`None`: nothing of these sections).
    fn does(text: &str, chain: &[&str], key: &str) -> Option<String> {
        let all = lines(text);
        chain.iter().find_map(|section| {
            all.iter().find_map(|(s, b)| b.as_ref().filter(|(k, _)| s == section && *k == key).map(|(_, w)| w.join(" ")))
        })
    }

    #[test]
    fn the_camera_leaves_the_horns_key_while_driving() {
        assert_eq!(settle(CARS), None, "the stock keys don't clash");
        let horn = CARS.replace("G = VEH_HORN\n", "").replace("V = FRONTEND_RS", "V = FRONTEND_RS VEH_HORN");
        let new = settle(&horn).expect("settled");
        assert_eq!(does(&new, &["vehicle", "common"], "V").as_deref(), Some(""));
        assert_eq!(does(&new, &["vehicle", "common"], "G").as_deref(), Some("key:F20"));
        assert_eq!(does(&new, &["passenger", "vehicle", "common"], "V").as_deref(), Some("key:F20"));
        assert_eq!(does(&new, &["passenger", "vehicle", "common"], "G").as_deref(), Some("INTERACT_POS"));
        assert_eq!(settle(&new), None, "once is enough");
        // The horn back on G: every line as it was.
        let back = settle(&new.replace("V = FRONTEND_RS VEH_HORN", "V = FRONTEND_RS\nG = VEH_HORN")).expect("undone");
        assert!(!back.contains(KEYS) && does(&back, &["vehicle", "common"], "V").as_deref() == Some("key:F20"));
        // The player already gave the camera a key there: only the passenger's is missing.
        let own = horn.replace("[vehicle]\n", "[vehicle]\nV =\nG = key:F20\n");
        let new = settle(&own).expect("passenger");
        assert_eq!(new.lines().filter(|l| l.ends_with(KEYS)).count(), 1);
        assert_eq!(does(&new, &["passenger", "vehicle", "common"], "V").as_deref(), Some("key:F20"));
        // Those two lines as an earlier file of ours had them give way.
        let earlier = horn.replace("[vehicle]\n", "[vehicle]\n# Huatweni: V is the horn while driving, so G.\nV =\nG = key:F20\n");
        assert_eq!(settle(&earlier), settle(&horn));
    }

    #[test]
    fn the_replies_follow_the_lock_on_and_the_horn_on_e_does_nothing_else() {
        let moved = CARS.replace("E = INTERACT_LOCKON_VEH\nG = VEH_HORN", "J = INTERACT_LOCKON_VEH\nE = VEH_HORN");
        let new = settle(&moved).expect("settled");
        assert_eq!(does(&new, &["vehicle", "common"], "E").as_deref(), Some(""));
        assert_eq!(does(&new, &["vehicle", "common"], "J").as_deref(), Some("key:F22 layer:talk"));
        assert_eq!(does(&new, &["heli", "vehicle", "common"], "J").as_deref(), Some("key:F22"));
        assert_eq!(does(&new, &["heli", "vehicle", "common"], "E").as_deref(), Some(""));
        assert_eq!(unsettle(&new).join("\n") + "\n", moved);
    }

    #[test]
    fn the_older_split_moves_k_to_where_the_pictures_are_read() {
        let old = STOCK.replace(
            "Mouse1 = key:F23\r\n",
            "Mouse1 = key:F23\r\n# Huatweni (hit / pick up): with empty hands R picks up and left click hits; K hits too and kicks doors in.\r\nR =\r\nK = key:F23\r\n",
        );
        assert_ne!(old, STOCK);
        assert_eq!(split(&old, false).as_deref(), Some(STOCK));
        assert_eq!(split(&old, true), split(STOCK, true));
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
        assert!(on.contains("\r\nR =\r\n") && !on.contains("K = key:F23") && !on.contains("K hits too"));
        assert_eq!(split(&on, false).as_deref(), Some(taken.as_str()));
        assert_eq!(split("", true), None);
    }

    #[test]
    fn a_walk_key_shortens_the_movement_keys_and_goes_again() {
        let text = "[options]\r\npressure_key = LAlt\r\n[common]\r\nV = key:F20\r\n[foot]\r\nZ = @LS_UP\r\nS = @LS_DOWN GRIP\r\nQ = @LS_LEFT X*-1\r\nD = @LS_RIGHT\r\nX = tap:key:Tab   # holster\r\n[aim : -]\r\nZ = @LS_UP\r\n";
        let on = walk(text, Some(("X", 0.4))).unwrap();
        assert_eq!(does(&on, &["foot"], "X").as_deref(), Some("tap:key:Tab layer:walk"));
        assert_eq!(does(&on, &["walk"], "Z").as_deref(), Some("MOVE_UD*-0.4 MOVE_UP_ONLY*0.4"));
        assert_eq!(does(&on, &["walk"], "Q").as_deref(), Some("MOVE_LR*-0.4 MOVE_LEFT_ONLY*0.4"));
        assert_eq!(walk(&on, Some(("X", 0.4))), None, "once is enough");
        assert_eq!(walk(&on, None).as_deref(), Some(text));
        // The meter's key moves over, and a key of the section behind keeps what it does.
        let on = walk(&on, Some(("LAlt", 0.3))).unwrap();
        assert_eq!(does(&on, &["options"], "pressure_key").as_deref(), Some("RAlt"));
        assert_eq!(does(&on, &["foot"], "X").as_deref(), Some("tap:key:Tab"));
        assert_eq!(does(&walk(text, Some(("V", 0.3))).unwrap(), &["foot"], "V").as_deref(), Some("key:F20 layer:walk"));
        assert_eq!(walk(&on, None).as_deref(), Some(text));
        assert_eq!(walk("[foot]\nW = JUMP\n", Some(("X", 0.4))), None, "no movement keys, no walk key");
        assert_eq!(settle(&on).unwrap_or(on.clone()), on, "the two leave each other's lines");
    }

    #[test]
    fn apply_backs_up_and_needs_truekeys() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(!apply(dir.path(), true, false, None)?);
        let path = dir.path().join(FILE);
        fs::write(&path, STOCK)?;
        assert!(apply(dir.path(), true, false, None)?);
        assert!(!apply(dir.path(), true, false, None)?);
        assert_eq!(fs::read_to_string(dir.path().join(BACKUP))?, STOCK);
        assert!(apply(dir.path(), false, false, None)?);
        assert_eq!(fs::read_to_string(&path)?, STOCK);
        Ok(())
    }

    // The real files, when TRUEKEYS_INI names one: only the marked lines may be new.
    #[test]
    fn real_file() -> Result<()> {
        let Some(path) = std::env::var_os("TRUEKEYS_INI") else { return Ok(()) };
        let text = fs::read_to_string(path)?;
        let on = split(&text, true).context("not the stock arrangement")?;
        assert_eq!(on.lines().count(), text.lines().count() + 4);
        assert_eq!(split(&on, false).as_deref(), Some(text.as_str()));
        Ok(())
    }
}
