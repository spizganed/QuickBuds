# Brand plans

QuickBuds adds a brand only when the open source community has already worked out its protocol.
The project does not reverse-engineer a new brand and does not buy earbuds for it.
Each brand driver names its sources here and in the README credits.

## Plan

The order goes from the quickest and easiest brand to the slowest and hardest. It weighs how complete and
active the open source work is, its licence, the transport (RFCOMM without root is easy), and the market share
(Omdia, Q2 2026: Apple 20.5 %, Xiaomi 10.4 %, Samsung 6.7 %, Huawei 6.2 %, OPPO 5.0 %). One brand can have
more than one project: each one adds models or features.

0. **Anker Soundcore** (done): OpenSCQ30.
1. **Samsung Galaxy Buds:** GalaxyBudsClient, Gadgetbridge, BudsLink.
2. **Sony:** mos9527/SonyHeadphonesClient, Plutoberth/SonyHeadphonesClient, Gadgetbridge, BudsLink.
3. **Nothing and CMF:** something-x, nada, EarA, Gadgetbridge, BudsLink.
4. **Huawei and Honor:** OpenFreebuds, Gadgetbridge.
5. **Xiaomi and Redmi:** Gadgetbridge, BudsLink, redmi-buds-linux, MibudsControllerforLinux.
6. **Bose:** bosectl, based-connect, Gadgetbridge, BudsLink.
7. **Qualcomm GAIA brands** (Moondrop, EarFun, Haylou, UGREEN, Baseus, SOUNDPEATS, 1MORE, Sennheiser):
   Gadgetbridge, momentum4-control, BudsLink. One shared frame layer serves all of them.
8. **QCY:** OpenQCY-Desktop, OpenQCY.
9. **Apple AirPods and Beats:** LibrePods, MagicPodsCore, BudsLink.
10. **JBL:** JblTray.
11. **Google Pixel Buds:** pbpctrl, opencontrolpixelbudspro2.

No open source protocol work is known for boAt, Noise, vivo and iQOO, Jabra earbuds, Marshall and Skullcandy.
They wait.

## Why this order

- **Samsung:** one protocol for all Buds models over RFCOMM, and a large, active source. The port has the same shape
  as the Soundcore port.
- **Sony:** popular, with MIT sources. It has two protocol versions and many flags for each model, so it takes longer.
- **Nothing and CMF:** a small protocol with MIT sources. The projects are small.
- **Huawei and Honor:** a complete GPL-3.0 source, but in Python and for the desktop only.
- **Xiaomi and Redmi:** the second brand by market share. The sources are small, and the buds need an
  authentication step.
- **Bose:** a clean MIT source, tested mostly on headphones. Some earbuds have only the BMAP service.
- **Qualcomm GAIA brands:** each brand is small, but one frame layer unlocks many low-cost models.
- **QCY:** the protocol changes with the chip (BLE or JieLi RCSP).
- **Apple:** the largest share, but Android needs root for L2CAP, except on a few phones. The battery from the BLE
  advertisement needs no root.
- **JBL:** the open work covers one model.
- **Google:** Android already has Pixel Buds settings, and the protocol needs a protobuf stack.

## Projects

| Project | Brands | Licence |
| --- | --- | --- |
| [OpenSCQ30](https://github.com/Oppzippy/OpenSCQ30) | Soundcore | GPL-3.0 |
| [GalaxyBudsClient](https://github.com/timschneeb/GalaxyBudsClient) | Samsung | GPL-3.0 |
| [mos9527/SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient) | Sony | MIT |
| [Plutoberth/SonyHeadphonesClient](https://github.com/Plutoberth/SonyHeadphonesClient) (archived) | Sony | MIT |
| [something-x](https://github.com/SoaOaoS/something-x) | Nothing, CMF | MIT |
| [nada](https://github.com/chukfinley/nada) | Nothing, CMF | MIT |
| [EarA](https://github.com/oneydef/EarA-linux) | Nothing, CMF | GPL-3.0 |
| [OpenFreebuds](https://github.com/melianmiko/OpenFreebuds) | Huawei, Honor | GPL-3.0 |
| [redmi-buds-linux](https://github.com/creeperkafasi/redmi-buds-linux) | Xiaomi, Redmi | MIT |
| [MibudsControllerforLinux](https://github.com/HansZC/MibudsControllerforLinux) | Xiaomi, Redmi | MIT |
| [bosectl](https://github.com/aaronsb/bosectl) | Bose | MIT |
| [based-connect](https://github.com/Denton-L/based-connect) | Bose | GPL-3.0 |
| [momentum4-control](https://github.com/f3Y0/momentum4-control) | Sennheiser | MIT |
| [OpenQCY-Desktop](https://github.com/GiorgioRafael/OpenQCY-Desktop) | QCY | MIT |
| [OpenQCY](https://github.com/HttpKiwi/OpenQCY) | QCY | unclear: facts only |
| [LibrePods](https://github.com/librepods-org/librepods) | Apple, Beats | GPL-3.0 |
| [MagicPodsCore](https://github.com/steam3d/MagicPodsCore) | Apple, Beats | GPL-3.0 |
| [JblTray](https://github.com/emperorbug46/JblTray) | JBL | MIT |
| [pbpctrl](https://github.com/qzed/pbpctrl) | Google | Apache-2.0 |
| [opencontrolpixelbudspro2](https://github.com/tedsluis/opencontrolpixelbudspro2) | Google | AGPL-3.0 |
| [Gadgetbridge](https://codeberg.org/Freeyourgadget/Gadgetbridge) | many | AGPL-3.0 |
| [BudsLink](https://github.com/maniacx/BudsLink) | many | GPL-3.0 |

[PairFree](https://github.com/Omega-Destroyer/PairFree) (GPL-3.0) covers 17 brands. Its Jabra, Sennheiser,
SOUNDPEATS, 1MORE, EarFun, Cambridge Audio, Skullcandy and JBL data come from its own study of the vendor apps.
Such a fact counts only when a second project agrees.

## Rules

- A fact from a source gets a link to that source in the driver and in OPPO-PROTOCOL.md.
- Code copied from a source keeps its copyright note and its licence in the file header.
- Gadgetbridge code is AGPL-3.0. GPL-3.0 section 13 allows a combination with it. A file copied from it keeps
  its AGPL note, and the README credits name it. The AGPL's network clause adds nothing here: no copied code runs
  on a server.
- An owner of the earbuds confirms each model with the model test before it counts as confirmed.

## State

- Soundcore: `core/src/soundcore/` (framing, common packets, a table per model, a sans-IO driver). Models: every
  OpenSCQ30 model except the A3116 speaker, 40 in all. A tester's Space A40 (A3936) works; the others come from
  OpenSCQ30's recorded packets. Android finds Soundcore buds by the vendor service
  `0cf12d31-fac3-4553-bd80-d6832e7xxxxx` or a name that starts with "soundcore", and the Rust engine drives them.
  The settings each model has: [SOUNDCORE-PROTOCOL.md](./SOUNDCORE-PROTOCOL.md). The desktop app connects to them
  too (Windows, Linux).
- Samsung: `core/src/samsung/` (framing, the status and extended status layouts, a table of 13 models, a sans-IO
  driver: noise control, low latency, equalizer preset, find my earbuds). Sources: GalaxyBudsClient and Gadgetbridge
  (facts only). Wire format: [SAMSUNG-PROTOCOL.md](./SAMSUNG-PROTOCOL.md). No shell detects Galaxy Buds yet: the
  brand joins `Brand::ALL` with its pages. No owner has tested it.
