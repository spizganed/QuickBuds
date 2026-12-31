# Sound details on Android

Open **Hearing profile → Sound details** below the radar. The switch beside each effect describes its
last known state. A dash means that data is missing. Opening the panel never changes an earbud setting.

## Hearing profile

Choose an ear above the radar. A positive value raises the signal at that frequency, a negative value
reduces it, and 0 dB leaves its magnitude unchanged. The six rows sample a continuous filter response.
They are not necessarily six independent equalizer controls. The profile remains inspectable while
disabled if the earbuds return its filters.

Tap the frequency to inspect both ears at any whole Hz between 20 and 20,000. The R−L row subtracts
the left response from the right. Phase is wrapped into [−180°, 180°). Group delay is the negative
derivative of phase with respect to angular frequency, converted to milliseconds. It describes the
filters at that frequency. It cannot tell you the Bluetooth latency or the delay of the spatial effect.

Save the profile CSV for all 19,981 frequencies. Test and ear scan have separate gain columns. The
total combines their gains, phases and group delays at the same frequency using their respective
sample rates. Missing expected filters leave the total blank. See [protocol §20](OPPO-PROTOCOL.md)
for the coefficient order. The CSV contains personal hearing corrections. Keep it private.

The current custom EQ, when available, appears separately. Its values describe control points.
Summing their dB values with profile gains would require knowing the full response of each EQ band.

## Dynamic sound on realme Buds Air7 Pro

The known Bluetooth fields describe the switch and three control levels. With dynamic sound on and
at least one known level, expand **Experimental estimate** to see a rough range per isolated band.
Expand **−5 … +5** to see the assumption at each step. For instance, +2 gives about +2.4 to +3.4 dB
relative to zero. This is a linear extrapolation from an [independent report by the Arclet Sound
developer](https://www.reddit.com/r/Earbuds/comments/1ygft1j/what_i_learned_adding_realme_buds_air7_pro/)
for model 064C12. It places the bands around 100, 3000 and 5400 Hz. The actual gain, bandwidth,
overlap and dependence on volume or firmware remain unverified. The app excludes these estimates
from both CSV exports. Use a measured comparison to check a specific step.

## External A/B measurements

Each effect has its own A and B slots. The slots keep the files in memory while the screen is open.
The system picker reads only files you choose. QuickBuds does not record audio, generate sweeps or
send files to a server.

1. Use a fixed measurement microphone and earphone coupler with a repeatable test signal. Leave the
   earbud in the fixture. Keep the seal, ear, source channel, playback level, mic gain, codec, ANC,
   EQ preset and all other effects fixed. Disable automatic gain control. Repeat the baseline to
   check variability.
2. For **hearing profile**, compare off to on. For **dynamic sound**, leave it on, start at zero,
   change one band, then repeat for each level. Compare adjacent levels to check linearity. For
   **spatial sound**, compare off to on and check that the codec stayed the same. For channel
   mixing, drive only the left input and measure the left and right outputs separately. Repeat
   with the right input. A channel below the noise floor cannot give a reliable difference.
3. Export each trace as UTF-8 text with the same ascending frequency grid. A REW text export with
   Hz, dB and optional phase in degrees works. Use a shared timing reference for phase. If timing
   drifts between runs, omit the phase column. Use filenames that identify the ear and setting.
4. Load A before the change and B after it. Replace just B for the next step. The panel shows the
   nearest actual frequency, both levels, B−A in dB and wrapped phase difference where available.
   Save the comparison CSV for every matching frequency. A difference describes the two recordings
   under those conditions. It cannot uniquely identify an algorithm, limiter or spatial filter.

Example input with synthetic data, one trace per file

```text
* Left ear, baseline
Hz,dB,deg
80,75.2,179
250,73.0,-45
1000,74.1,8
```

Use a decimal point and separate columns by commas, spaces or tabs. Comments start with * or #.
Keep at least two and at most 131,072 points in the 20–20,000 Hz interval. The reader skips points
outside that interval, treats all-zero phase as unavailable and rejects mismatched frequency grids.
It limits each line to 4096 characters and the file to 8,388,608 characters. Profile and comparison
CSVs are analysis outputs, not input traces.
