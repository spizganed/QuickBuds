# Core API

`core/` (`buds-core`) is the portable protocol library. It holds one driver for each brand, the model data and
one brand-neutral feature model. The Android app and the desktop app are shells around it. A shell owns the socket,
the service and the UI. It never reads a brand's frames.

## The driver

A driver does no I/O. It never blocks and never reads a clock or a file. Each brand has one driver. All drivers
implement `BudsDriver` (`core/src/driver.rs`):

| Input | Meaning |
|---|---|
| `connected(now, name)` | The shell opened the link. The init sequence starts. |
| `on_bytes(now, unix, bytes)` | Bytes from the socket. |
| `command(now, json)` | A request from the UI, as `{"c": <name>, ...}`. None: the brand has no such command. |
| `tick(now)` | The clock. The shell calls it at `next_wake()` or sooner. |
| `disconnected(now)` | The link is gone. The OPPO state keeps the last buds' model, bitmap and switches, so the rows stay. |
| `case_stand_in(now, level, charging)` | A case level from the BLE advertisement, after `CaseUnknown`. |

Each input returns a list of effects (`driver::Effect`): `Send(bytes)`, `Log`, `State` (the state changed),
`Save(key, value)`, `Ready`, and the effects of one brand (`Hearing`, `FindPhone`, `LidClose`, `CaseUnknown`,
`Fallen`). `Silent` comes from every brand: no byte from the buds in 8 s after `connected` (`Watched`). `common()` gives the brand-neutral state, `app_state()` the JSON that the Android app reads.
In the OPPO JSON, `switches` is null until the `0x810D` reply of the link arrives. The phone then keeps its saved reply.
A wait between two frames is a step in the driver's queue.

`Brand::driver()` makes the driver of a brand. Both shells keep one driver for each brand across links and give
each link to the driver of its brand: the Android bridge (`core-jni`) and the desktop link thread
(`desktop-tauri/src/session.rs`). Brand settings go to the concrete driver through `as_any_mut()` (the OPPO
`Settings`). Each brand module has an `app_json.rs` with its JSON commands and state.

`Brand` is also the brand table of the shells:

- `Brand::detect(services, name)`: the brand of buds from the service UUIDs the system lists for them and their name.
  None: no brand claims them. The shells then try OPPO, which has no name rule.
- `Brand::services(offered)`: the service UUIDs of one connect, in order.
- `Brand::id()` and `Brand::from_id()`: the brand's name in JSON and over JNI (`nativeBrand`, `nativeDetect`,
  `nativeServices`; Android `protocol/Brand.kt`).

A new brand adds a `Brand` value, its rules in `detect` and `services`, its driver and its `app_json.rs`. The
shells need no new link code. They need pages for the brand's own settings.

## The feature model

The app has no generic settings page. Each feature has its own hand-made control in a fixed place in the UI.
A brand maps its protocol onto these features. A feature that no screen has yet gets a hand-made control once.
After that, every brand that has the feature uses it.

`core/src/model.rs` holds the shared state (`Common`): connection, name, model id, battery levels with their
maximum, wear, noise control mode and modes, low latency, and the feature keys. The feature keys are the row keys
of `oppo/row_rules.rs`, the same as the Android `RowRules.kt`. A driver gives it with `common()`.

Rules:
- The driver lists the features of the connected buds. A control shows only when its feature is on that list.
- A feature has one id in one append-only list. A feature never changes its meaning.
- The widgets, the tiles and the notification read only the shared state: battery, wear, noise control,
  low latency, and the busy and failure state of the setting engine.
- A feature value is typed: a switch, a choice from a list, a level in a range, an EQ curve, or a list of devices.
  The driver gives the limits: the list of choices, the range and its step, the EQ band count and frequencies.
- Each new feature label needs all 26 locales (`scripts/check-locales.py`).

## Mapping: Soundcore

Source: OpenSCQ30 (`lib/src/devices/soundcore/`). Each model is a table in `core/src/soundcore/models.rs`.

### Where the controls are

Android has 4 Soundcore screens: `SoundcoreSettingsActivity` (find my earbuds, noise control details, the cycle, the switches and
choices, auto power off, volume limit, firmware), `SoundcoreButtonsActivity`, `SoundcoreEqActivity` and
`SoundcoreDualActivity`. They use the same row, card and sheet parts as the OPPO screens, so they look the same.
The home screen keeps its rows: noise control, low latency (gaming mode), high-quality audio (LDAC), the equalizer,
dual connection and earbud settings open the Soundcore screens. Each row shows only when the model has its key.
Why not the OPPO screens: they read OPPO model data (the `models.json` gesture tables, `EqCodec`, the `0x8100`
bitmap). The Soundcore driver gives its own data (`state_json`): lists of sound mode fields, switches, choices and
buttons, each with its values and value names. The screens build their rows from these lists, so a new model needs
a table in the core and no screen code. The desktop app builds its Soundcore pages (equalizer, gestures, earbud
settings) from the same `state_json`.

| Feature | Control |
|---|---|
| Battery, case battery | Battery rings, widgets, notification. Levels in steps (0 to 5, 1 to 10) or percent. |
| Firmware, serial | Earbud settings, About. |
| Noise control and its fields | Home noise control (the modes the model has); the fields in Earbud settings. |
| Equalizer | EQ screen: the model's presets and, on most models, a custom curve of 8 bands. |
| Gestures | Gesture screen: per group and side; reset; the noise control cycle in Earbud settings. |
| Dual connection | Dual connection screen. |
| LDAC, gaming mode | High-quality audio and low latency rows. |
| One-byte settings | Earbud settings: a switch or a choice each (prompts and tones, wear detection, auto play, leak compensation, surround, touch lock, touch controls, Dolby, side tone, press sensitivity, volume balance, case language, the D1301 sleep settings). |
| Auto power off, volume limit | Earbud settings. |

### Later

The D1301 alarms (OpenSCQ30 has no write for them) and the A3116 speaker. The groups (spatial audio, the A3954
case, easy chat, the A3876 lights, the D1301 sleep timer and post-sleep audio) show as their own sections in
Earbud settings.

### OPPO features that Soundcore does not have

The Soundcore driver does not list them, so their controls stay hidden: golden sound and the OPPO hearing profile, the fit
test, game sound type, head gestures, the bass engine and dynamic
sound, voice boost, auto-answer, find phone, game EQ, the codec picker, power saving and the alert volume.

## Strings

OpenSCQ30 has labels in 19 locales (`lib/i18n/`). Its owner allows copies. A copied label keeps the GPL note of
the source. The 7 locales it does not have need new text.
