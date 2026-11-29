# ![](./assets/32x32.png) move

move (Multiple Objects Vault Efficiently) is a desktop app for organizing images, videos, and other files by date. It is built with Rust and [GPUI](https://gpui.rs/).

![move on macOS with source and target folders selected](./screenshot-mac.png)

Choose or drop a source folder and a target folder, then select **Move**. In **Settings**, edit the destination pattern using `{CREATED_YYYY}`, `{CREATED_MM}`, `{CREATED_DD}`, and `{FILE_NAME}`. The default is `{CREATED_YYYY}/{CREATED_MM}{CREATED_DD}/{FILE_NAME}`. Existing `dev.ssssota.move/config.json` settings are loaded automatically.

## Build and run

macOS and Windows are supported. Linux support and packages are temporarily paused pending a fix for an [upstream GPUI build issue](https://github.com/zed-industries/gpui/issues/12).

Install the stable Rust toolchain. On macOS, install Xcode or its Command Line Tools. On Windows, use the MSVC Rust toolchain and Visual Studio Build Tools with Desktop development with C++.

```sh
cargo run --locked
cargo test --locked
```

## Package a release

On Windows, GPUI needs `fxc.exe` to build release shaders. If the compiler is missing from `PATH`, set `GPUI_FXC_PATH` to its full path before running the release build. In PowerShell, substitute your installed Windows SDK version if it differs:

```powershell
$env:GPUI_FXC_PATH = "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.0.22621.0\x64\fxc.exe"
```

Generate the notices shown in **Settings → Licenses**, build the release binary, then run cargo-packager for your platform:

```sh
cargo install --locked cargo-about --version 0.9.3 --features cli
cargo about generate --locked -o assets/licenses.txt about.hbs
cargo install --locked cargo-packager --version 0.11.8
cargo build --release --locked
cargo packager --release --formats dmg
```

Use `dmg` on macOS or `nsis` on Windows. Installers are written to `dist/`.
