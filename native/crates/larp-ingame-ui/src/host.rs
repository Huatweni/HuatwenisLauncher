use crate::achievements::{AchievementNotice, AchievementSettingsView, AchievementsSnapshot};
use crate::bundle::BundleNotice;
use crate::extra::Extras;
use crate::line::Line;
use crate::settings::{SettingId, Settings, When};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GamePauseState {
    Playing,
    NativePauseMenu,
    Cutscene,
    Frontend,
    Loading,
}

impl GamePauseState {
    pub fn allows_sheet(self) -> bool {
        self != GamePauseState::Cutscene
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u16,
    pub vrr: bool,
    pub hdr: bool,
    pub peak_nits: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastKind {
    BootHint,
    AutoFixed,
    Undone,
    SettingSaved(SettingId, When),
    ApplyFailed(SettingId),
    /// A graphics change that remakes the frame was refused: the last one is
    /// still settling; seconds left.
    Cooling(SettingId, u8),
    SaveFailed(SettingId),
    /// A row of the host's own was changed.
    ExtraSaved(Line<48>, When),
    ExtraFailed(Line<48>),
    BundleCapturing,
    Bundle(BundleNotice),
    Screenshot(ScreenshotNotice),
    /// A message of the host's own; `true` for good news.
    Note(Line<192>, bool),
    Achievement(AchievementNotice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenshotNotice {
    Saved(Line<192>),
    Failed(Line<192>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostError {
    Rejected,
    /// Refused for now: the last change of this kind is still settling;
    /// seconds left.
    Cooling(u8),
    Unavailable,
    Io,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockReason {
    Override,
    Benchmark,
    Launch,
    /// The launcher gave a value this window does not offer.
    Launcher,
}

impl LockReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::Override => "Locked by [overrides]",
            Self::Benchmark => "Locked by benchmark",
            Self::Launch => "Locked by launch flag",
            Self::Launcher => "Set in the launcher",
        }
    }
}

pub trait OverlayHost {
    fn apply_live_setting(
        &mut self,
        id: SettingId,
        value: u8,
        when: When,
    ) -> Result<When, HostError>;
    fn persist_setting(&mut self, id: SettingId, value: u8) -> Result<(), HostError>;
    fn undo_last(&mut self, restored: &[(SettingId, u8)]);
    fn current_display_info(&self) -> DisplayInfo;
    fn trigger_toast(&mut self, kind: ToastKind);

    /// When a change to `id` takes effect in this host.
    fn timing(&self, id: SettingId) -> When {
        id.spec().when
    }

    /// The value the host now holds for `id`, read back after a linked setting changed it.
    fn current(&self, _id: SettingId) -> Option<u8> {
        None
    }

    /// The options the host adds to the catalog's, as they stand.
    fn extras(&self) -> Extras {
        Extras::default()
    }

    /// Sets the host's row `key` to its option `value` and keeps it. With `keep` false
    /// (a slider still held) a row that applies at once is only shown.
    fn set_extra(&mut self, _key: &'static str, _value: u16, _keep: bool) -> Result<When, HostError> {
        Err(HostError::Unavailable)
    }

    /// Asks the host to open its full settings menu; returns whether it will.
    fn open_full_menu(&mut self) -> bool {
        false
    }

    /// Every value the host now holds, read again each time the sheet opens; `None` keeps the sheet's own.
    fn snapshot(&self) -> Option<Settings> {
        None
    }

    /// Whether `id` is fixed for this run outside the sheet, so the sheet shows it locked.
    fn fixed(&self, _id: SettingId) -> bool {
        false
    }

    fn lock_reason(&self, id: SettingId) -> Option<LockReason> {
        self.fixed(id).then_some(LockReason::Launch)
    }

    /// Asks the host for a bug bundle: the next frame's picture, the logs, settings and save, zipped.
    fn request_bug_bundle(&mut self) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }

    /// How the bundle last asked for ended, once it has; `None` while it is still being made.
    fn poll_bundle_toast(&mut self) -> Option<BundleNotice> {
        None
    }

    /// Whether `id` is currently clamped by an engine safety guard below the saved choice.
    fn clamped(&self, _id: SettingId) -> bool {
        false
    }

    /// Completion from the screenshot writer or a capture error.
    fn poll_screenshot_toast(&mut self) -> Option<ScreenshotNotice> {
        None
    }

    /// Requests a clean shutdown of the running title from the Quick Panel's Exit Game button.
    fn exit_game(&mut self) -> bool {
        false
    }

    /// Drains the next pending achievement unlock or progress notice for the toast queue.
    fn poll_achievement_toast(&mut self) -> Option<AchievementNotice> {
        None
    }

    /// Current achievements summary, settings, and row snapshot for the F10 Achievements tab.
    fn achievements_snapshot(&self) -> Option<AchievementsSnapshot> {
        None
    }

    /// Applies and persists updated achievement settings from the F10 Achievements tab.
    fn set_achievement_settings(&mut self, _settings: AchievementSettingsView) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }

    /// Fires a sample achievement toast and chime preview immediately.
    fn trigger_test_achievement_toast(&mut self) -> Result<(), HostError> {
        Err(HostError::Unavailable)
    }
}
