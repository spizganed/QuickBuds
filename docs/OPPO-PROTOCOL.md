# OPPO-PROTOCOL.md — the OPPO, OnePlus and realme wire format

This is the wire format of the OPPO, OnePlus and realme earbud RFCOMM link.
The Rust `core/` engine implements this protocol (`core/src/wire.rs`, `core/src/msg.rs`, `core/src/cmd.rs`,
`core/src/feature_sync.rs`, and `core/src/oppo/`). Both the Android app and the desktop app run it.
Each section names its code files.

Each fact comes from a capture, from our own buds, or from the vendor apps' behaviour (studied for
interoperability only). This file describes the code. It does not describe the vendor apps.

**Evidence tags:**
- `[VENDOR]`: HeyMelody's behaviour, or realme Link's where a line says so. The project studied the vendor apps for interoperability only.
- `[CAPTURE]`: a frame in a capture on our own buds.
- `[TESTED]`: a manual test on our own buds.
- `[REPORT]`: a line in a user's report log.
- `[FIRMWARE]`: read from the model's published firmware image, for interoperability. It shows what the buds accept and answer, not what an app sends. The models: OnePlus Buds 4 (EU v108), Buds 3 (IN v121), Buds Pro 3 (IN v143; data section copied from flash at boot), Nord Buds 4 Pro (IN v158; the same image serves Enco Air5 Pro and Buds Ace 3). realme: Buds T200 Lite (IN 1.1.0.61).
- `[GUESS]`: unverified.

Never promote a claim without evidence. Never remove a `[GUESS]` tag to tidy up.

**Test device:** OnePlus Buds 4, firmware `B4.1-260810-1153` (HeyMelody shows `138.138.105`). Other models differ in feature ids, button ids and ANC bits. "Wired, unverified" means the app sends it but no owner of that model has read a write back.

**Status:** complete for every feature the apps build. Section 22 lists every unused command and its layout. Some ids there remain unread.

**How to add a fact:**

1. Check HeyMelody and realme Link first.
2. Check the `0x8100` bitmap and the `0x8200` codes: does the firmware claim it?
3. Subscribe to the event, or silence looks like absence.
4. Capture from a known state. The developer says what he did, in order ([PACKET-CAPTURE.md](./PACKET-CAPTURE.md)).
5. **Never guess a payload or an enum.** Log the raw value; let the device name it. Confirming a read is cheap; a guessed write fails silently.
6. **Read every write back.** An ack of `00` is not proof.
7. **Do not refute a theory with a sample that may be a different kind of event.**

Update this file in the same commit as the protocol change.

---

## Models at a glance

- One row per model that has a report log with frames from the buds. `scripts/model-table.py` collects facts in [model-facts.json](./model-facts.json) and makes both tables from that file. `?` means the logs do not prove it.
- Product id is what the buds report; `*` means only the log header has it. It can differ from the id in `models.json`, and two models can share one.
- "Works" comes from all Test my earbuds results of the model. "Owner checked": a person marked it. "Only the buds confirmed": an automatic step got the value back, and nobody checked the effect. "Marked broken": a person marked it so; `mixed` means it worked in another test. The cause can also be the phone, for example no LHDC.
- Bud in closed case: whether a battery reply 1 s or more after it went in still lists it. Many `still reported` replies come as the lid shuts. Charging bit `never`: in two or more reports a bud below 100 % sat in the open case for 5 s or more, and no log has the bit. In-ear sensor `yes`: one log has both "in the ear" and "out".
- Refused writes: status `1` the buds lack it, `2` they refuse it now (section 16). Some refusals depend on the codec, the phone or the wearing state.

<!-- model-table:start -->

58 models.

| Model | Product id | Firmware seen | Charging bit | Bud in closed case | In-ear sensor | Reports |
|---|---|---|---|---|---|---|
| OnePlus Buds 3 | 063C14 | v127.127.101 | case | left out | yes | 11 |
| OnePlus Buds 4 | 065414 | v138.138.105<br>v126.126.105<br>v123.123.105 | never | left out | yes | 16 |
| OnePlus Buds Clip | 06E410 | v132.132.018 | ? | ? | ? | 2 |
| OnePlus Buds Pro 2 | 062014 | v196.196.101 | ? | ? | yes | 1 |
| OnePlus Buds Pro 2R | 063414 | v196.196.101 | ? | ? | ? | 1 |
| OnePlus Buds Pro 3 | 064014 | v143.143.039 | buds | left out | yes | 7 |
| OnePlus Buds Pro 4 | 067814 | v116.116.100 | buds | ? | yes | 3 |
| OnePlus Buds Z2 | 061014 | v700.700.580<br>v700.580 | buds | left out | yes | 5 |
| OnePlus Bullets Wireless Z3 | 051014 | v105<br>v103 | ? | ? | ? | 6 |
| OnePlus BulletsWireless Z2 ANC | 050C14 | v113 | ? | ? | ? | 2 |
| OnePlus Nord Buds 2 | 062414 | v113.113.103 | ? | still reported | ? | 2 |
| OnePlus Nord Buds 2r | ? | v113.113.101 | ? | ? | ? | 2 |
| OnePlus Nord Buds 3 | 065014 | v110.110.100 | ? | ? | ? | 6 |
| OnePlus Nord Buds 3 Pro | 064414 | v155.155.101 | case | still reported | yes | 5 |
| OnePlus Nord Buds 3r | 065854 * | v112.112.101 | case | still reported | ? | 22 |
| OnePlus Nord Buds 4 | 067014 * | v116.116.101 | buds | still reported | yes | 11 |
| OnePlus Nord Buds 4 Pro | 066814 | v158.158.106<br>v158.158.105<br>v153.153.105 | both | left out | yes | 14 |
| OPPO Enco Air2 Pro | 063810 | v119.119.104<br>v119.104 | ? | ? | yes | 3 |
| OPPO Enco Air3 Pro | 065C10 | v201.201.107 | ? | ? | ? | 1 |
| OPPO Enco Air3i | ? | v107.107.101 | ? | ? | ? | 1 |
| OPPO Enco Air5 | 06D810 * | v113.113.101 | ? | ? | yes | 3 |
| OPPO Enco Air5 Pro | 06C410 | v158.158.105 | buds | ? | yes | 2 |
| OPPO Enco Buds | 062410 | v193.193.118 | ? | ? | ? | 2 |
| OPPO Enco Buds2 | 060C12 | v115.177<br>v115.115.177<br>v112.112.176 | ? | ? | ? | 7 |
| OPPO Enco Buds2 Pro | ? | v208.208.101 | ? | ? | ? | 1 |
| OPPO Enco Buds3 Pro | 06A850 * | v118.118.102 | ? | ? | ? | 5 |
| OPPO Enco Free2 | 062010 | v140.140.1019 | ? | ? | ? | 1 |
| OPPO Enco Free3 | 066010 | v201.201.107 | case | still reported | yes | 1 |
| OPPO Enco R4 | ? | v118.118.102 | ? | ? | ? | 1 |
| OPPO Enco X | 061410 | v151.151.109 | ? | ? | yes | 1 |
| OPPO Enco X2 | 063C10 | v154.154.120 | ? | ? | yes | 1 |
| OPPO Enco X4 | 06EC10 | v112.112.100 | ? | ? | yes | 1 |
| realme Buds Air 3 | 101C06 | v1.1.0.118.020.1.1.0.118.020 | buds | ? | yes | 1 |
| realme Buds Air 3 Neo | 061812 | v11029.11029<br>v11028.11028 | ? | ? | ? | 8 |
| realme Buds Air 3S | 200006 | v1.1.0.056.1.1.0.056.101 | ? | ? | ? | 1 |
| realme Buds Air 5 | 062414 | v1.1.0.52.1.1.0.52.0 | case | still reported | yes | 9 |
| realme Buds Air 5 Pro | 060C12 | v1.1.0.68.1.1.0.68.026 | ? | still reported | yes | 2 |
| realme Buds Air6 | 063412 | v1.1.0.71.1.1.0.71.0 | ? | ? | yes | 5 |
| realme Buds Air6 Pro | 063012 | v1.1.0.75.1.1.0.75.026<br>v1.1.0.72.026<br>v1.1.0.72.1.1.0.72.026 | case | ? | yes | 12 |
| realme Buds Air7 | 064812 | v1.1.0.66.1.1.0.66.088<br>v1.1.0.62.1.1.0.62.088<br>v1.1.0.52.1.1.0.52.077 | ? | ? | yes | 10 |
| realme Buds Air7 Pro | 064C12 | v1.1.0.85.033<br>v1.1.0.85.1.1.0.85.033<br>v1.1.0.84.033 | ? | ? | yes | 10 |
| realme Buds Air8 | 066812 | v1.1.0.104.1.1.0.104.771752195<br>v1.1.0.104.1.1.0.104.771751936<br>v1.1.0.50.1.1.0.50.771751936 | ? | ? | yes | 11 |
| realme Buds Air8 Pro | 066C12 | v1.1.0.90.1.1.0.90.032<br>v1.1.0.64.1.1.0.64.032<br>v1.1.0.57.032 | case | ? | yes | 8 |
| realme Buds Clip | 065C12 | v1.1.0.48.1.1.0.48.024 | ? | ? | ? | 2 |
| realme Buds T01 | 064412 | v1.1.0.18.1.1.0.18.001 | ? | ? | ? | 3 |
| realme Buds T100 | 060020 | v1.1.0.65.1.1.0.65.001 | buds | ? | ? | 8 |
| realme Buds T110 | 062812 | v1.1.0.75.1.1.0.75.001<br>v1.1.0.73.1.1.0.73.001 | buds | ? | ? | 9 |
| realme Buds T200 | 065452 | v1.1.0.47.1.1.0.47<br>v1.1.0.47 | case | ? | ? | 7 |
| realme Buds T200 Lite | 065052 | v1.1.0.61.1.1.0.61.026<br>v1.1.0.61.1.1.0.61.025<br>v1.1.0.61.1.1.0.61.023 | ? | ? | ? | 9 |
| realme Buds T200x | 065852 | v2.1.0.68.2.1.0.68.026<br>v1.1.0.62.1.1.0.62.025<br>v1.1.0.62.1.1.0.62.023 | ? | ? | ? | 8 |
| realme Buds T300 | 062412 * | v1.1.0.062.1.1.0.062.042<br>v1.1.0.060.1.1.0.060.042<br>v1.1.0.060.1.1.0.060.000 | case | still reported | ? | 14 |
| realme Buds T310 | 063C12 | v1.1.0.47.1.1.0.47<br>v1.1.0.47<br>v1.1.0.45.1.1.0.45 | case | ? | ? | 56 |
| realme Buds T500 Pro | 066452 | v1.1.0.89.088<br>v1.1.0.89.1.1.0.89.088<br>v1.1.0.48.1.1.0.48.088 | ? | left out | yes | 7 |
| realme Buds Wireless 3 | 200005 | v1.1.0.65 | ? | ? | ? | 4 |
| realme Buds Wireless 3 Neo | 050C12 | v1.1.0.36.1.1.0.36.001 | ? | ? | ? | 1 |
| realme Buds Wireless 5 ANC | 051412 | v1.1.0.64<br>v1.1.0.63 | ? | ? | ? | 10 |
| realme Cobble Speaker | 060020 | ? | ? | ? | ? | 2 |
| realme TechLife Buds | 066012 | v1.1.0.42.1.1.0.42 | ? | ? | ? | 1 |

| Model | Works: owner checked | Works: only the buds confirmed | Marked broken | Refused writes (status) |
|---|---|---|---|---|
| OnePlus Buds 3 | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | low latency (mixed), Hi-Res (mixed), hearing profile (mixed) | hearing test 1/15 |
| OnePlus Buds 4 | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | BassWave, alert volume, lost reminder | Hi-Res (mixed), gestures (mixed), find (mixed) | Hi-Res 2 |
| OnePlus Buds Clip | battery, low latency, Hi-Res, 3D audio, EQ, dual, gestures, wear detection, find | none | Hi-Res (mixed) | Hi-Res 2 |
| OnePlus Buds Pro 2 | battery, ANC, find | none | low latency, Hi-Res | Hi-Res 2 |
| OnePlus Buds Pro 2R | battery, EQ, gestures, find | none | low latency | ? |
| OnePlus Buds Pro 3 | battery, ANC, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | low latency, BassWave, game sound | low latency (mixed), Hi-Res (mixed), wear detection (mixed), find (mixed) | ANC mode 14 |
| OnePlus Buds Pro 4 | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | none | none seen |
| OnePlus Buds Z2 | battery, ANC, low latency, gestures, wear detection, find | none | none | ANC mode 14 |
| OnePlus Bullets Wireless Z3 | battery, 3D audio, EQ | BassWave | low latency | low latency 1 |
| OnePlus BulletsWireless Z2 ANC | battery, ANC, EQ, find | low latency | none | none seen |
| OnePlus Nord Buds 2 | battery, ANC, low latency, EQ, gestures, find | BassWave | none | none seen |
| OnePlus Nord Buds 2r | battery, low latency, EQ, gestures, find | none | none | none seen |
| OnePlus Nord Buds 3 | battery, ANC, low latency, 3D audio, hearing profile, EQ, dual, gestures, find | none | none | none seen |
| OnePlus Nord Buds 3 Pro | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | Hi-Res (mixed), 3D audio (mixed) | none seen |
| OnePlus Nord Buds 3r | battery, low latency, 3D audio, EQ, dual, gestures, find | alert volume | battery (mixed), 3D audio (mixed) | gestures 1 |
| OnePlus Nord Buds 4 | battery, ANC, low latency, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | none | none seen |
| OnePlus Nord Buds 4 Pro | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | low latency (mixed), Hi-Res (mixed), hearing profile (mixed) | none seen |
| OPPO Enco Air2 Pro | battery, ANC, EQ, gestures, wear detection, find | none | low latency | none seen |
| OPPO Enco Air3 Pro | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | none | ? |
| OPPO Enco Air3i | low latency, 3D audio, EQ, gestures | none | battery | ? |
| OPPO Enco Air5 | battery, ANC, low latency, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | none | none seen |
| OPPO Enco Air5 Pro | battery, ANC, 3D audio, dual, gestures, wear detection, find | Hi-Res, EQ, alert volume, game sound | low latency, Hi-Res (mixed), hearing profile | Hi-Res 2, hearing test 1 |
| OPPO Enco Buds | battery, gestures, find | low latency | low latency (mixed), find (mixed) | none seen |
| OPPO Enco Buds2 | battery, low latency, EQ, gestures | none | none | none seen |
| OPPO Enco Buds2 Pro | battery, EQ, gestures, find | none | low latency | none seen |
| OPPO Enco Buds3 Pro | battery, low latency, EQ, dual, gestures, find | none | 3D audio | gestures 1 |
| OPPO Enco Free2 | battery, ANC, hearing profile, EQ, dual, gestures, wear detection, find | none | low latency | ? |
| OPPO Enco Free3 | battery, ANC, low latency, Hi-Res, hearing profile, EQ, gestures, wear detection, find | none | none | fit test 16 |
| OPPO Enco R4 | find | battery, low latency, EQ, gestures, alert volume, game sound | none | gestures 1 |
| OPPO Enco X | battery, ANC, Hi-Res, hearing profile, EQ, gestures, wear detection, find | none | none | ? |
| OPPO Enco X2 | ? | ? | ? | none seen |
| OPPO Enco X4 | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, wear detection, find | none | gestures | none seen |
| realme Buds Air 3 | hearing profile, wear detection | battery, low latency, dual | none | none seen |
| realme Buds Air 3 Neo | battery, low latency, 3D audio, EQ, gestures, wear detection | none | wear detection (mixed) | none seen |
| realme Buds Air 3S | battery, EQ, gestures, find | none | none | none seen |
| realme Buds Air 5 | battery, ANC, low latency, EQ, gestures, wear detection, find | wind noise, voice boost, find phone | none | ANC mode 14 |
| realme Buds Air 5 Pro | ? | ? | ? | none seen |
| realme Buds Air6 | battery, ANC, wind noise, low latency, Hi-Res, EQ, dual, gestures, wear detection, find | none | wind noise (mixed) | none seen |
| realme Buds Air6 Pro | battery, ANC, wind noise, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | BassWave, voice boost | none | ANC mode 14 |
| realme Buds Air7 | battery, ANC, wind noise, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | none | none seen |
| realme Buds Air7 Pro | battery, ANC, wind noise, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | voice boost, find phone | wind noise (mixed), Hi-Res (mixed) | none seen |
| realme Buds Air8 | battery, ANC, wind noise, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | voice boost, find phone | ANC (mixed), low latency (mixed), EQ (mixed), dual (mixed), gestures (mixed) | none seen |
| realme Buds Air8 Pro | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, dual, gestures, wear detection, find | wind noise, EQ, voice boost, find phone | Hi-Res (mixed), wear detection (mixed) | ANC mode 14 |
| realme Buds Clip | battery, 3D audio, EQ, gestures, find | none | low latency, EQ (mixed) | none seen |
| realme Buds T01 | battery, low latency, gestures | none | low latency (mixed) | none seen |
| realme Buds T100 | battery, low latency, hearing profile | voice boost | low latency (mixed), Hi-Res, 3D audio, hearing profile (mixed), dual, wear detection | none seen |
| realme Buds T110 | battery, low latency, gestures | none | low latency (mixed) | none seen |
| realme Buds T200 | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | low latency (mixed), hearing profile (mixed) | none seen |
| realme Buds T200 Lite | battery, low latency, EQ, dual, gestures | none | battery (mixed), find | none seen |
| realme Buds T200x | battery, ANC, low latency, EQ, dual, gestures, find | none | low latency (mixed), Hi-Res, 3D audio, hearing profile, EQ (mixed), find (mixed) | none seen |
| realme Buds T300 | battery, ANC, low latency, 3D audio, EQ, gestures, find | none | low latency (mixed), EQ (mixed) | none seen |
| realme Buds T310 | battery, ANC, wind noise, low latency, 3D audio, EQ, dual, gestures, find | voice boost, find phone | ANC (mixed), low latency (mixed), EQ (mixed), wear detection | ANC mode 1, Hi-Res 1, game sound 1, hearing profile 1, switch 35 1, wear detection 1 |
| realme Buds T500 Pro | battery, ANC, wind noise, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, gestures, wear detection, find | none | none | none seen |
| realme Buds Wireless 3 | battery, ANC, low latency, Hi-Res, 3D audio, hearing profile, EQ, dual, wear detection | find phone | wind noise | wind noise 1 |
| realme Buds Wireless 3 Neo | none | battery, low latency, EQ, dual, find phone | gestures, find | none seen |
| realme Buds Wireless 5 ANC | battery, ANC, wind noise, low latency, 3D audio, EQ, dual, gestures, find | voice boost, find phone | low latency (mixed) | device switching 1 |
| realme Cobble Speaker | battery, low latency | none | none | none seen |
| realme TechLife Buds | none | battery, low latency, 3D audio, EQ, dual, gestures | none | device switching 1 |

<!-- model-table:end -->

---

## How the buds behave

The facts here come from captures, logs and tests. Details and per-model rules are in sections 3, 13-16, 18 and 21.

- **The app is a remote control.** The buds decide. An ack of `00` means "accepted", not "applied". The app shows only
  what the buds report, so it reads every write back (section 3, [FEATURE-SYNC.md](./FEATURE-SYNC.md)).
