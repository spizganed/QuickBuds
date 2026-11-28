package com.spizganed.quickbuds.protocol

/*
 * The command constants and the frame helpers the screens and the log tools use. The protocol itself (frames,
 * commands, decoding) is in the Rust core: core/src/cmd.rs, core/src/msg.rs, core/src/wire.rs.
 * Shared data is not here: Feature.kt, Capabilities.kt, ModelCatalog.kt, AncModes.kt.
 */

// ===== OpoProtocol =====

/**
 * OPPO / OnePlus / realme earbud RFCOMM protocol constants.
 *
 * PROVENANCE — almost nothing here was documented by the vendor. The command
 * numbers and payload shapes are reverse-engineered, and the main source is
 * Zhaoyi-ya/OppoPodsManager (https://github.com/Zhaoyi-ya/OppoPodsManager),
 * with additional framing details from
 * Star-ZER0/Pods-Protocol-Reverse-Engineering.
 *
 * READ docs/OPPO-PROTOCOL.md BEFORE EDITING THIS FILE. It documents the frame layout,
 * every known command, the ANC set-vs-notify trap, and the assumptions that were
 * already proven wrong once. Its evidence tags record the source of each area; tag a new
 * constant there when you add it here.
 *
 * Do not copy code from those projects without checking their licenses first.
 */
object OpoProtocol {

    const val SPP_UUID_PRIMARY = "00001107-D102-11E1-9B23-00025B00A5A5"
    const val SPP_UUID_FALLBACK = "0000079A-D102-11E1-9B23-00025B00A5A5"
    /** Plain SPP. Some realme buds carry this protocol here and offer no vendor UUID (issue #49). */
    const val SPP_UUID_PLAIN = "00001101-0000-1000-8000-00805F9B34FB"

    const val CMD_FIND_BUDS = 0x0400
    /** Earbud fit test, `01` start / `00` stop. `[VENDOR]` `switchCompactnessDetectionStatus` (OPPO-PROTOCOL.md §20). */
    const val CMD_FIT_TEST = 0x0405
    const val CMD_SET_ANC = 0x0404
    /** Firmware version, empty payload -> `0x8105`. `[CAPTURE]` 2026-09-27 (OPPO-PROTOCOL.md §7). */
    const val CMD_QUERY_FIRMWARE = 0x0105
    const val CMD_SET_EQ = 0x0406
    const val CMD_SAVE_CUSTOM_EQ = 0x0418
    const val CMD_SET_BASSWAVE_LEVEL = 0x041B
    /** Alert-sound (prompt) volume, `[level]` 1..10. `[CAPTURE]` 2026-09-25, OPPO-PROTOCOL.md §18. */
    const val CMD_SET_ALERT_VOLUME = 0x0427
    /**
     * Another device on the buds' list, `[VENDOR]` (OPPO-PROTOCOL.md §19): `0x0429 01 <MAC>` connect, `02 <MAC>`
     * disconnect, `04 00` preferred device automatic, `04 01 <MAC>`; the MAC in written order (the list
     * reply carries it reversed). Read the preferred one with `0x0132 02` -> `00 02 <00 auto | 01 <MAC>>`.
     */
    const val CMD_MULTI_CONNECT = 0x0429
    const val CMD_QUERY_PREFERRED = 0x0132

    /**
     * setKeyFunction — write the gesture bindings back.
     *
     * **`0x0401` IS CONFIRMED ON THE DEVICE.** Every write is acked
     * immediately — `RX AA 08 00 00 01 84 .. 01 00 00`, payload `00` = success — and the
     * `0x8108` read-back then shows a real `KEYFN DIFF:` change. The feature works.
     *
     * How the wrong number got in, kept because it is the trap:
     *   - `0x0402` was sent repeatedly in a WELL-FORMED frame (`TotalLen 80 = 7 + 73`,
     *     payload `12` + 18x4) and the buds ignored it in total silence: no ack, and the
     *     0x8108 read-back still showed the old table. **A wrong command number fails
     *     silently** — "it worked" and "it did nothing" are indistinguishable without
     *     reading the table back, which is why every write re-reads and diffs.
     *   - `0x0401` is what the Melody-derived setting tables list for `setKeyFunction`
     *     (`BtOperate.m2699L`), and those tables run 0x0400, 0x0401, 0x0403, 0x0404 —
     *     0x0402 does not appear among them at all.
     *   - OppoPodsManager mentions 0x0402 only inside a COMMENT on its 0x0108 query line,
     *     and defines no constant for it. An earlier note here took that comment as a table
     *     entry, which is how the wrong number got in — and it cost a session.
     *
     * Payload SHAPE: `<count> [deviceType, button, buttonAction, function]...`, which is
     * what the `0x8108` read reply returns minus its leading status byte.
     */
    const val CMD_SET_KEY_FUNCTION = 0x0401

