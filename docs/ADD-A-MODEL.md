# Add or fix a model

Each earbud model is one line in `app/src/main/assets/models.json`. The Android app and the desktop app read the same file.

## Find the data

1. Ask the owner for a report: Settings › **Test my earbuds**. The report holds the product ID, the command list and the buds' answers.
2. Read the `MODEL DATA:` line and the `CAPABILITIES:` line in the log. They show which entry the app used and which commands the buds list.
3. Find the product ID (`PRODUCT ID: 063012`) in `models.json`. If the line is missing, copy a similar model.

## The common keys

| Key | Meaning |
| --- | --- |
| `id`, `name` | The product ID (6 hex digits) and the model name. |
| `confirmed` | The rows that an owner tested and confirmed. |
| `statusQuery` | The feature IDs to ask the buds for, for example `05 06 0B 11 18 1B`. A row shows only if the buds answer. |
| `windMode` | Show the wind noise switch (feature `0x1A`). |
| `windFirmware` | The lowest firmware with the wind switch, for example `"1.1.0.100"`. Older firmware hides the row. |
| `noFind` | `1`: hide Find my earbuds. The buds ack the command and play no tone (realme Buds T200 Lite, T200x). |
| `noGame` | `1`: hide Low latency. The buds answer the switch with 0 but refuse the write with status 1 (OnePlus Bullets Wireless Z3). |
| `noHearing` | `1`: hide Hearing profile. The buds list the switch, but the firmware refuses the hearing test and the ear scan with status 1 (OPPO Enco Air5 Pro, reports 44, 410). |
| `lostReminder` | `1`: HeyMelody lists the lost reminder (switch `16`) for this model. Other buds that report `16` show the row as experimental. |
| `gameConfirm` | `read`: the buds apply the low latency write and never push. The app reads the state back at once. Without it, the app reads after 3 s with no push. |
| `seqless` | `1`: the buds answer with their own sequence byte, not ours (realme Buds T100). |
| `ancModes`, `gestures`, `eqPresets`, `codecs` | Noise modes, gesture options, equalizer presets and codecs. Copy them from a model of the same family. |

[FEATURE-SYNC.md](./FEATURE-SYNC.md) explains how the app writes a setting and confirms it. [OPPO-PROTOCOL.md](./OPPO-PROTOCOL.md) lists the commands.

## Check your change

```bash
python3 -c "import json; json.load(open('app/src/main/assets/models.json'))"
./gradlew :app:testDebugUnitTest
```

Write in the pull request which model you tested, and with which result. Do not copy data from the HeyMelody or realme Link apps. Use only what your own earbuds answer.
