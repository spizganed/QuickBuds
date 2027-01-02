# Architecture

QuickBuds has five parts. This file shows how they connect and why. The wire format is in
[OPPO-PROTOCOL.md](./OPPO-PROTOCOL.md). The setting engine is in [FEATURE-SYNC.md](./FEATURE-SYNC.md).

## The parts

| Part | Folder | Language | Role |
|---|---|---|---|
| Core | `core/` | Rust | Frames, typed messages, commands, the setting engine, the model data and the OPPO driver. No I/O. One dependency: `serde_json`. |
| Android app | `app/` | Kotlin | Phone UI, Bluetooth link, service, widgets, tiles, notification. |
| Desktop app | `desktop-tauri/` | Rust, web UI | Windows, Linux and macOS (macOS: IOBluetooth through `src/bt_macos.m`). The link thread (`desktop-tauri/src/session.rs`) runs the core's driver. The Tauri window shows the UI from `desktop-tauri/ui/`. |
| Report Worker | `report-worker/` | JavaScript | Cloudflare Worker: problem reports, the daily count, the update check, the Discord digest, the public numbers (`/public/stats`, rebuilt by the cron every 3 hours). |
| Site | `docs/index.html`, `docs/site/` | HTML, JavaScript | GitHub Pages. It loads the releases (GitHub API), the model list (`models.json`) and the public numbers in the browser. No build step. |

The core has no Bluetooth code. Each platform shell owns the RFCOMM socket and passes bytes in and out.
This keeps the core testable without a device.

The OPPO driver (`core/src/oppo/driver.rs`) holds the whole protocol of one link: the init sequence, the replies and
pushes, the UI's commands and the setting engine. The shell gives it three inputs: the bytes it reads
(`on_bytes`), a UI command (`command`) and the clock (`tick`). The driver returns a list of `Effect`s: frames to
write, log lines, a changed `Snapshot`, settings to store. A wait between two frames is a step in the driver's
queue, so the driver never blocks. The shell calls `tick` at `next_wake` or sooner. Why: the same driver can run
behind a JNI call on Android, and every brand gets a driver of this shape (docs/BRANDS-PLANS.md). Every brand
driver implements `BudsDriver` (`core/src/driver.rs`, docs/CORE-API.md); the JNI bridge holds one for each brand.
The driver runs one UI command at a time. Commands that arrive during a command's waits go in one batch, and only
the last of several quick EQ picks is sent (`core/src/oppo/eq_logic.rs`).

The Android app has no protocol code of its own. It carries the core as a native library (`core-jni/`,
`libbuds_core_jni.so`), and the core drives every link (`protocol/RustDriver.kt`). `BudsConnectionManager` is the
shell: it owns the socket, gives the core the bytes and the UI commands (JSON), writes the core's frames and maps the
core's state JSON to its fields and listeners (`applyRust`). All core calls run on one thread. The core reads the
battery every 5 min and on the lid-close push. Its effects ask the shell to ring the phone (find phone), to skip the
reconnect after a lid close (`lidClose`), to read the case level from the BLE advertisement (`caseUnknown`), and to
show the fall notification (`fallen`, `FallAlert`). The desktop app ignores `fallen`: it has no notifications.
A link is ready when the buds send their first byte. `BudsService` and the UI see "connected" then, not when the socket
opens. A link with no byte in 8 s gives `silent` (`Watched` in `core/src/driver.rs`, one watch for every brand). Android
closes the socket, adds the service to the skipped ones and connects again with the other services. The desktop
ends the link and skips those buds in the rescan until the user taps Connect. Why: plain SPP `1101` opens on OnePlus
buds that never answer it.
Without the native library the app does not connect, so a phone build without the NDK cannot talk to buds.
Why one engine: a protocol fix goes into the core once and reaches Android and the desktop. A panic in the core is
caught in the bridge.
The connect picks the brand first (`Brand::detect` in the core, through `protocol/Brand.kt`: the service list, then
the name). Soundcore buds use the Soundcore driver (`core/src/soundcore/driver.rs`).
The connect saves the brand (`Brand.setLast`, `protocol/Brand.kt`). On a Soundcore link, `ModelCatalog.current` is null, and
`Rows`, `AncModes`, reports and the model test read the Soundcore state instead. The Soundcore driver keeps the raw
state packet and gives every setting as one JSON object (`state_json`, the `sc` key of the bridge state).
Each model is a table in `core/src/soundcore/models.rs`: the state packet field by field, the buttons, the sound
modes, the equalizer write and the settings. The driver adds the field lengths up for the offsets.
Why a table: OpenSCQ30 has 36 model files with the same parts in other orders; one generic driver and a table per
model keep each model to about 20 lines, and a test parses every recorded packet (`demo.rs`) with its table.
`applyRust` saves it and calls `onSoundcore`. The 4 Soundcore screens (`ui/Soundcore*Activity.kt`) repaint from it
and write with `soundcoreSet` (bridge command `sc`). Wire format: docs/SOUNDCORE-PROTOCOL.md.
The desktop app calls the core directly (`desktop-tauri/src/main.rs` re-exports `cmd`, `msg`, `wire` and the OPPO model data in `core/src/oppo/`).
On a Soundcore link the `snapshot` event has `brand` `soundcore` and the driver's `state_json` as `sc` (`soundcore_json` in `desktop-tauri/src/link.rs`).
The UI (`desktop-tauri/ui/app.js`) then shows the Equalizer, Gestures and Earbud pages as the Soundcore sections `sceq`, `scgest` and `scearbud`. They have the same rows and dialogs as the phone screens, and the Earbud page holds the dual connection.
A page changes its rows only when the row list changes. A new value changes the switch, the value text or the subtitle in place.
A write goes out as the command `sc` (`key`, `value`), `sc_reset` or `sc_device`. The driver changes its copy at once and a new snapshot follows. A sound mode write is the exception: the driver reads the state after it, and only the buds' `06 01` push or the state packet changes the mode. The Overview, the Hearing and the Test pages of the OPPO protocol are hidden or reduced on a Soundcore link.