    const val CMD_GAME_SOUND = 0x0423
    const val CMD_QUERY_SPATIAL_TYPE = 0x012A
    const val CMD_QUERY_CODEC_LIST = 0x0123
    const val CMD_GAME_EQ_STATE = 0x0420
    /** Head gestures' mapping: `0x0431 <type>`, `0` nod answers / shake declines, `1` the reverse. `[VENDOR]` */
    const val CMD_SET_HEAD_MOTION_TYPE = 0x0431
    const val CMD_PERSONAL_NOISE = 0x0412
    const val PERSONAL_NOISE_TEST = 1
    const val PERSONAL_NOISE_USE_STORED = 2
    const val PERSONAL_NOISE_CANCEL = 3
    /** Tap sensitivity 1..5 (lower triggers more easily): `0x042D <level>`, read `0x0133` -> `00 <level> <default>`. `[VENDOR]` */
    const val CMD_SET_TAP_LEVEL = 0x042D
    const val CMD_QUERY_TAP_LEVEL = 0x0133

    // --- Golden Sound test (OPPO-PROTOCOL.md §20), `[CAPTURE]` 2026-09-29 + `[VENDOR]` ---
    const val CMD_GOLDEN_DETECT = 0x040D      // q0: ear scan `04 01|00 <uid>`, hearing test `02 01|00`
    const val CMD_GOLDEN_SCAN_DATA = 0x0415   // v0: ear-scan data

    /**
     * The hold cycle's noise type, the second byte of [Commands.holdAncModes] and [Commands.queryNoiseSwitchModes].
     * `[VENDOR]`: 1 for one cycle shared by both buds, 3 (left) / 4
     * (right) on models whose `longPressType` gives each bud its own hold.
     */
    const val HOLD_TYPE_SHARED = 1
    const val HOLD_TYPE_LEFT = 3
    const val HOLD_TYPE_RIGHT = 4

    /**
     * `act 0x02`, toggled `[CAPTURE]` between `fn 0x00` and `fn 0x1D` while he switched
     * HeyMelody's on-call **double tap** row between None and Answer/end call, twice. The
     * bytes are exactly what shipped from the vendor app; the ENGLISH LABEL ("double tap")
     * is `[TESTED]` on a real call — see [KeyFunctionParser.BUTTON_ON_CALL].
     *
     * Named (not inlined) so [com.spizganed.quickbuds.ui.OnCallConfigStore] can reverse-map a
     * device reading back to a row without duplicating these numbers.
     */
    const val ON_CALL_ACT_DOUBLE_TAP = 0x02
    const val ON_CALL_FN_ANSWER_END = 0x1D

    /**
     * `act 0x06`, toggled `[CAPTURE]` between `fn 0x00` and `fn 0x1C` while he switched
     * HeyMelody's on-call **long hold** row between None and Decline call, twice. Same
     * evidence as the double-tap pair above: the bytes are measured, and the "long hold"
     * label is `[TESTED]` on a real call.
     */
    const val ON_CALL_ACT_LONG_HOLD = 0x06
    const val ON_CALL_FN_DECLINE = 0x1C

    /**
     * `[VENDOR]`: callControl 28 / 32 are `act 0x01` (single tap),
     * 29 / 33 / 36 `act 0x02`, 30 / 34 `act 0x03`, 31 / 35 `act 0x06`; all `btn 0x06`, `dev 0x04`.
     */
    const val ON_CALL_ACT_SINGLE_TAP = 0x01

    // --- Equalizer, all [CAPTURE] 2026-09-23 (OPPO-PROTOCOL.md §17) ---

    /** Little-endian unsigned 16-bit value at [i]. */
    fun u16(b: ByteArray, i: Int) = (b[i].toInt() and 0xFF) or ((b[i + 1].toInt() and 0xFF) shl 8)

    fun bytesToHex(bytes: ByteArray): String =
        bytes.joinToString(" ") { "%02X".format(it) }
}
