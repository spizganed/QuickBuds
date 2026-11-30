# SAMSUNG-PROTOCOL.md — the Samsung Galaxy Buds wire format

This is the RFCOMM protocol of the Samsung Galaxy Buds, as QuickBuds speaks it. The code is in `core/src/samsung/`:

- `packet.rs`: the two framings and the CRC.
- `models.rs`: one row per model.
- `msg.rs`: the decode of the status packets, the pushes and the answers.
- `driver.rs`: the state and every write.
- `app_json.rs`: the Android app's JSON commands and state, and the `BudsDriver` interface.

The sources give facts only. No code is copied:
- `[GBC]`: GalaxyBudsClient (<https://github.com/timschneeb/GalaxyBudsClient>), GPL-3.0, commit `da9da27`.
- `[GB]`: Gadgetbridge (<https://codeberg.org/Freeyourgadget/Gadgetbridge>), AGPL-3.0, commit `e550703`. It knows 6 models.
- `[CAPTURE]`: a real 0x61 packet in the GBC test data (8 models). The core tests decode all 8.
- `[GUESS]`: unverified.

The developer owns no Samsung buds. No test ran on a device.

## 1. Connect

- Service (`Brand::services`): Buds2 and later `2e73a4ad-332d-41fc-90e2-16bef06523f2` `[GBC]`. Galaxy Buds (2019)
  `00001102-0000-1000-8000-00805f9b34fd`. Buds+, Live and Pro plain SPP `00001101-0000-1000-8000-00805f9b34fb`
  `[GBC]`. The driver takes the first one that the buds list, in this order. Else plain SPP.
- `[GB]` uses plain SPP for Buds2, Buds2 Pro and Buds3 Pro. `[GBC]` uses the new service. Unsettled.
- Brand pick (`Brand::named`): a name that contains "Galaxy Buds", or starts with "Buds2", "Buds3", "Buds4",
  "Buds FE" or "Buds Core". `Brand::owns`: the new service or the legacy one. Samsung is not in `Brand::ALL`
  yet, so `Brand::detect` never gives it. `Brand::from_id("samsung")` finds it.
- The driver sends nothing on connect. The buds push 0x60 and 0x61 at once and on every change `[GBC]`.
- The first 0x61 of a link gets one MANAGER_INFO (0x88) with the payload `01 02 22`: client type 1, the "other
  phone" type 2, and 34. `[GBC]` sends the same third byte (the Android SDK number, default 34) on every platform,
  and type 1 ("Samsung"). QuickBuds sends 2, as the notes of `[GBC]` say for a phone that is not a Samsung.
- `[GBC]` and its notes say the buds expect a one-byte zero reply to 0x60, 0x61 and 0x63. The code of `[GBC]` does
  not send it. The driver does not send it either.
- The model comes from the Bluetooth name (section 5). A name that matches no model: the driver reads only the
  bytes that every Plus-and-later layout shares (battery, wear, case) and has no commands. The user can rename
  Buds2 and later. `[GBC]` also reads a device id in the SDP list; the driver has no SDP data.

## 2. Framing

Both layouts end in a CRC-16/XMODEM (polynomial 0x1021, start 0, no reflection, no final xor) of the message id and
the payload, low byte first. `[GBC]` `[GB]` `[CAPTURE]`

| Part | Galaxy Buds (2019) | Buds+ and later |
|---|---|---|
| Start | `FE` | `FD` |
| Header | type byte, size byte | 2 bytes, little-endian |
| Id | 1 byte | 1 byte |
| Payload | n bytes | n bytes |
| CRC | 2 bytes | 2 bytes |
| End | `EE` | `DD` |

- Size = 1 (id) + payload + 2 (CRC). A whole packet is size + 4 bytes in both layouts.
- Legacy type byte: 0 from the phone, 1 from the buds `[CAPTURE]`.
- Plus header: bits 0 to 9 the size, bit 12 (`0x1000`) the type, bit 13 (`0x2000`) a fragment `[GBC]`. The phone
  clears the type and fragment bits `[GB]`. The captures show buds pushes with the type bit set (Buds+, Live) and
  clear (Pro, Buds2 Pro). The reader ignores the type bit.
- Fragments carry firmware, dumps and traces. The reader drops them.
- The reader resyncs on the next start byte, drops a packet with a bad CRC or a wrong end byte, and ignores zero
  padding after a packet.
- Example: Find My Earbuds start on Plus framing is `fd 03 00 a0 ea b5 dd`.

## 3. Messages

| Id | Name | Direction | Payload |
|---|---|---|---|
| 0x60 | STATUS_UPDATED | buds | Legacy: `[1]` L, `[2]` R, `[5]` wear. Plus and later: `[0]` revision, `[1]` L, `[2]` R, `[5]` placement, `[6]` case, `[7]` charging (Buds2 and later). |
| 0x61 | EXTENDED_STATUS_UPDATED | buds | Section 4. |
| 0x42 | ACK | buds | `[0]` id of the command, then its current values. |
| 0x51 | RESP | buds | `[0]` id, `[1]` result (0 is success). |
| 0x77 | NOISE_CONTROLS_UPDATE | buds | `[0]` mode: 0 off, 1 ANC, 2 ambient, 3 adaptive. |
| 0x81 | AMBIENT_MODE_UPDATED | buds | `[0]` 1 is on. |
| 0x9B | NOISE_REDUCTION_MODE_UPDATE | buds | `[0]` 1 is ANC on (Live). |
| 0x91 | TOUCH_UPDATED | buds | `[0]` touch pad locked. |
| 0xA1 | FIND_MY_EARBUDS_STOP | both | No payload. The buds push it when the user stops the ring. |
| 0x88 | MANAGER_INFO | phone | `01 02 22`. |
| 0x78 | NOISE_CONTROLS | phone | `[0]` mode (0 off, 1 ANC, 2 ambient, 3 adaptive). Pro and later. |
| 0x98 | SET_NOISE_REDUCTION | phone | `[0]` 0 or 1. Live. |
| 0x80 | SET_AMBIENT_MODE | phone | `[0]` 0 or 1. Galaxy Buds (2019) and Buds+. |
| 0x85 | ADJUST_SOUND_SYNC | phone | `[0]` 0 or 1: low latency. Buds+ and later. On the 2019 buds the id is voice focus. |
| 0x86 | EQUALIZER | phone | Plus and later: `[0]` 0 off, 1 bass boost, 2 soft, 3 dynamic, 4 clear, 5 treble boost. 2019 buds: `[0]` on, `[1]` type. |
| 0xA0 | FIND_MY_EARBUDS_START | phone | No payload. |
| 0xA6 | FIND_MY_EARBUDS_ON_WEARING_START | phone | No payload. The buds ring while worn. |

Sources: `[GBC]` `Message/SppMessageEnums.cs` and the encoders; `[GB]` `GalaxyBudsProtocol.java` confirms 0x78, 0x98,
0x80, 0x85, 0x86, 0xA0 and 0xA1.

- Placement nibble (high L, low R): 0 not connected, 1 worn, 2 out of the case and not worn, 3 in the case, 4 in a
  closed case. `[GBC]`
- Legacy wear byte: 0 none, 1 right, 16 left, 17 both. This is the code of `[GBC]`. Its notes say 1 is left and 16
  is right. The driver follows the code. `[GUESS]` The 2019 buds cannot tell the case from "out".
- Charging byte: bit 0 case, bit 2 right, bit 4 left. `[GBC]`
- Battery: 0 to 100. The driver shows 0 and any value above 100 as unknown. The Buds+ capture has a case value of 101
  `[CAPTURE]`; the Buds4 Pro and FE captures have case 0.
- EQ type of the 2019 buds: 0 to 4 and 5 to 9 are two sets with the same 5 names. The driver writes 5 to 9 and reads
  both. An EQ off write keeps the last type, else 7. `[GBC]`
- Find: 0xA0 starts the ring. The models with "ring while worn" use 0xA6: Buds2 from revision 9, Buds2 Pro from
  revision 4, and FE, Core and Buds3 and later. `[GBC]` No source shows the answer to 0xA0. The driver reads 0x42 or
  0x51 (result 0) for 0xA0, 0xA6 and 0xA1 as the ring state. `[GUESS]`
- Touch lock: Live and Pro: 1 is locked. Buds2 and later: bit 7 of the touch byte is "touch on", so bit 7 clear is
  locked. Buds4 has no lock. The driver reads the lock and does not write it, because the sources disagree on the
  write (`[GBC]` `LockTouchpadEncoder` against `[GB]`).

## 4. The 0x61 layouts

Payload offsets. `[0]` is the revision, `[2]` battery L, `[3]` battery R in every layout. A field that the payload
does not reach is absent. "Rev" is `[0]`.

| Layout | Models | Fields |
|---|---|---|
| Legacy | Buds (2019) | `[6]` wear, `[7]` ambient on, `[9]` ambient volume, `[10]` EQ on, `[11]` EQ type, `[12]` lock (15-byte payload) or lock in the high nibble (14-byte payload). |
| Plus | Buds+ | `[6]` placement, `[7]` case, `[8]` ambient on, `[9]` ambient volume, `[10]` low latency, `[11]` EQ, `[12]` lock. |
| Live | Live | `[6]` placement, `[7]` case, `[8]` low latency, `[9]` EQ, `[10]` lock, `[12]` ANC on. |
| Pro | Pro | Live offsets, `[12]` noise mode, `[23]` ambient volume. |
| Buds2 | Buds2 | Pro offsets. Charging byte at `[36]` from rev 10. |
| Buds2Pro | Buds2 Pro | Pro offsets. Charging byte at 41, +1 from rev 3, +1 from rev 8, from rev 11. |
| Fe | FE, Core, Buds3 FE | Pro offsets. Charging byte at `[43]`. |
| Buds3 | Buds3, Buds3 Pro | Pro offsets. Charging byte at `[42]`. |
| Buds4 | Buds4, Buds4 Pro | Pro offsets. Charging byte at `[43]`. No lock flag. |

Source: `[GBC]` `ExtendedStatusUpdateDecoder.cs`; each layout is checked against its `[CAPTURE]` (Core, Buds3, Buds3 Pro,
Buds3 FE and Buds4 have no capture: `[GUESS]`, taken from the decoder). `[GBC]` marks FE, Core and Buds3 FE as
approximated. The FE capture holds `1d` at the head tracking byte, which is no bool: the FE tail is doubtful.

## 5. Models

Name patterns are parts of the Bluetooth name. The longest part that the name contains picks the model, case
ignored: "Buds2 Pro" before "Buds2". `[GBC]` `DeviceBaseName`.

| Id | Model | Name part | Service | Layout | Max ambient | Modes | Low latency | Find |
|---|---|---|---|---|---|---|---|---|
| SM-R170 | Galaxy Buds (2019) | `Galaxy Buds (` | legacy | Legacy | 4 | off, ambient | no | 0xA0 |
| SM-R175 | Galaxy Buds+ | `Galaxy Buds+ (` | plain | Plus | 2 | off, ambient | yes | 0xA0 |
| SM-R180 | Galaxy Buds Live | `Buds Live` | plain | Live | none | off, ANC | yes | 0xA0 |
| SM-R190 | Galaxy Buds Pro | `Buds Pro` | plain | Pro | 3 | off, ambient, ANC | yes | 0xA0 |
| SM-R177 | Galaxy Buds2 | `Buds2` | new | Buds2 | 2 | off, ambient, ANC | yes | 0xA6 from rev 9 |
| SM-R510 | Galaxy Buds2 Pro | `Buds2 Pro` | new | Buds2Pro | 2 | off, ambient, ANC | yes | 0xA6 from rev 4 |
| SM-R400N | Galaxy Buds FE | `Buds FE` | new | Fe | 2 | off, ambient, ANC | yes | 0xA6 |
| SM-R410 | Galaxy Buds Core | `Buds Core` | new | Fe | 2 | off, ambient, ANC | yes | 0xA6 |
| SM-R530 | Galaxy Buds3 | `Buds3` | new | Buds3 | 2 | + adaptive | yes | 0xA6 |
| SM-R420 | Galaxy Buds3 FE | `Buds3 FE` | new | Fe | 2 | + adaptive | yes | 0xA6 |
| SM-R630 | Galaxy Buds3 Pro | `Buds3 Pro` | new | Buds3 | 2 | + adaptive | yes | 0xA6 |
| SM-R540 | Galaxy Buds4 | `Buds4` | new | Buds4 | 2 | + adaptive | yes | 0xA6 |
| SM-R640 | Galaxy Buds4 Pro | `Buds4 Pro` | new | Buds4 | 4 | + adaptive | yes | 0xA6 |

- Every model has the 5 EQ presets and Find My Earbuds. The Samsung model codes are the ids.
- The Live has an ambient passthrough from rev 5 `[GBC]` that the driver does not offer: its status has no ambient
  byte. `[GUESS]`
- Adaptive mode: `[GBC]` lists it for Buds4 and Buds4 Pro. Its decoder also uses it for Buds3 and Buds3 Pro.
  The driver offers it from Buds3 on. Unverified for Buds3, Buds3 Pro and Buds3 FE.
- The "ring while worn" revisions for Buds2 and Buds2 Pro come from `[GBC]` feature rules.

## 6. What the driver does

- It sends nothing on connect, and one MANAGER_INFO after the first 0x61.
- A write changes no state. The state changes from the buds' answer: an ACK with the value in force, a push (0x77,
  0x81, 0x9B) or the next 0x61. If the buds refuse, the ACK or the 0x61 shows the old value.
- Noise control: 0x78 on Pro and later, 0x98 on Live, 0x80 on the 2019 buds and Buds+. A mode that the model lacks
  gets no write.
- Features given to the shell: `anc` (more than one mode), `game` (low latency), `eq`, `find`.
- Not built: ambient volume, touch writes, gesture tables, custom EQ, time sync, version info, firmware.

## 7. Open doubts

1. Legacy wear byte: code and notes disagree (section 3).
2. Service of Buds2, Buds2 Pro and Buds3 Pro: `[GB]` plain SPP, `[GBC]` the new service.
3. The meaning of the MANAGER_INFO type byte for a phone that is not a Samsung, and whether the buds need it.
4. The answer to a find start. The ring state is a guess.
5. The FE, Core, Buds3, Buds3 FE and Buds4 layouts beyond the shared head.
6. Buds2 Pro ambient volume: the capture has 3, `[GBC]` gives a maximum of 2.
7. Adaptive mode on the Buds3 family.
8. The 14-byte legacy status (one touch byte) against the 15-byte one: `[GBC]` cannot tell them apart.
