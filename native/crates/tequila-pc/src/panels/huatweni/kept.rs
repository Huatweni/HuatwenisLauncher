//! What belongs to this window alone and to no option of the game: the performance counter, calm movement, the hint at the start, and how
//! achievements are told. It is kept beside the game's settings in `huatweni-overlay.ini`.
//!
//! The launcher has some of these too, and says them at each start. What it says counts when it is another thing than at the last start; as long as
//! it says the same, what was chosen in the window stays.
use std::collections::BTreeMap;
use std::path::PathBuf;

use larp_ingame_ui::HudMode;
use larp_ingame_ui::achievements::{AchievementSettingsView, AchievementToastPosition, AchievementToastsMode};

pub(super) const FILE: &str = "huatweni-overlay.ini";
const POSITIONS: [AchievementToastPosition; 4] =
    [AchievementToastPosition::TopCenter, AchievementToastPosition::BottomCenter, AchievementToastPosition::TopRight, AchievementToastPosition::BottomRight];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Kept {
    pub(super) hud: HudMode,
    pub(super) calm: bool,
    pub(super) hint: bool,
    pub(super) achievements: AchievementSettingsView,
}

impl Default for Kept {
    fn default() -> Self {
        Self { hud: HudMode::Off, calm: false, hint: true, achievements: AchievementSettingsView::default() }
    }
}

fn hud_of(word: &str) -> HudMode {
    match word.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => HudMode::Off,
        "mini" | "small" | "simple" => HudMode::Compact,
        _ => HudMode::Expanded,
    }
}

fn hud_word(mode: HudMode) -> &'static str {
    match mode {
        HudMode::Off => "off",
        HudMode::Compact => "simple",
        HudMode::Expanded => "full",
    }
}

fn toasts_of(word: &str) -> AchievementToastsMode {
    match word.trim() {
        "off" | "0" => AchievementToastsMode::Off,
        "on" | "1" => AchievementToastsMode::On,
        _ => AchievementToastsMode::Auto,
    }
}

/// The variables of the launcher's, each with the name its value has in the file.
const SAID: [(&str, &str); 4] = [
    ("LARP_PERF_OVERLAY", "counter"),
    ("LARP_ACHIEVEMENT_TOASTS", "achievement_toasts"),
    ("LARP_ACHIEVEMENT_PROGRESS", "achievement_progress"),
    ("LARP_ACHIEVEMENT_VOLUME", "achievement_volume"),
];

fn lines(text: &str) -> BTreeMap<&str, &str> {
    text.lines().filter(|l| !l.trim_start().starts_with([';', '#', '['])).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect()
}

impl Kept {
    /// Out of the file's text and what the launcher says.
    fn of(text: &str, said: impl Fn(&str) -> Option<String>) -> Kept {
        let file = lines(text);
        let value = |name: &str| -> Option<String> {
            let (var, _) = SAID.iter().find(|(_, n)| *n == name)?;
            let (now, last) = (said(var).unwrap_or_default(), file.get(format!("launcher_{name}").as_str()).copied());
            // (With nothing in the file, or with news from the launcher, the launcher's.)
            if last == Some(now.as_str()) { file.get(name).map(|v| (*v).to_owned()) } else { Some(now) }
        };
        let on = |name: &str, usual: bool| file.get(name).map_or(usual, |v| *v == "1");
        let usual = Kept::default();
        let volume = value("achievement_volume").and_then(|v| v.parse().ok()).unwrap_or(usual.achievements.volume);
        Kept {
            hud: hud_of(&value("counter").unwrap_or_default()),
            calm: on("calm", usual.calm),
            hint: on("hint", usual.hint),
            achievements: AchievementSettingsView {
                enabled: false,
                toasts: toasts_of(&value("achievement_toasts").unwrap_or_default()),
                sound: on("achievement_sound", true),
                volume: volume.min(100),
                position: file.get("achievement_place").and_then(|v| POSITIONS.into_iter().find(|p| p.as_toml_str() == *v)).unwrap_or_default(),
                hide_secrets: on("achievement_hide_secrets", true),
                progress_toasts: value("achievement_progress").is_some_and(|v| v == "1"),
            },
        }
    }

    fn text(&self, said: impl Fn(&str) -> Option<String>) -> String {
        let a = &self.achievements;
        let bit = |on: bool| u8::from(on).to_string();
        let own = [
            ("counter", hud_word(self.hud).to_owned()),
            ("calm", bit(self.calm)),
            ("hint", bit(self.hint)),
            ("achievement_toasts", a.toasts.as_toml_str().to_owned()),
            ("achievement_progress", bit(a.progress_toasts)),
            ("achievement_sound", bit(a.sound)),
            ("achievement_volume", a.volume.to_string()),
            ("achievement_place", a.position.as_toml_str().to_owned()),
            ("achievement_hide_secrets", bit(a.hide_secrets)),
        ];
        let mut text = String::from("; What the settings window (F10) of Huatweni's Launcher keeps for itself.\r\n");
        own.iter().for_each(|(name, value)| text += &format!("{name} = {value}\r\n"));
        text += "; What the launcher said when this was written.\r\n";
        SAID.iter().for_each(|(var, name)| text += &format!("launcher_{name} = {}\r\n", said(var).unwrap_or_default().trim()));
        text
    }

    fn path() -> Option<PathBuf> {
        Some(crate::settings::home()?.join(FILE))
    }

    fn env(name: &str) -> Option<String> {
        std::env::var(name).ok().map(|v| v.trim().to_owned())
    }

    pub(super) fn read() -> Kept {
        let text = Self::path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        Self::of(&text, Self::env)
    }

    /// (Only when the player changed something.)
    pub(super) fn write(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::other("there is no folder for it"))?;
        std::fs::write(path, self.text(Self::env))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_here_stays_until_the_launcher_says_something_else() {
        let says = |counter: &'static str| move |name: &str| (name == "LARP_PERF_OVERLAY").then(|| counter.to_owned());
        let mut kept = Kept::of("", says("mini"));
        assert_eq!((kept.hud, kept.hint, kept.achievements.volume), (HudMode::Compact, true, 50));
        kept.hud = HudMode::Off;
        kept.hint = false;
        kept.achievements.volume = 80;
        kept.achievements.position = AchievementToastPosition::TopRight;
        kept.achievements.progress_toasts = true;
        let text = kept.text(says("mini"));
        assert_eq!(Kept::of(&text, says("mini")), kept);
        let news = Kept::of(&text, says("full"));
        assert_eq!((news.hud, news.hint, news.achievements.volume), (HudMode::Expanded, false, 80));
    }
}
