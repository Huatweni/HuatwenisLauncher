//! The changelog page: what changed in each version of Huatweni's Launcher, newest first.
use super::paint::{AMBER, CYAN, GRAD, LINE, PANEL, PINK, SUB, WHITE, label};
use super::*;

pub(crate) const CHANGELOG: u32 = 1070;

/// (version, date, changes), newest first. The first entry is this build's version.
pub(crate) const CHANGES: &[(&str, &str, &[&str])] = &[
    (
        "2.2.2-rc.1",
        "26 Dec 2026",
        &[
            "New and experimental: the native PC renderer by Tequila can be installed from the launcher, under Settings, Expert. It is off by default and needs an NVIDIA RTX card.",
            "The native PC renderer has our menu, overlay, settings window and theme, and uses the same saves, mods and keys.",
            "Its first start is shorter: it prepares what the game really draws first. The rest is finished in the background after you close the game.",
            "The volume slider for the game no longer jumps back when it is dragged past the end.",
            "Restoring saves is safer: if it is interrupted, the next start puts the earlier saves back.",
            "Downloads that were interrupted go on where they stopped.",
            "Match Monitor finds the right resolution on screens that are a few pixels off 16:9.",
        ],
    ),
    (
        "2.2.1",
        "26 Dec 2026",
        &[
            "Short pauses of about a tenth of a second while playing are gone on PCs where a virus scanner checks new files.",
            "When video memory runs short, nearby textures such as car paint stay sharp for longer and come back sooner. Trees and grass no longer fall back to their short distances.",
            "Small plants are drawn lighter in the distance, which brings a few more fps in places with many plants. A new option, Small plants in 3D, sets how far.",
            "Roads lit by headlights at night no longer break up into small dark blocks.",
            "Shadows of street lamps and headlights under cars are smooth with an upscaler instead of dotted.",
            "New option for TrueKeys, Weapons on their own key: E takes money and other things and never swaps your gun.",
            "Frame rate limits of 80 and 100 fps, and a choice of the camera data for DLSS frame generation.",
        ],
    ),
    (
        "2.2.1-rc.2",
        "25 Dec 2026",
        &[
            "Grass, small plants and leaves on the ground appear from farther away. Grass distance sets how far.",
            "Fountains and other single objects appear from farther away. A new option, Small objects, sets how far.",
            "At sunrise and sunset, areas in the shade stay dark in the distance instead of turning dark when you come close. A new option, Sun shadow distance, sets how far.",
            "Trees change their models less often while the space for textures is short.",
            "DLSS frame generation together with Reflex no longer leaves strong ghosting.",
            "If you use Low End, choose it once more in the launcher to keep the shorter, lighter distances.",
        ],
    ),
    (
        "2.2.1-rc.1",
        "25 Dec 2026",
        &[
            "Trees, palms and bushes stay 3D models three times as far away, so you no longer see flat pictures turn into trees while you come closer. A new option, Trees in 3D, sets how far.",
            "Finer tree models reach farther too, and change softly.",
            "F10 is now a window with tabs that you use with your mouse. It holds every option of the engine, and the launcher's Settings follow the same order.",
            "Keys chosen in the launcher now change in the game as well: menu, counter and screenshot key, walking, camera, horn and lock-on. You can pick a key by pressing it.",
            "Mouse speed, aiming speed and inverted mouse from the launcher now work in the game.",
            "Saves are kept in your Windows user folder (AppData, Roaming), so they stay when the launcher's folder goes. Your saves are copied there once. The old ones stay where they are.",
            "New switches: dark edges while aiming, lens flare and black bars in cutscenes.",
            "FSR and MVFG frame generation start again when Streamline is chosen in the settings. Before, no pictures were generated.",
            "The edge of the sun's shadow behind moving cars is steadier.",
            "Three more known crashes of the game are caught, one of them in the parachute mission.",
            "A save no longer fails while a virus scanner looks at its files.",
            "Setup has a step for your saves and shows where other ports keep theirs.",
            "Discord says Benchmarking.. while a VIrage benchmark runs.",
        ],
    ),
    (
        "2.2.0",
        "25 Dec 2026",
        &[
            "Trees and larger plants change softly from their distant picture to the 3D model, and small plants no longer appear only when you are close. This works as far as video memory allows.",
            "Fine textures arrive earlier and keep their detail for longer while driving, as far as memory allows.",
            "Sun shadows stay visible at mid distance. On NVIDIA cards a faster program draws them, with the same picture.",
            "DLSS frame generation on RTX 20 and 30 cards spaces its pictures evenly, which reduces the flicker between sharp and blocky while moving.",
            "Street lamps in the distance light the ground and the mist again in the standard engines.",
            "Ray Reconstruction stays active through brief delays to reduce flicker.",
            "Very crowded views no longer write past the game's list of visible objects, which could crash it.",
            "Music plays with the opening titles and while loading. The song is Inner Light by Elderbrook and Bob Moses. Your own MP3 files in the sfx folder stay as they are.",
            "Sound has two new choices: Bootup sound (Music, SFX or Off) and Loading screen music (on or off).",
            "Graphics groups the upscaler, frame generator and multiplier together, and Settings includes the F10 options.",
            "The second round of shaders shows its progress. The hint to press Enter from the test builds is gone.",
            "Coming from 2.1.8, the first start prepares shaders again. Coming from 2.1.9-rc.4 or rc.5, it does not.",
        ],
    ),
    (
        "2.1.9-rc.5",
        "25 Dec 2026",
        &[
            "The startup sound and the loading song now come with the download and play by themselves. The song is Inner Light by Elderbrook and Bob Moses.",
            "Your own MP3 files in the sfx folder stay as they are.",
            "Both engines are unchanged. Updating from 2.1.9-rc.4 requires no shader rebuild.",
        ],
    ),
    (
        "2.1.9-rc.4",
        "25 Dec 2026",
        &[
            "Trees and larger plants change softly from their distant picture to the 3D model, over 25 metres instead of 5.",
            "Street lamps in the distance light the ground and the mist again in the standard engines. Before, their light went out as you moved away.",
            "Very crowded views no longer write past the game's list of visible objects, which could crash it.",
            "On NVIDIA cards the sun shadows are drawn by a faster program with the same picture. It saves about half a millisecond per frame on an RTX 3080 at 1440p.",
            "Large ray-traced reflection passes run in parts instead of being cut off at high render resolutions.",
            "The launcher's own frame generation waits until the picture it uses is finished.",
            "Table copies are told apart by what they show, and memory requests wait for Windows to make room.",
            "The first start after this update prepares shaders again.",
            "VODKA has been discontinued. The credits now open with a thank you to everyone who worked on it.",
        ],
    ),
    (
        "2.1.9-rc.3",
        "24 Dec 2026",
        &[
            "Graphics groups the upscaler, frame generator and multiplier together. Settings now includes the F10 graphics, HDR and overlay options.",
            "Sound lets you choose separate MP3s for startup and loading. Setup and updates preserve your music.",
            "On RTX 20 and 30 cards the generated pictures of DLSS frame generation are spaced evenly, which stops the flicker between sharp and blocky while moving.",
            "Bushes, small palms and other small plants show their distant picture from afar instead of missing until you are close.",
            "Ray Reconstruction keeps the surface data of the current frame when the game releases it early, so the picture should no longer break up for a moment while moving.",
            "On RTX 20 and 30 cards DLSS frame generation comes first when Frame Warp is also on. Before, FSR generated the frames.",
            "Older half-resolution menu settings now use the default size to prevent cropped menus and loading screens.",
        ],
    ),
    (
        "2.1.9-rc.2",
        "24 Dec 2026",
        &[
            "Fine textures, trees and plants keep their detail for longer while driving, as far as memory allows.",
            "The second round of shaders after you press Start shows its progress. It can take many minutes the first time.",
            "After shaders compile, click the game window and press Enter or use Start or A on a controller. A new hint shows when input is ready.",
            "Startup sound and loading music are included at 15% volume. Your own MP3 files in sfx still take priority.",
        ],
    ),
    (
        "2.1.9-rc.1",
        "24 Dec 2026",
        &[
            "All four sun shadow maps stay at full size to keep shadows visible at mid distance.",
            "Ray Reconstruction stays active through brief delays to reduce flicker.",
            "Detail while driving requests finer textures earlier. Fade in detail blends in new textures once.",
            "F9 shows render size, output size and upscaler.",
        ],
    ),
    (
        "2.1.8",
        "23 Dec 2026",
        &[
            "Restored the startup sound when no custom file is present.",
            "Both engines are unchanged. Updating from 2.1.7 requires no shader rebuild.",
        ],
    ),
    (
        "2.1.7",
        "23 Dec 2026",
        &[
            "Hitting and picking up have separate keys. With empty hands R only picks up, and left click or K hits. Switch: Separate hit and pick up. Reload, Grab person and Pick up can each be moved to another key.",
            "Distant buildings should keep their lit windows at night.",
            "Power lines and thin cables should stay whole with DLSS and FSR.",
            "Some ray-traced lighting read a number as a yes/no mask. That is fixed.",
            "DLSS models L and M judge brightness themselves, and the light meter can no longer be replaced while it is being read. This should mean fewer flashes and brightness jumps.",
            "Texture loading follows the order the game asked for, so textures should arrive earlier while driving.",
            "Without frame generation, a frame rate cap waits once per frame instead of twice, for steadier frame times.",
            "On NVIDIA cards each new pipeline is first used by one thread at a time, to avoid a known driver crash.",
            "If the graphics driver loses the card, the game closes with a clear report instead of freezing.",
            "Geometry is only drawn once its data has arrived, and copies wait for the shaders that wrote the data.",
            "Starting is more reliable when Windows has little low memory free.",
            "The first start after this update builds the shaders once more.",
        ],
    ),
    (
        "2.1.6",
        "23 Dec 2026",
        &[
            "Added a sound for the full title animation.",
        ],
    ),
    (
        "2.1.5",
        "23 Dec 2026",
        &[
            "Standard engines should fix issues with distant trees, window lighting, grainy reflections, glass reflections and dotted ray-traced shadows.",
            "Quick changes between upscaling modes now share a single history reset on standard engines.",
            "Standard engines can fall back to FSR frame generation if DLSS frame generation cannot start.",
            "Frame generation is off with the experimental Beer engine because it could crash the graphics driver there.",
            "LARP_FIRST_SPEED, LARP_FG_FALLBACK and LARP_SHARPEN_COMPUTE_SYNC default to 1. Experimental LARP_FG_KEEP_HISTORY defaults to 0.",
            "Average frame rates for 3080 were similar to 2.1.3.",
            "Fixed a rare crash when the game read memory while it was being moved.",
            "Standard engines finish mesh pipelines on worker threads and request a video memory reservation on smaller cards.",
            "Standard engines reset native DLSS frame generation after a hitch and clear texture recovery delays when memory pressure drops.",
            "DLSS Stabiliser is available in F10 on standard engines without Ray Reconstruction. It starts off.",
        ],
    ),
    (
        "2.1.4-rc.1",
        "22 Dec 2026",
        &[
            "Experimental release candidate. Keep a backup of your settings before testing.",
            "All engines adjust motion vectors when render size changes, reset DLSS history after gaps over one second and reuse Streamline frame tokens.",
            "Standard engines reset native DLSS frame generation after a hitch and clear texture recovery delays after VRAM pressure subsides.",
            "Standard engines add DLSS Stabiliser in F10. It starts off and is unavailable with Ray Reconstruction.",
            "Turn on Test builds to receive release candidates. Stable updates remain available.",
        ],
    ),
    (
        "2.1.3",
        "22 Dec 2026",
        &[
            "2.1.0 Hotfix 3.",
            "Huatweni's Menu now ships with the launcher and is on by default. Open it with F4, or RB and D-pad left.",
            "MODS: Huatweni's Menu has its own switch. It and the VISE menu share F4, so turning one on turns the other off.",
            "Updates keep the menu off if you turned it off.",
        ],
    ),
    (
        "2.1.2",
        "22 Dec 2026",
        &[
            "2.1.0 Hotfix 2.",
            "Changing several graphics options quickly now applies them one reset at a time, to prevent a lasting frame rate drop. Upscaler changes still apply at the next start.",
            "Full video memory: texture space that can be reused is now counted, so kept textures are not thrown out again and again.",
            "DLSS frame generation is reset once when a slow stretch starts, not again on every frame over 100 ms.",
            "After a video memory paging timeout, texture loading in the background resumes once it has drained and memory has been measured again.",
            "MODS: a VISE copied in by hand no longer blocks the other mod menu, and installing VISE says when its own menu is off.",
            "The update question is now a panel inside the launcher, over a blurred page, and waits until you press START.",
            "Shader screen: clicks and keys no longer reach the game through TrueKeys, and the mouse is taken back after an overlay drops it.",
            "Smooth frame pacing, adapted from VODKA 0.9.0, is on by default: switch it under Display or in F10. It steps aside for frame generation, Reflex limits and VSync holds.",
            "Reading game archives retries a few times when Windows is short on memory.",
            "DLSS Auto, standard engines only: RTX 40 and 50 use model M for Performance and L for Ultra Performance, everything else K.",
            "SYSTEM: what your PC has is shown smaller and dimmer next to each hardware target.",
        ],
    ),
    (
        "2.1.1",
        "22 Dec 2026",
        &[
            "A hotfix for 2.1.0.",
            "A left click no longer starts the game while shaders are still compiling.",
            "Controls: the page arrows no longer sit on top of Controller & options, and the sensitivity − and + buttons show their signs.",
            "SYSTEM: each hardware target shows what your PC has.",
            "TEST versions are only listed when Test builds is on.",
            "MODS: the VISE mod menu is now optional and off on new installs. If you already have it, your choice is kept.",
        ],
    ),
    (
        "2.1.0",
        "22 Dec 2026",
        &[
            "The main tabs moved to the left side, with the sub tabs along the top.",
            "The save manager has its own main tab: SAVES.",
            "Everything is set in Montserrat, and the new logo replaces the old mark and icon.",
            "PLAY and its menu button are one matching pair with a clear split.",
            "Buttons are drawn as one clean shape, without the stray line at a corner.",
            "Opening titles: no glowing line behind the name, a glare that runs over the letters only, and START glows when you point at it.",
            "The F10 menu and the fps HUD use the launcher's font, logo and your chosen theme.",
            "The mod menu loads again next to VISE and follows your theme.",
            "SETTINGS: Beer RR (crisp reflections), an experimental switch for NVIDIA RTX cards. It shows up when its engine is installed.",
            "Shader compiling screen: two cats walk to 100% and touch noses. The full bar stays for 2 seconds, and a click no longer skips it.",
        ],
    ),
    (
        "2.0.0",
        "22 Dec 2026",
        &[
            "A new launcher: HOME, SETTINGS, MODS and SYSTEM tabs along the top, with sub tabs under them, slanted textured buttons, new switches, sliders and smooth animations.",
            "HOME: quality presets (Low End PC, Xbox Series S, Xbox Series X, PS5 Pro), a recommendation for your PC, and your own named presets with save, delete, import and export.",
            "PLAY has a menu: preload shaders first, then play.",
            "SETTINGS: Graphics, Display, HDR, Controls, Audio, Tools and UI in one place, with a setting search. UI has a theme gallery with previews, your own theme files, and import.",
            "MODS: browse, download, install, turn on or off and remove mods (VISE and others), checked by SHA-256.",
            "SYSTEM: PC overview with checks, runtimes with download buttons, VIrage benchmarking and play-session logs you can export.",
            "Click the version in the bottom-left corner to check for updates, read this changelog or install an older version.",
            "Shader compiling screen: a centred bar with a running cat and only the percentage.",
            "The cinematic opening titles keep the typewriter.",
        ],
    ),
    (
        "1.6.5-TEST8",
        "21 Dec 2026",
        &[
            "Target 30 rendered frames and 60 displayed at 1440p with DLSS Quality K, RCAS 0.20 and 100% view distance.",
            "Remove the launcher background image.",
        ],
    ),
    (
        "1.6.5-TEST7",
        "21 Dec 2026",
        &[
            "Use setup for a first install or an upgrade that keeps your settings.",
            "The Update button checks the installer checksum before running setup.",
            "Discord Rich Presence works by default in setup and the full ZIP. Set mode=off in HuatweniPresence.ini to disable it.",
            "Fix the read-only settings warning caused by line ending changes in some builds.",
        ],
    ),
    (
        "1.6.5-TEST6",
        "21 Dec 2026",
        &[
            "Turn on the low-room texture trim by default. Set LARP_TRIM_LOW_ROOM=0 to turn it off.",
            "Turn on Streamline hitch recovery by default.",
            "Add the VODKA #4800 resident texture heaps for read-only textures, with fallback and VRAM accounting.",
            "Launcher: the Update button reads GitHub Releases. Stable builds show a pop-up; TEST builds need Test builds on.",
        ],
    ),
    (
        "1.6.5-TEST5",
        "21 Dec 2026",
        &[
            "Use LARP_SHADOW_TRACE=1 to log texture waits that may affect shadows. The trace covers all draws.",
            "Test keeping recently released detailed textures longer within the same cache limit with LARP_KEPT_DETAIL=1.",
            "Try LARP_DSTORAGE_BARRIER_PRIO=1 to prioritize the final reads of a stalled streaming batch.",
        ],
    ),
    (
        "1.6.5-TEST4",
        "21 Dec 2026",
        &[
            "Test a 12.5% increase in building and object texture distances when the game uses a scale of 1.0.",
            "Keep more texture detail cached on supported midrange cards when memory is available.",
            "Give small mip requests a head start in DirectStorage and add optional texture and read latency logs.",
        ],
    ),
    (
        "1.6.5-TEST3",
        "21 Dec 2026",
        &[
            "RCAS now limits isolated bright speckles after sharpening when the speckle filter is enabled.",
            "Frame generation diagnostics now include history resets from the game and missing camera history.",
        ],
    ),
    (
        "1.6.5-TEST2",
        "21 Dec 2026",
        &[
            "Ported texture filtering and video memory fixes from 0.8.0.",
            "Added 16:10 display modes, an experimental first-person field of view slider and an optional classic FPS counter.",
            "Added support for importing wrapped save backups and read-only Windows checks.",
        ],
    ),
    (
        "1.6.5-TEST",
        "21 Dec 2026",
        &[
            "Removed the \"update available / Download release\" banner and the \"Check for updates\" setting. They came from the upstream larp-more-better release check and could offer to replace this build.",
        ],
    ),
    (
        "1.6.4-TEST2",
        "21 Dec 2026",
        &[
            "Optional smooth frame pacing (LARP_SMOOTH_PACING=1) for steadier frame times, like VODKA 0.9. Off by default.",
            "Optional video memory help with frame generation (LARP_VRAM_FG=1) and lower paging priority for idle read-only textures (LARP_RO_TEX_HEAPS=1). Off by default.",
            "Optional shimmer and headlight speckle clamp (LARP_SPEC_CLAMP=1) and yellow tint reduction (LARP_YELLOW_CAST=0 to 1), needs RCAS sharpening. Off by default.",
            "Optional sharper fine detail trial for hair and other atlas textures (LARP_HAIR_FIX=1). Off by default.",
        ],
    ),
    (
        "1.6.4-TEST",
        "21 Dec 2026",
        &[
            "Mouse clicks are now held back while shaders are still being prepared, like Space and controller buttons.",
            "Optional trial (LARP_TRIM_LOW_ROOM=1): frees unused textures sooner when video memory is almost full. Off by default.",
            "Optional frame generation trace (LARP_FG_TRACE=1) logs jitter, motion vectors and resets for checking FG quality. Off by default.",
        ],
    ),
    (
        "1.6.3",
        "21 Dec 2026",
        &[
            "DLSS sharpening can now use RCAS, like VODKA, next to CAS and NIS. Pick it in Graphics or F10.",
            "Plain texture samplers are read correctly, a fix taken from the upstream project.",
            "An optional guard (LARP_KEEP_LOCKED_BLOBS=1) keeps the shader cache safe when Windows has it locked. Off by default.",
        ],
    ),
    (
        "1.6.2",
        "20 Dec 2026",
        &[
            "Controls lets you put Drop carried item on a separate key while keeping Jump and Pickup on Space.",
            "Tools > Performance flags sustained video memory pressure and GPU timeouts. Saved reports include focused readings and engine details.",
            "The engine tracks texture uploads with less CPU work and briefly keeps recently released detail when memory allows.",
        ],
    ),
    (
        "1.6.1",
        "20 Dec 2026",
        &[
            "Smoother driving: texture cleanup no longer stalls the game (a 12-minute drive had no slow frames, against 178 before). By Astra.",
            "Tools → Performance: fps, stutter, video memory and frame generation of your last session, in plain words, compared with the one before.",
            "In the game's F10 menu, the upscaler, its quality, ray reconstruction mode and DLSS preset now apply at the next start: changing them while playing could leave the game at 10 fps until a restart.",
            "Picking a preset also clears leftover debugging switches, one of which slowed every frame.",
            "Tools → NVIDIA shader heap works on PCs where it was never set (it said \"Condition failed\").",
            "Discord shows who you play as: Driving as Jason, Exploring as Lucia.",
        ],
    ),
    (
        "1.6.0",
        "19 Dec 2026",
        &[
            "Crowd and traffic density (Graphics → Visuals), 25% to 150%.",
            "Audio → Game volume, 0% to 300%, for games that are too quiet. Music, speech and effects are set in the game's own Audio menu.",
            "Choose a keyboard layout or use your own saved layout under Controls.",
            "Save import works with VODKA, LMB and other ports: an imported save goes in as the newest version (before, the game kept its own and deleted it). VODKA's saves are found on their own.",
            "The Compiling shaders bar sits at the top of the screen, and the game ignores clicks and keys until it's done.",
        ],
    ),
    (
        "1.5.5",
        "19 Dec 2026",
        &[
            "DLSS frame generation checks window focus and retries after a prolonged stall.",
            "The play log distinguishes focus changes, missing inputs and frames without generation.",
        ],
    ),
    (
        "1.5.4",
        "19 Dec 2026",
        &["NVIDIA shader fix for flickering trees and foliage."],
    ),
    (
        "1.5.3",
        "19 Dec 2026",
        &[
            "Cleaner shadows: soft shadows at the console's High and no sun screen-space shadows, which made shadows grainy at DLSS Balanced.",
            "No ray-traced shadows of moving objects: they flickered on boats and cars and slowed the busiest scenes. Their regular shadows stay.",
        ],
    ),
    (
        "1.5.2",
        "19 Dec 2026",
        &[
            "Fixes from larp-more-better v0.7.0 hotfix 1 and 2:",
            "Frame generation no longer gets stuck \"paused\" during play because of the Settings screen.",
            "Less memory flooding on 10 GB cards (no more grainy roads or black dots for a few seconds), and the memory trimmer stops releasing empty heaps over and over.",
            "Sand and beach flicker fixed: split-thread lighting is off unless you turn it on.",
            "L3 + R3 first person is off by default, so Focus / Special Ability works on a controller.",
            "Bug reports include the game logs again (private paths and names removed) and your GPU, memory and driver.",
            "Performance overlay: \"compact\" no longer opens the detailed view, and \"detail\" / \"full\" are understood.",
            "Graphics > Advanced: the frame gen backend's other choice is now named NVIDIA NGX (it never was Skodar).",
            "Intel XeSS frame generation gets its 2x-4x multiplier.",
        ],
    ),
    (
        "1.5.1",
        "19 Dec 2026",
        &[
            "Tools: \"Skip the intro\" (on skips it), and the Discord switch has three stops you can click: Off, Game (the game only) and Full (what you are doing too).",
        ],
    ),
    (
        "1.5.0",
        "19 Dec 2026",
        &[
            "Controls and Hotkeys are one tab: keybinds with Save, Import and Export, plus mouse, aiming and vehicle sensitivity and invert Y (live in a running game).",
            "New Audio tab: crackle protection and the controller speaker.",
            "Tools: turn the intro back on, and choose what Discord shows (everything, the game only, or nothing).",
            "Smaller F9 HUD in one accent colour; the mod menu is 18% smaller.",
            "\"Compiling shaders\" screen in Montserrat, with an animated bar and light rays at its edge.",
        ],
    ),
    (
        "1.4.0",
        "19 Dec 2026",
        &[
            "Frame generation is called DLSS everywhere, as in VODKA: F10 and the launcher offer 2× to 6×.",
            "Smaller F9 HUD; the detailed view names the graphics card.",
        ],
    ),
    (
        "1.3.0",
        "19 Dec 2026",
        &[
            "New performance HUD (F9) in the F10 overlay's liquid glass: frame-gen and native FPS apart, CPU and GPU use, and what fills the video memory.",
            "Huatweni's Menu: rebuilt from source as our own, in the F10 look; the other themes and the Christmas takeover are gone.",
            "Sharper textures with DLSS: NVIDIA's own texture-detail guide (LARP_TEXTURE_BIAS=nvidia).",
            "From VODKA 0.8.0: tire and footprint trails no longer drop out (one dispatch past the GPU's limit).",
        ],
    ),
    (
        "1.2.0",
        "19 Dec 2026",
        &[
            "New Hotkeys tab: a full keyboard and mouse to see every binding and move any game action to another key.",
            "New Changelog page, above the version in the sidebar.",
            "Huatweni's Menu redesigned: dark glass, the launcher's Inter font, rounded cards; selected by default instead of the Christmas theme.",
            "Launcher folder cleaned: old backups, logs and installers removed.",
        ],
    ),
    (
        "1.1.0",
        "19 Dec 2026",
        &[
            "Keyboard and mouse through truekeys: V horn, G camera view in vehicles, M map.",
            "The launcher can show its own Discord status.",
            "New launcher design: sidebar from the top-left corner, Home in a grid, a new launcher icon.",
            "The mod menu became Huatweni's Menu, in the launcher's colours.",
            "The pipeline bar shows real progress instead of filling early.",
            "Fewer lag spikes (4400 MiB texture budget); sharper reflections (High + Crisp).",
        ],
    ),
    (
        "1.0.0",
        "Dec 2026",
        &[
            "Huatweni's Launcher: Larp More Better rebranded and built from source.",
            "DLSS frame generation working, 2 GB shader heap, G-Sync off, even frame pacing.",
            "Performance HUD and pipeline loading bar; an Alder Lake build of the engine.",
        ],
    ),
];