Both apps decode a frame in one place: `buds_core::msg::decode` (`core/src/msg.rs`), with `core/src/oppo/protocol.rs` mapping each message to `Event` for `core/src/oppo/driver.rs`. The Dev tools log shows the core's text for each frame (`protocol/LogDecoder.kt`); a frame without that text is one the core does not decode.

One setting does not go to the buds. Buds whose bitmap lacks `0xEF03` cannot make 3D audio; the phone does.
`app/.../bluetooth/PhoneSpatial.kt` reads the Android `Spatializer` and writes an OPLUS audio parameter. Only OPPO,
OnePlus and realme phones have that spatializer, so the row shows only there. Why: the switch on the buds plays
nothing on other phones (OPPO-PROTOCOL.md section 18). The desktop app hides the row.
Phone-made 3D audio and high-quality audio exclude each other, as on the buds: one turns the other off after a dialog.

One request goes the other way: the buds ask the phone to ring. realme buds with the `findPhone` flag send `0x0502 05`
on a gesture. `app/.../bluetooth/PhoneRinger.kt` plays the default ringtone on the alarm stream and posts a
notification with a Stop action. Why: the ring needs a phone, so the desktop app has no Find phone row.

"Open app" (a gesture action on each row that offers Voice assistant) sets the gesture to function `0x03` and keeps an
app for that gesture. The buds then make Android send `VOICE_COMMAND`, which `app/.../ui/AssistantGestureActivity.kt`
handles once the user picks QuickBuds with "Always". The buds also push the gesture on the link (`0x0204 F1`: side,
gesture, function); the core gives it as the `gesture` effect. `AssistantGesture` waits up to 0.7 s for that push and
opens the app of that gesture. A gesture set to Voice assistant has no app: the command goes on to the next
`VOICE_COMMAND` handler. With no link (no push), the one app opens only when every voice assistant gesture has it.
Why: the intent names no gesture, but the push does, so each gesture can open its own app.

A connect tries `079A`, then `1107` (`Brand::services` in `core/src/driver.rs`; `desktop-tauri/src/bt.rs`). Plain SPP `1101` comes last,
and only when the buds' service list has neither. Why: some realme buds carry the protocol only on `1101`, while on
OnePlus and OPPO buds `1101` carries other frames (OPPO-PROTOCOL.md section 1).

