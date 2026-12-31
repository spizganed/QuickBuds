<div align="center">

# QuickBuds

**Control your earbuds without the vendor app.**

OnePlus · OPPO · realme · DIZO · Soundcore

Android · Windows · Linux · macOS

[![Stable](https://img.shields.io/github/v/release/spizganed/QuickBuds?label=stable&color=3DDC84)](https://github.com/spizganed/QuickBuds/releases/latest)
[![Beta](https://img.shields.io/github/v/release/spizganed/QuickBuds?include_prereleases&label=beta&color=7c8cff)](https://github.com/spizganed/QuickBuds/releases)
[![Downloads](https://img.shields.io/github/downloads/spizganed/QuickBuds/total?color=blue)](https://github.com/spizganed/QuickBuds/releases)
[![Website](https://img.shields.io/badge/Website-QuickBuds-7c8cff)](https://spizganed.github.io/QuickBuds/)
[![Discord](https://img.shields.io/badge/Discord-Chat-5865F2?logo=discord&logoColor=white)](https://discord.gg/pvsnEf9TrZ)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support-FF5E5B?logo=kofi&logoColor=white)](https://ko-fi.com/spizganed)

<img src="docs/images/hero.png" width="800" alt="QuickBuds on a phone and on a PC">

<img src="docs/images/extras.png" width="800" alt="The tray panel on the PC and the home screen widgets">

</div>

QuickBuds is an open-source app for OnePlus, OPPO, realme and DIZO earbuds and for 40 Soundcore earbuds and
headphones. It replaces HeyMelody, realme Link and the Soundcore app, on the phone and on the PC.
It shows only the controls your model has. The phone has home screen widgets and Quick Settings tiles.
The PC has a tray icon. It is a hobby project. You can support it on [Ko-fi](https://ko-fi.com/spizganed).

## Install

Pair your earbuds in the system's Bluetooth settings first. QuickBuds connects to paired earbuds. It does not pair them.

- **Android 8 or later:** install `QuickBuds<version>.apk` from the [latest release](https://github.com/spizganed/QuickBuds/releases/latest). Allow the Bluetooth permission when the app asks.
- **Windows 10 or 11:** run `winget install spizganed.QuickBuds`, or run `QuickBuds<version>-windows-x64-setup.exe` from the [latest release](https://github.com/spizganed/QuickBuds/releases/latest). The installer needs no administrator rights and adds QuickBuds to the Start menu. For a portable copy, unzip `QuickBuds<version>-windows-x64.zip` and run `quickbuds.exe`.
- **Linux (x64, any distribution):** run this command. It needs `curl` and no administrator rights. Without BlueZ (the Bluetooth service), it asks to install it.

  ```sh
  curl -fsSL https://raw.githubusercontent.com/spizganed/QuickBuds/main/scripts/install-linux.sh | sh
  ```

  The Arch package, BlueZ per distribution, other ways and how to remove it: [INSTALL-LINUX.md](./docs/INSTALL-LINUX.md).

- **macOS 12 or later:** download `QuickBuds<version>-macos.dmg` from the [releases](https://github.com/spizganed/QuickBuds/releases) and drag QuickBuds into Applications. The app is not notarized: the first start needs right-click › Open.

The apps update themselves from the GitHub releases. The GitHub releases are the only official downloads.
An APK from another site is genuine only with this signing certificate (SHA-256, see `apksigner verify --print-certs`):
`9ae0ea888079cbd86af5a24391cd351af4a81fc04ebe9bd8429074c736249f61`

## Supported earbuds

QuickBuds knows all 140 models of the HeyMelody and realme Link lists, and most of them work. A feature that does not work on your model is a bug: send a report from the app, open an [issue](https://github.com/spizganed/QuickBuds/issues) or write on [Discord](https://discord.gg/pvsnEf9TrZ).
It works on any Android phone, not only on OnePlus, OPPO and realme phones.
The full list, with the features owners tested: [MODELS.md](./docs/MODELS.md).
QuickBuds also controls 40 Soundcore earbuds and headphones, on Android and on the PC ([SOUNDCORE-PROTOCOL.md](./docs/SOUNDCORE-PROTOCOL.md)).
The next brands and their open source projects: [BRANDS-PLANS.md](./docs/BRANDS-PLANS.md).

## Features

Battery and wear, noise control, equalizer, high-quality audio, 3D audio, low latency, gestures, dual connection,
find my earbuds, hearing test and fit test. Widgets, tiles and a battery notification on the phone. A tray panel on the PC.
Three styles on the phone (Material, Pixel art, Glass), one more on the PC (QuickBuds; Material on the phone and Glass on the PC by default), many themes, 27 languages. All of it: [FEATURES.md](./docs/FEATURES.md).
Tasker, MacroDroid and Automate can change earbud settings: [AUTOMATION.md](./docs/AUTOMATION.md).

## Help and reports

- Something does not work? Send a report from Settings › Feedback. No GitHub account is needed.
- A feature is missing? Only a Bluetooth snoop log of the vendor app can add it. How: [REPORTING.md](./docs/REPORTING.md).
- Want to follow a bug or discuss it? Open a [GitHub issue](https://github.com/spizganed/QuickBuds/issues).
- Want it more private? Write to me on [Discord](https://discord.gg/pvsnEf9TrZ). Other owners are there too.

## Privacy

Once a day, the app sends its platform, its version and a random install ID. The app sends no earbud data.
Details and how to turn it off: [PRIVACY.md](./docs/PRIVACY.md).

## For developers

- [CONTRIBUTING.md](./docs/CONTRIBUTING.md): build, tests, translations and the rules.
- [OPPO-PROTOCOL.md](./docs/OPPO-PROTOCOL.md): the OPPO, OnePlus and realme wire format, each claim with its source.
- [SOUNDCORE-PROTOCOL.md](./docs/SOUNDCORE-PROTOCOL.md): the Soundcore wire format, ported from OpenSCQ30.
- [ROADMAP.md](./docs/ROADMAP.md): the plan and the features decided against.
- [PACKET-CAPTURE.md](./docs/PACKET-CAPTURE.md): how to capture the earbuds' traffic.

Everything to build and release QuickBuds is in this repository, except the signing key.

## Credits

The OPPO, OnePlus and realme protocol in [OPPO-PROTOCOL.md](./docs/OPPO-PROTOCOL.md) comes from my own Bluetooth captures and
device tests, hundreds of user reports, and the vendor apps and firmware, studied for interoperability only. In the first days I also used
[OppoPodsManager](https://github.com/Zhaoyi-ya/OppoPodsManager), [OppoPods](https://github.com/Leaf-lsgtky/OppoPods) and
[Pods-Protocol-Reverse-Engineering](https://github.com/Star-ZER0/Pods-Protocol-Reverse-Engineering) as a reference.

The PC app uses [Tauri](https://tauri.app) and
[tray-icon](https://github.com/tauri-apps/tray-icon). Fonts: [Doto](https://github.com/oliverlalan/Doto) and
[Google Sans Flex](https://github.com/googlefonts/googlesans-flex) (SIL Open Font License 1.1).
The Soundcore support is a port of [OpenSCQ30](https://github.com/Oppzippy/OpenSCQ30) by Kyle Scheuing (GPL-3.0).

## The future of QuickBuds

I plan to maintain QuickBuds for years. If I ever forget about it or stop maintaining it, everything you need to continue is
here: the full code, the [protocol documentation](./docs/OPPO-PROTOCOL.md) and the [model data](./docs/MODELS.md).
Feel free to fork it and build on it. Only the signing key is not in the repo, so a fork signs its builds with its own.

Want to help maintain it? Write to me on [Discord](https://discord.gg/pvsnEf9TrZ).

## License

Copyright (C) 2026 spizganed

QuickBuds is under the GNU General Public License v3.0 or later. Everyone can use, study, change and share
QuickBuds under this licence. It has no warranty. See [LICENSE](./LICENSE).

Code copied from another open source project keeps its copyright note and its licence. The credits list
each of these projects. Contributors keep the copyright of their work and license it under the same GPL.

QuickBuds is an independent project. It is not affiliated with OnePlus, OPPO, realme, HeyTap or their
affiliates. Those companies do not endorse or sponsor it. OnePlus, OPPO, realme, HeyMelody and the earbud
model names are trademarks of their owners. This text uses them only to say which devices the app works
with. The project studied the protocol only to make these earbuds work with this app.

## Star History

<a href="https://www.star-history.com/?repos=spizganed%2Fquickbuds&type=date&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=spizganed/quickbuds&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=spizganed/quickbuds&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=spizganed/quickbuds&type=date&legend=top-left" />
 </picture>
</a>
