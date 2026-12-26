use crate::extra::{Extras, MAX_EXTRAS};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum When {
    Now,
    Reset,
    Start,
}

impl When {
    pub fn badge(self) -> &'static str {
        match self {
            When::Now => "Live",
            When::Reset => "Resets frame",
            When::Start => "Restart needed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Quick,
    Upscaling,
    Visuals,
    Display,
    Controls,
    Interface,
    Achievements,
    Expert,
}

impl Tab {
    /// In the order of the launcher's Settings page.
    pub const ALL: [Tab; 8] = [
        Tab::Quick,
        Tab::Upscaling,
        Tab::Visuals,
        Tab::Display,
        Tab::Controls,
        Tab::Interface,
        Tab::Achievements,
        Tab::Expert,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Quick => "Quick",
            Tab::Upscaling => "Upscaling",
            Tab::Visuals => "Graphics",
            Tab::Display => "Display",
            Tab::Controls => "Controls",
            Tab::Interface => "Interface",
            Tab::Achievements => "Achievements",
            Tab::Expert => "Expert",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Tab::Quick => "The options most players change",
            Tab::Upscaling => "Upscaling, frame generation and input delay",
            Tab::Visuals => "Ray tracing, textures, distance and effects",
            Tab::Display => "Window, frame rate, HDR and game HUD",
            Tab::Controls => "Keyboard, mouse, camera and controller",
            Tab::Interface => "Performance counter and this menu",
            Tab::Achievements => "Your progress and its messages",
            Tab::Expert => "The game's own hidden settings; some can cost a lot or change nothing you see",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn step(self, delta: i32) -> Tab {
        let n = Tab::ALL.len() as i32;
        Tab::ALL[(self.index() as i32 + delta).rem_euclid(n) as usize]
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingId {
    Upscaler,
    UpscaleQuality,
    DlssPreset,
    RayReconstruction,
    RrMode,
    FrameGen,
    StreamlineFg,
    Reflex,
    RtQuality,
    Refresh,
    Hdr,
    HdrPeak,
    Sharpening,
    TextureDetail,
    MotionBlur,
    PerfHud,
    Prompts,
    ReduceMotion,
    BootHint,
    MenuStyle,
    PadChord,
    FrameWarp,
    DlssNr,
    HdrPaperWhite,
    KbmEnabled,
    KeyboardDriving,
    HeatHaze,
    DepthOfField,
    Vignette,
    Resolution,
    AdaptivePacing,
    Vsync,
    RtGiUltra,
    ControlPreset,
    FirstPerson,
    TouchpadMap,
    PadFirstPerson,
    WindowMode,
    HdrBrightness,
    SharpenMode,
    DsTriggers,
    DsHaptics,
    FirstPersonFov,
    Stabilise,
}

pub const SETTING_COUNT: usize = 44;

impl SettingId {
    pub const ALL: [SettingId; SETTING_COUNT] = [
        SettingId::Upscaler,
        SettingId::UpscaleQuality,
        SettingId::DlssPreset,
        SettingId::RayReconstruction,
        SettingId::RrMode,
        SettingId::FrameGen,
        SettingId::StreamlineFg,
        SettingId::Reflex,
        SettingId::RtQuality,
        SettingId::Refresh,
        SettingId::Hdr,
        SettingId::HdrPeak,
        SettingId::Sharpening,
        SettingId::TextureDetail,
        SettingId::MotionBlur,
        SettingId::PerfHud,
        SettingId::Prompts,
        SettingId::ReduceMotion,
        SettingId::BootHint,
        SettingId::MenuStyle,
        SettingId::PadChord,
        SettingId::FrameWarp,
        SettingId::DlssNr,
        SettingId::HdrPaperWhite,
        SettingId::KbmEnabled,
        SettingId::KeyboardDriving,
        SettingId::HeatHaze,
        SettingId::DepthOfField,
        SettingId::Vignette,
        SettingId::Resolution,
        SettingId::AdaptivePacing,
        SettingId::Vsync,
        SettingId::RtGiUltra,
        SettingId::ControlPreset,
        SettingId::FirstPerson,
        SettingId::TouchpadMap,
        SettingId::PadFirstPerson,
        SettingId::WindowMode,
        SettingId::HdrBrightness,
        SettingId::SharpenMode,
        SettingId::DsTriggers,
        SettingId::DsHaptics,
        SettingId::FirstPersonFov,
        SettingId::Stabilise,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn spec(self) -> &'static SettingSpec {
        &CATALOG[self.index()]
    }

    pub fn listed(self) -> bool {
        !UNLISTED.contains(&self)
    }
}

pub const UNLISTED: [SettingId; 1] = [SettingId::DlssNr];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Toggle,
    Choice,
    Slider,
    /// Nothing to go through: the host does something, and says what the row shows.
    Press,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingSpec {
    pub id: SettingId,
    pub label: &'static str,
    pub home: Tab,
    pub quick: bool,
    pub advanced: bool,
    pub when: When,
    pub control: Control,
    pub options: &'static [&'static str],
    pub default: u8,
    pub blurb: [&'static str; 2],
}

pub mod value {
    pub const OFF: u8 = 0;
    pub const ON: u8 = 1;
    pub const UPSCALER_DLSS: u8 = 0;
    pub const UPSCALER_DLSS_RR: u8 = 4;
    pub const FG_OFF: u8 = 0;
    pub const FG_2X: u8 = 1;
    pub const FG_3X: u8 = 2;
    pub const FG_4X: u8 = 3;
    pub const FG_6X: u8 = 5;
    pub const RT_STOCK: u8 = 0;
    pub const RT_CRISP: u8 = 1;
    pub const RT_MAX: u8 = 2;
    pub const RT_AUTO: u8 = 3;
    pub const FPS_UNLIMITED: u8 = 0;
    pub const FPS_30: u8 = 1;
    pub const FPS_60: u8 = 2;
    pub const FPS_120: u8 = 3;
    pub const FPS_240: u8 = 4;
    pub const HUD_OFF: u8 = 0;
    pub const HUD_COMPACT: u8 = 1;
    pub const HUD_EXPANDED: u8 = 2;
    pub const PROMPTS_AUTO: u8 = 0;
    pub const PROMPTS_XBOX: u8 = 1;
    pub const PROMPTS_PLAYSTATION: u8 = 2;
    pub const PROMPTS_KEYBOARD: u8 = 3;
    pub const PROMPTS_STEAM: u8 = 4;
    pub const STYLE_QUICK: u8 = 0;
    pub const STYLE_CLASSIC: u8 = 1;
    pub const STYLE_FULL: u8 = 1;
    pub const WINDOW_BORDERLESS: u8 = 0;
    pub const WINDOW_FULLSCREEN: u8 = 1;
    pub const WINDOW_WINDOWED: u8 = 2;
    pub const SHARPEN_NIS: u8 = 0;
    pub const SHARPEN_CAS: u8 = 1;
    pub const SHARPEN_RCAS: u8 = 2;
    pub const PAD_FIRST_PERSON_OFF: u8 = 0;
    pub const PAD_FIRST_PERSON_STICKS: u8 = 1;
    pub const PAD_FIRST_PERSON_GRIP: u8 = 2;
    pub const HDR_BRIGHTNESS_NEUTRAL: u8 = 10;
}

const OFF_ON: &[&str] = &["Off", "On"];
pub const CUSTOM: &str = "Custom";

pub const CATALOG: [SettingSpec; SETTING_COUNT] = [
    SettingSpec {
        id: SettingId::Upscaler,
        label: "Upscaler",
        home: Tab::Upscaling,
        quick: true,
        advanced: false,
        when: When::Reset,
        control: Control::Choice,
        options: &["DLSS", "FSR", "XeSS", "Off", "DLSS RR"],
        default: 0,
        blurb: [
            "Draws fewer pixels, then rebuilds a sharp full-size image.",
            "Off keeps the game's own scaler; DLSS suits NVIDIA.",
        ],
    },
    SettingSpec {
        id: SettingId::UpscaleQuality,
        label: "Upscale Quality",
        home: Tab::Upscaling,
        quick: true,
        advanced: false,
        when: When::Reset,
        control: Control::Choice,
        options: &["Performance", "Balanced", "Quality", "Native"],
        default: 0,
        blurb: [
            "How far below your screen's resolution the game is drawn.",
            "Performance gives the most frames; Native keeps every pixel.",
        ],
    },
    SettingSpec {
        id: SettingId::DlssPreset,
        label: "DLSS Preset",
        home: Tab::Upscaling,
        quick: false,
        advanced: true,
        when: When::Reset,
        control: Control::Choice,
        options: &["Auto", "Preset J", "Preset K", "Preset L", "Preset M"],
        default: 0,
        blurb: [
            "Picks which NVIDIA image model cleans up the picture.",
            "Auto chooses a preset based on the DLSS quality mode.",
        ],
    },
    SettingSpec {
        id: SettingId::RayReconstruction,
        label: "Ray Reconstruction",
        home: Tab::Upscaling,
        quick: false,
        advanced: true,
        when: When::Reset,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: [
            "Uses NVIDIA's AI to clean up ray-traced light and reflections.",
            "Needs DLSS as the upscaler.",
        ],
    },
    SettingSpec {
        id: SettingId::RrMode,
        label: "Ray Reconstruction Mode",
        home: Tab::Upscaling,
        quick: false,
        advanced: true,
        when: When::Reset,
        control: Control::Choice,
        options: &["Auto", "Native", "Quality", "Balanced", "Performance", "Ultra Perf"],
        default: 0,
        blurb: [
            "How sharp the picture is while Ray Reconstruction runs.",
            "Auto follows Upscale Quality.",
        ],
    },
    SettingSpec {
        id: SettingId::FrameGen,
        label: "Frame Generation",
        home: Tab::Upscaling,
        quick: true,
        advanced: false,
        when: When::Reset,
        control: Control::Choice,
        options: &["Off", "2×", "3×", "4×", "5×", "6×"],
        default: 0,
        blurb: [
            "Adds frames between real ones for smoother motion.",
            "Adds a little input delay, so it works best above 60 FPS.",
        ],
    },
    SettingSpec {
        id: SettingId::StreamlineFg,
        label: "Frame Gen Backend",
        home: Tab::Upscaling,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Choice,
        options: &["Auto", "NVIDIA Streamline"],
        default: 0,
        blurb: [
            "Chooses which backend runs frame generation.",
            "Takes effect the next time the game starts.",
        ],
    },
    SettingSpec {
        id: SettingId::Reflex,
        label: "NVIDIA Reflex",
        home: Tab::Upscaling,
        quick: true,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Off", "On", "On + Boost"],
        default: 1,
        blurb: [
            "Reduces the delay between input and action.",
            "Boost goes a bit further at the cost of a little more power.",
        ],
    },
    SettingSpec {
        id: SettingId::RtQuality,
        label: "RT denoiser tuning",
        home: Tab::Visuals,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Choice,
        options: &["Default (stock)", "Crisp", "Max", "Auto"],
        default: 0,
        blurb: [
            "Fine-tunes how ray-traced lighting is cleaned up each frame.",
            "Default keeps the stock look; Crisp and Max look sharper.",
        ],
    },
    SettingSpec {
        id: SettingId::Refresh,
        label: "Frame Rate Limit",
        home: Tab::Display,
        quick: true,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Unlimited", "30 FPS", "60 FPS", "120 FPS", "240 FPS"],
        default: 0,
        blurb: [
            "Caps how many frames the game draws each second.",
            "A cap keeps motion steady and fans quieter.",
        ],
    },
    SettingSpec {
        id: SettingId::Hdr,
        label: "HDR Output",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: [
            "Brighter highlights and richer colour on an HDR screen.",
            "Turn it on only if your display supports HDR.",
        ],
    },
    SettingSpec {
        id: SettingId::HdrPeak,
        label: "HDR Peak Brightness",
        home: Tab::Display,
        quick: true,
        advanced: false,
        when: When::Now,
        control: Control::Slider,
        options: &[
            "400 nits", "500 nits", "600 nits", "700 nits", "800 nits", "900 nits", "1000 nits", "1100 nits",
            "1200 nits", "1300 nits", "1400 nits", "1500 nits", "1600 nits", "1700 nits", "1800 nits", "1900 nits",
            "2000 nits", "2100 nits", "2200 nits", "2300 nits", "2400 nits", "2500 nits", "2600 nits", "2700 nits",
            "2800 nits", "2900 nits", "3000 nits", "3100 nits", "3200 nits", "3300 nits", "3400 nits", "3500 nits",
            "3600 nits", "3700 nits", "3800 nits", "3900 nits", "4000 nits", "4100 nits", "4200 nits", "4300 nits",
            "4400 nits", "4500 nits", "4600 nits", "4700 nits", "4800 nits", "4900 nits", "5000 nits", "5100 nits",
            "5200 nits", "5300 nits", "5400 nits", "5500 nits", "5600 nits", "5700 nits", "5800 nits", "5900 nits",
            "6000 nits", "6100 nits", "6200 nits", "6300 nits", "6400 nits", "6500 nits", "6600 nits", "6700 nits",
            "6800 nits", "6900 nits", "7000 nits", "7100 nits", "7200 nits", "7300 nits", "7400 nits", "7500 nits",
            "7600 nits", "7700 nits", "7800 nits", "7900 nits", "8000 nits", "8100 nits", "8200 nits", "8300 nits",
            "8400 nits", "8500 nits", "8600 nits", "8700 nits", "8800 nits", "8900 nits", "9000 nits", "9100 nits",
            "9200 nits", "9300 nits", "9400 nits", "9500 nits", "9600 nits", "9700 nits", "9800 nits", "9900 nits",
            "10000 nits",
        ],
        default: 6,
        blurb: [
            "Tells the game how bright your screen can get.",
            "Match your display so highlights neither clip nor look dull.",
        ],
    },
    SettingSpec {
        id: SettingId::Sharpening,
        label: "Sharpening",
        home: Tab::Upscaling,
        quick: true,
        advanced: false,
        when: When::Now,
        control: Control::Slider,
        options: &["Off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1.0"],
        default: 0,
        blurb: [
            "Makes the upscaled picture look crisper.",
            "Too much can make edges look harsh.",
        ],
    },
    SettingSpec {
        id: SettingId::TextureDetail,
        label: "Texture Detail",
        home: Tab::Visuals,
        quick: true,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Full", "1 level down", "2 levels down"],
        default: 0,
        blurb: [
            "Lower detail frees video memory and steadies the frame rate.",
            "Full keeps the highest texture detail.",
        ],
    },
    SettingSpec {
        id: SettingId::MotionBlur,
        label: "Motion Blur",
        home: Tab::Visuals,
        quick: true,
        advanced: false,
        when: When::Reset,
        control: Control::Choice,
        options: &["Off", "25%", "50%", "75%", "100%", "150%", "200%"],
        default: 4,
        blurb: [
            "Controls how much fast movement blurs.",
            "100% is the game's standard strength.",
        ],
    },
    SettingSpec {
        id: SettingId::PerfHud,
        label: "Performance Overlay",
        home: Tab::Interface,
        quick: true,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Off", "Compact", "Detailed"],
        default: value::HUD_COMPACT,
        blurb: [
            "Shows frame rate and frame time on screen while you play.",
            "The counter key (F9) cycles it at any time.",
        ],
    },
    SettingSpec {
        id: SettingId::Prompts,
        label: "Button Prompts",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Auto", "Xbox", "PlayStation", "Keyboard", "Steam"],
        default: 0,
        blurb: [
            "Chooses which button icons the game shows.",
            "Auto follows the controller or keyboard you used last.",
        ],
    },
    SettingSpec {
        id: SettingId::ReduceMotion,
        label: "Reduce Motion",
        home: Tab::Interface,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: [
            "Turns off the sliding and fading animations in this menu.",
            "Changes apply straight away.",
        ],
    },
    SettingSpec {
        id: SettingId::BootHint,
        label: "Boot Hint",
        home: Tab::Interface,
        quick: false,
        advanced: true,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: [
            "Shows the menu keys when the game starts.",
            "It hides itself after a few seconds.",
        ],
    },
    SettingSpec {
        id: SettingId::MenuStyle,
        label: "In-game menu style",
        home: Tab::Interface,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Quick Panel", "Full Menu"],
        default: 0,
        blurb: [
            "Picks which menu the menu key (F10) and the controller chord open.",
            "Full Menu opens every game and layer setting.",
        ],
    },
    SettingSpec {
        id: SettingId::PadChord,
        label: "Controller Menu Chord",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: [
            "Off: Start and Select act instantly; the menu key opens this menu.",
            "On: Start+Select also opens it, with a short wait on each press.",
        ],
    },
    SettingSpec {
        id: SettingId::FrameWarp,
        label: "Reflex 2 Frame Warp (Exp.)",
        home: Tab::Upscaling,
        quick: false,
        advanced: true,
        when: When::Start,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: [
            "Experimental: warps the view with late input before display.",
            "Native presenter. No Streamline/XeSS FG. Restart required.",
        ],
    },
    SettingSpec {
        id: SettingId::DlssNr,
        label: "DLSS 5 Neural Rendering (Exp.)",
        home: Tab::Upscaling,
        quick: false,
        advanced: true,
        when: When::Start,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: [
            "Experimental: relights upscaled frames with NVIDIA DLSS 5.",
            "Needs DLSS or RR and a supported driver; falls back if absent.",
        ],
    },
    SettingSpec {
        id: SettingId::HdrPaperWhite,
        label: "HDR Paper White",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Slider,
        options: &[
            "80 nits", "100 nits", "120 nits", "150 nits", "180 nits", "200 nits",
            "220 nits", "250 nits", "300 nits", "350 nits", "400 nits", "450 nits", "500 nits",
        ],
        default: 5,
        blurb: [
            "Controls midtone and non-peak brightness in HDR.",
            "200 nits is reference; adjust live to match room lighting.",
        ],
    },
    SettingSpec {
        id: SettingId::KbmEnabled,
        label: "Mouse & Keyboard",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: [
            "Enables PC mouse and keyboard input alongside controllers.",
            "Changes apply live without restarting the game.",
        ],
    },
    SettingSpec {
        id: SettingId::KeyboardDriving,
        label: "Keyboard Driving",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: [
            "Use W/S for gas and brake, Space for the handbrake.",
            "Changes apply live without restarting the game.",
        ],
    },
    SettingSpec {
        id: SettingId::HeatHaze,
        label: "Heat haze",
        home: Tab::Visuals,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Enables the heat distortion effect.", "Applies to heat shimmer around vehicles and scenery."],
    },
    SettingSpec {
        id: SettingId::DepthOfField,
        label: "Depth of field",
        home: Tab::Visuals,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Enables scene depth-of-field blur.", "May change focus effects in cutscenes and gameplay."],
    },
    SettingSpec {
        id: SettingId::Vignette,
        label: "Vignette",
        home: Tab::Visuals,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Enables screen-edge darkening.", "Turn it off to brighten the corners."],
    },
    SettingSpec {
        id: SettingId::Resolution,
        label: "Resolution",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Choice,
        options: &["Match monitor", "5120x2160", "3840x2160", "5120x1440", "3840x1600", "3440x1440", "2560x1600", "2560x1440", "2560x1080", "1920x1200", "1920x1080", "1664x936", "1280x720"],
        default: 0,
        blurb: ["Sets the title display size at startup.", "Match monitor uses the launcher display size."],
    },
    SettingSpec {
        id: SettingId::AdaptivePacing,
        label: "Smooth frame pacing",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Evens out CPU-limited frames.", "Paused with frame generation or explicit pacing."],
    },
    SettingSpec {
        id: SettingId::Vsync,
        label: "VSync",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: ["Synchronizes presentation to display refresh.", "Changes apply immediately."],
    },
    SettingSpec {
        id: SettingId::RtGiUltra,
        label: "RT GI Ultra",
        home: Tab::Visuals,
        quick: false,
        advanced: false,
        when: When::Start,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: ["Enables the higher ray-traced GI preset.", "Takes effect the next time you launch."],
    },
    SettingSpec {
        id: SettingId::ControlPreset,
        label: "Keyboard & Mouse Preset",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Stock", "Vodka", "Classic"],
        default: 0,
        blurb: ["Selects the keyboard and mouse layout.", "Changes apply immediately."],
    },
    SettingSpec {
        id: SettingId::FirstPerson,
        label: "First-person view",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 0,
        blurb: ["Switches the title camera. F7 also toggles it.", "Applies on foot and while driving."],
    },
    SettingSpec {
        id: SettingId::TouchpadMap,
        label: "DualSense map gestures",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Swipe to pan and pinch to zoom on the map.", "Touchpad clicks keep their normal controls."],
    },
    SettingSpec {
        id: SettingId::PadFirstPerson,
        label: "First-Person Shortcut",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Off", "L3 + R3", "Steam Right Grip"],
        default: value::PAD_FIRST_PERSON_STICKS,
        blurb: ["Switches between first and third person on a controller.", "Changes apply straight away."],
    },
    SettingSpec {
        id: SettingId::WindowMode,
        label: "Window Mode",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Borderless", "Fullscreen", "Windowed"],
        default: value::WINDOW_BORDERLESS,
        blurb: ["Chooses how the game window fills the screen.", "Changes apply immediately."],
    },
    SettingSpec {
        id: SettingId::HdrBrightness,
        label: "HDR Brightness",
        home: Tab::Display,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Slider,
        options: &[
            "0.50", "0.55", "0.60", "0.65", "0.70", "0.75", "0.80", "0.85", "0.90", "0.95", "1.00",
            "1.05", "1.10", "1.15", "1.20", "1.25", "1.30", "1.35", "1.40", "1.45", "1.50", "1.55",
            "1.60", "1.65", "1.70", "1.75", "1.80", "1.85", "1.90", "1.95", "2.00",
        ],
        default: value::HDR_BRIGHTNESS_NEUTRAL,
        blurb: [
            "Scales HDR brightness below the peak.",
            "Changes apply straight away.",
        ],
    },
    SettingSpec {
        id: SettingId::SharpenMode,
        label: "Sharpening Mode",
        home: Tab::Upscaling,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["NIS", "CAS", "RCAS (VODKA)"],
        default: value::SHARPEN_NIS,
        blurb: ["Chooses the DLSS filter. Set sharpening above zero", "to see its effect. Changes apply straight away."],
    },
    SettingSpec {
        id: SettingId::DsTriggers,
        label: "DualSense Adaptive Triggers",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Adds trigger resistance and effects on a DualSense.", "Changes apply immediately."],
    },
    SettingSpec {
        id: SettingId::DsHaptics,
        label: "DualSense Haptics",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Toggle,
        options: OFF_ON,
        default: 1,
        blurb: ["Plays game audio through the DualSense haptic motors.", "Changes apply immediately."],
    },
    SettingSpec {
        id: SettingId::FirstPersonFov,
        label: "First-person FOV (Experimental)",
        home: Tab::Controls,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Slider,
        options: &["Off", "60°", "61°", "62°", "63°", "64°", "65°", "66°", "67°", "68°", "69°", "70°", "71°", "72°", "73°", "74°", "75°", "76°", "77°", "78°", "79°", "80°", "81°", "82°", "83°", "84°", "85°", "86°", "87°", "88°", "89°", "90°", "91°", "92°", "93°", "94°", "95°", "96°", "97°", "98°", "99°", "100°", "101°", "102°", "103°", "104°", "105°", "106°", "107°", "108°", "109°", "110°", "111°", "112°", "113°", "114°", "115°", "116°", "117°", "118°", "119°", "120°"],
        default: 0,
        blurb: [
            "Experimental: base horizontal first-person view at 16:9.",
            "Off keeps the game's own view. Game build 1.0.2.1 only.",
        ],
    },
    SettingSpec {
        id: SettingId::Stabilise,
        label: "DLSS Stabiliser (Test)",
        home: Tab::Upscaling,
        quick: false,
        advanced: false,
        when: When::Now,
        control: Control::Choice,
        options: &["Off", "Notch", "Temporal", "On", "Strong"],
        default: 0,
        blurb: ["Calms shimmer on hair, chrome and glossy surfaces.", "Not used with Ray Reconstruction. Applies straight away."],
    },
];

/// Returns `Some(reason)` when a row does not apply to the currently active upscaler
/// (e.g. normal DLSS-only controls under DLSS RR, or `RrMode` when DLSS RR is off).
fn rr_active(settings: &Settings) -> bool {
    let upscaler = settings.known(SettingId::Upscaler);
    upscaler == Some(value::UPSCALER_DLSS_RR)
        || (upscaler == Some(value::UPSCALER_DLSS)
            && settings.known(SettingId::RayReconstruction) == Some(value::ON))
}

pub fn rr_controls(settings: &Settings, id: SettingId) -> bool {
    rr_active(settings) && match id {
        SettingId::DlssPreset => true,
        SettingId::UpscaleQuality => settings.known(SettingId::RrMode).is_some_and(|m| m != 0),
        _ => false,
    }
}

pub fn row_disabled_reason(settings: &Settings, id: SettingId) -> Option<&'static str> {
    let upscaler = settings.known(SettingId::Upscaler);
    match id {
        SettingId::RrMode if !rr_active(settings) => Some("Needs DLSS RR"),
        SettingId::DlssPreset if rr_controls(settings, id)
            || upscaler.is_some_and(|u| u != value::UPSCALER_DLSS) => Some("DLSS only"),
        SettingId::UpscaleQuality if rr_controls(settings, id) => Some("Using RR Mode"),
        SettingId::Stabilise if rr_active(settings) || upscaler.is_some_and(|u| u != value::UPSCALER_DLSS) => Some("DLSS only"),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Settings {
    values: [u8; SETTING_COUNT],
    unknown: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self::defaults()
    }
}

impl Settings {
    pub fn defaults() -> Self {
        Self {
            values: CATALOG.map(|s| s.default),
            unknown: 0,
        }
    }

    pub fn get(&self, id: SettingId) -> u8 {
        self.values[id.index()]
    }

    /// The value the host is known to hold, or `None` when it holds a choice this menu cannot show.
    pub fn known(&self, id: SettingId) -> Option<u8> {
        self.is_known(id).then(|| self.get(id))
    }

    pub fn is_known(&self, id: SettingId) -> bool {
        self.unknown & (1 << id.index()) == 0
    }

    /// Marks the host's value as a choice outside this menu's options, so it is shown and kept as is.
    pub fn with_unknown(mut self, id: SettingId) -> Self {
        self.values[id.index()] = 0;
        self.unknown |= 1 << id.index();
        self
    }

    pub fn is_on(&self, id: SettingId) -> bool {
        self.get(id) != value::OFF
    }

    pub fn set(&mut self, id: SettingId, v: u8) -> bool {
        let max = id.spec().options.len() as u8 - 1;
        let v = v.min(max);
        let changed = self.values[id.index()] != v || !self.is_known(id);
        self.values[id.index()] = v;
        self.unknown &= !(1 << id.index());
        changed
    }

    pub fn with(mut self, id: SettingId, v: u8) -> Self {
        self.set(id, v);
        self
    }

    pub fn label(&self, id: SettingId) -> &'static str {
        if !self.is_known(id) {
            return CUSTOM;
        }
        id.spec().options[self.get(id) as usize]
    }

    pub fn stepped(&self, id: SettingId, delta: i32, wrap: bool) -> u8 {
        let n = id.spec().options.len() as i32;
        if !self.is_known(id) {
            return if delta > 0 { 0 } else { (n - 1) as u8 };
        }
        let v = self.get(id) as i32 + delta;
        if wrap {
            v.rem_euclid(n) as u8
        } else {
            v.clamp(0, n - 1) as u8
        }
    }
}

/// A row of a tab: one of the catalog's, or one the host adds (its place in [`Extras`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowRef {
    Setting(SettingId),
    Extra(u8),
}

/// Where a row stands: a catalog setting, a host's row by its key, or one shown only in Advanced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    S(SettingId),
    X(&'static str),
    A(&'static str),
}

use Place::{A, S, X};

pub type Section = (&'static str, &'static [Place]);

/// The tabs with their headings, related options side by side. The launcher's
/// Settings page keeps the same order. A key the engine does not have is passed
/// over; a row of the host with no place here goes to the Expert tab.
pub const LAYOUT: &[(Tab, &[Section])] = &[
    (Tab::Upscaling, &[
        ("Upscaling", &[
            S(SettingId::Upscaler), S(SettingId::UpscaleQuality), S(SettingId::DlssPreset), A("scaling_mode"), A("taa"),
        ]),
        ("Ray Reconstruction", &[S(SettingId::RayReconstruction), S(SettingId::RrMode), A("rr_preset")]),
        ("Sharpness", &[
            S(SettingId::Sharpening), S(SettingId::SharpenMode), S(SettingId::Stabilise), X("texture_bias"),
        ]),
        ("Frame generation", &[
            S(SettingId::FrameGen), X("frame_generator"), S(SettingId::StreamlineFg), A("mfg_unlocker"), A("LARP_FG_HUDLESS"),
        ]),
        ("Input delay", &[S(SettingId::Reflex), S(SettingId::FrameWarp), S(SettingId::DlssNr)]),
    ]),
    (Tab::Visuals, &[
        ("Ray tracing", &[S(SettingId::RtQuality), S(SettingId::RtGiUltra)]),
        ("Distance and streets", &[
            X("LARP_LOD_SCALE_DEFAULT"), X("LARP_PLANT_DISTANCE"), A("LARP_PLANT_SIZE"), X("LARP_PLANT_MODELS"), A("LARP_PLANT_FADE"),
            X("LARP_GRASS_DISTANCE"), X("LARP_OBJECT_ALONE"), X("LARP_CSM_REACH"),
            X("crowd_density"), X("traffic_density"),
        ]),
        ("Textures and memory", &[
            S(SettingId::TextureDetail), X("LARP_MIP_FADE"), X("LARP_DRIVING_DETAIL"), X("vram_limit"), A("stream_budget"),
            A("card_budget"), A("nvapi_cvv"),
        ]),
        ("Effects", &[
            S(SettingId::MotionBlur), A("motion_blur_limit"), S(SettingId::DepthOfField), S(SettingId::Vignette),
            X("LARP_AIM_VIGNETTE"), S(SettingId::HeatHaze), X("LARP_LENS_FLARE"), X("LARP_CUTSCENE_BARS"),
        ]),
        ("Brightness", &[X("exposure"), X("gamma")]),
    ]),
    (Tab::Display, &[
        ("Window", &[S(SettingId::WindowMode), S(SettingId::Resolution), X("stretch"), A("console")]),
        ("Frame rate", &[S(SettingId::Refresh), S(SettingId::Vsync), S(SettingId::AdaptivePacing), A("sync_interval")]),
        ("HDR", &[
            S(SettingId::Hdr), S(SettingId::HdrPeak), S(SettingId::HdrPaperWhite), S(SettingId::HdrBrightness),
            X("hdr_tonemap"), A("hdr_exposure"), A("hdr_highlights"), A("hdr_shadows"), A("hdr_contrast"),
            A("hdr_saturation"), A("hdr_highlight_saturation"), A("hdr_blowout"), A("hdr_hue_correction"),
            A("hdr_grade_strength"), A("hdr_white_clip"), A("hdr_gamma_correction"), A("hdr_black_floor"),
            A("hdr_vignette"), A("hdr_dither"), A("hdr_hue_processor"), A("hdr_per_channel"),
            A("hdr_blowout_restoration"), A("hdr_saturation_correction"), A("hdr_grade_hue_correction"),
            A("hdr_renodx_upgrade"),
        ]),
        ("Game HUD", &[X("hud_scale"), X("hud_placement")]),
    ]),
    (Tab::Controls, &[
        ("Keyboard and mouse", &[
            S(SettingId::KbmEnabled), S(SettingId::ControlPreset), X("sensitivity"), X("LARP_ADS_SENS"), X("invert_y"),
            X("wheel_invert"), X("controls"), X("mixed_input"),
        ]),
        ("On foot", &[X("LARP_WALK_KEY"), X("LARP_WALK_SCALE"), X("LARP_LMB_MELEE")]),
        ("Driving and camera", &[
            S(SettingId::KeyboardDriving), X("vehicle_auto_center"), S(SettingId::FirstPerson), S(SettingId::FirstPersonFov),
        ]),
        ("Controller", &[
            S(SettingId::Prompts), S(SettingId::PadChord), S(SettingId::PadFirstPerson), S(SettingId::DsTriggers),
            S(SettingId::DsHaptics), S(SettingId::TouchpadMap),
        ]),
    ]),
    (Tab::Interface, &[
        ("Performance counter", &[
            S(SettingId::PerfHud), X("panel_corner"), X("panel_scale"), X("panel_opacity"), X("panel_color"),
            X("panel_small_detail"),
        ]),
        ("Menu and keys", &[
            X("LARP_MENU_KEY"), X("LARP_PANEL_KEY"), X("LARP_SHOT_KEY"),
            S(SettingId::MenuStyle), S(SettingId::ReduceMotion), S(SettingId::BootHint), X("advisor"), X("language"),
        ]),
    ]),
];

/// The same tabs for a host whose list is all its own ([`Extras::own`]): the native game.
/// What it does not name stands on the Expert tab.
pub const NATIVE: &[(Tab, &[Section])] = &[
    (Tab::Quick, &[
        ("", &[
            X("upscaler"), X("upscaler_mode"), X("frame_generation"), X("reflex"), X("frame_rate"), X("ray_tracing"),
            X("texture_detail"), X("draw_scale"), X("motion_blur"), S(SettingId::PerfHud),
        ]),
    ]),
    (Tab::Upscaling, &[
        ("Upscaling", &[X("upscaler"), X("upscaler_mode"), A("dlss_preset"), A("fsr4_int8"), A("scaling_mode"), A("taa")]),
        ("Ray Reconstruction", &[X("ray_reconstruction"), X("beer_rr"), A("rr_preset")]),
        ("Sharpness", &[X("upscaler_sharpening"), X("upscaler_sharpener"), X("mip_bias")]),
        ("Frame generation", &[X("frame_generation"), X("frame_generator")]),
        ("Input delay", &[X("reflex"), A("frame_warp"), A("frame_warp_reach")]),
    ]),
    (Tab::Visuals, &[
        ("Ray tracing", &[X("ray_tracing"), X("distant_rt_shadows")]),
        ("Distance and streets", &[X("draw_scale"), X("crowd_density"), X("traffic_density")]),
        ("Textures and memory", &[X("texture_detail"), A("nvapi_cvv")]),
        ("Effects", &[
            X("motion_blur"), A("motion_blur_limit"), A("motion_blur_scale"), X("depth_of_field"), X("vignette"), X("aim_vignette"),
            A("dark_edges"), A("darkening_strength"), A("screen_overlay"), X("heat_haze"), X("lens_flare"), X("cutscene_bars"),
        ]),
        ("Weather and water", &[X("weather"), X("rain_fix"), A("water_light")]),
        ("Brightness", &[X("exposure"), X("gamma"), A("shadow_lift")]),
        ("Light without ray tracing", &[
            A("light_estimate"), A("neutral_probe"), A("reflection_estimate"), A("fog_cap"), A("mirror_light"),
        ]),
    ]),
    (Tab::Display, &[
        ("Window", &[
            X("display_mode"), X("resolution"), X("aspect_ratio"), X("supersampling"), X("stretch"), X("pause_bars"),
            A("adapter"), A("dark_title"), A("keep_awake"),
        ]),
        ("Frame rate", &[X("frame_rate"), X("pace"), A("sync_interval"), A("pause_idle")]),
        ("HDR", &[
            X("hdr"), X("hdr_peak_brightness"), X("hdr_paper_white"), X("hdr_brightness"), X("hdr_brightness_multiplier"),
            A("hdr_black_level"), A("hdr_peak_nits"),
        ]),
        ("Game HUD", &[X("hud_scale"), X("hud_placement")]),
    ]),
    (Tab::Controls, &[
        ("Keyboard and mouse", &[
            X("keys_aim"), X("keys_stick"), X("keys_invert"), X("keys_wheel"), X("keys_actions"), A("keys_layout"),
        ]),
        ("On foot", &[X("keys_sprint")]),
        ("Driving and camera", &[X("keys_driving"), X("keys_center"), X("first_person"), X("first_person_fov")]),
        ("Controller", &[X("keys_prompts"), X("pad_triggers"), X("pad_light"), X("pad_other_light"), X("pad_speaker")]),
        ("Keys on foot", &[
            X("bind_MoveUp"), X("bind_MoveDown"), X("bind_MoveLeft"), X("bind_MoveRight"), X("bind_Walk"),
            X("bind_Sprint"), X("bind_A"), X("bind_X"), X("bind_Y"), X("bind_B"),
            X("bind_RB"), X("bind_LS"), X("bind_RS"), X("bind_LB"), X("bind_RT"),
            X("bind_LT"), X("bind_Focus"), X("bind_SwitchShoulder"), X("bind_QuickThrow"), X("bind_Dive"),
        ]),
        ("Keys for driving and flying", &[
            X("bind_Handbrake"), X("bind_Horn"), X("bind_Headlights"), X("bind_VehicleAim"), X("bind_AircraftYawLeft"),
            X("bind_AircraftYawRight"), X("bind_AircraftPitchForward"), X("bind_AircraftPitchBack"), X("bind_AircraftGear"),
        ]),
        ("Keys for phone, map and menus", &[
            X("bind_Menu"), X("bind_View"), X("bind_DpadUp"), X("bind_DpadDown"), X("bind_DpadLeft"),
            X("bind_DpadRight"),
        ]),
        ("Keys as the right stick", &[
            X("bind_RightStickMouse"), X("bind_LookUp"), X("bind_LookDown"), X("bind_LookLeft"), X("bind_LookRight"),
        ]),
        ("All keys", &[X("keys_reset")]),
    ]),
    (Tab::Interface, &[
        ("Performance counter", &[S(SettingId::PerfHud), X("perf_alerts")]),
        ("Menu", &[S(SettingId::ReduceMotion), S(SettingId::BootHint)]),
        ("Start and screenshots", &[X("skip_intro"), X("skip_start"), X("screenshot_folder")]),
    ]),
];

/// Whether a tab names the key; a row no tab names stands on Expert, under its group. `own`: in the list of a host with rows of its own only.
pub fn placed(key: &str, own: bool) -> bool {
    if own { NATIVE } else { LAYOUT }.iter().flat_map(|(_, sections)| *sections).flat_map(|(_, places)| *places).any(|p| matches!(p, X(k) | A(k) if *k == key))
}

pub const MAX_ROWS: usize = SETTING_COUNT + MAX_EXTRAS;
/// Headings on one tab at most.
const MAX_HEADS: usize = 24;
pub const ROW_H: f32 = 58.0;
pub const HEAD_H: f32 = 38.0;

/// The rows of a tab from top to bottom, with the headings above some of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    refs: [RowRef; MAX_ROWS],
    /// 1 and up: the heading above the row; 0: none.
    heads: [u8; MAX_ROWS],
    len: usize,
    ids: [SettingId; SETTING_COUNT],
    id_len: usize,
    titles: [&'static str; MAX_HEADS],
    title_len: usize,
}

impl Rows {
    const EMPTY: Self = Self {
        refs: [RowRef::Extra(u8::MAX); MAX_ROWS],
        heads: [0; MAX_ROWS],
        len: 0,
        ids: [SettingId::Upscaler; SETTING_COUNT],
        id_len: 0,
        titles: [""; MAX_HEADS],
        title_len: 0,
    };

    /// The catalog's rows alone.
    pub fn for_tab(tab: Tab, advanced: bool) -> Self {
        static NONE: std::sync::LazyLock<Extras> = std::sync::LazyLock::new(Extras::default);
        Self::build(tab, advanced, &NONE)
    }

    pub fn build(tab: Tab, advanced: bool, extras: &Extras) -> Self {
        let mut rows = Self::EMPTY;
        match tab {
            Tab::Quick if !extras.own => {
                for s in CATALOG.iter().filter(|s| s.quick && s.id.listed()) {
                    rows.push(RowRef::Setting(s.id), "");
                }
            }
            Tab::Achievements => {}
            Tab::Expert => {
                // Each heading once, its rows below it.
                let loose = |r: &crate::extra::ExtraRow| !placed(r.key, extras.own);
                for (i, first) in extras.rows().iter().enumerate().filter(|(_, r)| loose(r)) {
                    if extras.rows()[..i].iter().any(|r| loose(r) && r.group == first.group) {
                        continue;
                    }
                    for (j, r) in extras.rows().iter().enumerate().skip(i) {
                        if loose(r) && r.group == first.group {
                            rows.push(RowRef::Extra(j as u8), r.group);
                        }
                    }
                }
            }
            _ => {
                let sections = if extras.own { NATIVE } else { LAYOUT }.iter().find(|(t, _)| *t == tab).map_or(&[][..], |(_, s)| *s);
                for (title, places) in sections {
                    for place in *places {
                        let row = match *place {
                            S(id) => ((advanced || !id.spec().advanced) && id.listed()).then_some(RowRef::Setting(id)),
                            X(key) => extras.find(key).map(RowRef::Extra),
                            A(key) => extras.find(key).filter(|_| advanced).map(RowRef::Extra),
                        };
                        if let Some(row) = row {
                            rows.push(row, title);
                        }
                    }
                }
            }
        }
        rows
    }

    fn push(&mut self, row: RowRef, title: &'static str) {
        if self.len == MAX_ROWS {
            return;
        }
        if !title.is_empty() && self.titles[..self.title_len].last() != Some(&title) && self.title_len < MAX_HEADS {
            self.titles[self.title_len] = title;
            self.title_len += 1;
            self.heads[self.len] = self.title_len as u8;
        }
        if let RowRef::Setting(id) = row {
            self.ids[self.id_len] = id;
            self.id_len += 1;
        }
        self.refs[self.len] = row;
        self.len += 1;
    }

    /// Every row, top to bottom.
    pub fn refs(&self) -> &[RowRef] {
        &self.refs[..self.len]
    }

    /// The catalog's rows among them.
    pub fn as_slice(&self) -> &[SettingId] {
        &self.ids[..self.id_len]
    }

    pub fn position(&self, row: RowRef) -> Option<usize> {
        self.refs().iter().position(|&r| r == row)
    }

    /// The heading above row `i`.
    pub fn head(&self, i: usize) -> Option<&'static str> {
        self.heads.get(i).filter(|&&h| h > 0).map(|&h| self.titles[usize::from(h) - 1])
    }

    /// How far below the list's top row `i` begins (the end of the list for `len`).
    pub fn top(&self, i: usize) -> f32 {
        let i = i.min(self.len);
        let heads = self.heads[..(i + 1).min(self.len)].iter().filter(|&&h| h > 0).count();
        i as f32 * ROW_H + heads as f32 * HEAD_H
    }

    pub fn height(&self) -> f32 {
        self.top(self.len)
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_indexed_by_id() {
        for (i, s) in CATALOG.iter().enumerate() {
            assert_eq!(s.id.index(), i);
            assert_eq!(SettingId::ALL[i], s.id);
            assert!((s.default as usize) < s.options.len());
            if s.control == Control::Toggle {
                assert_eq!(s.options, OFF_ON);
            }
        }
    }

    #[test]
    fn every_tab_has_rows_and_quick_holds_ten() {
        for tab in Tab::ALL {
            if matches!(tab, Tab::Achievements | Tab::Expert) {
                continue;
            }
            for advanced in [false, true] {
                let rows = Rows::for_tab(tab, advanced);
                assert!(!rows.is_empty(), "{tab:?} {advanced}");
                assert!(rows.len() <= MAX_ROWS, "{tab:?} {advanced}");
            }
        }
        assert_eq!(Rows::for_tab(Tab::Quick, false).len(), 10);
    }

    #[test]
    fn the_quick_tab_holds_only_rows_that_apply_without_a_restart() {
        for advanced in [false, true] {
            for &id in Rows::for_tab(Tab::Quick, advanced).as_slice() {
                assert_ne!(id.spec().when, When::Start, "{id:?}");
            }
        }
        let quick = Rows::for_tab(Tab::Quick, false);
        assert_eq!(
            quick.as_slice(),
            &[
                SettingId::Upscaler,
                SettingId::UpscaleQuality,
                SettingId::FrameGen,
                SettingId::Reflex,
                SettingId::Refresh,
                SettingId::HdrPeak,
                SettingId::Sharpening,
                SettingId::TextureDetail,
                SettingId::MotionBlur,
                SettingId::PerfHud,
            ]
        );
        assert!(Rows::for_tab(Tab::Upscaling, false).as_slice().contains(&SettingId::StreamlineFg));
        assert!(Rows::for_tab(Tab::Visuals, false).as_slice().contains(&SettingId::RtQuality));
        assert!(Rows::for_tab(Tab::Upscaling, true).as_slice().contains(&SettingId::RrMode));
        assert!(!Rows::for_tab(Tab::Upscaling, false).as_slice().contains(&SettingId::RrMode));
    }

    #[test]
    fn the_new_live_rows_carry_their_choices_and_timing() {
        assert_eq!(SettingId::TextureDetail.spec().options, &["Full", "1 level down", "2 levels down"]);
        assert_eq!(SettingId::TextureDetail.spec().when, When::Now);
        assert_eq!(SettingId::MotionBlur.spec().when, When::Reset);
        assert_eq!(SettingId::MotionBlur.spec().control, Control::Choice);
        assert_eq!(SettingId::RrMode.spec().options.len(), 6);
        assert_eq!(SettingId::RrMode.spec().home, Tab::Upscaling);
        assert_eq!(SettingId::Refresh.spec().when, When::Now);
        assert_eq!(SettingId::Reflex.spec().when, When::Now);
        assert_eq!(SettingId::UpscaleQuality.spec().when, When::Reset);
    }

    #[test]
    fn simple_mode_hides_only_advanced_rows() {
        let simple = Rows::for_tab(Tab::Upscaling, false);
        let advanced = Rows::for_tab(Tab::Upscaling, true);
        assert!(!simple.as_slice().contains(&SettingId::DlssPreset));
        assert!(advanced.as_slice().contains(&SettingId::DlssPreset));
        assert!(simple.as_slice().contains(&SettingId::StreamlineFg));
    }

    #[test]
    fn set_clamps_and_steps_wrap_or_stop() {
        let mut s = Settings::defaults();
        assert!(s.set(SettingId::FrameGen, 9));
        assert_eq!(s.get(SettingId::FrameGen), value::FG_6X);
        assert_eq!(s.stepped(SettingId::FrameGen, 1, true), value::FG_OFF);
        assert_eq!(s.stepped(SettingId::FrameGen, 1, false), value::FG_6X);
        assert!(!s.set(SettingId::FrameGen, value::FG_6X));
    }

    #[test]
    fn frame_generation_steps_live_from_2x_to_4x_and_up_to_6x() {
        let mut s = Settings::defaults().with(SettingId::FrameGen, value::FG_2X);
        assert_eq!(s.label(SettingId::FrameGen), "2×");
        let to = s.stepped(SettingId::FrameGen, 2, false);
        assert_eq!(to, value::FG_4X);
        assert!(s.set(SettingId::FrameGen, to));
        assert_eq!(s.label(SettingId::FrameGen), "4×");
        assert_eq!(s.stepped(SettingId::FrameGen, 9, false), value::FG_6X);
        assert_eq!(SettingId::FrameGen.spec().options, &["Off", "2×", "3×", "4×", "5×", "6×"]);
    }

    #[test]
    fn an_unknown_host_value_reads_custom_and_any_edit_replaces_it() {
        let s = Settings::defaults().with_unknown(SettingId::Refresh);
        assert_eq!(s.label(SettingId::Refresh), CUSTOM);
        assert_eq!(s.known(SettingId::Refresh), None);
        assert_eq!(s.stepped(SettingId::Refresh, 1, false), 0);
        assert_eq!(s.stepped(SettingId::Refresh, -1, false), value::FPS_240);
        let mut edited = s;
        assert!(edited.set(SettingId::Refresh, s.get(SettingId::Refresh)));
        assert_eq!(edited.known(SettingId::Refresh), Some(value::FPS_UNLIMITED));
        assert_eq!(edited.label(SettingId::Refresh), "Unlimited");
        assert_ne!(s, edited);
    }

    #[test]
    fn defaults_match_what_the_game_runs_with_nothing_saved() {
        let s = Settings::defaults();
        assert_eq!(s.label(SettingId::FrameGen), "Off");
        assert_eq!(s.label(SettingId::UpscaleQuality), "Performance");
        assert_eq!(s.label(SettingId::MenuStyle), "Quick Panel");
        assert_eq!(SettingId::Upscaler.spec().options[3], "Off");
        assert_eq!(s.get(SettingId::PadChord), value::ON, "Start and Select open the quick panel");
        assert_eq!(s.label(SettingId::PadFirstPerson), "L3 + R3");
        assert_eq!(s.label(SettingId::WindowMode), "Borderless");
        assert_eq!(s.label(SettingId::FirstPersonFov), "Off");
        assert_eq!(SettingId::FirstPersonFov.spec().options[61], "120\u{b0}");
        assert_eq!(s.label(SettingId::HdrBrightness), "1.00");
        assert_eq!(s.label(SettingId::SharpenMode), "NIS");
        assert_eq!(s.label(SettingId::Stabilise), "Off");
        assert_eq!((s.get(SettingId::DsTriggers), s.get(SettingId::DsHaptics)), (value::ON, value::ON));
    }

    #[test]
    fn pc_port_rows_are_honest_about_when_they_apply() {
        for (id, when) in [
            (SettingId::WindowMode, When::Now),
            (SettingId::HdrBrightness, When::Now),
            (SettingId::SharpenMode, When::Now),
            (SettingId::PadFirstPerson, When::Now),
            (SettingId::DsTriggers, When::Now),
            (SettingId::DsHaptics, When::Now),
        ] {
            assert_eq!(id.spec().when, when, "{id:?}");
        }
        let brightness = SettingId::HdrBrightness.spec();
        assert_eq!(brightness.control, Control::Slider);
        assert_eq!((brightness.options.len(), brightness.options[0], brightness.options[30]), (31, "0.50", "2.00"));
    }

    #[test]
    fn the_controller_chord_is_a_live_controls_toggle() {
        let spec = SettingId::PadChord.spec();
        assert_eq!(spec.label, "Controller Menu Chord");
        assert_eq!((spec.home, spec.when, spec.control), (Tab::Controls, When::Now, Control::Toggle));
        assert!(Rows::for_tab(Tab::Controls, false).as_slice().contains(&SettingId::PadChord));
        assert!(!Rows::for_tab(Tab::Quick, true).as_slice().contains(&SettingId::PadChord));
        assert!(spec.blurb[0].contains("menu key") && spec.blurb[1].contains("Start+Select"));
    }

    #[test]
    fn badges_never_promise_instant_apply_for_reset_or_start() {
        assert_eq!(When::Now.badge(), "Live");
        assert_eq!(When::Reset.badge(), "Resets frame");
        assert_eq!(When::Start.badge(), "Restart needed");
        assert_eq!(SettingId::StreamlineFg.spec().when, When::Start);
        assert_eq!(SettingId::RtQuality.spec().when, When::Start);
        assert_eq!(SettingId::FrameWarp.spec().when, When::Start);
        assert_eq!(SettingId::DlssNr.spec().when, When::Start);
        assert!(Rows::for_tab(Tab::Upscaling, true).as_slice().contains(&SettingId::FrameWarp));
        assert!(!Rows::for_tab(Tab::Upscaling, false).as_slice().contains(&SettingId::FrameWarp));
    }

    #[test]
    fn dlss5_neural_rendering_is_listed_on_no_tab_in_either_view() {
        assert_eq!(UNLISTED, [SettingId::DlssNr]);
        for tab in Tab::ALL {
            for advanced in [false, true] {
                assert!(!Rows::for_tab(tab, advanced).as_slice().contains(&SettingId::DlssNr), "{tab:?} {advanced}");
            }
        }
        assert!(SettingId::ALL.into_iter().filter(|&id| !id.listed()).eq([SettingId::DlssNr]));
    }

    #[test]
    fn every_setting_stands_once_on_its_home_tab_and_every_heading_once() {
        let mut seen = Vec::new();
        for (tab, sections) in LAYOUT {
            for (title, places) in *sections {
                assert!(!title.is_empty() && !places.is_empty(), "{tab:?}");
                for place in *places {
                    assert!(!seen.contains(place), "{place:?} stands twice");
                    if let S(id) = place {
                        assert_eq!(id.spec().home, *tab, "{id:?}");
                    }
                    seen.push(*place);
                }
            }
        }
        for id in SettingId::ALL {
            assert!(seen.contains(&S(id)), "{id:?} has no place");
        }
    }

    #[test]
    fn host_rows_stand_beside_related_settings_and_the_rest_goes_to_expert() {
        use crate::extra::sample;
        let extras = Extras::new([
            sample("tree_quality", &["low", "high"], 0, Control::Choice),
            sample("exposure", &["0", "1"], 0, Control::Choice),
            sample("taa", &["0", "1"], 0, Control::Choice),
            sample("LARP_PLANT_MODELS", &["1", "2"], 0, Control::Choice),
        ]);
        let graphics = Rows::build(Tab::Visuals, false, &extras);
        let plants = graphics.position(RowRef::Extra(3)).expect("plants");
        assert_eq!(graphics.head(plants), Some("Distance and streets"));
        assert!(graphics.position(RowRef::Extra(1)).is_some());
        let at = |advanced| Rows::build(Tab::Upscaling, advanced, &extras).position(RowRef::Extra(2));
        assert!(at(false).is_none() && at(true).is_some(), "advanced rows wait for Advanced");
        let expert = Rows::build(Tab::Expert, false, &extras);
        assert_eq!(expert.refs(), &[RowRef::Extra(0)]);
        assert_eq!(expert.head(0), Some("Other"));
    }

    #[test]
    fn a_host_with_its_own_list_shows_no_setting_it_does_not_have() {
        use crate::extra::sample;
        let extras = Extras::whole([
            sample("upscaler", &["a", "b"], 0, Control::Choice),
            sample("keys_aim", &["a", "b"], 0, Control::Choice),
            sample("tree_quality", &["a", "b"], 0, Control::Choice),
        ]);
        let mine = [SettingId::PerfHud, SettingId::ReduceMotion, SettingId::BootHint];
        for tab in Tab::ALL {
            let rows = Rows::build(tab, true, &extras);
            assert!(rows.as_slice().iter().all(|id| mine.contains(id)), "{tab:?}");
        }
        assert_eq!(Rows::build(Tab::Quick, false, &extras).len(), 2);
        assert_eq!(Rows::build(Tab::Expert, false, &extras).refs(), &[RowRef::Extra(2)]);
        for (tab, sections) in NATIVE.iter().skip(1) {
            let mut seen = Vec::new();
            for place in sections.iter().flat_map(|(_, places)| *places) {
                assert!(!seen.contains(place), "{tab:?}: {place:?} stands twice");
                seen.push(*place);
            }
        }
    }

    #[test]
    fn rows_begin_below_their_headings() {
        let rows = Rows::for_tab(Tab::Interface, false);
        assert_eq!(rows.head(0), Some("Performance counter"));
        assert_eq!(rows.head(1), Some("Menu and keys"));
        assert_eq!(rows.top(0), HEAD_H);
        assert_eq!(rows.top(1), ROW_H + 2.0 * HEAD_H);
        assert_eq!(rows.height(), rows.len() as f32 * ROW_H + 2.0 * HEAD_H);
        assert_eq!(Rows::for_tab(Tab::Quick, false).top(3), 3.0 * ROW_H);
    }
}