/// This build's version, as the sidebar and the changelog show it.
pub(crate) const VERSION: &str = CHANGES[0].0;

/// The versions the changelog lists: TEST ones only with Test builds on.
fn listed(test_builds: bool) -> Vec<&'static (&'static str, &'static str, &'static [&'static str])> {
    CHANGES
        .iter()
        .filter(|(version, ..)| test_builds || !version.contains('-'))
        .collect()
}

#[test]
fn test_versions_need_test_builds() {
    let all = listed(true);
    assert_eq!(all.len(), CHANGES.len());
    assert_eq!(all[0].0, VERSION);
    let stable = listed(false);
    assert!(stable.len() < CHANGES.len());
    assert!(stable.iter().all(|c| !c.0.contains('-')));
    if !VERSION.contains('-') {
        assert_eq!(stable[0].0, VERSION);
    }
    assert!(stable.iter().any(|entry| entry.0 == "2.1.3"));
    assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
}

impl AppState {
    pub(crate) fn changelog(&mut self, p: &mut Painter, x: f32, y: f32) {
        let body = TypeToken {
            size: 15.,
            line: 22.,
            semibold: false,
        };
        label(p, "Changelog", x + 48., y + 56., 28., WHITE);
        p.text(
            "What changed in each version of Huatweni's Launcher, newest first.",
            x + 48.,
            y + 84.,
            body,
            SUB,
            false,
        );
        // Two columns, newest top left; each row as tall as its taller card.
        let (gap, first) = (14., y + 110.);
        let w = (1184. - gap) / 2.;
        let changes = listed(self.cfg.ui.test_builds);
        let heights: Vec<f32> = changes
            .iter()
            .map(|(_, _, items)| {
                102. + items.iter().map(|it| p.wrapped_height(it, w - 58., body) + 10.).sum::<f32>()
            })
            .collect();
        let row_h: Vec<f32> = heights.chunks(2).map(|c| c.iter().copied().fold(0., f32::max)).collect();
        // Older versions sit below the window: the mouse wheel scrolls them in.
        let bottom = y + 784.;
        let total = row_h.iter().map(|h| h + gap).sum::<f32>() - gap;
        self.scroll_max = (first + total - bottom).max(0.);
        self.scroll = self.scroll.clamp(0., self.scroll_max);
        p.push_clip(Rect::new(x, first - 4., 1300., bottom - first + 4.));
        for (i, (version, date, items)) in changes.iter().copied().enumerate() {
            let cx = x + 48. + (i % 2) as f32 * (w + gap);
            let top = first - self.scroll + row_h[..i / 2].iter().map(|h| h + gap).sum::<f32>();
            let latest = i == 0;
            let r = Rect::new(cx, top, w, row_h[i / 2]);
            // The whole list has more letters than one frame can hold: draw what can be seen.
            if r.bottom() < first - 4. || top > bottom {
                continue;
            }
            p.rect(r, PANEL.alpha(0.92), 16.);
            p.border(r, if latest { CYAN.alpha(0.7) } else { LINE }, if latest { 1.5 } else { 1. }, 16., None);
            if latest {
                p.gradient(Rect::new(cx + 22., top + 50., 64., 3.), GRAD, 0., 2.);
            }
            label(p, &format!("v{}", version.replace('-', " ")), cx + 22., top + 40., 24., WHITE);
            let tag = if latest { "LATEST" } else { "" };
            if !tag.is_empty() {
                let tw = p.measure(tag, body, false) + 20.;
                let tr = Rect::new(r.right() - tw - 18., top + 22., tw, 26.);
                p.rect(tr, AMBER.alpha(0.18), 13.);
                p.text_center(tag, tr.x + tw * 0.5, tr.y + 18., body, AMBER);
            }
            p.text(date, cx + 22., top + 76., body, SUB.alpha(0.7), false);
            let mut ty = top + 108.;
            for item in items.iter() {
                p.rect(Rect::new(cx + 24., ty - 9., 6., 6.), if latest { PINK } else { LINE }, 3.);
                let end = p.wrap(item, cx + 40., ty, w - 58., body, WHITE);
                ty = end + 32.;
            }
        }
        p.pop_clip();
    }
}