A second link is a fallback. When another app holds `079A` (every try fails fast with `read ret -1`) and the buds' SDP
lists the Fast Pair Message Stream, `app/.../bluetooth/FastPairBattery.kt` opens that stream and passes its battery
messages (`protocol/FastPairStream.kt`) to the same listeners. A new connect or a Disconnect closes it. Why: on a
OnePlus phone the system holds `079A` and cannot be turned off (issue #18); the stream is the only other channel. A missing or `0` case level beside the normal link starts a 10 s BLE scan, at most once every 5 min. A bud that goes in or out of the case, a moved lid and a closing case start one too
(`bluetooth/AdvertCaseScan.kt`, `protocol/FastPairAdvert.kt`). Why: Google Play Services holds the stream, but the
advertisement is free to read. Was: a short stream read beside the link. Is: the scan only. The desktop app has no fallback.
With no fresh scan level, a `0` case level shows the last real level of these buds (kept per address). The core's driver keeps the same rule (`Settings::case_level`); the desktop keeps the level per address in `settings.json`. The Android app gives the core the scanned level too (`case_stand_in`), with the same 5 min rule. Why: the buds
report `0` while no bud sits in the open case (issue #47).

## The model data

`app/src/main/assets/models.json` lists every model. Each entry has the id, the name, the commands the buds accept,
and per-model flags (for example `seqless`, `gameConfirm`, `noFind`). Code reads an entry only through
`protocol/ModelProfile.kt` and its Rust twin `core/src/oppo/profile.rs`. A new key goes there once. Code never
tests a model name. A new model needs only a new entry ([ADD-A-MODEL.md](./ADD-A-MODEL.md)). The Worker imports the
same file to accept a report only for a known model.

## From a button to the buds and back

1. The user taps a control. The UI calls `setFeature(id, on)` on the connection manager (Android) or sends a
   `Cmd` to the link thread (desktop). The screens, the widgets and the tiles take this one path. The manager picks
   the command, the restart and the coupled switch (3D audio and high-quality audio).
2. Game mode (`Cmd::LowLatency`) and Hi-Res (`Cmd::Hires`) go through the engine in `FeatureSync`
   (`core/src/feature_sync.rs`). It shows "Applying" and sends the first write. The control does not move.
   The buds ack each write with a status. The next write goes out after status 0. The engine confirms the setting
   by a status read, a push from the buds, or the ack alone. The model entry in `models.json` can change the way
   (`gameConfirm`). The engine emits `changed`, and the UI shows the new value. A refusal or a missing answer
   shows a toast that names the setting.
3. The other switches write directly in the driver (`core/src/oppo/driver.rs`): `Cmd::Features` (3D audio,
   hearing, auto play/pause, wind noise and the rest), `Cmd::BassWave` and `Cmd::Dual`. Each sends the feature write,
   then a status read (`Cmd::Dual` also sends the phone state). The ack with status 0 applies the value, and the
   status read has the last word.
4. On desktop, a tap moves the switch at once. The game mode switch keeps the tapped value for 2.5 s or while its
   engine operation runs (`S._llHold` in `desktop-tauri/ui/app.js`), so an older snapshot does not flip it back.
   After that the buds' report sets it.

The buds are the only source of truth. The app is a remote control.

An OPPO write never changes the driver's state when it is sent. For the switches, the EQ, the bass level, the game
sound type, the 3D audio type, the head gesture type and the tap level, the buds' ack with status 0 applies the value
(a second write before the ack replaces it). The read after the write, sent when the buds list it, or a push then
has the last word. A non-zero status keeps the old value. A refused `0x0403` write gives the same notice as
a refused engine operation. The noise control mode follows the same rule. The buds' push `03` or the read `0x010C`
after the write's reply sets the mode. A level is kept only when the reply has status 0 or a noise cancelling push
comes, so a refused level does not name the next plain "noise cancelling" report. The Android widget store
(`WidgetStateStore`) gets the mode only from that report (`BudsService.onAncModeState`). The main screen, the
notification, the widgets and the tiles read the store, and the desktop windows read the snapshot. Each keeps the
old mode until the buds report the new one. While a mode write is not settled, the core also gives the pick as
`ancPending` (`noise_pending` in `Common`). Every control shows `ancPending ?: anc`. It clears on the read-back after the
last reply, on a refusal, on no answer in `ACK_MS`, and on a link change. The last-mode save and "on connect" use only
`anc`. The alert volume follows the write's ack and the read after it.
"Noise control on connect" runs once for each Bluetooth connect of the buds, not for each RFCOMM link. The app
closes its own link when the phone locks and when a socket fails, and the buds stay connected. On Android,
`KeepAliveReceiver` marks the connect on `ACL_CONNECTED` (classic transport). `BudsService` applies the mode on the
next mode report. On the desktop, `session.rs` keeps the buds that got it in this connect. They leave that set
when the system reports no link to them. The last mode is saved only from a mode the buds reported.

Test my earbuds saves the value of each setting before it changes it, and forgets it when the buds confirm it again. The restore that sets them back belongs to the
app, not to the test screen: `ModelTestRestore`, started by `BudsService` when a link is ready, and by the screen
when a test ends. On the desktop, `modeltest.rs` runs it on the link's `Effect::Ready`, after the status reply. A lost link ends the
restore, and the next link starts it again. `core/src/modeltest.rs` decides both apps' next write, wait, refusal and
restore (on Android through `TestEngine`). The app gives it a look at the buds every 100 ms and does what comes back. The
step lists and the steps with the person are in each app. An EQ preset that neither the built-in list nor the buds' custom list
has is never sent.

## Main flows

### Connect (Android)

1. `KeepAliveReceiver` sees an audio profile connect. `BudsDevice` picks the paired device that is the buds: a model
   picked by hand, else earbuds connected now, else the address saved last. A smart band or a watch is not earbuds.
2. `BudsConnectionManager.connect` opens the RFCOMM socket with the OPPO SPP UUID.
3. `onLinkUp` starts the init sequence on its own thread: handshake, product id, broadcast codes, then the
   notification registration.
4. Reads follow, and only for commands that the model lists (`Capabilities`): status, ANC, battery, wearing, gestures,
   spatial type, codec, game sound. Models with the batch command get these reads in one frame.
5. Replies arrive as frames. `core/src/wire.rs` reassembles them, `core/src/msg.rs` turns them into typed messages, and `core/src/oppo/driver.rs` updates its state and emits effects. The manager tells its listeners:
   `BudsService` (notification, chip), the activities, the widgets and the tiles.
   `core/src/oppo/driver.rs` reads the battery (`core/src/cmd.rs`) every 5 min while the link is up, and when the lid closes.
   Some buds push no case change (issue #47). Both Android and the desktop run this driver logic.
   Every brand reports levels to `BudsService.onBattery`. `LowBatteryWarner` decides there when to warn: the lower
   earbud against the user's threshold, once per discharge. It warns again only after the level rose 5 % above the
   threshold, and not while the earbud charges. `LowBatteryAlert` shows the notification and
   plays the sound on the media stream, so the earbuds play it.
   A connect clears the stored wear state. The wear query or the next wear event sets it, because some buds
   (T300) have no wear query and report wear only on a change.
6. A link that drops without our request reconnects with growing delays (8 tries; a new connect or a link that lived 30 s resets the count). The service parks when the link is idle.
   A locked screen puts the service to sleep: it closes the link and keeps the last levels. The unlock reconnects.
   Why: a held link costs battery. Four options need the buds' events on a locked phone, so each one keeps the link up:
   Smart auto-pause, Find my phone, the low battery warning and the lost earbud alert (`BudsService.needsLink`).
   Find my phone and the lost earbud alert are switches on the buds: the service reads their last reported state.
   Sleep, wake and park go to the report log.

The desktop link thread (`desktop-tauri/src/session.rs`) runs the core's driver, which has the same sequence and the same rules.

### A setting change

See "From a button to the buds and back". A write that restarts the link (Hi-Res, power saving, codec)
waits for the first report after the reconnect.

### A problem report

1. The user fills the form (`ReportActivity` on Android, the Feedback page on desktop).
2. `ProblemReport` builds the log: a header, the packet log and the app's own warnings. It removes Bluetooth
   addresses and device names before the log leaves the phone.
3. The app posts JSON to `/report` on the Worker.
4. The Worker checks the model, the description and the log, and limits one sender to 5 reports an hour.
   It stores the report in D1.
5. A cron runs every 15 minutes. It puts each new report on a queue. The queue consumer posts one Discord message
   for each report.
6. The developer reads the report on the Worker page with the read key and sets its status in D1.

### The desktop tray panel

A left click on the tray icon opens the quick panel. A right click shows a menu: Quick access, Open QuickBuds, Quit. On Windows and macOS a double click opens the app. On Windows the panel uses a transparent window without Acrylic (`desktop-tauri/src/main.rs`), and the page tints itself (`desktop-tauri/ui/app.css`). On Linux a layer-shell
compositor pins it to a screen corner. App settings › Panel corner picks the corner, or Automatic: the half of the
screen with the click point the tray host sent. On Linux, a host that sends no point (0, 0, or a right click before
any left click) gets the top right. On Wayland only the bar knows where the icon is: an app cannot read the pointer
or the bar edge. The hosts that send `Activate(0, 0)` are the Quickshell bars (Noctalia, DankMaterialShell), and their
bar is at the top by default. KDE, GNOME and Waybar send the point. Why the setting: a bar can sit on any edge
(issue #46, report #232).
Each click goes to the log as `TRAY CLICK` with the point or "no position".

### The desktop connect popup

App settings › Connection popup (`connect_popup`, experimental, off by default) shows a card at the bottom centre of the work area when earbuds connect, as the phone's popup does.
The "popup" window (`desktop-tauri/src/popup.rs`) has no focus, no taskbar entry and a transparent margin around the card.
The link thread (`session.rs`) asks for it once per Bluetooth connect: on the same edge as "Noise control on connect"
(a lost link or the earbud test is no new connect), when the link is ready and the buds have reported a battery level.
A link lost after the buds report the lid closing ends the connect: Windows lists the buds as connected for some seconds
after, so the rescan alone missed it. Buds that were connected when the app started get no popup on their first link.
It does not show over a main window that is visible and has the focus. The page shows the left bud, the case and the right bud
(glyph, level, name) with the model name centred below, as `ConnectPopup.kt` does. On the desktop it closes after 4 s, on the phone after 6 s (the pointer on the card holds the timer) and opens the main window on a click.

### The Windows 11 Quick Settings card

The "qs" window (`desktop-tauri/src/qs_card.rs`) shows a small card next to the Quick Settings flyout (Win+A).
The card shows the device name, the link state, the codec, the battery, the noise modes and the noise cancelling levels.
The page is `index.html?view=qs` (`buildQs` in `desktop-tauri/ui/app.js`). It reads the same snapshot as the panel and the main window.
App settings › Show above Quick Settings turns it on (off by default). Only Windows 11 (build 22000 or later) shows the row.
App settings › Windows 11 style (on by default) draws it as a card of the flyout: the flyout's tiles, the shell theme and the
shell accent (`AccentPalette`). Off, it has the app's own look.

The flow:
1. At start, a thread sets out-of-context WinEvent hooks for show, hide, location change, cloak and uncloak.
2. Each event of a window goes through a check of the window class, the process image and, on builds before 24H2, the thread description. The flyout title is localized, so the check does not use it.
3. When the flyout is open, the card takes the panel's x and width and the scale of the flyout's monitor. On 26H2 the flyout
   window (`ControlCenterWindow`) is as tall as the work area; its window region is the panel plus a margin (12 px at the
   sides and bottom, 8 px at the top). The region changes with no window event when the media card comes in, so the card
   checks the region every 100 ms while it shows. Older flyouts have no region: their `DWMWA_EXTENDED_FRAME_BOUNDS` is the panel.
   The card window has an invisible 7 px frame on three sides (its shadow); the card grows by it.
4. The card goes 12 px above the flyout. With no room above (a taskbar at the top), it goes below.
5. The card slides with the flyout as one of its cards: the same offset at the same time, from points filmed on 26H2
   (`IN_CURVE`, `OUT_CURVE`). It sits right under the taskbar in the z-order, so the taskbar and the flyout cover it where
   it passes behind them. From its creation and between opens it waits behind the taskbar, still shown: WebView2 draws nothing for about 200 ms
   after its window shows. Windows sends the flyout's hide only at the end of its slide out, so while the card shows, a
   loop reads the state of Esc, the Windows keys and the mouse buttons (GetAsyncKeyState, every 8 ms, no input hook):
   a press of one of them, a button outside the flyout and the card, starts the slide out. If the flyout is still open after that (Esc on one of its pages goes back), the card comes back in. With
   Animation effects off, nothing slides.

The card window has `WS_EX_NOACTIVATE` and shows with `SWP_NOACTIVATE`, so a click on the card does not take the focus from the flyout.
If the flyout closes all the same, the card stays until the mouse button is up, so the click completes.
DWM gives the window the 8 px round corners of the Windows 11 flyouts. The Acrylic is the accent policy of
`SetWindowCompositionAttribute`: the system backdrop draws a flat colour while its window is inactive, and the card never
activates.

### A crash report

Android: an uncaught-exception handler (`QuickBudsApp.kt`) writes the stack trace and the log. The next start shows it once
with Send. Desktop (`desktop-tauri/src/crash.rs`): each log line also goes to `log.txt` in the settings folder. A panic writes
its message to `crash.txt`. On Linux and macOS a fatal signal writes its name there too, with `write` only. At the next start a
non-empty `crash.txt` and the old `log.txt` become `crash-<time>.txt`. On macOS the record also gets the exception and the
crashed thread's frames from the system's `.ips` crash report (image names, no paths). ReportCrash can write the `.ips`
after the app is open again: Send looks again with the time of `crash.txt` and updates the saved file. Our binary is stripped,
so its frames show `+0x<imageOffset>`, and the record names the image's arch, UUID and base. To decode them, take
`QuickBuds<version>-macos-dSYM.zip` of the release with that UUID (`dwarfdump --uuid QuickBuds.dSYM` shows it) and run
`atos -arch <arch> -o QuickBuds.dSYM/Contents/Resources/DWARF/quickbuds -l 0x100000000 <0x100000000 + imageOffset>...`
(the offset counts from the image base; the binary's `__TEXT` starts at 0x100000000). The main window opens, also after a `--tray` start,
and offers Send. The report goes to the Worker with `crash` set, so the model check does not apply.
Why: the desktop log lives in memory, and a crash lost it. A log file and a marker survive every crash. A clean exit, a
logout or a kill leaves `crash.txt` empty, so they show no dialog.

### The daily count and replies

Once a day the app posts its platform, version and random install ID to `/ping`. The Worker counts the install.
If the developer wrote a reply to a report of that install, the answer carries it. The app stores it, shows it once,
and sends its id in `ack` on the next ping. The Worker marks the reply as seen only then.
The user can turn the count off in Settings.

### The update check

1. The app asks `/latest` on the Worker, not GitHub. This saves the 60 requests an hour that GitHub gives one IP.
2. The Worker answers from the edge cache for 5 minutes. On a miss it asks GitHub and keeps the fields the apps need.
   It stores the last good answer in KV, and writes KV only when the release changes.
3. If the Worker fails, the app asks GitHub directly.
4. Android needs the `.apk` asset in the release. It downloads the file and opens the system installer through a FileProvider. The user confirms.
5. Desktop picks the file for its system and checks `SHA256SUMS`. An installed Windows copy (`unins000.exe` beside
   the program) runs `-windows-x64-setup.exe` with `/VERYSILENT`: the installer replaces the program, updates the
   uninstall entry and starts the new version. A portable Windows copy (`-windows-x64.zip`) and the Linux AppImage
   (`-linux-x64.AppImage`) replace their own program. On Linux only an AppImage replaces itself. A Linux build that is
   not an AppImage, or a program in a folder it cannot write to, opens the release page instead.
6. Beta channel (switch "Beta versions"). Until the user sets it, it is on in a beta build and off in a stable build. A beta is a GitHub pre-release with a tag like
   `v6.4.0-beta.1`. With the switch on, the app asks the GitHub release list and takes the highest version,
   pre-releases included. The Worker `/latest` answers only stable releases, so the beta path skips it.
   The order is `6.3.0` < `6.4.0-beta.1` < `6.4.0-beta.2` < `6.4.0`.
7. Back to stable. Android blocks a lower `versionCode`, so a beta install stays until the next stable release.
   `versionCode` comes from `versionName` (`app/build.gradle.kts`): a beta gets a code below its own stable.
   Desktop has no such block: with the switch off, a beta build offers the latest stable release at once.

## Rules that keep the parts in step

- A protocol change updates `core/` (`cmd.rs`, `msg.rs`) and OPPO-PROTOCOL.md together. The Android app has no copy.
- Docs change in the same commit as the code.
- Which rows show, and which ids `0x010D` asks, is one rule set: `protocol/RowRules.kt` and its port
  `core/src/oppo/row_rules.rs`. Every screen, widget and tile asks it. Both run `testdata/row_fixtures.json`.
- A new user-visible string needs all 26 locales. `scripts/check-locales.py` checks this.
- A change to `models.json` needs `npx wrangler deploy` in `report-worker/`. Else the Worker rejects reports for the new model.
