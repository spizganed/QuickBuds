# Build the desktop app

The same code builds on Linux, Windows and macOS. You need Rust (stable, from [rustup.rs](https://rustup.rs)).

- **Linux:** also BlueZ and the development packages below.
- **Windows:** rustup's default MSVC toolchain needs the Visual Studio C++ Build Tools; rustup offers them. The app needs the WebView2 runtime. Windows 11 has it.
- **macOS (12 or newer):** the Xcode command line tools (`xcode-select --install`). `build.rs` compiles the IOBluetooth
  bridge `src/bt_macos.m`. The first connect asks for Bluetooth access (`Info.plist`).

| Distribution | Packages |
|---|---|
| Arch | `base-devel dbus gtk3 webkit2gtk-4.1 libayatana-appindicator librsvg openssl` |
| Debian / Ubuntu | `build-essential pkg-config libssl-dev libdbus-1-dev libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev` |

```bash
git clone https://github.com/spizganed/QuickBuds.git
cd QuickBuds/desktop-tauri
cargo test
cargo install tauri-cli --version "^2" --locked
cargo tauri dev
```

Pair the earbuds in the system's Bluetooth settings first. The app connects to them once their audio is
connected. Icons, strings and `models.json` come from the Android app at build time, so the two apps never
hold separate copies.

## Release files

`scripts/desktop-dist.sh <version>` builds the Windows zip and the Linux AppImage into the folder dist in desktop-tauri, on
Linux. The Windows exe is cross-built with `cargo-xwin`. It needs `cargo install cargo-xwin`,
`rustup target add x86_64-pc-windows-msvc`, clang, lld, llvm, `zip` and podman. The Linux build runs in the image
of `scripts/desktop-build.Containerfile` (Ubuntu 24.04, tauri-cli). With `QB_NATIVE=1` it builds Linux without
podman, on the current system. With `QB_APPIMAGE_ONLY=1` it builds the AppImage only.

`cargo tauri build --bundles appimage` makes the AppImage. It has WebKitGTK inside, so the AppImage needs no distro
packages. The AppImage updates itself: the updater replaces the file in `$APPIMAGE`.
From the phone, `gh workflow run Build -f appimage_only=true` builds the AppImage only.

The Windows installer `QuickBuds<version>-windows-x64-setup.exe` comes only from the Build workflow. Its
`windows-installer` job compiles `packaging/windows/quickbuds.iss` with Inno Setup 6 on a Windows runner, around the
`quickbuds.exe` of the zip. The installer is per user (`%LOCALAPPDATA%\Programs\QuickBuds`) and needs no
administrator rights. The `AppId` in the script must not change: with it, a new installer updates the installed copy.
An uninstall by hand asks if it also deletes the settings. The answer "No" is the default.
`scripts/installer-art.sh` makes the installer art and `desktop-tauri/icons/` from the launcher icon of the phone app.

The macOS DMG comes only from the Build workflow (job `macos`): `tauri build --target universal-apple-darwin --bundles dmg`
on a macOS runner gives one app for Apple silicon and Intel, `QuickBuds<version>-macos.dmg`. The bundle settings for macOS
are in `tauri.macos.conf.json`, so the Linux and Windows bundles do not change. The app is ad-hoc signed, not notarized:
macOS asks once before the first start. The macOS app does not replace itself; the update page opens the release page. The
job also keeps line tables in a dSYM for both arches (artifact `macos-dsym`, `QuickBuds<version>-macos-dSYM.zip`; the shipped
binary stays stripped). Attach it to the release: crash reports need it to decode our frames (see ARCHITECTURE.md, A crash report).
