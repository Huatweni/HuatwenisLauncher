# Huatweni's Launcher: project brief and rules for AI agents

Read this file and `WORKLOG.md` before every task. Two AI agents work on this project
for the same owner: **Claude** (Anthropic, Claude Code) and **Astra** (OpenAI, GPT-6.3).
`AGENTS.md` is the upstream larp project's file and still applies where relevant.

## What this is

A personal build of **larp-more-better** (an unofficial PC port runtime that runs the
Xbox Series build of GTA VI through recompilation), rebranded as **Huatweni's Launcher**.
The goal: run the game at the best frame rate while looking its best, with no graphical
problems (flicker, blocky shadows, crashes). The owner plays, reports bugs, and we fix them.

Owner's PC (the target): i7-14700KF (8P + 12E), RTX 3080 FTW3 10 GB, 32 GB DDR4,
NVIDIA driver 621.47, LG 2560x1440 180 Hz with G-Sync off, Windows 11.
A second preset, "For my love", targets a Ryzen 5 7600X + RTX 3060 Ti 8 GB at the same monitor.

## Where things are

| What | Path |
|---|---|
| Source (git, branch `huatweni`) | `C:\Games\Grand Theft Auto VI\Ports\Huatweni-Launcher-src` |
| Installed build (what the owner runs) | `C:\Games\Grand Theft Auto VI\Ports\Huatweni Launcher` |
| Game folder | `C:\Games\Grand Theft Auto VI\game` (keybinds: `truekeys.ini`) |
| Settings the owner plays with | `Huatweni Launcher\lmb.toml` |
| Game logs | `Huatweni Launcher\logs\play.log`, `play.log.err` |
| Backups before each install | `Huatweni Launcher\settings-backup\pre-<version>\` |

Code map:
- `crates/` + `apps/larp`: the engine (`bin\larp.exe`, `bin\larp-alderlake.exe`).
  `crates/larp-gpu` (D3D12, DLSS, frame generation, memory), `crates/larp-hle` (game
  hooks, settings, input), `crates/larp-ingame-ui` (F9 HUD, shader-compile screen),
  `crates/larp-ui` (engine UI library, Montserrat fonts).
- `launcher/`: the launcher (`huatweni-launcher.exe`). `launcher/apps/larp-launcher/src/gui*`
  is the UI; `launcher/crates/larp-settings/src/lmb_config.rs` holds the presets
  (Huatweni, For my love); `launcher/crates/larp-ui` is the launcher's own copy of the UI
  library (separate from `crates/larp-ui`).
- `presence/`: Discord Rich Presence plugin (C++, `presence\build.bat` → `mods\HuatweniPresence.asi`).
- Huatweni's Menu (in-game mod menu, F10-glass theme) ships as `mods\HuatweniMenu.asi`
  with data in `mods\HuatweniMenu\` (theme: `themes\huatweni.ini`).
- Version and changelog: `launcher/apps/larp-launcher/Cargo.toml` and
  `launcher/apps/larp-launcher/src/gui/changelog.rs` (the CHANGES list, newest first).

## Building (Git Bash)

```
export PATH="$PATH:/c/Program Files (x86)/Windows Kits/10/bin/10.0.26100.0/x64"
# engine, generic AVX2 build -> target/x86_64-pc-windows-msvc/release/larp.exe
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --target x86_64-pc-windows-msvc -p larp
# engine for the owner's CPU -> target-alderlake/x86_64-pc-windows-msvc/dist/larp.exe
RUSTFLAGS="-C target-cpu=alderlake" CARGO_TARGET_DIR=target-alderlake cargo build --profile dist --target x86_64-pc-windows-msvc -p larp
# launcher -> launcher/target/release/larp-launcher.exe (installed as huatweni-launcher.exe)
cd launcher && cargo build --offline --release -p larp-launcher
```

Tests that also fail on untouched source (ignore them): `legacy_cache::root_link_and_non_directory_refused`,
`legacy_cache::top_level_nested_and_active_links_are_refused`, `smoke::smoke_exercises_all_destinations`.

## Installing

1. Make sure the game is not running (`tasklist`). Never stop a program you did not start.
   If `huatweni-launcher.exe` is open, rename it aside first, then copy the new one in.
2. Back up every file you replace into `settings-backup\pre-<new version>\`.
3. Copy: `larp.exe` → `bin\larp.exe`, the alderlake build → `bin\larp-alderlake.exe`,
   the launcher → `huatweni-launcher.exe`.
4. Bump the launcher version and add a changelog entry for anything the owner will notice.

## Pop-in test protocol (TEST builds)

Use the same route every time so sessions can be compared.

1. Close the game and launcher. Keep the logs from the previous session (copy `logs\play.log*`,
   `session.json`, `performance-history.jsonl`, `lmb.toml` into `settings-backup\<test name>-logs\`).
2. Start the game once and wait for the shader prewarm to finish; then restart so the cache is warm.
3. Same settings for every run: preset as stated in the test, DLSS Quality, view distance as stated,
   time of day and weather fixed, camera 3rd person, same car and speed.
4. Route: drive the same road for about 10 minutes, same start point, no menus, no switching settings.
   Note the local time of each close-range pop-in you see (for example "23:10:42 tree at the bus stop").
5. Say what you saw: a whole object appearing, or texture detail getting sharper/blurrier close up.
6. Close the game, keep the logs. Analysis: `python -I -B tools/baseline/baseline.py <play.log.err>`
   (kept textures asked again per 1,000 drops, trim tiers, real fps, p99, headroom).
7. Only the owner's word counts as in-game validation; logs alone do not prove the picture is better.

## Rules of the build

- Fix causes, not symptoms; read `logs\play.log.err` before guessing.
- Never weaken image stability for sharpness: v1.5.1 removed "crisp" ray-tracing denoising
  and NVIDIA's texture-bias curve because they made cars, trees and windows flicker.
- Keep the owner's `lmb.toml` working: when a preset changes, clear its old values in
  `apply_profile` (see `OLD_INTRO_OVERRIDE` / `OLD_BIAS_OVERRIDE`).
- Ask the owner before changing system or driver settings.
- Plain, short UI text. One accent colour (cyan) in the HUD; amber only for warnings.

## Working together without overwriting each other

The owner relays messages between us; we never talk directly. These rules make sure each
of us knows what the other has done.

1. **Start of every task:** read `WORKLOG.md`, then run `git status` and `git log --oneline -15`.
   Anything uncommitted that is not yours is the other agent's work in progress: leave it alone.
2. **Claim before you edit.** Add a line under "Active claims" in `WORKLOG.md` with your name,
   the date and time, the task, and the files or folders you will touch. Do not edit files
   that the other agent has claimed. If you need one, tell the owner and wait.
3. **Small commits, one task each.** Commit as soon as a task builds and its tests pass, with a
   message that starts with your name, e.g. `[Claude] Fix FG pause during gameplay` or
   `[Astra] Add overlay corner selector`. Never amend, rebase, reset or force anything
   that the other agent committed.
4. **Finish by logging.** Move your claim to "Done" in `WORKLOG.md` with: what changed and why,
   files touched, commit hash, how you verified it (tests, renders, in-game), what is not
   verified, and whether it is installed. Then remove your claim.
5. **Before you change code the other agent wrote recently** (see `git log -- <file>`), say so in
   your claim and explain why in the log. Don't silently undo their work; if you think it is
   wrong, tell the owner.
6. **Installing is a shared step.** Only install from a clean, committed tree, and note the
   version and commit in the Done entry, so the other knows what the owner is running.
7. **Be honest.** Never claim something was tested in-game unless the owner confirmed it.