- **Three kinds of answer, and one exception.**
  - Answers with the value: reads. The reply repeats the `Seq`. The OnePlus Buds 4 echo a status read with a non-zero `Seq`.
  - Acks only: writes. Status `00` can hide a dropped value. The Buds 4 acked `0x0021` and read back `0x0001` `[CAPTURE]`.
  - Silent: a wrong command number, and `0x0402`, get no reply `[CAPTURE]`. The Air7 Pro lists `0x012A` and never answers it.
    The realme Buds T310 do not answer `0x0124`; they answer `0x012C`. They never push the game-mode change (reports #16 and #73).
    An ANC change is silent until the app subscribes to push `03`.
  - Exception: the realme Buds T100, T110 and Wireless 3 Neo answer with their own `Seq`, not ours (reports #100, #171, #180, #414) `[CAPTURE]`. `models.json` marks them `seqless`. The T200 Lite and T200x also send `04` in byte 2, but echo our `Seq`.
- **3D (spatial) audio gives no clue that it works.** The realme Buds Air7 Pro play no sound on the `1B` switch (issue #9).
  The OPPO Enco Buds3 Pro list `1B` and report `1B=1` after a write, yet two owners hear no 3D audio (reports #60 and #61).
  The app hides the row on that model.
- **The case does not report "closed" on some models.** The OnePlus Buds 4 report the case and a bud inside it only
  while the lid is open. A closed lid leaves only the outside bud in the reply. The pushes fall to `0` about 1 s before the socket drops. The realme Buds Air7 Pro send the case at level `0` with the lid closed (issue #9).
- **Some models have no wear detection.** The realme Buds T200, T200x and the OnePlus Nord Buds 3r answer "out" for a bud
  in every state (report #46). They answer `0` or `4` in the case. The Bullets Wireless Z3 and the Buds Ace report `3`.
- **Models differ in features.** The status reply and the `0x8100` bitmap list what a model claims. A claim is not proof:
  see the Enco Buds3 Pro above. Section 21 lists the model rules.

---

## 1. Transport

Classic Bluetooth **RFCOMM / SPP**, not BLE. One long-lived socket. The buds push events at any time.

| UUID | Use |
|---|---|
| `0000079A-D102-11E1-9B23-00025B00A5A5` | Tried first. The one that works on Buds 4 `[CAPTURE]`, as HeyMelody does `[VENDOR]` |
| `00001107-D102-11E1-9B23-00025B00A5A5` | Tried second. Never connects on Buds 4 (~5 s timeout); kept for other models |
| `00001101-0000-1000-8000-00805F9B34FB` | Plain SPP. Tried third, only when the buds offer neither UUID above |

The connect order is the UUIDs secure first, then insecure: `079A` secure, `1107` secure, `079A`
insecure, `1107` insecure. Then RFCOMM channel 15 by reflection. A 12 s watchdog closes a connect that
blocks. A connect makes 5 socket tries in total (7 with `1101`), then stops. A lost link gets 8 reconnect tries `[CAPTURE]`. The desktop app tries
the UUIDs in the same order and takes the channel from the buds' SDP record.

Plain SPP `1101` is in the order only when the buds' service list has neither `079A` nor `1107`. Android reads
the cached list; an empty list means not known, and the app skips `1101`. Linux asks the buds' SDP server per UUID. Windows
takes WSA error 10049 on both UUIDs as "no such service": issue #49 shows 10049 where Linux finds no record. Why: realme Link picks one UUID per model
from a per-model config. 31 of its 34 built-in configs pick `1101`; the T110, the T01 and the DIZO Buds Z Power pick `079A` `[VENDOR]`.
realme Link talks to the T310 on a different channel from QuickBuds, with the same frames `[CAPTURE]`. The realme Buds Air Pro
has no built-in config and offers neither vendor UUID (issue #49). OnePlus and OPPO buds list `079A`, so they never try `1101`. A stale SDP cache can still list services but not `079A`, and then `1101` opens on OnePlus buds as a silent link. The core ends a link with no byte from the buds in 8 s (`Effect::Silent`); the shell skips that service on its next try, and no name rule skips `1101`.

A case lid close ends the socket (section 13) `[CAPTURE]`.

**RFCOMM servers in the firmware** `[FIRMWARE]`:
- Buds 4: `079A` on channel 15, a plain SPP `1101` on channel 12, and one more SPP server on channel 29.
- Buds Pro 3: `1101` on channel 12, `079A` on channel 15, `079B` on channel 24 (a sound-record service).
- Nord Buds 4 Pro: `079A` takes 2 links (two phones). `1101` takes the chip maker's own tool frames, not this protocol: a write there gets no reply. `079B` is listed but has no server.
- On these buds only `079A` carries this protocol. A phone opens a channel only once, so a second app on the same phone cannot share it.

**Fast Pair Message Stream** (`df21fe2c-2515-4fdb-8886-f12c4d67927c`, Google's public spec). Many models list it in SDP.
It is a separate RFCOMM service, so it opens while another app holds `079A` `[TESTED]` (Buds 4: secure works, insecure fails).
Message: `<group> <code> <length u16 BE> <data>`. On open the buds send, without a request `[CAPTURE]`:
`03 01` model id (Buds 4: `75410D`), `03 02` BLE address (Buds 4: zeros), `03 03` battery `<left> <right> <case>`.
A battery byte is the level 0-100; `7F` = not known; bit 7 = charging. When every `079A` try fails fast with
`read ret -1` (another holder) and SDP lists the stream, QuickBuds opens it and shows the battery only. It writes nothing.
With the normal link up, QuickBuds does not open the stream. Google Play Services holds it, and a read fails at once with `read ret -1` (Buds 4, 2026-11-13) `[CAPTURE]`. Was: one short read for a missing case level. Is: the BLE scan below.

**Code:** `core/src/driver.rs` holds the UUID constants and connect order. The socket code is in `bluetooth/` (Android) and `desktop-tauri/src/bt.rs` (desktop).

---

## 2. Frame format

```
AA  <TotalLen>  <Slice> 00  [<Fsn>]  <Cmd LE>  <Seq>  <PayLen LE>  <Payload...>
```

| Field | Size | Meaning |
|---|---|---|
| `AA` | 1 | Frame start |
| TotalLen | 1-3 | LEB128: 7 bits per byte, low bits first, bit 7 set = more bytes. Counts every byte after itself |
| Slice | 1 | `00` whole message, `01` first slice, `02` middle slice, `03` last slice `[VENDOR]` |
| `00` | 1 | Always zero |
| Fsn | 1 | Slice counter, from `00`. Present in every slice, absent in a whole message `[VENDOR]` |
| Cmd | 2 | Command id, little endian |
| Seq | 1 | Picked by the sender; the reply echoes it. A push has `FF` on some models, a running counter or `00` on most (section 3) `[REPORT]` |
| PayLen | 2 | Payload length, little endian |
| Payload | PayLen | The message body |

Examples `[CAPTURE]`:

```
AA 07 00 00 00 01 01 00 00                  handshake 0x0100, PayLen 0
AA 0A 00 00 04 04 06 03 00 01 01 01         set ANC Off
AA 0C 00 00 04 02 FF 05 00 03 01 01 08 00   ANC push (Seq FF)
```

- Whole message: `TotalLen = 7 + PayLen`. Slice: `TotalLen = 3 + slice length` `[CAPTURE]`.
- **TotalLen is standard LEB128** `[CAPTURE]`: one byte below 128, else 7 bits per byte, low first, high bit = more. A length that subtracts 1 first does not fit. A 124-byte payload goes out as `AA 83 01` (131). A 250-byte reply arrives as `AA 81 02` (257). Golden Sound (section 20) uses frames over 127 bytes.
- The framer normalises every frame to a one-byte length. After that the header is a fixed 9 bytes: **cmd at 4-5, seq at 6, payload length at 7-8, payload from index 9**. A wrong offset gives garbage, not an error.
- No checksum.

### Slicing `[VENDOR]`

A message that does not fit the frame budget goes out in slices.

```
AA  <TotalLen>  <Slice> 00  <Fsn>  <part of Cmd/Seq/PayLen/Payload>
```

- `Slice`: `00` whole message, `01` first slice, `02` middle slice, `03` last slice.
- `Fsn` (slice counter, from `00`) is present in every slice, never in a whole message. `TotalLen` is then `3 + data`, not `2 + data`.
- The receiver joins the slice data in order. It parses the message when `Slice` is `03`. A middle or last slice with no first slice before it is dropped. A declared `PayLen` larger than the bytes present cuts the payload to the bytes present `[VENDOR]`.
- A slice frame has `TotalLen` 4 or more. A whole message has `TotalLen` 7 or more.
- The receiver reads a byte stream, not separate reads. It discards bytes before `AA`, reads `TotalLen`, and waits for that many bytes. The core framer drops a `Len` below 2 or above 4096.
- A read that starts with `AA` begins a new frame. Any other read continues the frame in progress.
- The sender splits a message when it exceeds the frame budget. The budget is 660 bytes by default. For the upgrade data command `0x0302`, a value of 1-659 from the buds replaces it `[VENDOR]`. Some bulk transfers use a larger budget. QuickBuds sends none.
- `Slice` bit 3 (`0x08`) marks a message the buds send on their own. The realme Buds T310 and OnePlus Bullets Wireless Z3 send every push as `08` with no extra bytes `[CAPTURE]`. Buds 4 firmware adds 2 bytes after the payload, probably a check value `[FIRMWARE]`. `PayLen` ends the message either way. QuickBuds never sets it, and reads it only on a whole message.
- One write at a time. Wait for the write to finish (5 s limit) and pause a model-specific interval between slices.

**Code:** `core/src/wire.rs`.

---

## 3. Sequence and replies

The sender picks `Seq`. The reply repeats it `[CAPTURE]`. QuickBuds uses these ranges `[CAPTURE]`:

| Seq | Use |
|---|---|
| `00` | The status poll `0x010D`, and the connect and plain status reads |
| `01`-`BF` | The generic counter of the other commands |
| `C0`-`DF` | The feature-sync engine; wire seq = `C0 + (n mod 0x20)` |
| `F0` | The battery query `0x0106` |
| `F2` | The wearing query `0x0109` |
| `FF` | A push from the buds: mainly Buds 4, Buds 3 and Enco Free3, and not on each push |

- The buds echo a status read with a non-zero seq: the reply `0x810D` carries the same seq `[TESTED 2026-10-24]`.
- Reply command = request command with bit 15 set (`0x0106` → `0x8106`) `[CAPTURE]`. A write reply carries a status byte, `00` = accepted. Accepted does not mean applied: read the state back.
- A refused `0x0403` write carries a non-zero status. `01` means the buds lack the id. `02` or any other value means they refuse it now (section 16). The buds refuse a `0x0404` write with `0E` when no bud is in an ear (section 14).
- The app matches a reply on `(Seq, Cmd & 0x7FFF)` `[VENDOR]`.
- `Seq` does not tell a push from a reply: use the command. Most models number their pushes with a running counter. The T300, Nord Buds 3r, Enco Buds3 Pro, Enco Air5, Enco Buds and Enco X always send `00` (all report logs) `[REPORT]`.
- The realme Buds T200x count up from the request's `Seq` for each frame they send. When a push goes first, the reply has `Seq` + 1: write `0404` with `2C`, push `2C`, ack `8404` with `2D` (reports 28, 63) `[REPORT]`. Only the noise mode ack and the wear reply do this, and the app takes both by the command alone.
- The realme Buds T01 `064412`, Buds Air Pro `200006` and Buds Wireless 3 Neo `050C12` answer with their own counter, as the T100 and T110 do (reports 118, 375, 414) `[REPORT]`. `models.json` marks all three `seqless`.

**Code:** `core/src/wire.rs` (the sequence counter and the envelope).

---

## 4. Command classes

| Range | Class |
|---|---|
| `0x01xx` | Query, reply `0x81xx` |
| `0x02xx` | Event registration and pushes (`0x0204` push) |
| `0x03xx` | Firmware upgrade (not used) |
| `0x04xx` | Write, reply `0x84xx` |
| `0x05xx` | Requests from the buds |
| `0x0Fxx` | Private channel (not used) |

`0x01F0` and `0x01F2` are not commands. Each is a command byte welded to its Seq. Battery is `0x0106`;
wearing is `0x0109`.

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`.

---

## 5. Command bitmap

The reply to `0x0100` is `00` and then bytes read least significant bit first. Bit n, when set, enables the commands
in the table. The vendor app refuses a command with no bit and never sends it. Always enabled: `0x0100`-`0x0104`,
`0x0106`, `0x010B`, `0x010D`, `0x0F00`, `0x0F03`, `0x0F04`.

The table has 69 bits. Bits past the buds' bitmap length are off `[VENDOR]`. Buds 4 `[CAPTURE]`:
`00 FF 77 5A EA 67 0E 20 07`. That is every command the app uses, not `0x0422` / `0x012A`.

| Bit | Commands |
|---|---|
| 0 | `0x0105` |
| 1 | `0x0106` |
| 2 | `0x0107` |
| 3 | `0x0108` `0x0401` `0x0416` |
| 4 | `0x0109` |
| 5 | `0x0400` |
| 6 | `0x0402` |
| 7 | `0x0403` |
| 8 | `0x010C` `0x0404` |
| 9 | `0x0405` |
| 10 | `0x0406` `0x010F` |
| 11 | `0x0407`, `0x0110` |
| 12 | - |
| 13 | `0x0408` |
| 14 | `0x0409` |
| 15 | - |
| 16 | - |
| 17 | `0x0114` |
| 18 | - |
| 19 | `0x040E` `0x040D` `0x0115` `0x0116` |
| 20 | `0x040F` |
| 21 | `0x0410` `0x0119` |
| 22 | `0x0205` |
| 23 | `0x0F00` |
| 24 | - |
| 25 | `0x0118` `0x0411` |
| 26 | `0x011A` `0x0412` |
| 27 | `0x011C` `0x0413` |
| 28 | - |
| 29 | `0x0112` `0x040B` |
| 30 | `0x011E` `0x011F` `0x0415` |
| 31 | `0x040D` |
| 32 | - |
| 33 | `0x0121` `0x0417` |
| 34 | `0x0122` `0x0418` |
| 35 | `0x0419` |
| 36 | `0x011D` `0x0414` |
| 37 | `0x0123` `0x041A` |
| 38 | `0x0124` `0x041B` |
| 39 | `0x0125` `0x041C` `0x0127` `0x041D` `0x041F` |
| 40 | `0x0421` `0x0023` `0x0024` `0x0022` `0x0126` `0x0129` |
| 41 | `0xEF01` |
| 42 | `0xEF02` |
| 43 | `0xEF03` `0x041E` |
| 44 | `0x0420` |
| 45 | `0x001C` |
| 46 | - |
| 47 | `0x0422` `0x012A` |
| 48 | `0xEF04` |
| 49 | `0x0423` `0x012B` |
| 50 | - |
| 51 | `0x0424` |
| 52 | `0xEF06` |
| 53 | - |
| 54 | `0x012C` (realme Link table only) |
| 55 | `0x0425` `0x012E` `0x0426` |
| 56 | `0x012F` |
| 57 | `0x0427` `0x0130` |
| 58 | `0x0131` `0x0428` |
| 59 | `0x0429` `0x0132` |
| 60 | `0x0014` |
| 61 | `0x042D` `0x0133` |
| 62 | `0x042E` |
| 63 | `0xEF07` |
| 64 | `0xEF08` `0x0136` `0x0433` |
| 65 | `0xEF09` |
| 66 | `0x0431` `0x0134` |
| 67 | `0x0432` `0x0135` `0x0435` |
| 68 | `0x0117` |

Bits 35, 64, 67 and 68 enable `0x0419`, `0x0136`, `0x0433`, `0x0432`, `0x0135`, `0x0435` and `0x0117` `[VENDOR]`.
QuickBuds never sends these, because their payloads are unknown. HeyMelody sends nothing else, and
QuickBuds sends nothing else either `[VENDOR]`.

**Code:** `core/src/msg.rs` (`Bitmap`); `core/tests/bitmap_table.json` checks both tables.

---

## 6. Connection and init sequence

Init sequence `[CAPTURE]` (Buds 4, both apps): wait 300 ms, then one message every 200 ms.

```
0x0100 handshake → 0x0103 product id → 0x0200 broadcast codes → 0x0205 subscribe →
0x010D features → 0x010C 01 01 ANC → 0x010C 04 01 Smart level (Smart models) →
0x0130 alert volume → 0x0106 battery → 0x0109 wear → 0x0108 gesture table →
0x010C 02 01 hold cycle (02 03 / 02 04 on per-bud holds) → 0x0105 firmware →
0x012A spatial type → 0x0123 codec list → 0x0114 codec → 0x012B game sound →
0x0134 head motion → 0x041E 00 3D audio on the buds (spatialToggle models)
```

The buds can lose the first frames of a link: the OnePlus Nord Buds 2 answered none for some seconds
(report #425) `[REPORT]`. While the `0x8100` reply is missing, the app sends the unanswered frames of the
first three again, about once a second, 6 times at most. Then the init goes on without them. A missing `0x8103`
does not wait: the Nord Buds 3r answer the handshake and never the product id read `[REPORT]`.

With bitmap bit 56, every read after the subscription goes out in one `0x012F` frame. A later status
read goes alone. The read order starts with `0x010D`, `0x010C 01 01` and `0x010C 04 01` on Smart
models. Then `0x0130`, `0x0106`, `0x0109`, `0x0108` and the hold-cycle reads. Then `0x0105`,
`0x012A`, `0x0123`, `0x0114`, `0x012B` and `0x0134`. The reads end with the EQ reads (`0x010F`, `0x0122`, BassWave level, bass bands), each only if the buds list it.
A model with `spatialToggle` gets `0x041E 00`
after the reads.

The app does not poll after that. Battery, wearing, ANC and game mode arrive as pushes `[TESTED]`.
Was: a keep-alive poll. Is: none. No stale link seen `[TESTED]`.

### What the buds are and accept

- **Bitmap** `0x8100` (section 5) `[VENDOR]`: `00`, then bytes read LSB first. Bit n enables a fixed list of commands. The app checks every command against the bitmap. It does not send a command with no bit. realme Buds Air 5, Air 5 Pro, Air6, Air6 Pro, OnePlus Buds Z2 and Nord Buds 2 declare `PayLen` 5 here but send 6 or 7 bytes: the real bitmap runs to the end of the frame. Air 5: `AA 0E 00 00 00 81 01 05 00 00 BF 0F 5A 00 45 70`, where `45` holds bits 34 (custom EQ) and 38 (BassWave level) `[CAPTURE]`. The app does this for `0x8100` only; `PayLen` ends every other message.
- **Product id** `0x8103` `[CAPTURE]`: `00 <id, 3 bytes LE>`. Buds 4: `00 14 54 06` is `065414`. realme Buds T200 add 3 bytes that change between replies (`20 45 04`, `06 00 04`) `[CAPTURE]`. Only the first 3 id bytes count. Four colour ranges fold into one id before the model lookup `[VENDOR]`: `100100`-`100102` → `060414`, `100200`-`100202` → `060814`, `108100`-`108102` → `068414`, `108200`-`108202` → `068814`.
- **Model lookup** `[VENDOR]`: an entry whose `name` equals the Bluetooth name exactly. Also an entry whose `id` equals the product id. An entry that matches both wins, then the first name match, then the first id match. A model picked by hand overrides it until other buds connect. Name before id matters: OPPO Enco Buds2 report `060C12`, the realme Buds Q2s id (issue #5) `[CAPTURE]`. A renamed device matches no name and falls back to its id.
- **Firmware** `0x0105` → `0x8105` `[CAPTURE]`: `00 <count>` then UTF-8 `deviceType,versionType,version` triples, joined by commas. Buds 4: `00 04` + `1,2,138,2,2,138,3,1,01,3,2,105`. Device types: `1` left, `2` right, `3` case `[VENDOR]`. The app shows the `versionType` 2 versions in reply order, joined by dots: `138.138.105`.
- **Offered codes** `0x8200` = `00 <count> <codes>`. Buds 4 `[CAPTURE]`: `00 09 01 02 03 04 08 0B F1 F2 F3`. Read it before deciding that an event does not exist: silence usually means "not subscribed". Nord Buds 3 Pro (`064414`) offers only `00 02 02 01` (wear, battery) `[CAPTURE]`. OPPO Enco Buds2 (`060C12`) also offers `02 01` `[CAPTURE]`.
- **Subscribe** `0x0205 <count> <codes>`, count first `[CAPTURE]`. The app asks for `01 02 03`. It adds `04` when the bitmap has `0x0405`, `08` when it has `0x040D`, and `0B` when it has `0x0412`. It keeps only the codes the buds offered, as the vendor app registers exactly the offered list `[VENDOR]`.
  - Never send `01 01 02 02`: that is "count 1, battery only". The buds accept it and never push wearing.
  - Never drop `03` when offered. Without it Buds 4 sends no ANC change made on the buds.
  - Buds without `0x0205` in the bitmap take `0x0201 <code>` once per code `[VENDOR]`.
  - The `0x8205` ack: `01 02 01 00 02 00` and, for five ids, `01 05 01 00 02 00 03 00 04 00 08 00` (Buds 4): `01 <count>`, then `<id> 00` per id `[GUESS]`. Fewer ids than asked means a part was rejected. HeyMelody reads none of these bytes; the ack only ends its connect setup `[VENDOR]`.
  - Nord Buds 3 Pro (`064414`) sent no `0x8205` when asked for `01 02 03 04 08 0B` `[CAPTURE]`. It still pushed an ANC change once without `03`.

Per-model product id and bitmap rules are in sections 21.1 and 21.2.

**Code:** `core/src/oppo/driver.rs`, `core/src/oppo/profile.rs`, `core/src/cmd.rs`, `core/src/msg.rs`.

---

## 7. Queries — `0x01xx`

Details in the sections cited. `—` = empty payload.

| Cmd | Name | Request → reply | Section |
|---|---|---|---|
| `0x0100` | Handshake | — → command bitmap | 5 |
| `0x0101` | Remote MTU | `00 02` (u16 512) → `00 <mtu u16>` | 22 |
| `0x0102` | Remote vendor id | `FF FF` (65535), or `9A 07` (1946) from another app → `00 <vendor id u16>` | 16, 22 |
| `0x0103` | Product id | — → `00 <3 bytes LE>` | 6 |
| `0x0104` | Remote protocol version | — (the buds send it) → `00 <UTF-8 version>` | 22 |
| `0x0105` | Firmware version | — → `00 <count> <triples>` | 6 |
| `0x0106` | Battery | — → `00 <count> <part> <raw>...` | 13 |
| `0x0107` | Upgrade capability | — → `00 <count>`, then `<count>` × 2 bytes | 22 |
| `0x0110` | Volume enhancer state; realme Link reads it on connect | — → `00 <01 on, 00 off>` `[CAPTURE]` (T300 `01`; T310, Air 5 `00`; T500 Pro follows each write and keeps the value over a reconnect, issue #84) | 22 |
| `0x0120` | Unknown; realme Link reads it on connect. The Buds 4 firmware names it language `[FIRMWARE]` | — → `00 03` on the T310 `[CAPTURE]` | 22 |
| `0x0108` | Gesture table | — → `00 <count> <entries>` | 15 |
| `0x0109` | Wearing | — → `00 <count> <part> <state>...` | 13 |
| `0x010B` | Colour id | — → `00 <colour id>` | 22 |
| `0x010C` | ANC state / hold cycle | `01 01`, `02 01` / `02 03` / `02 04`, `04 01` | 14 |
| `0x010D` | Feature switches | `<count> <ids>` → `00 <count> <id> <value>...` | 16 |
| `0x010F` | Current EQ | — → `00 <id>` | 17 |
| `0x0112` | Dual connection device list | — → `00 <count> <entries>` | 19 |
| `0x0114` | Current codec | — → `00 <codec>` | 18 |
| `0x0115` / `0x011E` | Golden Sound active record | — | 20 |
| `0x0116` / `0x011F` | Golden Sound filters | see section 20 | 20 |
| `0x0117` | Earphone identity | `<count> <types>`, the vendor asks `03 02 03 04` → `00 <count>` then `<type> <len u16> <value>` | 22 |
| `0x0118` | Ear-restore data | `<count> <ids>` → `00 <count>` then `<type> <len u16> <data>` | 22 |
| `0x0119` | Zen-mode file information | — → `00 <file id u32> <file well u32> <name>` | 22 |
| `0x011A` | Personalised ANC result stored? | — → `00 <exist>` | 20 |
| `0x011C` | Related-device info | — → `00 <flags u16>` then the push `0D` fields in order | 22 |
| `0x011D` | Free-dialog recovery time | — → `00 <time>` | 22 |
| `0x0121` | Tone list | — → `00 <count>` then `<id u32> <valid> <crc u32> <selected> <nameLen> <name>` | 22 |
| `0x0122` | Custom EQ list | — → `00 <count> <presets>` | 17 |
| `0x0123` | Codecs offered | — → `00 <u16 LE mask>` | 18 |
| `0x0124` | BassWave level | — → `00 FB 05 <level>` | 17 |
| `0x0125` | Account key | — → `00 <len> <type> <key, len bytes>` | 22 |
| `0x0126` | Spine-health history `[GUESS]` | `<start u32> <end u32>` → `00` then the push `09` stream | 22 |
| `0x0127` | Screen-off broadcast delay | — → `00 <delay>` | 22 |
| `0x0129` | Spine-health calibration state | — → `00 <state>` | 22 |
| `0x012A` | Spatial type | — → `00 <type>` | 18 |
| `0x012B` | Game sound type | — → `00 <selected> <count> <types>` | 18 |
| `0x012C` | realme dynamic sound bands | — → `00 <count>`, then `<min> <max> <level> <band>` per band | 17 |
| `0x012E` | AI summary type | — → `00 <AI summary type>` | 22 |
| `0x012F` | Batch query | see section 12 | 12 |
| `0x0130` | Alert-sound volume | — → `00 <level>` | 18 |
| `0x0131` | AI translation app status | — → `00 <status>` | 22 |
| `0x0132` | Preferred device | `02` → `00 02 <00 | 01 <MAC>>` | 19 |
| `0x0133` | Tap sensitivity | — → `00 <level> <default>` | 18 |
| `0x0134` | Head gesture mapping | — → `00 <type>` | 18 |
| `0x0135` | Voice-assistant config | — → `00 <bits>`: bit 0 type 0, bit 1 type 1, bit 2 type 2 (highest set bit wins), bit 7 the in-ear music mute flag | 22 |
| `0x0136` | LE / BR link switch state | — → `00 <bits>`: bit 0 state, bit 1 owner, bit 2 reset | 22 |

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`.

---

## 8. Subscriptions — `0x02xx`

| Cmd | Name | Payload |
|---|---|---|
| `0x0200` | Query broadcast codes | — → `0x8200` = `00 <count> <codes>` |
| `0x0201` | Subscribe one event | `<code>` → `8201 00 <code>` (realme Buds Air 3S, report #203) `[CAPTURE]` |
| `0x0204` | Push | `payload[0]` = event code (section 10) |
| `0x0205` | Subscribe | `<count> <codes...>`, count first |

- `0x0200` lists the codes the buds offer. Read it before deciding that an event does not exist `[CAPTURE]`.
- `0x0205` subscribes. Use `0x0201 <code>` once per code on buds without `0x0205` in the bitmap `[VENDOR]`.
- The app asks for `01 02 03`. It adds `04` when the bitmap has `0x0405`, `08` when it has `0x040D`, and `0B` when it has `0x0412`. It keeps only the codes the buds offered `[VENDOR]`.
- Models that offer exactly `02 01` (wear, battery) never ack `0x0205`: 0 acks in 284 sends on 13 models, among them the realme Air series and T500 Pro, OnePlus Buds Z2, Nord Buds 3 and 3 Pro `[REPORT]`. Several of them push ANC changes (`03`) all the same.
- The `0x8205` ack is `01 <count>` then `<code> 00` per code `[GUESS]`. The vendor app reads none of it. The reply ends the setup.

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`.

---

## 9. Writes — `0x04xx`

Details in the sections cited. `—` = empty payload.

| Cmd | Name | Payload | Section |
|---|---|---|---|
| `0x0400` | Find my earbuds | `01` / `00` | 18 |
| `0x0401` | Gesture write | `<count> [dev, btn, act, fn]...` | 15 |
| `0x0402` | Free-music request (the buds send it) | the phone answers `00` | 22 |
| `0x0403` | Feature switch | `<id> <01/00>` | 16 |
| `0x0404` | ANC mode / hold cycle | `01 01 <mask>` / `02 <kind> <mask>` | 14 |
| `0x0405` | Fit test | `01` / `00` | 20 |
| `0x0406` | Select built-in EQ | `<id>` | 17 |
| `0x0407` | Volume enhancer (realme Buds T01; Air 5 `[CAPTURE]`; T500 Pro: louder, tested by its owner, issue #84 `[REPORT]`; T310 untested); `0x0110` reads it | `<01 on, 00 off>` | 22 |
| `0x0408` | Related-device list | `<hostType> <host MAC 6> <count>`, then `<type> <MAC 6> <state>` per device; at most 6 | 22 |
| `0x0409` | Unused | — | 22 |
| `0x040B` | Device action (realme Link) | `01 <MAC> <00 disconnect \| 01 connect \| 02 forget>` | 19 |
| `0x040D` | Golden Sound ear scan / hearing test | `04 01 <id>` / `04 00 <id>` / `02 01` / `02 00` | 20 |
| `0x040E` | Golden Sound tone / record | see section 20 | 20 |
| `0x040F` | Camera state | `<state>` | 22 |
| `0x0410` | Tone file check | — | 22 |
| `0x0411` | Golden Sound restore | `01 01 01 00 <desc>` | 20 |
| `0x0412` | Personalised ANC test | `01` / `02` / `03` | 20 |
| `0x0413` | Phone state for device switching | `<flags> 00 <values>` | 19 |
| `0x0414` | Free-dialog recovery time | `<time>` | 22 |
| `0x0415` | Golden Sound ear-scan data | `03 A8 00 <scan> <id>` / `02` / `01 00 00 00000000` | 20 |
| `0x0416` | Unused | — | 22 |
| `0x0417` | Tone file check | — | 22 |
| `0x0418` | Custom EQ create / save / delete | see section 17 | 17 |
| `0x0419` | Host capabilities | `<bits>` | 22 |
| `0x041A` | Set codec (`hiRes` models) | `<codec> <hiRes> 00` | 18 |
| `0x041B` | BassWave level | `FB 05 <level>` | 17 |
| `0x041C` | Account key | `01 01 <len> <key>` binds, `02` clears | 22 |
| `0x041D` | Screen-off broadcast delay write | `<delay>` | 22 |
| `0x041E` | 3D audio source | `00` the buds, `01` the phone | 18 |
| `0x041F` | Device build model | `<len> <UTF-8 model>` | 22 |
| `0x0420` | Game equalizer | `01 <state>` | 18 |
| `0x0421` | Spine-health range | `<state> <step>` | 22 |
| `0x0422` | Spatial type | `<type>` | 18 |
| `0x0423` | Game sound type | `<type> 01` | 18 |
| `0x0424` | LE Audio action | `<type> <value>` | 22 |
| `0x0425` | AI summary type | — | 22 |
| `0x0426` | AI prompt sound | — | 22 |
| `0x0427` | Alert-sound volume | `<level>` 1..10 | 18 |
| `0x0428` | AI translation | — | 22 |
| `0x0429` | Device manager / preferred device | see section 19 | 19 |
| `0x042B` | One-shot voice operation | `<type> <data>` | 22 |
| `0x042C` | Start or stop the sound record | `<on> 00` | 22 |
| `0x042D` | Tap sensitivity | `<level>` 1..5 | 18 |
| `0x042E` | Multi-conversation switch | `<v>` | 22 |
| `0x0430` | Speech-assist dialog status | `<status>` | 22 |
| `0x0431` | Head gesture mapping | `<type>` | 18 |
| `0x0432` | Voice-assistant control type | `<t>`: `01`, `02` or `04` | 22 |
| `0x0433` | LE / BR link switch | `<on>` | 22 |
| `0x0434` | Earbud control sound channel | `<off>`: `01` is off | 22 |
| `0x0435` | Start voice-assistant config | `00` | 22 |

- A write reply is `0x84xx`. Status `00` means accepted. Read the state back.
- `0x0401` is the gesture write `[CAPTURE]`. Its reply is `0x8401 00`. `0x0402` gets no reply at all. A wrong command number fails silently (section 15).
- Writes that QuickBuds does not send have no builder in `core/src/cmd.rs`. Their layouts are in section 22.

**Code:** `core/src/cmd.rs`.

---

## 10. Pushes — `0x0204`

`payload[0]` is the event code. `Seq` varies by model (section 3). "After the code" below means the bytes that follow
`payload[0]`. The app drops a known code with too few bytes. It keeps an unknown code as raw bytes.

| Code | Event | Layout after the code |
|---|---|---|
| `01` | Battery | `<count>` then `<part> <raw>` pairs (section 13) `[CAPTURE]` |
| `02` | Wearing | `<count>` then `<part> <state>` pairs (section 13) `[CAPTURE]` |
| `03` | ANC | `01 01 <mode LE, 1-4 bytes>` current mode; `02 <kind> <mask LE>` hold-cycle mask; `04 01 <mask LE>` the level Smart chose `[CAPTURE]` |
| `04` | Fit test | `<dev> <result>` per bud; `dev` `01` left, `02` right. A bud missing from the list has no result `[CAPTURE]` |
| `05` | Game mode | `<state>`; on four product ids (`062410` `062810` `063010` `063410`) `<x> <x> <state>`. The push confirms a game-mode write about 1 s after the ack; a read sooner returns the old value `[CAPTURE]` |
| `06` | Dual connection devices | `<count>` then devices (section 19) `[CAPTURE]` |
| `07` | No handler | — |
| `08` | Hearing test status | `<kind> <status>`; kind `02` hearing test, `04` ear scan |
| `09` | Hearing-enhancement frequency stream | `<uid u32 BE> <ear 01 L / 02 R> <total u16 LE> <index> <type> <floats, f32 LE>` (section 22) |
| `0A` | Zen-mode switch state | `<state>` `[VENDOR]`. QuickBuds has no zen-mode feature (needs the vendor's tone files) |
| `0B` | Personalised ANC result | `<result>` |
| `0C` | No handler | — |
| `0D` | Related-device info | `<flags u16 LE>` then the fields whose flag is set, in this order: bit 0 capability `<u8>`, bit 1 version `<u8>`, bit 2 wear `<u8>`, bit 3 status `<u8>`, bit 4 name `<len> <bytes>` `[VENDOR]`. Status bits: 0 phone has no active command, 1 connected by the related device, 2 HFP busy, 3 A2DP busy, 4 the other device's auto switch is closed. A field whose bytes are missing is absent |
| `0E` | Ear scan result | `<kind> <len u16 LE> <data> <id u32 BE>`; `len` is not 0 (section 20) `[CAPTURE]` |
| `0F` | Public event | `<flags u16 LE> <data>`. The first match wins: bit 0 alert-sound volume `<v>`; bit 1 nothing; bit 2 handheld device `<mode> [<MAC 6, reversed>]`, mode `00` = automatic, no MAC; bit 4 tap level `<v>` `[VENDOR]`. Bit 3 volume enhancer `<01 on, 00 off>`: the T500 Pro push `0F 08 00 <v>` before each `8407` (issue #84) `[REPORT]`; the app does not use it. Needs at least 1 data byte; a MAC needs 6 more |
| `10` | One-shot state | Voice-wakeup audio stream setup `[VENDOR]`: flags, sample-rate type, format, channels, codec, frame size u16 LE, session state, VAD state. Not built (voice wakeup is decided against) |
| `11` | Tone-change list | List of tone records `[VENDOR]`. Not built (tone files come from the vendor's servers) |
| `F1` | Gesture fired | `<side> <button> <act> <fn> <context> <int16 LE options...>`; needs 5 bytes (section 15) `[CAPTURE]` |
| `F2` | Connected-devices info (answered) | `<count>` then `<MAC 6, reversed> <times u16 LE> <nameLen> <name>` |
| `F3` | Content unknown | HeyMelody ignores it `[VENDOR]`. It is in the `0x8200` list. It falls through the vendor event switch like an unknown code |
| `F4` | Diagnostic JSON (answered) | UTF-8 JSON |
| `F5` | Head gesture type | `<type>` |
| `F6` | Head-motion try result | `<result>`; one byte `[VENDOR]` |
| `F7` | Voice-assist control type | `<bits>`: bit 0 type 0, bit 1 type 1, bit 2 type 2 (highest set bit wins), bit 7 a support flag `[VENDOR]` |
| `F8` | LE / BR link switch state | `<bits>`: bit 0 state, bit 1 owner, bit 2 reset flag `[VENDOR]` |
| `F9` | AI translation audio focus | `<v>`; online feature, not built |

Codes `07` and `0C` have no handler. Code `09` is the hearing-enhancement frequency stream. The vendor
app joins the packets until both ears are complete.

### Feature push `0x0503`

`0x0503 <count> <id> <value>...` reports a changed switch after a `0x0403` write or a buds gesture. The realme Buds T200 Lite confirm a low-latency write only with it (report #182) `[CAPTURE]`.
95 frames in ten reports prove the layout, including a 17-pair frame and one extra byte after the last
pair on OPPO Enco Buds3 Pro `[CAPTURE]`. The app feeds the pairs to the sync engine as a push, so a
model that reports the new game-mode state only here confirms the write (reports #63 and #73).

`0x0504 <id>` reports that the EQ changed. `0x0510 <type>` reports that the spatial type changed. `0x0506` (custom EQ list) and `0x0508` (one bass band) report EQ edits (section 17) `[CAPTURE]`.
`0x0508 FB 05 <level>` without the band byte reports one bass level (reports #15 and #150) `[CAPTURE]`.

`0x050E <count> (<part> <u32 LE>)...` comes from 13 models in the reports, for the left (`01`) and the right
(`02`) bud. HeyMelody reads no field of it. The meaning of the value is unknown `[CAPTURE]` `[VENDOR]`.

`0x0517 <flags>` is a link mode state: bits 0 and 1 both set mean on, bits 4 and 5 give a level (report #83:
`0B`) `[VENDOR]`.

A hold-cycle write raises push `03 02 <kind> <mask>` (section 14).

Per-model push rules are in section 21.9 and the sections it names.

**Code:** `core/src/msg.rs`.

---

## 11. Requests from the buds and replies

Some firmwares wait for these answers and reset the link when none comes. Nord Buds 3 Pro (`064414`,
issue #2) `[CAPTURE]` sends `0x0500` with a real `Seq` and `00 00 00 00`. It sends the request again,
then stops answering queries. It resets the link 3-5 s after connect, every time, if no answer comes.
Buds 4 sends `0x0500` empty and works either way.

Every answer repeats the request's `Seq` and sets bit 15 of its command.

| From the buds | Answer | Meaning |
|---|---|---|
| `0x0500` | `00 <Unix seconds u32 LE>` | Time request, sent on connect with `0x0501` `[CAPTURE]` |
| `0x050C` | `00 01 00` | Is the foreground app on a list the buds hold: no |
| `0x051C` | `00 00 00` | The app's capabilities; the middle byte is fast discovery: off |
| `0x051D` | `01` | The phone's spatial mode. The vendor app answers with the mode, and `01` for bad data; QuickBuds always sends `01` |
| push `F2` | `00 F2` | Connected-devices info, parsed or not |
| push `F4` | `00 F4 {"cmd":<its cmd>}` | Diagnostic JSON; `01 F4` when it is not a JSON object; `00 F4` when empty. Buds 4 sends these with `Seq` `FF` |
| a command outside groups `01`-`05` and `0F` | `01` | Unknown request |

- The vendor app does not answer any other push. This includes battery, wearing, ANC and `06`. `0x0501`, `0x0502` and `0x0504` get no answer.
- The vendor app adds `<zone offset seconds s32 LE>` to the time answer for models flagged for UTC timezone. Its list flags none, so the 4-byte form goes out for every model. A newer list may flag some.
- Buds 4 `[CAPTURE]`: `0x0500` answered within 5 ms, link unchanged.
- `0x0501` and `0x0502` are the camera state and shutter requests in HeyMelody. HeyMelody passes every `0x0502` to its camera feature (decided against).
- realme Link reads `0x0502 <action>` as a request from the buds `[VENDOR]`: `05` ring the phone, `06` stop the ring. The ring is the default ringtone on the alarm stream at one step below full volume, with vibration. realme Buds T200 Lite sent `0x0502 06` 23 times in report #189 `[CAPTURE]`; its meaning there is not proven.
- QuickBuds acts on `0x0502` only for a model with the `findPhone` flag. It plays the same ring and stops it on `06`, on the notification's Stop action or after 30 s. It sends no answer.

**Code:** `core/src/msg.rs`.

---

## 12. Batch query — `0x012F`

Bitmap bit 56. One message carries many queries `[CAPTURE]`: HeyMelody sends one with 24 queries after
`0x0100`, `0x0200` and `0x0205`.

- Request: `<count>` then `<cmd LE> <len LE> <payload>` per query.
- Reply: several `0x812F` messages with the request's `Seq`, each `00 <count>` then `<cmd LE> <len LE> <reply payload>` per answer. `cmd` is the query's. Handle each answer as the reply `cmd | 0x8000` with the batch's `Seq` `[VENDOR]`. An answer that runs past the end ends the list. The app drops an answer whose status byte is not `00`.
- Buds 4 query list `[CAPTURE]`: `0102 FFFF`, `0106`, `010B`, `0103`, `0101 0002`, `0114`, `0105`, `0107`, `0108 020301`, `010C 0201`, `010C 0101`, `010C 0301`, `010C 0401`, `010F`, `010D 09 05 04 0B 11 18 06 1B 1D 1C`, `0121`, `0123`, `0118 0101`, `011C`, `0115`, `011E`, `0122`, `0105`, `0109`. The reply came in three frames with 1, 21 and 2 answers.
- Buds without bit 56 (Enco Buds2) take the queries one by one. Enco Buds2 has a 4-byte bitmap `[CAPTURE]`.
- With bit 56, the connect-time reads after the event registration go out as one `0x012F`. A later status read goes alone.
- HeyMelody's `0x010D` id list for the Buds 4 is `05 04 0B 11 18 06 1B 1D 1C` `[VENDOR]`. The buds answered `00 08 05 00 04 00 0B 01 11 01 18 01 06 00 1B 00 1D 01` (no `1C`). It does not ask for `17`, `0C`, `09` or `30`-`3B`.
- QuickBuds sends its own list. A model without bit 56 takes the queries one by one.

**Code:** `core/src/msg.rs`.

---

## 13. Battery and wearing

**Battery** — query `0x0106`, reply `0x8106`, push `01`. Reply: `00 <count> <part> <raw>...`. Push:
`<count> <part> <raw>...` `[CAPTURE]`. A count of 0, or a list that runs past the end, is no list.
The parsers ignore the message and clear nothing.

- `part`: `01` left, `02` right, `03` case. Level = `raw & 7F`, charging = `raw & 80`. Example: `03 01 64 02 64 03 50`.
- A level above 100 means "not known". The realme Buds Air 3, Air 2 Neo and Q2 (all report the id `101C06`) send `FF` for the case (reports 363, 365, 366) `[REPORT]`.
- Level `0` means "not known": the app leaves that part out. The realme Buds Air7 Pro sends the case at `0` with the lid closed `[CAPTURE]` (issue #9). HeyMelody hides a part at `0` `[VENDOR]`.
- A part left out keeps its last level unless the "Hide old battery levels" setting is on. A bud in the closed case (wear `0`) that the report leaves out shows no level.
- The case, and a bud inside it, report only while the lid is open. With the lid closed, the query returns only the bud outside (`01 01 5A`) and the buds push nothing `[CAPTURE]`. The app shows the charging icon only for a part whose last report has the charging bit. OnePlus Buds Pro 3 send it for a bud in the open case (report 401) and realme Buds Air 5 for the case (report 382). OnePlus Buds 4 never send it for a bud in the case `[CAPTURE]`.
- Pushes come every 1-6 minutes on the buds' own clock, not tied to `0x0500` `[CAPTURE]`.
- Android QuickBuds also sends `0x0106` every 5 min and at the lid-close wear push (issue #47). Some buds push no case change. No capture proves that the lid-close read lands before the link drops.

**Wearing** — query `0x0109`, reply `0x8109`, push `02`. Payload: `<count> <part> <state>...`. A reply can put a status byte
before the count. The receiver accepts both, at offset 0 and at offset 1 `[CAPTURE]`. Query replies and pushes both need at least one part.
Every part must be `1`-`3`.

- The state is a set of bits `[VENDOR]`. Bit 0 means out of the case, bit 1 means in ear, bit 2 means lid open. Bit 3 means "safe remind": an earbud fell out (fall detection, switch `16`). The receiver clears bit 3 from the state. A part with bit 3 sets a fall flag for the report.
- Fall detection `[VENDOR]`: with switch `16` on, the buds play a sound and set bit 3. HeyMelody then shows a notification with "Find my earbuds". QuickBuds shows its notification once for each fall, only while the status read gives `16` on.
- Fall on the OnePlus Buds 4 `[CAPTURE]`: a right bud dropped out of the ear gave the push `0x0204 02 03 01 0F 02 00 03 04`. The bit 3 sits on the bud still in the ear (`07` → `0F`), and the dropped bud reports `00`. The bud played its sound and QuickBuds showed its notification.

| State | Meaning |
|---|---|
| `0` | In the case, lid closed |
| `1`, `5` | Out of the ear (lid closed, lid open) |
| `3`, `7` | In the ear (lid closed, lid open) |
| `4` | In the case, lid open |
| `2` | In the ear (realme Buds Air Pro `200006`: no bit 0 set) `[CAPTURE]` |

- **No in-ear sensor** `[CAPTURE]` (report #46, and the logs of the T200, T200x and Nord Buds 3r): these models answer `1` (out) for a bud in every state. They answer `0` or `4` when it sits in the case. The vendor wear-detection flag does not tell. The Bullets Wireless Z3 and the Buds Ace lack it and report `3`. The app therefore shows `1` and `5` as in the ear, with no wear label, until the buds report `3` or `7` once. It remembers that per model.
- Lid close `[CAPTURE]`: about 1 s before the socket drops, the pushes fall to `0`, ending with `01 00 02 00 03 00`. No lasting "closed" state exists. The app logs `Case closed` and skips the reconnect retries. Opening the lid brings `04 04 04` and the case battery. Buds 4 can link while the case is still closed: the first wear push is then all `0`, and the lid open changes it at once `[CAPTURE]`. The connect popup waits for that, so it needs no BLE scan.

### Other battery sources `[VENDOR]`

The RFCOMM link is not the only source. HeyMelody reads two more. QuickBuds reads the BLE advertisement for the case level. A Buds 4 capture confirms the OPPO packet's layout; the other sources have none.

- **BLE advertisement.** No connection is needed. The buds send manufacturer data of company `0x079A` (OPPO) or `0x072F` (OnePlus). realme uses `0xA408`. Numbers are little-endian.

| Offset | Size | Field |
|---|---|---|
| 0 | 3 | Product id |
| 3 | 2 | Flags |
| 5 | 2 | High byte `0x98`; low byte is `01` or `03` |
| then | 1 | Pairing state, if flag bit 1 |
| then | 6 | Other address, if flag bit 2 |
| then | 1 | Earbuds status, if flag bit 3 |
| then | 3 | Battery left, right, case, if flag bit 4 |
| then | 1 | Colour, if flag bit 5 |
| then | 2 | CRC16 value, if flag bit 6 |

  - Buds 4 `065414`, one bud out, right after a connect `[CAPTURE]`: `14 54 06 3F 00 01 98 04 <address> 09 00 B5 00 02` with company `0x079A`, not `0x072F`. Product id `065414`, flags `3F`, pairing state `04`, status `09`, only the right level valid (`B5` = 90), colour `02`.
  - Flag bit 0 must be set, or the packet is not a fast-pairing packet.
  - A battery byte has a valid flag in bit 0. When it is 0, the level is unknown. Else the level is `(byte >> 1) & 0x7F`.
  - Earbuds status `[CAPTURE]` (Buds 4): bit 0 lid open, bit 1 left out of the case, bit 2 left in the ear, bit 3 right out of the case, bit 4 right in the ear. `00` = closed case, `01` = both buds in the open case. The pairing state is `04` with a link and `00` after it ends.
  - The realme layout is at least 18 bytes. The address is at offset 8 and the lid bit is at offset 14, bit 0. Its battery bytes are unknown.
  - The Google Fast Pair service data `FE2C` (public spec) also carries battery when the buds are not discoverable. Byte 0 is flags. Then fields `0bLLLLTTTT` follow, each with L bytes. Type 3 (shown) or 4 (hidden) with L = 3 is the battery: left, right, case, in the stream's format. Buds 4 send `33` (type 3) with the lid open and `34` (type 4) with it closed `[CAPTURE]`.
  - QuickBuds scans for 10 s when the link gives no case level or `0`, at most once each 5 min. It also scans when a bud goes in or out of the case or the lid moves (at most once each 15 s), and one last time when the case closes. One sender with the link's left and right levels ends the scan after 2 s. An OPPO packet counts only with the product id of the connected buds. A `FE2C` packet names no model. It counts when one sender alone sends a case level, or when one sender alone has the link's left and right levels. Buds 4 at 2026-11-13: three senders, one with the link's 90 / 90 `[CAPTURE]`. The found case level counts for 5 min. With "Hide old battery levels" on, a report without the case starts no scan.
- **Call-audio event.** The buds send the AT command `+VDBTY` over the call-audio link. Android turns it into the broadcast `android.bluetooth.headset.action.VENDOR_SPECIFIC_HEADSET_EVENT`. The arguments are `[count, id, level, ...]`. Id 1 is left, 2 is right, 3 is the case. The level is a percent. A level of 0 is dropped. The command `+VDRV` carries the firmware versions.
- **System level.** Android keeps one battery level for each paired device. It has no left, right or case split.

Open: which models send these, and if the Air3i case level (report #184) is in them. A scan near real buds answers this.

Per-model battery and wearing rules are in section 21.8.

**Code:** `core/src/msg.rs`, `core/src/oppo/driver.rs`; `protocol/FastPairAdvert.kt` (Android BLE scan).

---

## 14. ANC (noise control)

Query `0x010C <what> <arg>`, reply `0x810C 00 <what> <arg-or-kind> <value>`, push `03`, write `0x0404`.

| Read | Reply or push | Meaning |
|---|---|---|
| `010C 01 01` | `01 01 <mode LE, 1-4 bytes>` | Current mode, a bitmask (report table below) `[CAPTURE]` |
| `010C 02 <kind>` | `02 <kind> <mask LE>` | Modes the hold cycles. `kind` `01` shared, `03` left, `04` right `[CAPTURE]` |
| `010C 04 01` | `04 01 <mask LE>` | The level Smart chose, in SET bits `[CAPTURE]` |
| — | `01 02 <level>` | Level report; the vendor app reads it, our buds never send it `[VENDOR]` |

The query `0x010C 01 01` returns `00 01 01 <mode LE>` (status, echo, value) `[CAPTURE]`. Read it on every
connect, so a reconnect corrects the display. The vendor app also reads `01 05 <mask>` as a mode mask.
QuickBuds has not seen it and does not decode it `[GUESS]`.

A read right after the SET ack can still return the old mode `[CAPTURE]`: OnePlus Buds Z2 (report 387) did, and pushed the new
mode about 0.2 s after the ack. The app shows the picked mode until the buds report it, 3 s at most. A refused SET ends the pick at once.

### SET — `0x0404 01 01 <mask>`

One bit set `[CAPTURE]`, `bit / 8 + 1` mask bytes, low byte first `[CAPTURE]`. The bit is the mode's `slot` in the
model list, never the mode's position in a list.

| Buds 4 mode | Bit | Payload |
|---|---|---|
| Off | 0 | `01 01 01` |
| ANC (last level) | 1 | `01 01 02` |
| Transparency | 2 | `01 01 04` |
| Deep | 4 | `01 01 10` |
| Medium | 5 | `01 01 20` |
| Light | 6 | `01 01 40` |
| Smart | 7 | `01 01 80` |
| Adaptive | 11 | `01 01 00 08` |

Adaptive is bit 11 (mask `0x0800`), not bit 8. Bit 8 gives `01 01 00 01`: plain Transparency `[FIRMWARE]` (Buds 4). Take the bit
from the model's `slot`, never from a mode's position in a list.

What the Buds 4 firmware does with a SET `[FIRMWARE]`:
- Payload `<type> <arg> <mask u16 LE>`. 2 bytes or fewer: status `01`. `<arg>` other than `01`: status `02`.
- Type `01` sets the mode. Type `02` sets the hold cycle (the same bits) and always succeeds. Any other type: status `01`.
- Both buds out of the ear: status `0E`. A failed mode change: status `01`.
- Bits `0x001` and `0x008` both mean Off. `0x002` is ANC at the last level. `0x004` is Transparency of the last kind.
  `0x100` is plain Transparency and `0x200` the second Transparency kind (voice enhance).
- The Buds 4 accept `0x200` although their mode tree has no voice-enhance child. Not tested by ear.
- Buds Pro 3 and Nord Buds 4 Pro use the same bits up to `0x200`; neither has Adaptive (`0x800`). Without the voice-enhance
  feature, `0x200` becomes `0x100`. The Nord Buds 4 Pro hold-cycle write takes `<arg>` `01` shared, `03` left, `04` right.

### Report table

The report table is not the SET table `[CAPTURE]`. A report names a child of the mode that was set `[CAPTURE]`:

| Raw (LE) | Mode |
|---|---|
| `0x0008` | Off |
| `0x0002` | ANC, generic |
| `0x0010` `0x0020` `0x0040` `0x0080` | Deep, Medium, Light, Smart |
| `0x0100` | Transparency |
| `0x0200` | Transparency with voice enhance |
| `0x0800` | Adaptive |

- The ANC stop reports whichever level is active. The value is a bitmask, not an enum.
- The mode tree is per model (`ancModes` in the model list): `mode`, `slot`, `variants` `[VENDOR]`. Mode ids: `1` Off, `2` Transparency, `3` Light, `8` Medium, `4` Deep, `5` noise reduction, `7` Smart, `10` Adaptive, `6` transparency with voice.
- SET sends the mode's `slot` as the bit. A level sends its child's index `[VENDOR]`.
- A report is looked up in the same tree, parents first, then children `[VENDOR]`.
- A model with no tree gets no noise control. Before the app knows the model, it uses the Buds 4 tree `[VENDOR]`.
- **realme models** `[VENDOR]`: the write table and the report table are the same. Off `01`, Transparency `02`, Light `04`, Deep and plain ANC `08`, Medium `10`, Smart `20`. The Air7 Pro's owner confirms them `[TESTED]`. The others are unverified. The Air7 Pro log's `0x810C 01 01` value `02` = Transparency.
- With no bud in an ear, the buds refuse a SET. The reply `0x8404` has status `0E` `[CAPTURE]`. One bud in an ear is enough. The app then says to put a bud in.
- After each reply `0x8404` to a mode SET, the app reads `0x010C 01 01`. The display changes only from that read or a push `03`, never from the SET.
- A push is a mode only when its two bytes after the code are `01 01`. A hold-cycle write also raises `03 02 <kind> <mask>`: that is the new cycle mask, not a mode. In the Buds 4 capture `<kind>` is `01` `[CAPTURE]`.
- The parser accepts an ANC mode push only when bytes 1-2 are `01 01`. Was: the app decoded the hold-cycle push as a mode, and the display stuck on a false mode. Is: the app treats it as the hold-cycle mask.
- Smart `[CAPTURE]`: the buds ack the SET and push `0x0080`. Right after, the buds push `03 04 01 20 00` and `03 04 01 40 00`. The lowest set bit of that mask is a SET bit: `0x20` Medium, `0x40` Light on Buds 4. The app reads it on connect for models with Smart. Buds 4 answers the read with ANC Off too, and pushes right after a Smart SET. The ANC label shows it ("ANC S·M").
- The vendor app reads a level report `01 02 <level>`. Our buds never send it. The app does not decode a mode mask `01 05 <mask>` `[GUESS]`. It does not send a level write `0x0404 01 02 <level>` `[GUESS]`.

### The hold's ANC cycle

The gesture table's `fn 08` only says "the hold cycles ANC". Which modes it cycles is a separate
setting. Clearing `fn` to `00` does not stop the cycle `[CAPTURE]`.

| | Frame |
|---|---|
| Read | `0x010C 02 01` → `00 02 01 <mask LE>` `[CAPTURE]` (`02 03` / `02 04` on per-bud holds, section 15) |
| Write | `0x0404 02 <kind> <mask LE>`, kind `01` shared, `03` left / `04` right on per-bud holds |

- The mask uses SET bits `[CAPTURE]`. Adding Adaptive moved `0x0007` to `0x0807`.
- The mask takes 1-4 bytes, the fewest that hold it `[VENDOR]`: `02 01 03` was acked and read back as `0x0003` `[CAPTURE]`.
- `kind` `01` is one setting for both buds `[TESTED]` `[CAPTURE]`. Models with a per-bud hold use `03` left and `04` right. realme models keep `01`.
- The buds drop level bits silently. They acked `0x0021` with `00` and read it back as `0x0001` `[CAPTURE]`. The ANC stop in the cycle is always bit 1.
- A single-bit mask is valid. The app never sends `0`. Clearing bit 1 alone has not been tested.
- `0x0404 01 02 <level>` is a possible level write `[GUESS]`. The app does not send it.

### Two tables, three rules

- An ANC change raises push `03`. Subscribe to `03`; without it, the change is silent.
- SET and report use different bits. Do not copy a report value into a SET payload.
- Adaptive is bit 11. Bit 8 is a different mode.

Per-model tree shapes, realme levels and counts are in section 21.3.

**Code:** `core/src/msg.rs`, `core/src/cmd.rs`, `core/src/oppo/types.rs`; `protocol/AncModes.kt`.

---

## 15. Gestures

### Gesture table

Read `0x0108`, reply `0x8108 00 <count> <entries>`, write `0x0401 <count> <entries>` `[CAPTURE]`. An
entry is 4 bytes: `<dev> <button> <act> <fn>` `[CAPTURE]`. The read reply has a 2-byte header `<status 00> <count>`.
74 bytes = 2 + 18 × 4.

- `dev`: `01` left, `02` right, `04` both buds (on-call rows, and a write that the buds fan out).
- `button`: `01` main gestures, `06` on-call group.
- `act`: `01` single, `02` double, `03` triple, `04` hold, `05` slide, `06` long hold / "super long press".
- `fn`: see the table below. `02` is listening music; the app never shows it.

A write holds a list, and the buds do not all read it `[CAPTURE]`. The realme Buds T110 `062812` and T01 `064412`
store only the first entry and ack `00` (reports #118, #418, #421). realme Link `[VENDOR]` and HeyMelody `[VENDOR]`
send one entry in each `0x0401`. The app does the same on every model:

- One frame for each entry that changes. The next frame goes out after the ack, or after 3 s without one.
- A non-zero status does not stop the list: some models answer `01` and still store the entry (Enco R4, report #406).
- One `0x0108` read after the last frame. Until its reply, a later command waits.
- The app skips an entry that already has the function. It skips nothing while a write has no read after it.

A reply with no entries replaces nothing. The app re-reads the table and diffs it after every write. A write
that matches no slot is refused loudly. The diff baseline is persisted (`QuickBudsKeyFnDiff`).

On Buds 4 a `fn` the buds do not support is accepted with status `00` and stored as none `[FIRMWARE]`. Only a read
of `0x0108` proves a gesture. In a list, the first refused entry stops the write with status `02`. The Buds 4 support `fn`
`01 02 03 04 05 06 08 09 0B 0C 0D 11 12 15 19 1A 1B 1C 1D`; `07` and `0A` only on the slide. `04` and `15` have
their own actions, with no known name. `04` is not an alias of `05`. The Buds 3 map the same `fn` up to `15` and have
no AI functions; the Buds Pro 3 add `19 1A 1B`. Their menus in the model list use only `fn` the firmware has.

`0x0402` is ignored without any reply `[CAPTURE]`. A wrong command number fails silently, so the app reads the
table again after every write and compares.

Buds 4 table (`act:fn`) `[CAPTURE]`: left/`01` `01:00 02:11 03:00 04:08 06:00 05:07`; left/`06` `02:00 03:00 06:00`; right/`01` `01:00 02:00 03:00 04:08 06:00 05:07`;
right/`06` `02:00 03:00 06:00`.

Call control `[CAPTURE]`: `0401 01 04 06 02 1D` (double tap answers and ends), `0401 01 04 06 06 1C`
(long hold declines). The clear writes are `0401 01 04 06 02 00` and `0401 01 04 06 06 00`. One write
lands on both buds. The labels are confirmed on a real call `[TESTED]`.

### `fn` values

`00 01 03 05 06 07 08 0A 0B 0C 11 1C 1D` are measured on Buds 4 `[CAPTURE]`. Do not re-derive them.

| `fn` | Function | `fn` | Function |
|---|---|---|---|
| `00` | none | `0D` | switch devices |
| `01` | play/pause | `11` | game mode |
| `02` | listening music (never shown) | `12` | zen mode |
| `03` | voice assistant | `16` | collect music |
| `05` `06` | previous, next track | `19` | AI summary |
| `07` | volume (slide; reports as `0B`/`0C`) | `1A` `1B` | AI translation |
| `08` | ANC cycle (hold) | `1C` `1D` | decline, answer and end call |
| `09` | favourite music | `20` | spy tap |
| `0A` | switch track (slide; reports as `05`/`06`) | | |
| `0B` `0C` | volume up, down | | |

On "OnePlus Buds" (`060414`) and "OnePlus Buds Z" (`060814`), previous and next are `04` and `05`
`[VENDOR]`. Which functions a row offers is per model (`gestures` and `callGestures` in the model list).

### `F1` push

`<side> <button> <act> <fn> <context> <int16 LE options...>` `[CAPTURE]`. Example, right hold:
`AA 0D 00 00 04 02 FF 06 00 F1 02 01 04 08 03`.

- `act` and `fn` are the table's pair. `fn` is the effective function (a slide reports `0B`/`0C` or `05`/`06`). A hold with `fn` cleared still reports `08`. A "modifier bits" reading does not fit.
- A frame with `act 00` is some other event `[GUESS]`. The vendor app stores the frame and reads no field of it.
- The push is diagnostic. Never use it as a control signal: read the effect from the ANC, game and wearing pushes. One double tap can report twice. The app follows faithfully. Do not "fix" it.

The table changes shape per bud and between writes `[CAPTURE]`. Slide once lived in button `01` on the
left and in two unbound buttons on the right. Writing both halves with the same `fn` folded them back
into one `btn 01` slot (19 → 18 entries). The app writes every slot that the table has for a (side,
act) pair, excluding only `btn 06`. It never hardcodes a button group or a count.

Per-model gesture menus, options and hold rules are in section 21.4.

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`, `core/src/oppo/driver.rs`, `core/src/oppo/types.rs`; `protocol/Gestures.kt`.

---

## 16. Feature switches

Write `0x0403 <id> <01|00>`. Read `0x010D <count> <ids>` → `00 <count> <id> <value>...`. Only ids the
firmware has come back `[CAPTURE]`. A missing id is a switch these buds do not have.

The reply `0x8403` carries the same seq byte `[CAPTURE]`. `payload[0]` is the status `[CAPTURE]`:

| Status | Meaning |
|---|---|
| `00` | Accepted |
| `01` | The buds lack that id (`04 0B 18 27 35` on the realme Buds T310) |
| `02` | The buds have the id and refuse it now |
| other | Refused now |

Status `02` is a condition, not a fault `[CAPTURE]`. The OnePlus Buds 4 refuses `18 01` 32 times while the phone
plays AAC. It accepts the same write while the phone plays LHDC V5.

- The id list is the model's `statusQuery` field in the model list `[VENDOR]`. A model without one gets 23 ids: `05 04 0B 11 13 18 06 1B 1C 27 28 1D 09 17 30 31 3A 32 35 37 38 3B 0C`. The `windMode` flag adds `1A`. Buds 4: `05 04 0B 11 18 06 1B 1D 1C` (matches the capture; the buds answered all but `1C`). Enco Buds2: `05 06` `[TESTED]`.
- The plain status read uses `Seq` `00` `[CAPTURE]`. The engine's own reads and writes use `C0`-`DF`, and the reply carries that seq (section 3).
- A longer list drops some links: one fixed 23-id list dropped the Enco Buds2 link (issue #5). `02 05 0D` kept it up `[CAPTURE]`.
- The id `05` is asked first for every model. The vendor app ignores the value and never writes it.
- Feature `1F` is for OPPO and OnePlus phones and is never asked.
- A game-mode write is confirmed by push `05`, not by a read. The buds apply the change about 1 s after the ack `[CAPTURE 2026-10-24]`.
- An id in the status reply does not prove the switch: see the Enco Buds3 Pro in section 21.5.

| Id | Switch | Notes |
|---|---|---|
| `04` | Wear detection (auto play/pause) | `[CAPTURE]` |
| `05` | ? | First id in every query; the vendor app ignores the value and never writes it `[VENDOR]` |
| `06` | Game mode, low latency | the apps call it Low latency mode; all models except where the bitmap has `0x0423`; there it is `28` |
| `07` | Party mode | realme Link writes `0x0403 07` (setting type 12) `[VENDOR]` |
| `08` | Auto-answer calls | realme Link writes `0x0403 08` (setting type 16, auto-answer calls, 17 of our realme models); the T310 answers `08` in the status read `[VENDOR]`. realme Link never reads it back, so QuickBuds keeps the last tap for models with the `autoAnswer` flag |
| `09` | Vocal enhancement; realme Link calls it Enhance voices | realme Buds T310: `0x0403 09 01` on, `09 00` off, both answer `00`; the status read answers `09 00` when off. realme Link reads it only at connect `[CAPTURE]`. realme Link shows the row on 16 realme models (flag `voiceBoost`) `[VENDOR]` On the T500 Pro each write also brings the push `03 01 01 02`, Transparency (issue #84) `[REPORT]` |
| `0B` | Golden Sound; the apps call it Hearing profile | section 20 `[CAPTURE]` |
| `0C` | Personalised ANC applied | the apps call it Personalised noise cancelling; the buds set it when a result applies. The T500 Pro store and read back a write (issue #84), which proves only the store `[REPORT]` |
| `0F` | Zen mode | not built; asked on 6 OnePlus and OPPO models, and no code reads the reply `[VENDOR]` |
| `11` | Dual connection | section 19 `[CAPTURE]` |
| `13` | Sound record | in both default id lists; asked on 5 models `[VENDOR]` |
| `16` | Lost reminder | HeyMelody calls it Earbud fall detection; switch `0x0403 16`; asked on 2 models (OPPO Enco Clip2, OnePlus Buds Clip, flag `lostReminder`) `[VENDOR]` and on the Buds 4 (flag `lostReminder`, a fall captured) and Enco X3i (the row says experimental); wear bit 3, section 13. The T500 Pro lack it: the status read answers a wrong id (`00 01 00 00`), but the write still gets `00` (issue #84) `[REPORT]` |
| `17` | Power saving | Either write restarts the buds; the link returns about 12 s later `[CAPTURE]` |
| `18` | Hi-Res | the apps call it High-quality audio; a quality switch, not a codec switch; a model with a codec list refuses it unless the phone plays LDAC or LHDC `[CAPTURE]` |
| `1A` | Wind noise reduction | Only models with the `windMode` flag; realme Link writes `0x0403 1A` `[VENDOR]`; the T500 Pro takes the write and reads it back (issue #84) `[REPORT]`; the Wireless 3 refuses it with status 1 (report 225) |
| `1B` | Spatial sound | the apps call it 3D audio; models without `0x012A` `[CAPTURE]` |
| `1C` | Smart volume | `[VENDOR]` |
| `1D` | BassWave | the apps call it Bass boost `[CAPTURE]` |
| `1E` | Log collection | asked on 16 models; no constant in the code `[VENDOR]` |
| `21` | Game equalizer | section 18 `[VENDOR]` |
| `26` | Find phone | realme Link writes `0x0403 26` (setting type 42, find phone, 22 of our realme models). The switch lets a buds gesture ring the phone; the ring request is `0x0502 05` (section 11) `[VENDOR]`. QuickBuds asks `26` only for the 21 models with the `findPhone` flag |
| `27` | Game sound; the apps call it game sound effects | the vendor app writes `0x0403 27` when the game-sound switch moves `[VENDOR]` |
| `28` | Game mode main switch | both default id lists ask it next to `06`; 10 models `[VENDOR]`. OPPO Enco Air5 `06D810`: `0x0403 28 01` and `28 00` ack `00`, the buds push `0x0503 01 28 <value>`, and `0x010D 01 28` reads the written value back `[TESTED]` |
| `30` `31` `32` `35` `3A` `3B` | Adaptive volume, adaptive ear, conversation awareness, hold volume, pause when asleep, head gestures | `[VENDOR]`, unverified on buds |
| `36` | Virtual bass | realme Link writes `0x0403 36` (setting type 46, virtual bass, realme Buds Clip) and reads it with `0x010D` id `36`; off by default `[VENDOR]`. QuickBuds asks `36` for the `virtualBass` flag |
| `37` | Swift Pair; HeyMelody calls it Windows Swift Pair | OPPO Enco Air5 `06D810`: `0x0403 37 00` and `37 01` ack `00`, the buds push `0x0503 01 37 <value>`, and `0x010D 01 37` reads the written value back `[TESTED]`. The same push follows the HeyMelody toggle on a second connected device `[CAPTURE]`. Other models unverified `[VENDOR]` |
| `38` | Hearing optimisation | the vendor UI writes `0x0403 38`; the `adaptive sound` label is unverified `[VENDOR]` |

- **Power saving `17`** `[CAPTURE]`: either write restarts the buds. The link returns about 12 s later and `0x810D` shows the new value. ANC, gestures, wear, codec (LHDC V5 48 kHz / 24-bit) and link parameters do not change. The buds do not bring phone audio back; the app asks for it. HeyMelody does not show this row (China-market feature `[VENDOR]`).
- **Head gesture mapping** `[VENDOR]`: `0x0431 00` = nod answers / shake declines, `01` = the reverse. Read `0x0134` → `00 <type>`, pushed as `F5 <type>`. Bitmap bit 66. Was: "HeyMelody parses only the push". Is: it parses both.
- **Game sound type** `[VENDOR]`: `0x0423 <type> 01`, Off (`0`) included. Read `0x012B` → `00 <selected> <count> <types>`. Types: `0` Off, `1` a Chinese game, `3` shooting games. Offered: the model's game sound types that the buds also list.

- **realme JieLi models** `[FIRMWARE]` (Buds T200 Lite): `0x0403` stores any id up to `0x28`, and `0x010D` reads it back. A read-back proves only the store, not the feature. The firmware handles `0x0100`-`0x0114`, `0x0120`, `0x0122`, `0x0200`-`0x0205`, `0x0400`-`0x040C` and `0x0418`.
- **realme models** `[VENDOR]` (realme Link 5.8.811): the per-model screen lists name the rows a model shows. The `statusQuery` for 30 realme models asks only for the ids of those rows: `04` smart play/pause, `06` game mode, `0B` hearing profile, `11` dual connection, `18` Hi-Res, `1B` 3D sound. Only the Air8 Pro, Air7 Pro, Air 5 Pro and Air6 Pro list a hearing profile. The T500 Pro does not (report #21), and its buds do not answer the tones. The Air7 Pro keeps its list: its owner confirmed it `[TESTED]`.
- A row whose id the model is not asked for does not show (HeyMelody parity: no Power saving or Personalised ANC on Buds 4).
- Parsed into `featureStates`, logged as `FEATURES:`. The buds' list wins over the model list while connected.

How HeyMelody builds the list `[VENDOR]`: `05`, then one id per supported feature, in this order:

`04` wear detection, `0B` hearing enhancement, `0C` personalised ANC, `0D` camera tap, `0F` zen mode, `11` dual
connection, `09` vocal enhancement, `13` sound record, `18` high-quality audio, `17` power saving, `15` smart
call, `16` lost reminder, `14` voice wakeup, `19` voice commands, `06` game mode, `1B` 3D audio, `1D` bass
boost, `1C` smart volume, `1E` log collection, `21` game equalizer, (`1F` OPPO and OnePlus phones only, skipped),
`22 23 24` neck health, `27 28` game sound effects (or bitmap `0x0423`), `30` adaptive volume, `31` adaptive ear,
`32` conversation awareness, `34` meeting assistant, `35` hold volume, `37` Swift Pair, `38` hearing
optimisation, `39` incoming-call voice control, `3B` head gestures, `3A` pause when asleep.

Ids the vendor app also builds: `0D` camera tap, `14` voice wakeup, `15` smart call, `19` voice command,
`22`-`24` neck health, `34` meeting assistant, `39` incoming-call control. Decided against: voice
wakeup `14`, voice command `19`, call control `39`, meeting assistant `34`. Planned, not built: neck health
(needs a capture first) and the camera tap `0D`. Both need no server and no vendor app `[TESTED]`.

realme Link writes the same ids: dynamic sound `1D`, enhance voice `09`, wind noise `1A`, game mode
`06`, wear `04`, dual `11`, Hi-Res `18`, 3D sound `1B` `[VENDOR]`. A second "enhance voice" setter
writes `0C` (ours: personalised ANC applied; do not assume they match). It reports power saving as
`05`, and that id is unresolved. The realme vocal-enhancement, wind-noise and dynamic-sound settings map
to `09`, `1A` and `1D`. No device test exists.

Ids `09`-`3B` without a `[CAPTURE]` are `[VENDOR]`, wired, unverified on buds. A row shows where
`0x810D` lists the id, or a hand-picked model has the flag.

### What the firmware accepts `[FIRMWARE]`

A `0x0403` write calls the firmware's set function for the id. No set function: status `01`. The function says
no: status `02`. Else `00`, and the buds read the value back and send it to the other bud. A `0x010D` read
leaves out an id that the buds do not have.

| Model | Ids the buds set and read |
|---|---|
| Buds 4 | `02 04 05 06 0B 0C 0D 11 12 14 16 17 18 19 1B 1D 1E` (no `1C`) |
| Nord Buds 4 Pro | `02 04 05 06 0B 0C 0D 11 12 13 14 15 16 18 19 1B 1D 27 28 34 37`; `1F` set only; no `1E` |
| Buds Pro 3 | `02 04 05 06 0B 0C 0D 11 12 13 14 15 16 18 19 1D 22 23 24 27 28`; `0F 1E 1F` set only; no `1B` `1C` |
| Buds 3 | `02 04 05 06 0B 0C 0D 11 12 14 16 17 18 19 1B 1D 27 28` (no `1C`) |

- `02` and `12` are plain stored bytes. No firmware code acts on them, and HeyMelody never asks for them.
- `18 01` (Hi-Res on) works only while the phone plays LHDC. Else status `02`. This is why a PC always refuses it.
- `06` is always accepted and applies after a 500 ms timer.
- Nord Buds 4 Pro: `28` (game mode on buds with `0x0423`) gets status `02` while no device counts as audio-connected.
  A PC with only the data link can get this.
- Buds Pro 3: `28` follows the same rule. An accepted `28` goes into the record of the phone that wrote it. If the buds
  find no record for that phone, they store nothing and still answer `00`. If the record is in a second mode, the value
  goes into the record, while a read of `28` returns another byte. So `28 01` can ack and still read `0` (reports #150, #179).
  On LHDC (`codec=8`), `28 01` flips `27` (game sound effects) from `0` to `1` while `28` stays `0` (report #362).
  The read does not confirm game mode on these buds.
- Vendor mode `[FIRMWARE]` (Enco Air5 Pro `06C410`, Buds Pro 3 `064014`): the buds keep one record for each phone.
  `0x0102 9A 07`, sent by the system earbud app of OPPO and OnePlus phones, sets the record's vendor mode. Then a
  write of `28` goes into `27`, and the read of `28` does not change (reports #362, #410). Any other value, `FF FF`
  too, clears the mode. HeyMelody sends `0102 FF FF` as its first query `[CAPTURE]`. The app sends it before the
  other reads on buds whose bitmap has `0x0423`. Not tested on buds. A side effect `[FIRMWARE]`: a record in vendor
  mode gets `27` = 0, until the system app connects again.
- Buds 4: power saving `17` refuses `02 14 18 19` while it is on. Turning it on saves and clears those
  switches; turning it off puts them back.
- Buds 4 also have `0D` (tap to take a photo) and `16` (lost reminder).

Per-model switch lists and flags are in section 21.5.

**Code:** `core/src/feature_sync.rs`, `core/src/oppo/row_rules.rs`, `core/src/oppo/driver.rs`.

---

## 17. Equalizer and BassWave

```
0x0406 <id>                                   select a built-in preset     reply 8406 00
push 0x0504 <id>                              the EQ changed
0x010F → 810F 00 <id>                         current EQ (Buds 4: 00-02 built-in, 04-06 custom)
0x0122 → 8122 00 <count> <presets>            custom list
0x0418 <action> <min> <max> <id> <nameLen> <name> <bands> [<freq u16 LE> <gain s8>]...     reply 8418 00 <id>
0x0403 1D <01|00>                             BassWave on, off
0x041B FB 05 <level> [<band>]                 BassWave level, -5..+5; read 0x0124 → 00 FB 05 <level> [<band>]
0x012C → 812C 00 <count> [FB 05 <level> <band>]...   all bands in one reply
push 0x0506 <count> <presets>                 the custom list changed (no status byte)
push 0x0508 FB 05 <level> <band>              one band changed
```

- realme dynamic sound `[CAPTURE]` (realme Buds T310): a switch (`1D`) and three sliders. Each slider write adds a band byte: `01` low, `02` medium, `03` high frequency. A model without the band byte ignores the write and still answers `00`. `models.json` marks these models with `bassBands` 3. realme Link 5.8.811 shows the three dynamic-sound sliders on 16 models `[VENDOR]`. realme Buds T500 Pro `[CAPTURE]` (2026-11-13): the same writes. Each `0x041B` gets `841B 00 01`, then push `0x0508` with the new band. The switch is `0x0403 1D 00|01`. The buds answer `0x012C`, not `0x0124`. The status query of a `bassEngine` or `bassBands` 3 model asks `1D`, so the app reads the switch. The Wireless 5 ANC answers `0x012C` with 3 bands (report 222). Seven models get one low-frequency slider without a band byte. That is the BassWave write, so `models.json` gives them `bassEngine`.
- The T310 does not answer `0x0124`. It answers `0x012C` with all three bands: `00 03 FB 05 03 01 FB 05 FD 02 FB 05 02 03` is low +3, medium -3, high +2 `[CAPTURE]`. Bitmap bit 54 gates `0x012C` in realme Link; the T310 sets it. The app reads it after each EQ read.
- A built-in preset write (`0x0406`) changes the three bands. Bass Boost on the T310 set +3, -2, +2 `[CAPTURE]`.

- A preset in the list: `<selected> <min> <max> <id> <nameLen> <name> <bands> <bands...>` `[VENDOR]`. `FA 06` is gain -6..+6. `FB 05` is -5..+5. The tag bytes are `FA 06` in every vendor frame seen `[VENDOR]`. Our Android app created presets with `00 00` from 6.4.0-beta.1 to 6.6.6-beta.1: realme Buds Air 5 keep `00 00`, and its bands still change the sound (report 389). A new preset gets `FA 06`, and a save corrects an old one.
- `0x0418` actions:
  - `01` create. Send id `00`. The buds assign it and return it in the reply.
  - `02` save and select. Send the whole preset, every time, also on every drag step and every rename.
  - `03` delete. The selection falls back to `00`.
- Ids are renumbered after create and delete. Read `0x0122` again each time `[CAPTURE]`.
- realme Buds T500 Pro `[CAPTURE]` (2026-11-13): 6 bands, `FA 06`, the layout above. New ids are `04`, `05`, `06`. After each `0x0418` the buds push `0x0506` with the whole list. realme Link shows no custom EQ for this model. The phone's system earbud screen does. The screen allows 3 custom presets. Deleting the selected preset selects id `03` (Clear Bass) and pushes `0x0504 03`.
- realme Buds T300 `062412` `[CAPTURE]` (issue #87, realme Link): `0x0122` with no payload lists 2 presets, ids `05` and `06`, 6 bands, `FA 06`. `0418 02` saves and selects id `06`, ack `8418 00 06`. `0x010F` then returns `00 06`, and `0x0122` moves the selected flag. No `0x0506` push. A name arrives cut to 20 bytes; who cuts it is unknown. `0407 00` and `0407 01` are acked `00`, but bit 11 is not set in the bitmap and nothing reads the state back, so the app offers no volume enhancer here.
- realme Buds Air 5 `[CAPTURE]` (realme Link, 2026-12-22): 6 bands, `FA 06`. `0418 01` with id `00` creates, the ack gives id `04`, and `0x010F` then returns `04`. Every drag step sends `0418 02` with the whole preset. Dynamic bass is one slider: `041B FB 05 <level>`, -5..+5, no band byte, ack `841B 00`. The switch is `1D`, read in `0x010D`.
- Built-in presets differ per model `[VENDOR]`: `eqPresets` lists `{mode, slot}`; `slot` is the `0x0406` id. Buds 4: 0 Balanced, 1 Clear Vocals, 2 Bass. Nord Buds 2r: 0, 1 Bold, 2. Types 1-4 are named differently where `eqKind` is `2` or the model has `eqAltNames`. 41 of 143 models have none.
- Firmware-gated lists drop entries whose `minFirmware` is above the buds' firmware `[VENDOR]` (the lower non-zero of left and right, `138` on Buds 4, unreadable = 0). Use `eqPresetsCompat`, else `eqPresetsByFirmware`, else `eqPresets`. Stable sort by `order` (0 if absent).
- realme models `[VENDOR]`: four built-ins. `0x0406` ids: 0 Nature Balance, 1 Bass Boost, 2 Clear Vocals, 3 Clear Bass (realme Link 5.8.811 names). 28 realme models have them, not in HeyMelody's list. `models.json` gives them our own types 101-104, `eqKind` 1. T110 and T01 have three other presets with unknown ids: no EQ until a capture.
- The custom preset section shows when the bitmap lists `0x0418` and the buds answered the `0x0122` preset list read, even with no preset: the user can then create one. No answer, no section. BassWave with `bassEngine` and `0x041B`, and dynamic sound (3 band sliders) with `bassBands` 3. An EQ row shows where `eqKind` is 1-4 or the custom section shows. New presets use the model's `customEqBands` (10 bands `31 62 125 250 500 1k 2k 4k 8k 16k` on 10 models), else 6 bands `62 250 1k 4k 8k 16k`. `customEqLimit` caps presets (default 3). Reads go out only where the bitmap lists them.

Per-model preset lists are in section 21.6.

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`, `core/src/oppo/driver.rs`, `core/src/oppo/eq_logic.rs`.

---

## 18. Sound and device settings

| Setting | Read | Write | Notes |
|---|---|---|---|
| Alert-sound volume | `0x0130` → `00 <level>` | `0x0427 <level>`, 1..10 | The reply to the write is `8427 00 <level>`. Send on slider release only: each write plays a prompt `[CAPTURE]` |
| Tap sensitivity | `0x0133` → `00 <level> <default>` | `0x042D <level>`, 1..5 | Flag `tapLevel`. Lower = taps trigger more easily. A change on the buds is push `0F` bit 4 (`0F 10 00 <level>`, no default byte). Warn below the default; offer a reset. Wired, unverified `[VENDOR]` |
| Head gesture | `0x0134` → `00 <type>`, push `F5` | `0x0431 <type>` | `00` nod answers and shake declines, `01` the reverse. Bitmap bit 66 `[VENDOR]` |
| Spatial type | `0x012A` → `00 <type>`, push `0x0510 <type>` | `0x0422 <type>` | `0` off, `1` fixed, `2` head tracking (Buds Pro 2, Buds Pro 3, Enco X3). Bitmap bit 47. Wired, unverified `[VENDOR]` |
| 3D audio source | — | `0x041E <source>` | `00` the buds render 3D audio, `01` the phone does. Bitmap bit 43, with `0xEF03`. HeyMelody sends only `01`; realme Link sends `00` on connect `[VENDOR]` |
| Current codec | `0x0114` → `00 <codec>` | — | Buds 4 `00 08` = LHDC V5 `[CAPTURE]`. realme Buds T200 (no `0x0123`) answer `00 01` while the phone plays LDAC (report #205). QuickBuds trusts it only from buds that answer `0x0123` |
| Codecs offered | `0x0123` → `00 <u16 LE mask>` | — | Bit k = codec k + 1. Buds 4 answers `00 46 01`, which decodes to AAC, LDAC and LHDC; the maker lists LHDC 5.0, AAC and SBC only. Trust the mask only on `hiRes` models `[CAPTURE]` |
| Codec | — | `0x041A <codec> <hiRes> 00` | `hiRes` is set only with codec 3 or 8. The buds restart `[VENDOR]` |
| Game sound type | `0x012B` → `00 <selected> <count> <types>` | `0x0423 <type> 01` | Type `0` off, `1` a Chinese game, `3` shooting games `[VENDOR]` |
| Game equalizer | — | `0x0420 01 <state>` | `01` when a game app comes to the foreground, `00` when it leaves. Applies only while feature `21` is on. Bitmap bit 44 `[VENDOR]` |
| Find my earbuds | — | `0x0400 <01\|00>` | Rings both buds; no side byte; the reply is `8400 00` `[CAPTURE]`. Warn when the buds are in the ears. realme Buds T200 Lite and T200x list `0x0400` but play no tone (report #162); realme Link has no Find item for them. The same for the realme Buds Wireless 3 Neo (report #414). `models.json` marks them `noFind` |

- Codecs: `1` SBC, `2` AAC, `3` LDAC, `4` aptX, `5` aptX HD, `6` aptX Adaptive, `7` LHDC, `8` LHDC V5. The app lists 8, 7, 3, 6, 5, 4, 2, 1 and drops 7 when 8 is offered `[VENDOR]`.
- Spatial sound and Hi-Res exclude each other `[VENDOR]`. Spatial on is `1B 01` then `18 00`; Hi-Res on is `1B 00` then `18 01`. HeyMelody warns, then writes this.
- `18` is a quality switch, not a codec switch `[CAPTURE]`. The phone's Bluetooth settings choose the codec. The switch raises the bitrate and the sampling rate only. With LHDC V5: on is 44.1-192 kHz, 400 kbps cap; off is 44.1 / 48 kHz, 256 kbps. The phone chose 48 kHz / 24-bit both times. Buds 4 has no LDAC.
- On a model with a codec list (`0x0123`), the buds accept `18 01` (`00`) when the phone uses LDAC (3) or LHDC (7, 8). They refuse it (`02`) while the phone plays AAC or SBC `[TESTED 2026-10-24]`. Read `0x0114` first. Report #33's phone played AAC, so the newer rule refuses those writes. The link stays up.
- Older models accept `18` on AAC `[CAPTURE: realme Buds Air 5 Pro #4, T500 Pro #21, Air7 Pro #27, OnePlus Nord Buds 3 Pro #50]`. The Nord Buds 3 Pro offers only SBC and AAC. The switch turns on, but the sound does not change (report #40).
- A refused `18` write changes nothing. An accepted write restarts the link. The buds return about 4 s later `[CAPTURE]`. The realme Buds T500 Pro accept it and keep the link up (report 128) `[CAPTURE]`.
- `18` and `0x8114` are per link `[CAPTURE]`: with dual connection each host reads its own value. Buds 4: phone `18=1`, LHDC V5; PC `18=0`, AAC, at the same time.
- realme models `[VENDOR]`: 3D sound is feature `1B` alone and Hi-Res is `18` alone, whatever the bitmap says. realme Link never writes one with the other (on some models it only warns).
- Smart auto-pause (pause only when both buds leave) is an app feature, not firmware. The app sends a media pause key. It and switch `04` are mutually exclusive in the UI.
- **Two ways for spatial sound** `[VENDOR]`: if the bitmap has `0x012A` (bit 47), the app writes `0x0422 <type>`. The types are `0` off, `1` fixed and `2` head tracking. It reads `0x012A` → `00 <type>`. The buds push `0x0510 <type>`. Else the app uses feature `1B`. Head tracking only where `spatialModes` has `2` (Buds Pro 2, Buds Pro 3, Enco X3). `0x0422` is wired, unverified.
- The Air7 Pro lists `0x012A` / `0x0422` but leaves `0x012A` unanswered `[VENDOR]`. Our key `spatialToggle` covers the realme models with 3D sound. It works on the Air7 Pro (its owner, issue #9). It is unverified on the others.
- **Who makes the 3D effect** `[VENDOR]`: HeyMelody shows the 3D audio row on a model with `spatialTypes` when the bitmap has `0xEF03`: the buds make the effect. Without `0xEF03`, the phone makes it. HeyMelody then shows the row only on Android 13 or later, only on an OPPO or OnePlus phone that supports these buds, and only when the bitmap lacks `0xEF04` (`0xEF04` = the buds have no motion sensor).
- OnePlus Nord Buds 3r `065854` has no `0xEF03` `[CAPTURE]`. The buds accept `0x0403 1B`, push `1B` and read it back, but no effect plays on other phones (a Redmi pad, reports #99, #142, #187, #188, issue #40). The switch works on the wire; the sound needs an OPPO or OnePlus phone. On a OnePlus or OPPO model whose bitmap lacks `0xEF03`, QuickBuds drives the phone's spatializer instead of `1B`. It shows the row only on Android 13 or later, on a phone whose `Spatializer.isAvailable()` is true. On an OPPO, OnePlus or realme phone the switch writes the OPLUS parameter. Android lets no normal app turn on the spatializer of other phones, so there the switch opens the Bluetooth settings. Elsewhere, and on the desktop, the row is hidden.
- **The phone's spatializer** `[VENDOR]`, not RFCOMM: state from the Android `Spatializer` (`isAvailable`, `isEnabled`, `isHeadTrackerAvailable`). Writes are audio parameters: `OPLUS_AUDIO_SET_SPATIALIZER_AUDIO;setEnabled;<true|false>`, `…;setDesiredHeadTrackingMode;<n>`, `…;setHeadTrackerEnabled;<bool>;<MAC>`. Reads: `OPLUS_AUDIO_GET_SPATIALIZER_AUDIO;getDesiredHeadTrackingMode` (`1` = head tracking) and `…;getHasHeadTracker`. The store HeyMelody never uses this path; the phone's built-in version does. Whether the phone takes the write from a normal app is untested. QuickBuds reads `isEnabled` back 600 ms later and, on no change, opens the phone's page (`oplus.intent.action.settings.HOLO_AUDIO` in `com.android.settings`).
- **3D audio source** `[VENDOR]` (bitmap bit 43, with `0xEF03`): `00` the buds render 3D audio, `01` the phone does. HeyMelody sends only `01`, when the phone's own spatializer takes over. realme Link sends `00` on every connect (no realme model prefers the phone). The apps do the same for `spatialToggle` models. Issue #9's "`1B` changes nothing" was a false alarm: the buds play no sound on the switch.
- **Codec picker** `[VENDOR]`, wired: models with `hiRes` (Enco X2, Enco Air3 Pro, Enco Free3) and `0x0123` in the bitmap. It replaces the Hi-Res switch. Write `0x041A <codec> <hiRes> 00`; `hiRes` only with codec 3 or 8 (else `0`). The buds restart; the app warns and asks for phone audio on the reconnect.

Per-model codecs, spatial and Hi-Res rules are in section 21.7.

**Code:** `core/src/cmd.rs`.

---

## 19. Dual connection

```
0x0112 → 8112 00 <count> <entries>            push 0x0204 06 <count> <entries>
entry: <MAC, 6 bytes reversed> <len> <state> <flags> <nameLen> <name UTF-8>
```

The entry layout is `[CAPTURE]`.

- `len` counts state, flags, nameLen and name.
- State `02` is connected. State `00` is not connected. A dropped device stays in the list `[CAPTURE]`.
- Flags: bit 0 this phone, bit 1 main audio device, bit 2 playing, bits 3-5 device type `[VENDOR]`.
- Toggle: `0x0403 11 <00|01>`, then `0x0413` with auto switch: `08 00 01` after off, `08 00 00` after on. The app sends it also when the screen opens `[CAPTURE]`. The app repeats the frame verbatim.
- `0x0413 <flags> 00 <values>`: the phone's state. One byte for each set flag, in bit order. Bit 0 protocol version, bit 1 screen on, bit 2 held by hand, bit 3 auto switch on, bit 4 music playing `[VENDOR]`. A `0` flag byte with no values (`00 00`) is valid. So `08 00 01` = auto switch on.
- Device manager `[VENDOR]`, wired, unverified: models whose `dualDevice` lists it (13 models; bitmap bit 59 `0x0429` `0x0132`. Buds 4 lacks it). `0x0429 01 <MAC>` connect, `02 <MAC>` disconnect, `03 <MAC>` unpair (`unpairDevice`, on all 13). The MAC is in written order, the reverse of the list. Preferred device: `0x0429 04 00` automatic, `04 01 <MAC>`. Read `0x0132 02` → `00 02 <00 | 01 <MAC>>`.
- Device action `[VENDOR]`, wired, unverified on realme buds: realme Link's form. `0x040B 01 <MAC> <action>`: `00` disconnect, `01` connect, `02` forget. The MAC is in list order. realme Link sends it from its dual-connection page (23 models in `models.json`, flag `deviceAction`) when the bitmap has `0x040B`. HeyMelody does not send it.
- Bitmap bit 29 covers `0x0112` and `0x040B` together, so the bit does not prove `0x040B`. OnePlus Buds 4 `065414` list it, but do not answer `0x040B 01 <MAC> 02`, and the device stays in the list `[CAPTURE]`.
- QuickBuds sends `0x0429` where the model lists the function and the buds take it, else `0x040B` on `deviceAction` models (`device_route`). It reads `0x0112` again after the write. The row keys are `dualManage` and `dualForget`.
- Related-device push `0D` (section 10) and the handheld device in push `0F` bit 2 belong to the same automatic switching. QuickBuds does not use them.

Per-model dual rules are in section 21.11.

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`.

---

## 20. Golden Sound, fit test, personalised ANC

### Golden Sound (hearing profile)

`[VENDOR]` `[CAPTURE]`. On and off: `0x0403 0B <01|00>`. It applies the record stored on the buds. The
buds hold only the active record. The phone keeps the list. A record: a 4-byte id (big endian, chosen
by the phone), 12 hearing values, 168 bytes of ear-scan data. A hearing value is
`<side 01 L / 02 R> <freq 01..06> <value, signed>`. The 12 values are left ears 1-6 then right ears
1-6. Every frame below matches a HeyMelody capture `[CAPTURE]`.

| Step | Frames |
|---|---|
| Read the active record | `0x0115` → `00 03 0C <12 values> <id> <name ASCII>`; `0x011E` → `00 03 A8 00 <168 scan> <id>` |
| Ear scan | `0x040D 04 01 <id>` start, `04 00 <id>` stop; the result arrives about 8 s later as push `0E 03 A8 00 <168> <id>` |
| Hearing test | `0x040D 02 01` start, `02 00` stop |
| Tone | `0x040E 03 01 <side> <freq> <value>`; `0x040E 04` stops it and goes before each new level |
| Apply | `0x0411 01 01 01 00 <desc>` (when the record has a description id; `0B` in the capture), `0x040E 03 0C <12 values> <id> <name>` (the name is the date, "2026/09/29 01:53"), `0x0415 03 A8 00 <scan> <id>` (when there is a scan), then `0x0403 0B 01` |
| Clear | `0x040E 02` and `0x0415 02`; after the test `0x040E 01 00 00000000` and `0x0415 01 00 00 00000000` |
| Status push `08` | `<2 test / 4 scan> <s>`: 1 or 3 audio playing, 2 or 4 resumed, 5 a bud out, 6 back in, 7 timed out |
| Filters | `0x0116 0C <12 values> <id>` → `00 <id> 04 <count LE> <packet> <enhance type> <floats>`; `0x011F A8 00 <scan> <id>` → `00 <id> 04 <rate LE> <count LE> <packet> <floats>` |

- Floats are little endian, left ear first, then right. A count is a multiple of 12. They are biquads `a0 a1 a2 b0 b1 b2`: 60 floats = 5 per ear, 72 = 6. The `0x0116` filter rate is 44100.
- **Android → Hearing profile → Sound details.** For the selected ear the table evaluates the same filters as
  the radar at 80, 250, 1200, 2400, 4800 and 10000 Hz. It keeps the signed gain before the radar takes
  its absolute value and clips it. Each section contributes `20 log10(|B| / |A|)` dB. The ear scan uses
  its reported rate. When a scan is expected the total waits for both filters. Missing values show a
  dash. A saved polygon cannot recover the sign. These figures describe the profile even when switched
  off. They exclude other effects and are neither hearing thresholds nor measured sound pressure.
- On realme models with `spatialToggle` the same panel shows the 3D and, where present, Hi-Res switches
  independently (§18). On `bassBands: 3` models it shows the dynamic sound switch and last known low,
  mid and high control levels (§17). These can come from a read, push or acknowledged edit. Zero is a
  level, separate from the switch. The known messages give no mapping to crossover frequencies, gain
  curves, dynamics or spatial delays. The panel never adds these levels to the profile response.
- [Sound details](SOUND-DETAILS.md) also documents the per-Hz filter calculations, phase, group delay,
  CSV and external A/B measurements. The optional Air7 Pro step estimates come from a third-party
  report linked there. They are separate from the protocol fields, measurements and profile data.
- A refused write (`0x840D` or `0x840E` with a non-zero status) ends the step `[VENDOR]`. Status `08` or `09`: audio plays. `0F`: another connected device is busy; the OnePlus Buds 3 sent it to a hearing-test start (report #248) `[CAPTURE]`. Reports #279 and #280 (Buds 3, Windows) show the same refusal with both buds in the ears, also with dual connection off (#280: status `11=00`). The cause is not known: it needs a capture of the vendor app's ear scan on the Buds 3. The Buds Pro 3 (#150) and Buds 4 (#260) start the test with dual connection on `[CAPTURE]`.
- The OPPO Enco Air5 Pro refuses an ear-scan start (`0x040D 04 01 <id>`) with status `01` on Windows (6 times, report #44). The cause is unknown. The wear state is a guess `[CAPTURE]`.
- `0x040F 01` in the capture is an unrelated camera feature.
- Slider: 25 stops `-120 -88 -55 -52 -49 -45 -41 -38 -35 -30 -25 -22 -19 -15 -11 -8 -5 -1 3 5 7 10 13 15 17`. Each move plays a tone, at most every 300 ms, starting near `-30`. The saved value is the stop snapped to the nearest of `-55 -49 -41 -35 -25 -19 -11 -5 3 7 13 17`. A loudness warning shows once at 10 or more.
- Radar graph: per ear, add the hearing and ear-scan biquads in dB (`20 log10 |B/A|`, 44100 Hz default). Read at 80, 10000, 4800, 2400, 1200 and 250 Hz (80 at the top, clockwise). Radius = `max(2, -|dB| × 10 / scale + 10)`, scales 7.5, 15, 15, 12.5, 12.5, 7.5. 10 means no change.
- The ear scan exists only on models whose list has `hearingScan`.

### Fit test

`[VENDOR]` `[CAPTURE]`. `0x0405 01` start, `00` stop. The reply is `00`. The result is push
`04 <dev> <s> <dev> <s>`: `1` good, `0` average, `6` poor, else an error. Buds 4: about 8.6 s →
`04 01 01 02 01`. Both buds must be in the ears. The app stops after 15 s and when the sheet closes.
It needs event `04` subscribed.

### Personalised ANC

`[VENDOR]`, wired, unverified. Model flag `personalAnc` (11 models), bitmap bit 26 (`0x0412`,
`0x011A`). Buds 4 lacks it.

| Step | Frame |
|---|---|
| Is a result stored? | `0x011A` → `811A 00 <exist>`; non-zero = yes |
| Test, use the stored result, cancel | `0x0412 01`, `02`, `03`; reply status `0F` = another connected device is busy |
| Result | push `0B <r>`: `0` applied, `1` too quiet, `2` poor fit, `3` wind, `4` movement, `5` audio or call |
| Off | `0x0403 0C 00`. The buds set `0C` on themselves when a result applies |

Both buds must be in the ears. The app waits 5 s for `0x811A` and 15 s for a result, and cancels when
the dialog closes.

Per-model Golden Sound, fit-test and personalised ANC rules are in section 21.10.

**Code:** `core/src/cmd.rs`, `core/src/msg.rs`, `core/src/oppo/driver.rs`.

---

## 21. Per-model rules

Every rule in this section names the model id, the byte and the value. A topic section points here.

### 21.1 Product id and model lookup

- Four colour ranges fold into one id before the lookup `[VENDOR]`: `100100`-`100102` → `060414`, `100200`-`100202` → `060814`, `108100`-`108102` → `068414`, `108200`-`108202` → `068814`.
- The model list matches the Bluetooth name exactly first, then the product id. An entry that matches both wins, then the first name match, then the first id match `[VENDOR]`.
- A model picked by hand overrides the lookup until other buds connect `[VENDOR]`.
- OPPO Enco Buds2: the model entry is `064810`, but the buds report product id `060C12`, the realme Buds Q2s id (issue #5) `[CAPTURE]`. A renamed device matches no name and falls back to its id.
- OnePlus Buds 4: model id `065414`, product id `00 14 54 06` `[CAPTURE]`.
- OnePlus Nord Buds 3 Pro `064414` (issue #2) `[CAPTURE]`.
- OnePlus Buds Pro `060C14` `[VENDOR]`.
- OnePlus Buds `060414`. OnePlus Buds Z `060814` `[VENDOR]`.
- Our keys for per-model exceptions (code tests no model name): `oldTrackBytes` (OnePlus Buds, Buds Z: previous and next track are `fn` 4 and 5), `holdAncOne` (Buds Pro `060C14`: the hold shows its ANC levels as one ANC), `eqAltNames` (Enco R, Enco Air2: types 1-4 have other names), `eqGentle4` (Enco R: type 4 is Gentle) `[VENDOR]`.

### 21.2 Bitmap and command support

- No reply to `0x0103` although the app always asks: Nord Buds 3r, T300 (also to realme Link), Enco Buds3 Pro, Enco Air5, Enco Buds2 Pro, Enco Air3i, Nord Buds 2r (reports 99, 103, 61, 173, 139, 184, 140) `[REPORT]`. Their product id comes from another source.
- One product id can belong to several models: `060C12` Enco Buds2, Q2s, Air 5 Pro, Enco Air2i; `062414` Nord Buds 2, realme Buds Air 5; `060020` T100, Cobble Speaker; `200006` Air Pro, Air 3S; `101C06` Air 3, Air 2 Neo, Q2 `[REPORT]`. Use the Bluetooth name first.
- `PayLen` can be wrong on more than `0x8100`: one byte short on `0x8114` and `0x8123` and one too many on `0x841E` (realme Air7, Air7 Pro, Air8, Air8 Pro, T500 Pro), one short on `0x8114` (Nord Buds 3, 3 Pro) and on `0x810D` (Buds Z2) (reports 209, 50, 62, 96) `[REPORT]`.
- In `0x810D` many realme models and some OnePlus models count every id that was asked. An unknown id ends the list as `00 00` or as leftover bytes, for example `00 AC` on the Buds Z2 (report 96) `[REPORT]`.
- `0x012A` is in the bitmap but gets no reply: Air7, Air7 Pro, Air8, Air8 Pro, T500 Pro, realme Buds Clip `[REPORT]`. The Air6 and Air 5 do not answer `0x0200` (reports 30, 255) `[REPORT]`.
- These connect only on `00001107-…`; `0000079A-…` fails: Buds Z2, Nord Buds 2, Nord Buds 2r, Enco Buds2 Pro, Bullets Wireless Z3, Bullets Wireless Z2 ANC (reports 96, 122, 140, 139, 397, 367) `[REPORT]`.
- OnePlus Buds 4 `065414`: bitmap `00 FF 77 5A EA 67 0E 20 07` `[CAPTURE]`. It enables every command the app uses, not `0x0422` / `0x012A`.
- OPPO Enco Buds2 (model entry `064810`, reported product id `060C12`): 4-byte bitmap `00 9B 2C 50 80` `[CAPTURE]`. It offers `02 01` and sends no `0x8205`. A long `0x010D` list dropped its link (issue #5). `02 05 0D` kept the link up `[CAPTURE]`.
- OnePlus Nord Buds 3 Pro `064414`: offered codes `00 02 02 01` (wear, battery) `[CAPTURE]`. It sent no `0x8205` when asked for `01 02 03 04 08 0B`. It pushed an ANC change once without `03`.
- OnePlus Buds 4 `065414`: `0x8205` ack `01 02 01 00 02 00`; for five ids `01 05 01 00 02 00 03 00 04 00 08 00` `[GUESS]`.
- OnePlus Buds 4 `065414`: `statusQuery` `05 04 0B 11 18 06 1B 1D 1C` `[CAPTURE]`. The buds answered `00 08 05 00 04 00 0B 01 11 01 18 01 06 00 1B 00 1D 01` (no `1C`) `[CAPTURE]`.
- OPPO Enco Buds2 (model entry `064810`, reported product id `060C12`): `statusQuery` `05 06` `[TESTED]`.
- realme Buds T310 `063C12`: the status reply uses status `01` for ids `04 0B 18 27 35`, so the buds lack them `[CAPTURE]`.
- A model without `statusQuery` (hand-added): 23 ids `05 04 0B 11 13 18 06 1B 1C 27 28 1D 09 17 30 31 3A 32 35 37 38 3B 0C`, plus `1A` where it has `windMode` `[VENDOR]`.
- The Enco X4 `06EC10` and Buds Pro 4 `067814`: `statusQuery` starts `05 04`, so the app asks for `04`.
- The `statusQuery` lists come from 85 HeyMelody models (HeyMelody 116.9.0). All 85 match the HeyMelody 117.6.6 id rule. The lists leave out `22`-`24`, `3C` and `3D` `[VENDOR]`.
- 30 realme models have a `statusQuery` with only the ids of the rows their realme Link screen shows: `04`, `06`, `0B`, `11`, `18`, `1B` `[VENDOR]`.
- realme models with `dualDevice` (11 models): bitmap bit 59 `0x0429` / `0x0132`. Buds 4 lacks it `[VENDOR]`.
- Models with `personalAnc` (11 models): bitmap bit 26 `0x0412` / `0x011A`. Buds 4 lacks it `[VENDOR]`.
- realme Buds Air Pro `200006` (issue #49): product id bytes `06 00 20`, reported as `200006`. The list's old id `8CD10F` is gone. Handshake bitmap `00 FF FF` (bits 0-15), so notifications are registered one by one with `0x0201` `[CAPTURE]`.
- realme Buds Air Pro `200006`: realme Link asks one id for each `0x010D` frame (`01 <id>`). Only `04` (=1), `05` (=0) and `06` (=0) answer with their own id. Any other id gets an entry whose id byte differs (`00 40`, `E6 BD`, `0D 0C`: stale memory) `[CAPTURE]`. `statusQuery` is `05 04 06`, and `gameId` 6 keeps `28` out of the ask list. Reading the junk is not needed: the cause was the long ask list, so the app no longer asks those ids. A reply to a list with unsupported ids is not captured `[GUESS]`.
- OnePlus Buds 4 `065414`: HeyMelody parity hides Power saving and Personalised ANC, because its list does not ask for `17` or `0C` `[VENDOR]`.

### 21.3 ANC

- realme Buds Air Pro `200006`: `0x010C` with an empty payload returns two replies, `00 02 02 0B` (hold cycle, kind `02`, mask `0B` = Off + Transparency + ANC) and `00 01 01 <mask>` `[CAPTURE]`. The app log shows the same replies for `01 01` and `02 01`. The mode is one byte, the SET mask itself: `08` ANC, `01` Off, `02` Transparency. Write `0x0404 01 01 <mask>`, ack `00` `[CAPTURE]`. This is the realme slot convention (`ancModes` slot 3 ANC, 0 Off, 1 Transparency, as on the T300) `[CAPTURE]`.
- realme Buds Air Pro `200006`: the hold cycle is kind `02`, one mask for both buds. Write `0x0404 02 02 <mask>`, ack `00` (masks `03`, `0B`, `0A`, `09` seen) `[CAPTURE]`. Our key `holdType` 2 sets the kind. The app reads it with `0x010C 02 02`, not captured `[GUESS]`.
- Buds 4 style: with or without Adaptive `11`, with or without Medium `[VENDOR]`.
- OPPO Enco Air5 `06D810` (firmware `116.116.101`): the `ancModes` tree in `models.json` matches the buds `[TESTED]`. SET and the `0x0204 03 01 01` push use the same one-byte mask: Off `01`, Transparency `04`, Deep `10`, Medium `20`, Light `40`, Smart `80`. HeyMelody names the levels High, Moderate, Low and Auto. After Smart the buds push `03 01 01 80`, then `03 04 01 <mask>` with a one-byte mask; `20` came with HeyMelody's "Auto: Moderate" `[CAPTURE]`.
- Buds 4 `065414` tree: `Off 0`, `ANC 1`, `Transparency 2`, `Deep 4`, `Medium 5`, `Light 6`, `Smart 7`, `Adaptive 11` `[CAPTURE]`. Off has a report child at 3. Transparency has one at 8.
- Tree shape `NC 0, Off 1, Transparency 2` (9 models) `[VENDOR]`: Buds 4's Off bytes turn ANC on there `[VENDOR]`.
- Tree shape `Off 0, Transparency 1, Light 2, Deep 3` (Enco X `061410`, Buds Z2 `061014`), plus `Smart 4` on Buds Pro `060C14` `[VENDOR]`.
- The app does not offer voice-transparency modes that need a per-bud support read (4 OPPO models) `[VENDOR]`.
- realme models `[VENDOR]` (bits in section 14): as a tree, Off 0, Transparency 1, ANC 3 with children Light 2, Deep 3, Medium 4, Smart 5. Only the levels a model has. T200 `065452`, T300 `062412`, T500 `067052`, T200x `065852` and Wireless 3 `050812` have plain ANC. N1 `064012` and T310 `063C12` have no Smart. 21 realme models have this tree in `models.json`.
- OnePlus Buds Pro `060C14`: shows `3` / `4` / `7` as one "ANC" option `[VENDOR]`. Its bit is the current level's, or Smart's (bit 4) outside ANC.
- Buds Z2 `061014` and Enco X `061410`: list strong (4) and weak (3) as their own cycle options `[VENDOR]`.
- OnePlus Buds 4 `065414`: Smart SET bit 7 is acked and pushed as `0x0080` `[CAPTURE]`. Right after, the buds push `03 04 01 20 00` and `03 04 01 40 00` `[CAPTURE]`.
- OnePlus Buds 4 `065414`: no bud in an ear refuses a SET with status `0E` `[CAPTURE]`. One bud is enough.
- realme Buds Air7 Pro `064C12`: its hold cycle is `0A` = ANC + Transparency. The cycle is one mask for both buds: write `0x0404 02 01 <mask>`, read `0x010C 02 01`. Our key `sharedHold` keeps type 1 on a per-bud hold `[VENDOR]`.
- OnePlus Buds 4 `065414`: hold mask `0x0007` before Adaptive, `0x0807` after `[CAPTURE]`.
- OnePlus Buds 4: `0x0021` was acked `00` and read back `0x0001`; level bits are dropped silently `[CAPTURE]`.
- Enco X `061410`, Buds Z2 `061014`, Buds Pro `060C14`: Smart is bit 4 where the model offers it.

### 21.4 Gestures

- The Enco Buds3 Pro and Nord Buds 3r answer a gesture write with status `01`, but the next `0x0108` read shows it applied (reports 61, 142) `[REPORT]`.
- The realme Buds T500 Pro store a single tap, ack it and read it back, but never run it (issue #84) `[REPORT]`.
- realme Buds Air Pro `200006` `[CAPTURE]`: the `0x0108` read needs the payload `0E 01 03 04 05 06 0B 0C 08 0D 11 1F 1A 1B 00`. The empty read gets `00 00` (our key `gestureQuery`). The reply table is sparse: a gesture set to Off has no entry (`00 05` + 5 entries: `02 01 02 05`, `01 01 03 06`, `02 01 03 06`, `01 01 04 08`, `02 01 04 08`).
- realme Buds Air Pro `200006` `[CAPTURE]`: a write is one entry, `0x0401 01 <dev> 01 <act> <fn>`, ack `00`. Act `02` is the realme Link "Tap", `03` "Triple tap", `04` the hold. `fn`: `01` play/pause, `06` next, `05` previous, `03` voice assistant, `08` switch noise modes, `00` off. A write for an act with no entry creates it. Our key `sparseGestures` makes the app write one entry and read an absent entry as Off. The `options` mask is the Tap options (`741`: none, voice assistant, play/pause, previous, next, noise cycle); Triple tap uses the same mask `[GUESS]`, only play/pause, next and Off are captured.
- Buds 4 `065414` table (`act:fn`) `[CAPTURE]`: left/`01` `01:00 02:11 03:00 04:08 06:00 05:07`; left/`06` `02:00 03:00 06:00`; right/`01` `01:00 02:00 03:00 04:08 06:00 05:07`; right/`06` `02:00 03:00 06:00` `[CAPTURE]`.
- Buds 4 `065414`, slide set to none `[TESTED]`: the next read has no `01 05 07`, but `02 05 00` and `03 05 00` for that bud. Slide set to volume again gives the one button `01` entry back. Match a slide by bud and action, never by button.
- Send several gesture changes one entry at a time, with one `0x0108` read after the last (section 15). A read between two writes shows the old table, and a later write built from it undoes a change `[TESTED]`.
- Buds 4 `065414` call control `[CAPTURE]`: double tap `0401 01 04 06 02 1D`, long hold `0401 01 04 06 06 1C`; clear with `02 00` / `06 00`. One write lands on both buds `[CAPTURE]`.
- OnePlus Buds `060414` and OnePlus Buds Z `060814`: previous and next are `04` and `05` `[VENDOR]`.
- Per-model menus: `gestures` and `callGestures` in `models.json`, one entry per row, `{gesture, options, minSelected}`. `options` is a mask: bit 1 voice assistant `03`, bit 4 play/pause `01`, bit 8/16 volume up/down `0B`/`0C`, bit 32/64 previous/next `05`/`06`, bit 128 noise cycle `08`, bit 256 favourite music `09`, bit 512 none `00`, bit 1024 volume `07`, bit 2048 switch track `0A`, bit 4096 switch devices `0D`, bit 8192 game mode `11`, bit 32768/65536/131072 collect music/zen/AI summary `[VENDOR]`.
- Buds 4 `065414`: `1:516 2:8807 3:3154531 5:3584`, hold `27`. It matches HeyMelody's menus `[TESTED]`.
- `gesture` → `act`: 1-6 are themselves. 16/17/18 = acts 1/2/3 (stem-press models). 11, 20, 27 = the hold's ANC cycle on act 4 (options = the model's top-level noise modes). 7, 8, 12-15 are text-only rows.
- Call control (all `btn 06`, `dev 04`): 28/32 = act 1, 29/33/36 = act 2, 30/34 = act 3, 31/35 = act 6. `options` 524288 = answer/end `1D`, 262144 = decline `1C`, 131072 = AI summary. A row without none (512) has one fixed option and writes nothing.
- OPPO Enco Air5 Pro `06C410`: the `F1` gesture report carries button id `06` `[VENDOR]`.
- realme models `[VENDOR]` (realme Link, issue #8), wired: per bud, double tap, triple tap and hold, the same `fn` bytes, `dev` 1 / 2, `btn 01`. The Air7 Pro's owner confirms them `[TESTED]`. The others are unverified.
- Holding both buds (Air 3S `061012`, T01 `064412`, T110 `062812`, T200 Lite `065052`, T200x `065852`): one entry `04 01 04 <fn>`, game mode `11` or none. The buds read it back as its own `dev 04` entry. Our key `bothHold` shows it as a gesture row. The app writes it like an on-call row. Not offered: volume on the noise-cycle hold (T500 `067052`, Air8 `066812`, T200x `065852`), AI options.
- realme neckbands (Wireless 3 Neo `050C12`, 5 ANC `051412`, 6 `051C52`, 6 ANC `052052`, 6 Neo `051812`): one button written as the left bud, `01 01 <act> <fn>`. Act 1-4 (single, double, triple, hold). Our key `oneButton` hides Left / Right. The battery reply holds one entry, device `01` (`01 01 1E`). The wear reply still lists left, right and case (`03 01 01 02 01 03 04`) and means nothing: the apps show one level and no wear state (report 223). The app does not offer the noise button of the two ANC ones (`01 04 01 08`, single press = the noise cycle).
- Other neckbands with `oneButton` `[REPORT]`: realme Buds Wireless 3 `050812` (reports #23, #225: battery `01 01 5A`, gestures on device `01` only), OnePlus BulletsWireless Z2 ANC `050C14` (#114, #367: battery `01 01 64`, wear always `03 01 03 02 03 03 04`) and OnePlus Bullets Wireless Z3 `051014` (#17, #59: battery `01 01 0A`, no `0x0108`; `0x010D` answers `06` and `28` with 0, but `0x0403 06 01` gets status 1, so it has no low latency, #397 to #399). The other neckbands (Enco M31, M33, Wireless 2, 2S, 2 Neo, Wireless Pro, DIZO Wireless) have no report yet; Enco M32, Bullets Wireless Z2 and Enco Quiet have no SPP.
- Per-bud hold (`holdMask`, 28 models) `[VENDOR]`: options 512 none, 128 noise cycle, 1 voice assistant, 8192 game mode. Each bud is written alone (`dev` 1/2, `act 04`). The cycle mask per bud uses type 3 / 4, read with `0x010C 02 03` / `02 04`.
- Minimum modes in the cycle: `minSelected`, else 2 on OnePlus models and per-bud holds, else 1 (Buds 4: 1) `[VENDOR]`.

### 21.5 Feature switches

- realme Link rows: dynamic sound `1D`, enhance voice `09`, wind noise `1A`, game mode `06`, wear `04`, dual `11`, Hi-Res `18`, 3D sound `1B`; a second enhance voice setter writes `0C`; power saving is reported as `05` `[VENDOR]`.
- Models with `windMode`: `0x010D` asks `1A` only for them. realme Buds Air7 Pro `064C12`, T310 `063C12` and T500 Pro `066452` have the wind-noise row in realme Link (T500 Pro: issue 30). Report #46 says the vendor app shows it `[VENDOR]`. No capture proves that every `windMode` model answers `[GUESS]`.
- A `windFirmware` gate hides the row below that firmware, part by part. realme Buds Wireless 3 `050812` on `1.1.0.65` answers `1A=0` for any id; realme Link shows the row from `1.1.0.100` (report 225) `[VENDOR]`.
- realme models with a hearing profile `[VENDOR]`: Air8 Pro `066C12`, Air7 Pro `064C12`, Air 5 Pro `061C12`, Air6 Pro `063012`. The T500 Pro `066452` does not list one (report #21), and its buds do not answer the tones.
- OPPO Enco Buds3 Pro: `1B` is in the status reply and reports `1B=1`, but `0x012A` is absent; two owners hear no 3D audio (reports #60 #61). The row is hidden through `statusQuery` `05 11 06` `[CAPTURE]`.
- `06` is game mode on every model except where the bitmap has `0x0423`; there it is `28`. Both default lists ask `06` and `28` next to each other `[VENDOR]`.
- On a `0x0423` model HeyMelody has two switches `[VENDOR]`. The main page writes `28`, the game mode main switch. The game page writes `06`, low latency, and a game sound type with `0x0423 <type> 01`.
- OnePlus Buds Pro 3 `064014` acks `0x0403 28 01` with `00`, but every read after it shows `28=0` (reports #150, #179) `[CAPTURE]`. `06` reads `1` in every log. The firmware explains it (section 16). HeyMelody writes `28` too `[VENDOR]`; a snoop log shows what it confirms with.
- `1E` log collection: asked on 16 models. `0F` zen mode: asked on 6 OnePlus and OPPO models. `13` sound record: asked on 5 models. `16` lost reminder: asked on 2 models (OPPO Enco Clip2 `06E010`, OnePlus Buds Clip `06E410`) `[VENDOR]`.
- `28` game mode main switch: 10 models `[VENDOR]`.
- OPPO Enco Air5 `06D810`: `28` reads back what was written, unlike the Buds Pro 3: `0x0403 28 01` then `0x010D 01 28` answers `00 01 28 01`, and `28 00` answers `00 01 28 00` `[TESTED]`.

### 21.6 Equalizer

- Buds 4 `065414`: built-ins 0 Balanced, 1 Clear Vocals, 2 Bass `[VENDOR]`. Current EQ `00`-`02` built-in, `04`-`06` custom `[CAPTURE]`.
- Nord Buds 2r `062C14`: built-ins 0, 1 Bold, 2 `[VENDOR]`.
- Types 1-4 are named differently where `eqKind` is `2` (or Enco R `063010` / Air2 `063410`) `[VENDOR]`.
- 41 of 143 models have no built-in presets `[VENDOR]`.
- realme: 28 models have four built-ins, not in HeyMelody's list. `0x0406` ids: 0 Nature Balance, 1 Bass Boost, 2 Clear Vocals, 3 Clear Bass (realme Link 5.8.811 names). `models.json` uses types 101-104, `eqKind` 1 `[VENDOR]`.
- realme T110 `062812` and T01 `064412`: three other presets with unknown ids. No EQ until a capture `[VENDOR]`.
- Firmware gate: drop an entry whose `minFirmware` is above the buds' firmware (the lower non-zero of left and right; `138` on Buds 4; unreadable = 0). Use `eqPresetsCompat`, else `eqPresetsByFirmware`, else `eqPresets`. Stable sort by `order` (0 if absent) `[VENDOR]`.
- 10 models use the 10-band custom EQ `[VENDOR]` `31 62 125 250 500 1k 2k 4k 8k 16k`. The others use 6 bands `62 250 1k 4k 8k 16k`. `customEqLimit` defaults to 3 `[VENDOR]`.

### 21.7 Codecs, spatial sound and Hi-Res

- Models with `hiRes` and `0x0123` `[VENDOR]`: Enco X2 `063C10`, Enco Air3 Pro `065C10`, Enco Free3 `066010`. They use the codec picker `0x041A` `[VENDOR]`.
- Head tracking (`spatialModes` 2) `[VENDOR]`: Buds Pro 2 `062014`, Buds Pro 3 `064014`, Enco X3 `067410` `[VENDOR]`.
- OnePlus Buds 4 `065414`: `0x0114` = `00 08` (LHDC V5) `[CAPTURE]`; `0x8123` = `00 46 01` (AAC, LDAC, LHDC). The maker lists LHDC 5.0, AAC and SBC only. The mask is trusted only on `hiRes` models `[CAPTURE]`.
- OnePlus Buds 4 `065414`: phone `18=1`, LHDC V5; PC `18=0`, AAC, at the same time `[CAPTURE]`.
- realme models with 3D sound: `spatialToggle` 1 `[VENDOR]`. The Air7 Pro `064C12` lists `0x012A` / `0x0422` but leaves `0x012A` unanswered. 3D sound works on it (issue #9) `[VENDOR]`. The others are unverified.
- realme Link never writes `1B` with `18`; on some models it only warns `[VENDOR]`.
- Older models accept `18` on AAC: realme Buds Air 5 Pro `061C12` (report #4), T500 Pro `066452` (report #21), Air7 Pro `064C12` (report #27), OnePlus Nord Buds 3 Pro `064414` (report #50) `[CAPTURE]`. The Nord Buds 3 Pro offers only SBC and AAC. The switch turns on, but the sound does not change (report #40).

### 21.8 Battery, wearing and the case

- The realme Buds T310 and T200 Lite never report a bud in the ear (`3`, `7`) in any log: no in-ear sensor (36 people) `[REPORT]`.
- realme Buds Air Pro `200006`: wear states are `0` case closed, `1` out, `2` in the ear, `4` case lid open (capture: `L=1 R=2 case=4`, then `L=0`, then `L=2`). The app maps `2` to in the ear. `6` is not seen. The in-ear detection switch `04` write `0x0403 04 <00|01>` got no ack in the capture, so the row shows (the status reply lists `04`) but is not listed as working `[CAPTURE]`. Battery layout is the usual one (`00 03 01 64 02 64 03 3C`).
- realme Buds Air7 Pro `064C12`: sends the case at level 0 with the lid closed (issue #9) `[CAPTURE]`.
- No in-ear sensor (report #46, T200 `065452`, T200x `065852`, Nord Buds 3r `065854`): answer `1` (out) in every state; `0` or `4` in the case `[CAPTURE]`. The app shows `1` and `5` as in the ear with no wear label until the buds report `3` or `7` once. It remembers this per model.
- The vendor wear-detection flag does not tell whether a model has the sensor. The Bullets Wireless Z3 `051014` and the Buds Ace `062814` lack it and report `3` `[CAPTURE]`.
- OnePlus Buds 4 `065414`: case and a bud inside report only with the lid open `[CAPTURE]`; closed lid returns only the outside bud `01 01 5A` `[CAPTURE]`.

### 21.9 Game mode

- realme Buds Air Pro `200006`: write `0x0403 06 <01|00>`. The buds push `0x0204 05 <value>` before the ack, and realme Link reads `0x010D 01 06` back (`gameId` 6, `gameConfirm` `read`) `[CAPTURE]`.
- realme Buds Air Pro `200006`: `0x0406 <01|00>` and `0x0407 <01|00>` were both acked `00`. Which one the Volume booster toggle sends is not proven, so the app offers neither `[GUESS]`.
- OnePlus Buds 4 `065414`: game-mode push `05 <state>` `[CAPTURE]`.
- `062410`, `062810`, `063010`, `063410`: game-mode push `05 <x> <x> <state>` `[VENDOR]`. The state is in byte 3, not byte 1.

### 21.10 Golden Sound, fit test, personalised ANC

- The realme Buds T310 sent the fit-test result only on realme Link's channel when both apps were linked, also for a test that QuickBuds started (one capture, two tests) `[CAPTURE]`.
- OPPO Enco Air5 Pro `06C410`: refuses an ear-scan start (`0x040D 04 01 <id>`) with status `01` on Windows (6 times, report #44) `[CAPTURE]`. The cause is unknown. The wear state is a guess.
- OnePlus Buds 4 `065414`: fit test takes about 8.6 s and returns `04 01 01 02 01` `[CAPTURE]`.
- `hearingScan` models `[VENDOR]`: the ear scan is offered only where the list has it.

### 21.11 Dual connection

- OnePlus Buds 4 `065414`: after off, `0x0413 08 00 01`; after on, `08 00 00` `[CAPTURE]`. `08 00 01` = auto switch on.
- Triple connection: realme Link supports 3 devices on 6 models (flag `tripleDevice`). The buds keep 3 devices. The switch is `11`, the same as dual. With 2 other devices connected, realme Link asks to disconnect one before it connects a third `[VENDOR]`. QuickBuds changes only the row names.
- realme Buds T500 Pro `066452`, firmware 1.1.0.89: no `0x0429` or `0x0132` in the bitmap `[REPORT]`. It has `0x040B` and `deviceAction`, so QuickBuds uses the realme Link form.

**Code:** `core/src/oppo/profile.rs`, `core/src/oppo/row_rules.rs`, `core/src/oppo/types.rs`, `core/src/cmd.rs`.

---

## 22. Not built

QuickBuds talks to the network only to check GitHub for updates and to send reports to the Worker. These commands belong to features that need the vendor's servers
or account, or that QuickBuds decided against. The app has no UI for them.

| Command | Feature |
|---|---|
| `0x0425`, `0x0426` | AI summary type, AI prompt sound |
| `0x0428`, push `F9` | AI translation |
| `0x041C` | Account key (`01 01 <len> <key>` binds, `02` clears) |
| `0x0410`, `0x0417`, push `11`, push `0A` | Tone and zen-mode files |
| `0x03xx` | Firmware upgrade |
| `0x040F`, `0x0501`, `0x0502` | Camera state and shutter |
| `0x0421` | Spine-health range |
| `0x042E` | Multi-conversation switch `[GUESS]` |
| `0x0424` | LE Audio action |
| push `10`, features `14` `19` `39` | Voice wakeup, voice commands, incoming-call voice control |

Some commands share a bitmap bit with the features above; others are always enabled. No QuickBuds feature
reads them. The table below gives their wire layouts. All rows are `[VENDOR]`; a request that the Buds 4
batch carries is also `[CAPTURE]`. u16 and u32 are little endian unless marked. QuickBuds sends none of them.
The queries and writes in this table are unread. Their meanings are `[GUESS]` where a row says so.
The writes are `0x0408`, `0x0414`, `0x0419`, `0x041D`, `0x041F`, `0x042B`, `0x042C`, `0x0430`,
`0x0432`-`0x0435`. The queries are `0x0107`, `0x0117`, `0x0119`, `0x011D`, `0x0125`-`0x0127`, `0x0129`, `0x012E`, `0x0135`, `0x0136`.

| Command | Payload | Reply | Meaning |
|---|---|---|---|
| `0x0014` | — | — | Bitmap bit 60. No sender or reader in the vendor app. The feature is voice wakeup. |
| `0x001C` | — | — | Bitmap bit 45. Capability bit in both apps; no sender or parser. Unknown. |
| `0x0022`-`0x0024` | — | — | Bitmap bit 40, the spine-health group. Capability bit in both apps; no sender or parser. Unknown. |
| `0x0101` | `00 02` (u16 512) | `00 <mtu u16>` | Remote MTU. In the Buds 4 batch. |
| `0x0102` | `FF FF` (65535), or `9A 07` (1946) from another app | `00 <vendor id u16>` | Remote vendor id. In the Buds 4 batch. The app sends `FF FF` on `0x0423` buds (section 16). |
| `0x0104` | — (the buds send it) | `00 <UTF-8 version>` | Remote protocol version. Always enabled. The vendor app reads the string and discards it. |
| `0x0107` | — | `00 <count>`, then `<count>` × 2 bytes | Upgrade capability. Bitmap bit 2. Was: frame budget. Is: upgrade capability. |
| `0x010B` | — | `00 <colour id>` | Buds colour id. In the Buds 4 batch. |
| `0x0117` | `<count> <types>`; the vendor asks `03 02 03 04` | `00 <count>` then `<type> <len u16> <value>` | Earphone identity. Type `01` brand, `02` left SN, `03` right SN, `04` box SN, `05` model, `06` product date. |
| `0x0118` | `<count> <ids>` | `00 <count>` then `<type> <len u16> <data>` | Ear-restore data. In the Buds 4 batch as `01 01`. |
| `0x0119` | — | `00 <file id u32> <file well u32> <name>` | Zen-mode file information. |
| `0x011C` | — | `00 <flags u16>` then the push `0D` fields in order | Related-device info. The query side of push `0D`. In the Buds 4 batch. |
| `0x011D` | — | `00 <time>` | Free-dialog recovery time. The query side of `0x0414`. |
| `0x0121` | — | `00 <count>` then `<id u32> <valid> <crc u32> <selected> <nameLen> <name>` | Tone list. In the Buds 4 batch. |
| `0x0125` | — | `00 <len> <type> <key, len bytes>` | Account key. The query side of `0x041C`. |
| `0x0126` | `<start u32> <end u32>` | `00` then the push `09` stream | Spine-health history for a time range `[GUESS]`: the reply decoder has no case for it. |
| `0x0127` | — | `00 <delay>` | Screen-off broadcast delay. |
| `0x0129` | — | `00 <state>` | Spine-health calibration state. |
| `0x012E` | — | `00 <AI summary type>` | AI summary type. |
| `0x0131` | — | `00 <status>` | AI translation app status. |
| `0x0135` | — | `00 <bits>`: bit 0 type 0, bit 1 type 1, bit 2 type 2 (highest set bit wins), bit 7 the in-ear music mute flag | Voice-assistant config. |
| `0x0136` | — | `00 <bits>`: bit 0 state, bit 1 owner, bit 2 reset | LE/BR link switch state. |
| `0x0402` | — (the buds send it) | `00` from the phone | Free-music request. The phone answers `0x8402 00`; the request has no payload field. |
| `0x0408` | `<hostType> <host MAC 6> <count>`, then `<type> <MAC 6> <state>` per device; at most 6 devices | — (unhandled) | Related-device list. |
| `0x0414` | `<time>` | `00` | Free-dialog recovery time. |
| `0x0419` | `<bits>` | `00` | Host capabilities. |
| `0x041D` | `<delay>` | `00` | Screen-off broadcast delay write. |
| `0x041F` | `<len> <UTF-8 model>` | `00` (not parsed) | Device build model. |
| `0x042B` | `<type> <data>` | `00 <type>`; when type is `03`, `<flags> <rate type> <format> <channels-1> <encode> <frame size u16> <session> <VAD>` | One-shot voice operation. |
| `0x042C` | `<on> 00` | `00` | Start or stop the sound record. |
| `0x0430` | `<status>` | — | Speech-assist dialog status. The vendor app drops the reply. |
| `0x0432` | `<type>`: `01`, `02` or `04` | `00` | Voice-assistant control type. The caller maps 0, 1, 2 to those bits. |
| `0x0433` | `<on>` | `00` | LE/BR link switch. |
| `0x0434` | `<value>`: `01` is off | `00` | Earbud control sound channel. The vendor app inverts the caller's flag. |
| `0x0435` | `00` | `00` | Start voice-assistant config. |
| `0xEF01`-`0xEF09` | — | — | Capability-only bits (41-43, 48, 52, 63-65). `EF08` gates the game-mode main switch and `EF09` gates voice commands. No sender or reader. |

- `0x01F0` and `0x01F2` are not commands. Each is a command byte welded to its Seq. Battery is `0x0106`, wearing `0x0109`.
- The vendor app does not send `0x042B`, `0x042C`, `0x0430` or `0x0434` behind a bitmap bit. They are not gated by the handshake.

**Code:** `core/src/msg.rs`, `core/src/cmd.rs`.

---

## 23. Log lines

| Line | Meaning |
|---|---|
| `TX: <hex> (<text>)` | A frame the core sent, with the core's text for it |
| `RX: <hex> (<text>)` | A frame from the buds, with the core's text for it |
| `RX: <hex>` (no text) | A frame the core does not decode. **Usually the point of a capture.** The model test lists these commands as `unknownRx` |
| `DAY <date>`, `APP START: <version>` | The lines have only the time: these give the date and each start of the app |
| `NOTE: (<text>)` | A step of the core, for example `battery on lid close` |
| `KEYFN DIFF:` | The gesture table against the last one read |

The text says what the frame sets or holds. Bytes the core does not read show as `not read: <hex>`. Text never holds a
device address. The command names are the tables of sections 7, 8 and 9: `core/tests/describe.rs` fails when one side
has a command the other lacks. Old logs read again with the current text: `cargo run --example decode_log < log`.

Dev tools shows a frame without core text in amber.

**Code:** `protocol/LogDecoder.kt`, `protocol/SimpleLog.kt`.

---

## 24. Open questions

- Hold cycle mask: bit 1 alone has never been cleared (section 14).
- Push `F1` `act 00`; `F3` (HeyMelody ignores both).
- The recurring `F1` family `AA 0D 00 00 04 02 FF 06 00 F1 01 01 XX YY 02`, and `02 01 08 0C 02` / `02 01 07 0B 02` (non-multiples of ten; maybe a fine battery field). **Do not guess these from a few samples.**
- `0x0404` type `02` is the hold cycle, not a level form `[FIRMWARE]` (Buds 4). No level form exists in that firmware.
- Switch `05`: HeyMelody never uses its value.
- Other models' ANC bits, gesture writes and `[VENDOR]` features: unverified until an owner reads a write back.

**Code:** `core/src/msg.rs`, `core/src/oppo/driver.rs`.
