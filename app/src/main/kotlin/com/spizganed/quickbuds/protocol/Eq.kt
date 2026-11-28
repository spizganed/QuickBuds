package com.spizganed.quickbuds.protocol

// ===== EqCodec =====

/**
 * Custom EQ presets — the `0x8122` list and the `0x0418` select/save frame.
 * `[CAPTURE]` 2026-09-23, confirmed against HeyMelody screenshots; see OPPO-PROTOCOL.md §17.
 *
 * List entry: `<flag> <tag 2B> <id> <nameLen> <name> <bandCount> [freq u16 LE, gain s8]...`
 * `flag` 01 = selected. `tag` is `FA 06` in every frame seen: `[VENDOR]` the gain range, min -6 then
 * max +6, which HeyMelody sets on a new preset. It is kept verbatim and echoed back.
 */
object EqCodec {

    const val GAIN_MIN = -6
    const val GAIN_MAX = 6

    class Preset(
        val id: Int,
        val name: String,
        val freqs: List<Int>,
        val gains: List<Int>,
        val selected: Boolean,
        val tag: ByteArray
    ) {
        fun withGain(band: Int, gain: Int) =
            Preset(id, name, freqs, gains.toMutableList().also { it[band] = gain }, selected, tag)

        fun withName(newName: String) = Preset(id, newName, freqs, gains, selected, tag)
    }

    /** HeyMelody's bands where the model list gives none (`customEqBands`: 10 bands on 10 models). */
    val DEFAULT_FREQS = listOf(62, 250, 1000, 4000, 8000, 16000)

    /** `0x0418` payload: `<action> <tag> <id> <nameLen> <name> <bandCount> <bands...>`. */
    fun encode(action: Int, p: Preset): ByteArray {
        val name = p.name.toByteArray(Charsets.UTF_8)
        val out = ArrayList<Byte>()
        out += action.toByte()
        out += p.tag.toList()
        out += p.id.toByte()
        out += name.size.toByte()
        out += name.toList()
        out += p.freqs.size.toByte()
        for (i in p.freqs.indices) {
            out += (p.freqs[i] and 0xFF).toByte()
            out += ((p.freqs[i] shr 8) and 0xFF).toByte()
            out += p.gains[i].toByte()
        }
        return out.toByteArray()
    }
}
