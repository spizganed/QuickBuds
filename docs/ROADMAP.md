# QuickBuds — Roadmap

The parked and unverified work. Finished work leaves this file. Protocol findings go in [OPPO-PROTOCOL.md](./OPPO-PROTOCOL.md).

**The north star is parity with HeyMelody.** Our own improvements come next, other models after that.

## Planned

- **Confirm more models.** The goal is about 100 models, or 80% of the list, confirmed. Today 52 are. Fix what the
  model tests and the issues report. A missing feature needs a snoop log and a screen recording
  ([PACKET-CAPTURE.md](./PACKET-CAPTURE.md#send-a-snoop-log-for-a-missing-feature)).
- **Protocol: keep `core/` and the facts ledger aligned.** Build a facts ledger that lists every command, push and
  feature against every model, with the gaps marked. Add each verified fact to `core/` and to
  [OPPO-PROTOCOL.md](./OPPO-PROTOCOL.md).
- **Soundcore extras:** Soundcore (`core/src/soundcore/`) already runs in both apps (Android, Windows, Linux, and macOS beta).
  Next: port the fit test and find how to turn HearID off (both need a capture of the Soundcore app).
- **Desktop (Tauri):** macOS is in beta. It needs a test by an owner.
- **Captures wanted:**
  - Buds push `0x050E` and answer `0x012C` (realme Air6, Air7 Pro and Air8): the layouts are unknown, so QuickBuds does
    not use them.
  - realme Buds Air8: announcement and tap sounds. `0x0132` belongs to the device manager. `0x0131` reads the AI
    translation setting (`0x0428`).

- **Features that read the buds and act on the phone.** Rule: no server and no vendor system app. Hide each one
  behind a model flag until an owner confirms it.
  - Head gestures: a nod answers a call and a shake declines it.
  - Neck health: needs a capture first.
  - Sleep detection, tap level, Spotify Tap and the camera tap.
  - Swift pair: a popup when the case lid opens.
- **More battery sources.** The BLE advertisement gives the case level when the link gives none or `0`. Left: the
  call-audio event, and the advertisement as the full battery source when another app holds the link. Captures
  wanted: the advertisement bytes of real buds.

## Parked

- **Other brands:** the order and the sources are in [BRANDS-PLANS.md](./BRANDS-PLANS.md). Soundcore is done; Samsung Galaxy Buds is next (`core/src/samsung/` is in progress).
- **Generic fallback (issue #22):** battery and connection state from Fast Pair and the standard battery service, for
  earbuds that QuickBuds does not know. Experimental, after the other brands.
  The Fast Pair Message Stream reader exists: it gives the battery when another app holds the earbuds (issue #18).
- **3D audio and high-quality audio tiles:** the connection manager holds the rule that turns one off when the other
  turns on, so a tile can use the same rule.

## Unverified

These work in code but no owner has confirmed them. They count as working until an issue says otherwise.

- realme Link data (noise control, gestures, wind noise) on the realme models that are not confirmed.
- The realme built-in EQ presets (Nature Balance, Bass Boost, Clear Vocals, Clear Bass) on the realme models that are not confirmed.
- Personalized ANC, the dual-connection device manager and the preferred device.

## Decided against — do not suggest again

- **A paid Apple Developer account.** No notarization and no channel that needs it. macOS ships as an ad-hoc signed DMG
  from the releases; the first start needs right-click › Open.
- **Any feature that needs a server.** Exception: the problem report's free Cloudflare Worker
  (`report-worker/`).
- **Firmware updates:** a failed flash can brick the buds. The firmware row points to HeyMelody.
- **Right-to-left languages:** they need a mirrored layout and a check of every custom-drawn view.
- **Widgets:** a lock-screen widget; a widget on/off switch; a widget larger than the launcher's padding
  (the host clips it).
- **Removed controls:** the fixed-level hold.
- **Smartspacer and other launcher plugins:** the notification, the widgets and the Quick Settings tiles cover
  quick access. A finished, tested pull request from a fork is welcome.
- **Removing the foreground-service notification:** Android 15 requires it for a `connectedDevice` service.
- **Slide up vs slide down:** the firmware maps the direction itself, as with HeyMelody.
- **Hearing profile:** the before / after preview (`0x040E 01` / `02`) and renaming (the date labels it).
- **HeyMelody features that need OPPO software:**
  - Voice wakeup (`0x14`, Breeno).
  - Voice commands (`0x19`, Chinese only).
  - Incoming-call voice control (`0x39`).
  - Meeting assistant (`0x34`).
  - Zen mode and white noise (server sound packs).
  - Personal dress (server skins).
  - AI translation, summary and clear call (ColorOS only).
- **Multi-conversation** (`0x042E`) and the **LE Audio action** (`0x0424`).
- **HeyMelody feature no model uses:** conversation mode (`smartCall`, `0x011D`).
- **HeyMelody pages with no value here:** Earphones Lab, Connection info (the status chip shows it),
  realme's "More functions", skins, guides, tutorials and diagnostics.
- **3D buds view** (the Aman-Kumar-Yadava fork's flat-drawn buds and case) and its Samsung / OnePlus
  look-alike styles: judged a poor prototype. Do not suggest it again.
- **Custom UI styles as a file** (import / export): built-in styles only.
- **A log on the main screen:** Dev tools owns logging.
