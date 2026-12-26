# What Huatweni's Launcher changes in Tequila 0.7.1

Licence: GPL-3.0-or-later, as Tequila. Build: `scripts/build-huatweni.ps1 -TargetDir <folder>`.

- **Start:** it works in the folder `HUATWENI_NATIVE_DIR` names, runs on NVIDIA RTX cards only, and ends with code 221 where the classic version is to start.
  `HUATWENI_PREPARE_ONLY=1` prepares everything and does not start the game.
- **Shorter first start:** before play only the pipelines that are really drawn with are made (`HUATWENI_PREPARE=drawn`; `all` as in Tequila). The rest is made
  after the game is closed, on half of the processor at idle priority. `apps/larp/often.pipelines` and `native/crates/tequila-pc/src/often.bin` hold hashes and states
  of pipelines our own drives used, nothing of the game's programs.
- **Fixed:** the two programs that share a page of memory while pipelines are made disagreed about its layout (five numbers and seven), so a request to stop and the
  word that everything was made were never heard.
- **The classic version's list of pipelines** is taken along (`HUATWENI_CLASSIC_PIPELINES`).
- **Look:** the menu, overlay, notices and windows are those of Huatweni's Launcher and follow its theme.
- **Settings:** the choices of the launcher (upscaler, frame generation, motion blur, picture effects and more) are the beginning; what is changed over the game afterwards stays.
- **Sound, mods, keys:** startup and loading sound, the mods folder with its loader, and the launcher's key settings.
