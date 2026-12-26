//! What the launcher chose, as a beginning and not for good (`HUATWENI_SETTINGS_SEED=1`).
//!
//! The launcher gives its choices as environment variables, which otherwise cannot be changed while the game runs. Here such a value counts once: if it is
//! another than at the last start it goes into the settings file, and from then on the player may change it over the game. As long as the launcher
//! says the same, what is in the file stays. (What it said last is in a small file beside the settings.)
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Opt, file, read, write};

fn beside(settings: &Path) -> PathBuf {
    settings.with_file_name("huatweni-launcher.ini")
}

fn parsed(text: &str) -> BTreeMap<String, String> {
    file::File::parse(text).entries().map(|e| (e.key.to_owned(), e.value.to_owned())).collect()
}

/// The choice that is the value; on a scale of many the nearest one, of two as near the higher.
fn of_choices(choices: &[larp_game::settings::Choice], value: f64) -> Option<usize> {
    const SCALE: usize = 5;
    let far = |n: usize| (choices[n].value - value).abs();
    if let Some(same) = (0..choices.len()).find(|&n| far(n) < 1e-4) {
        return Some(same);
    }
    let within = choices.iter().any(|c| c.value < value) && choices.iter().any(|c| c.value > value);
    if choices.len() < SCALE || !within {
        return None;
    }
    (0..choices.len()).min_by(|&a, &b| {
        let (a_far, b_far) = (far(a), far(b));
        if (a_far - b_far).abs() < 1e-9 { choices[b].value.total_cmp(&choices[a].value) } else { a_far.total_cmp(&b_far) }
    })
}

/// What the launcher says of an option that has no variable of its own in Tequila.
fn ours(of: &larp_game::settings::Setting) -> Option<f64> {
    let name = match of.key {
        "motion_blur" => "HUATWENI_MOTION_BLUR",
        _ => return None,
    };
    named(of, &std::env::var(name).ok()?)
}

/// The value of a choice by its name. (`meant` takes only numbers for the title's own fields.)
fn named(of: &larp_game::settings::Setting, text: &str) -> Option<f64> {
    of.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map(|c| c.value)
}

/// The options the launcher named are the player's from here on, but for values that are none of their choices.
pub(super) fn take_over(path: &Path, opts: &mut [Opt]) {
    let last = parsed(&read(&beside(path)).ok().flatten().unwrap_or_default());
    let mut now = BTreeMap::new();
    let mut news = Vec::new();
    for o in opts.iter_mut().filter(|o| !o.def.at_launch()) {
        let Some(value) = o.env.or_else(|| ours(o.def)) else { continue };
        let Some(pick) = of_choices(o.def.choices, value) else { continue };
        let text = o.def.choices[pick].text;
        now.insert(o.def.key.to_owned(), text.to_owned());
        if last.get(o.def.key).is_none_or(|before| before != text) {
            news.push((o.def, text));
            (o.pick, o.running) = (Some(pick), Some(pick));
        }
        o.env = None;
    }
    if news.is_empty() && now == last {
        return;
    }
    let kept = || -> std::io::Result<()> {
        if !news.is_empty() {
            let before = read(path)?;
            let mut file = file::File::parse(&before.clone().unwrap_or_else(file::default_text));
            news.iter().for_each(|(def, text)| file.set(def.key, text, file::section(def.page)));
            write(path, before.as_deref(), &file.text())?;
        }
        let mut text = String::from("; What the launcher chose at the last start.\n");
        now.iter().for_each(|(key, value)| text += &format!("{key} = {value}\n"));
        std::fs::write(beside(path), text)
    };
    match kept() {
        Ok(()) => tracing::info!("settings: the launcher chose {}", news.iter().map(|(def, text)| format!("{} = {text}", def.key)).collect::<Vec<_>>().join(", ")),
        Err(e) => tracing::warn!("settings: what the launcher chose counts, and is not kept: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SETTINGS;

    #[test]
    fn what_the_launcher_offers_is_found_among_the_choices() {
        let text = |key: &str, value: f64| {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap();
            of_choices(def.choices, value).map(|n| def.choices[n].text)
        };
        let modes = [(1.0, "native"), (0.77, "ultra quality"), (0.66666667, "quality"), (0.58, "balanced"), (0.5, "performance"), (0.33333333, "ultra performance")];
        modes.iter().for_each(|&(value, name)| assert_eq!(text("upscaler_mode", value), Some(name)));
        assert_eq!([0.75, 1.0, 1.1, 1.5].map(|v| text("draw_scale", v)), [Some("80%"), Some("100%"), Some("100%"), Some("150%")]);
        assert_eq!([0.0, 0.6, 1.5].map(|v| text("crowd_density", v)), [Some("0%"), Some("65%"), Some("150%")]);
        assert_eq!([0.2, 0.9].map(|v| text("traffic_density", v)), [Some("25%"), Some("85%")]);
        assert_eq!((text("draw_scale", 3.0), text("texture_detail", 0.5)), (None, None));
    }

    #[test]
    fn motion_blur_is_a_choice_by_name() {
        let def = SETTINGS.iter().find(|s| s.key == "motion_blur").unwrap();
        assert_eq!(["off", "On ", "default", ""].map(|t| named(def, t)), [Some(0.0), Some(1.0), None, None]);
        assert!([0.0, 1.0].iter().all(|&v| of_choices(def.choices, v).is_some()) && !def.at_launch());
    }

    #[test]
    fn the_launchers_choice_counts_once_and_then_the_players() {
        let folder = std::env::temp_dir().join(format!("huatweni-seed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.ini");
        let def = SETTINGS.iter().find(|s| s.key == "texture_detail").unwrap();
        let start = |said: f64| {
            let text = read(&path).unwrap().unwrap_or_else(file::default_text);
            let mut opts = super::super::options(&path, &file::File::parse(&text));
            opts.iter_mut().for_each(|o| o.env = (o.def.key == def.key).then_some(said));
            take_over(&path, &mut opts);
            let o = opts.iter().find(|o| o.def.key == def.key).unwrap();
            assert!(o.env.is_none());
            o.value()
        };
        assert_eq!(start(1.0), Some(1.0));
        super::super::keep(&path, def, "2 levels down").unwrap();
        assert_eq!(start(1.0), Some(2.0), "the launcher says what it said before");
        assert_eq!(start(0.0), Some(0.0), "another choice there is news");
        // What is none of the choices stays as it is given.
        let mut opts = super::super::options(&path, &file::File::parse(""));
        opts.iter_mut().for_each(|o| o.env = (o.def.key == def.key).then_some(0.37));
        take_over(&path, &mut opts);
        assert!(opts.iter().any(|o| o.env == Some(0.37)));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
