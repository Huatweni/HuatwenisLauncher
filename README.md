# Beer RR engine source for Huatweni's Launcher 2.1.1

This branch supplies the experimental bin/larp-beer-rr.exe only. See the [2.1.1 release](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v2.1.1) for downloads and [main](https://github.com/Huatweni/HuatwenisLauncher/tree/v2.1.1) for launcher and standard engine source. The launcher files in this snapshot belong to an earlier development build.

Build the engine in PowerShell with the Windows SDK and MSVC toolchain installed.

~~~powershell
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --locked --profile dist --target x86_64-pc-windows-msvc -p larp
~~~
