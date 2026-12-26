# Native PC renderer

`huatweni-native.exe` is a separate download: a changed build of [Tequila](https://github.com/recompdev/tequila) 0.7.1 (GPL-3.0-or-later).
Its complete source is on the branch `native-<version>` of this repository. Build it there with
`scripts/build-huatweni.ps1 -TargetDir <folder>`; put the result beside the engines in `bin`.

The launcher downloads the file of its own release and checks it against the size and SHA-256 it was built with
(`HUATWENI_NATIVE_MANIFEST`, see `launcher/apps/larp-launcher/src/native_component.rs`). What it makes from the player's own game
files stays in `data/native` on that PC.
