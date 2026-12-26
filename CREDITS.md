# Credits and Build Lineage

## In memory of VODKA

VODKA has been discontinued. May it rest in peace.

[VODKA](https://git.gtahub.st/skuza/vodka) by skuza and its contributors was one of the two projects this launcher grew from. Its work is still in here: frame pacing, tire and footprint trails, rain that matches the sky, clean water history, Ultra ray-traced lighting, textures that arrive in the right order, steadier starts on PCs with little memory, and many crash fixes. Other ports carry its fixes too, and we keep finding them there.

To skuza and everyone who wrote code, tested builds or sent a log: thank you. You shared your work openly, and that is why it lives on. We will look after our part of it, and we shall go on.

The exact changes and their authors are listed under [VODKA](#vodka) below.

## Driving and rendering fixes

Thanks to the GPL contributors listed below. The 2.1.9 test series adapts the speed rule, rain and sky matching, water history isolation and Ultra GI restoration (#5188 and #5189) from VODKA 0.9.2. The full-resolution water dispatch follows Nerr f73e22b through aqu1nex #533. Rain builds on Enlil and @kGierek (#1652 and #2326) and [KetcappDev's MIT-licensed work](https://github.com/KetcappDev/Larp-Universal-Rain-Fix).

LarpCity v1.4-rc.3 contributed the empty viewport and scissor fix (#354), HUD transition handling (#152) and idle texture recovery (#576 and #640). Pina Colada v36 informed sun shadow controls and the road material correction. Crash guards and title fixes draw on GimzzyLarp #154, Palmline and PengVIn 0.3.1. The optional tiled strand buffer adapts Pina Colada v32 and VODKA #4261. The road and tiled hair changes are separate from test1.

## Darner

Thanks to [Darner](https://git.gtahub.st/TrustNo1/Darner) by TrustNo1 and its contributors (GPL-3.0-or-later). Version 2.1.9 adapts from its releases up to v2026.12.24.02:

- The guard that keeps the list of visible objects within its room, by grosterr (Darner #1183, VODKA #96), on the first guard by sanleesam (VODKA #3217).
- Frame generation waits for compute work on the picture it shows (`9f0b999b`).
- Large reflection passes run in parts (`299129fc` and `8a09eb4d`).
- The faster sun shadow program, by jstBRA (LarpCity #5603) and ly05010419 (VODKA #939), in the form Darner carries (`285f460c`). Its source is in `shaders/builtin`.

Version 2.2.1 adds the switches for the dark edges while aiming, the lens flare and the black bars in cutscenes from v2026.12.24.03. The first two go back to ZiZc3's VI-Patch.

The light of far street lamps in the standard engines is PandaChanMan's fix (#1221), which VODKA, Darner and our Beer RR engine carry too.

## Pina Colada

Thanks to [Pina Colada](https://github.com/tobias77jo-pixel/pinacolada) and its upstream contributors (GPL-3.0). Version 2.1.5 adapts mesh pipeline work, video memory reservation and streaming priority from v2.PINA.32 (GimzzyLarp #164 and #155, larp-more-better #623).

Graphics fixes from v2.PINA.26 through v2.PINA.29 draw on larp-more-better #571, #552, #459 and #578. Frame generation, upscaling and sharpening changes through v2.PINA.32 draw on Darner (850db4ef), GimzzyLarp #118, mothercore (a6c4bc1) and Omega-VI (4bc5b51).

The material fix for distant windows and lights follows skuza-oss/VODKA #5124 (larp-ultimate v0.7, GPL-3.0) and extends it to two additional shaders.

Version 2.1.7 adapts further fixes from v2.PINA.33 through v2.PINA.36: distant windows by crsN, cables under an upscaler (larp-more-better #682), lane masks (larp-more-better #683 and #710), the first bind lock (Omega-VI 963bcdf), the check for a lost graphics card (Mothercore 2ed3694), the light meter guard (vicustom a05f503) and geometry upload checks.

Version 2.1.9 adapts from v2.PINA.42 and v2.PINA.43: table copies told apart by their views (from larp-more-better #779) and waiting for memory to commit (from VODKA #342).

## Tequila

### The native PC renderer

The experimental native PC renderer in version 2.2.2 **is Tequila's**. We thank [Tequila](https://github.com/recompdev/tequila) by **recompdev**, **Xmarc** and its contributors (GPL-3.0-or-later) for building it and sharing it openly. Our download is a changed build of [Tequila 0.7.1](https://github.com/recompdev/tequila/releases/tag/v0.7.1); the complete source is on our branch [native-2.2.2-rc.1](https://github.com/Huatweni/HuatwenisLauncher/tree/native-2.2.2-rc.1), with Tequila's licence and its full list of credits (`ATTRIBUTION.md`).

It grew from these projects, all GPL-3.0-or-later, as Tequila names them:

- **Hustler** by CoinTosser: the game as a Windows program with its own Direct3D 12 renderer, input, sound and system parts, and the binding planner of its converter.
- **Darner** by TrustNo1 and C-GDev: the tools that make the program, the shader pack and the pipeline list from the player's own files, the return to the classic version, and most of the settings, DLSS, Ray Reconstruction, frame generation, Reflex, HDR and Frame Warp parts.
- **LarpSandwich Native** by MochaMishu: the idea of a list of often drawn pipelines, driver compile threads on one core, even steps between generated pictures, XeSS frame generation (by way of MrEikka's jaxe) and ordinary memory for cards without Resizable BAR.
- **VI-Ultrawide** by outcome: ultrawide support. **PadLights** by WaterFB: controller light colours. **VIrage**: the benchmark harness.
- **Ememas07**, **CubanLegend**, **Katkat95**, **moistman7**, **SPIN0ZAi** and the others Tequila lists for controller, launcher, frame rate and ultrawide work.
- [Opus](https://opus-codec.org/) 1.5.2 (BSD-3-Clause).

What we added: our menu, overlay, windows, sounds and theme, our mod menu, Discord status and key layout, the install button, and a shorter first start that makes the pipelines the game really draws with first and the rest after you close it.

### Ported parts

Tequila also inspired the frame generation camera control and extra frame rate choices.

Thanks to [Tequila](https://github.com/recompdev/tequila) by recompdev and its contributors (GPL-3.0-or-later). Version 2.2.1 adapts from v0.6.0 the patience of the game's save while another program has its files open. The idea of the settings window with tabs in the game is theirs too; ours is our own code. The engine takes from it leaving out Reflex's sleep while unlocked DLSS frame generation runs, the steady edge of the sun's shadow, the guard for scripts that read a missing object (first in LinkoArts' fork and in VODKA v0.9.1) and the guard for the parachute mission. The places where the game chooses a tree's 3D model are from larp-more-better v0.8.1 as Tequila carries them; how far trees stay 3D models is our own work.

## LarpCity

Thanks to the [LarpCity larp contributors](https://git.larpcity.xyz/larpcity/larp/releases/tag/v1.4-rc.3) for v1.4-rc.3 (5b93652c714aeb6d8fda39e1b26be3501d85e054, GPL-3.0-or-later). See [LICENSE](LICENSE) for the license text.

On 22 December 2026 we adapted #537, #239 and the Streamline token cache from #374 for both standard engines and Beer RR. The standard engines also include #375, #675, #690 and Logan's texture recovery change #708.

Version 2.2.1 also takes from [v1.4-rc.4](https://git.larpcity.xyz/larpcity/larp/releases/tag/v1.4-rc.4) (GPL-3.0-or-later) the idea of leaving the lamps' screen shadows out behind an upscaler (#716).

## VODKA

Thanks to [VODKA](https://git.gtahub.st/skuza/vodka) and its contributors (GPL-3.0-or-later). Version 2.1.7 adapts from v0.9.1 (`b97d1a94`) and v0.9.2 (`330ec304`): realtime texture requests in submission order by @nvdw1 (#3791), the shared frame deadline and wait for buffer copies, the low memory fallback by @twinsticks (#19) and the reuse of decompression buffers by eyyun (LarpCity #1544).

The steady road surface under headlights in version 2.2.1 follows VODKA #1566.

The choice of the menu and the counter key in version 2.2.1 follows VODKA's. The wait for a free batch of jobs is from VODKA v0.9.0 (`d0f2baa81`) by @switchboy and @BigBungus1234.

## Music

The startup sound and the loading song are taken from **Inner Light** by **Elderbrook and Bob Moses**. The startup sound is a three second cut from the instrumental version. Thank you for the music.

The two files, `bin/music/bootup.mp3` and `bin/music/loadingscreen.mp3`, are only in the downloads and not in this source code. The recordings and the song belong to their owners. They are not covered by the GPL, and nobody receives a licence to them through this project.

## Huatweni's Menu

Huatweni's Menu ships with the launcher. It is a renamed and themed build of Kerosene 0.13.0 by ACDevkit and the Kerosene contributors (MIT). It is loaded with ViceHook by Ethan Aldrich. Its Body Shape feature builds on work by KLVS and Z-ROX. License and third-party notices are included with the download.

## Launcher 2.2 integrations

- Adaptive frame pacing is adapted from VODKA v0.9.0, contribution #2566 by @MiB119 and LarpedChimera.
- The bounded archive read retry follows VODKA #4657 by @VGLALALA (@ddxsuperman), building on #2619 by Elijah-J.
- Raw mouse recovery after an overlay takes input follows VODKA #4069 by @Gaetarra.

## Launcher 2.0 integrations

- [VIrage](https://github.com/VIrage-bench/VIrage) by VIrage-bench provides repeatable benchmark routes and measurements.
- [VISE](https://github.com/letilav0/VISE) by letilav0 and contributors provides the optional script loader, Luau runtime integration and a separately selectable menu.
- [No Filter](https://github.com/keiranross/nofilter) and [Sorry Officer](https://github.com/keiranross/SorryOfficer) are optional VISE scripts by keiranross.

The launcher retrieves these components on demand from their release pages. Their respective licenses apply.

## Upstream foundation

This project is a branch from [larp-frontier](https://git.gtahub.st/cuddlyblanket/larp-frontier) from CuddlyBlanket on Forgejo (not on github, but it is GPL-3.0-or-later). It is specifically on the 0.6 branch and is trying to be compatible with the 0.6 launcher specifically from larp-frontier (`3355eda`). It includes the Xbox Series GDK loader, some host modules, a d3d12 translation layer and a shader compiler.

## Release chain from `larp-frontier` (`3355eda`) to `v0.6.3`

The larp-more-better repository is a set of larp-frontier changes recorded in a series of commits from the base 3355eda commit.

Every tagged release, the full engine source is committed at the root of the repository and the launcher source is at launcher/

The BUILD.txt file is a text file that is included in Windows archived files that details the engine commit and SHA256SUMS.txt is another text file that has checksums of binaries.

| Release | Engine / tag commit | Crates and paths | Recorded changes on top of `larp-frontier` (`3355eda`) |
|---|---|---|---|
| `v0.6.0` | `fe98c7b` | `crates/larp-gpu/`, `crates/larp-shader/`, `crates/larp-hle/`, `launcher/` | Parallel four-packfile `cache-v06` precompilation, 8 to 10 GB VRAM streaming cap with WDDM spill guard, planar and interior mirror constant-binding recovery (`#22`), free core placement on Intel hybrid CPUs (`f10205c`), DLAA mip-bias cap (`#46`, `ea948d4`), submerged-volume column-partition fix (`#90`, `moistman7`), native `5120x2160` ultrawide (`#124`, `33b5dfc`), and standalone Rust Desktop Launcher (`launcher/`) |
| `v0.6.1` | `5d9aea1` | `crates/larp-gpu/`, `crates/larp-ingame-ui/`, `packaging/frontier-launcher/` | Dedicated present-queue and 10-bit HDR10 Quick Side Panel and HUD rendering, wrapping menu navigation, `tree_tessellation_enabled` defaulting to `off` (`030a9dd`), and live presented FPS with active frame generator in the compact HUD (`04952d1`) |
| `v0.6.2` | `47542cc` (`a712fff`) | `crates/larp-shader/`, `crates/larp-ingame-ui/`, `packaging/frontier-launcher/` | Opt-in controller `Start+Select` chord (`a88b126`), live-lane gating and 32-bit tile-flag reads in the four tiled shadow classifiers (`490c1c5`), single-wave shared-memory merge barriers (`4d2ba45`), `LARP_TILED_SHADOWS=stripped` dispatch order (`cfdb762`), and `shader_replace = auto` (`406c3b8`) |
| `v0.6.3` | `5c6340c` (`e605cbd`) | `crates/larp-shader/src/emit/`, `crates/larp-gpu/src/perf_flags.rs`, `launcher/compat/v0.6/` | Zero bundled replacement shaders (`bin\shader-replace\` removed), native `CS_SortRayTiles` (`a1bf269d5b19f025`) and `b1317a69b11072be` radix-sort translation (`c4b86a9`, `64b80db`, verified with `zecadinha` and `skodar`), and conservative default-off `LARP_HEAP_PASS_CLAIM`, `LARP_DEEP_BARRIERS` and `LARP_COPY_BATCH_BARRIERS` across engine and launchers (`e605cbd`) |

## Reproducing a release from source

Building from source is possible but it does require some specific things:
windows 10 or 11 64 bit
Visual studio 2022 build tools with c++ support
The windows sdk
rust 1.98.1. You can pin this version in rust-toolchain.toml file.

It seems that the bin/larp.exe binary is built for x86-64-v3 with the dist Cargo profile and the bin/larp-znver5.exe is built with znver5 and the release-znver5 profile.

This file is used to ensure parity between launcher/compat/v0.6/ and Desktop Launcher settings as well as pinning engine shas.

```powershell
# 1. Verify workspace tests
cargo test --workspace --locked

# 2. Build bin\larp.exe (x86-64-v3 Fat-LTO profile)
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --profile dist --locked --target x86_64-pc-windows-msvc -p larp

# 3. Build bin\larp-znver5.exe (AMD Zen 5 Fat-LTO profile)
$env:RUSTFLAGS = "-C target-cpu=znver5"
cargo build --profile release-znver5 --locked --target x86_64-pc-windows-msvc -p larp

# 4. Test and build larp-launcher.exe
Set-Location launcher
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
cargo test --locked --release
cargo build --locked --release --target x86_64-pc-windows-msvc -p larp-launcher
```

## Third-party notices

See [`LICENSE`](LICENSE) for the `GPL-3.0-or-later` license text and [`packaging/frontier-launcher/THIRD-PARTY.txt`](packaging/frontier-launcher/THIRD-PARTY.txt) for unmodified redistributable runtime libraries, statically linked open-source libraries (`libdeflate` 1.27 under `MIT`, `libopus` 1.5.2 under `BSD-3-Clause`) and `RenoDX` (`MIT`, Carlos Lopez / `clshortfuse` and contributors).
