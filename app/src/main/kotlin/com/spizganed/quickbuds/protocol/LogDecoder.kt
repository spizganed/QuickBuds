package com.spizganed.quickbuds.protocol

/**
 * Splits PacketLogger lines for the Dev Tools screen. The core writes each packet line as
 * `TX: AA 07 ... (text)` or `RX: AA 07 ... (text)`: the text in brackets is the core's own decode.
 * A packet line without that text is a frame the core does not decode ([DecodedLine.unknown]).
 * Lines without a packet ("NOTE: ...", connection messages) pass through as they are.
 */
object LogDecoder {

    enum class Direction { TX, RX, STATUS }

    /** One log line for display. */
    data class DecodedLine(
        val rawTimestamp: String,
        val direction: Direction,
        val label: String?,
        val description: String,
        val hexPayload: String?,
        /** "0x8106  seq 240  12 B  00 5A ...": command, sequence, payload size and the payload, for packets. */
        val detail: String? = null,
        /** The core gave no text for this packet: an unknown command or frame. Shown apart in Dev Tools. */
        val unknown: Boolean = false
    )

    /** "HH:mm:ss" for the readable view: the milliseconds go. The raw view keeps "HH:mm:ss.SSS". */
    fun displayTime(timestamp: String): String {
        val dot = timestamp.lastIndexOf('.')
        return if (dot > 0) timestamp.substring(0, dot) else timestamp
    }

    /** One PacketLogger line ("HH:mm:ss.SSS  message"). */
    fun decode(line: String): DecodedLine {
        val sep = line.indexOf("  ")
        val timestamp = if (sep >= 0) line.substring(0, sep) else ""
        val msg = if (sep >= 0) line.substring(sep + 2) else line
        val packet = PACKET.matchEntire(msg) ?: return DecodedLine(timestamp, Direction.STATUS, null, msg, null,
            unknown = msg.startsWith("DISCARDED"))
        val direction = if (packet.groupValues[1] == "TX") Direction.TX else Direction.RX
        val hex = packet.groupValues[2]
        val text = packet.groupValues[3].takeIf { it.isNotEmpty() }
        return DecodedLine(timestamp, direction, null, text ?: "Unknown packet", hex, detailOf(bytes(hex)), unknown = text == null)
    }

    /** The command of a packet line the core did not decode, or null. The model test lists these. */
    fun unknownCommand(line: String): Int? {
        val d = decode(line)
        if (!d.unknown || d.hexPayload == null) return null
        val b = bytes(d.hexPayload)
        return if (b.size >= 9 && b[0] == 0xAA.toByte()) OpoProtocol.u16(b, 4) else null
    }

    /** `TX: <hex> (text)`, the text optional. */
    private val PACKET = Regex("""(TX|RX): ((?:[0-9A-Fa-f]{2} ?)+?)(?: \((.*)\))?""")

    /** Longest payload printed in a detail line, in bytes; the raw tab has the rest. */
    private const val DETAIL_BYTES = 48

    private fun bytes(hex: String): ByteArray {
        val clean = hex.replace(" ", "")
        return ByteArray(clean.length / 2) { clean.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    }

    private fun detailOf(data: ByteArray): String {
        if (data.size < 9 || data[0] != 0xAA.toByte()) return "${data.size} B  ${OpoProtocol.bytesToHex(data)}"
        val payLen = OpoProtocol.u16(data, 7)
        val payload = data.copyOfRange(9, minOf(data.size, 9 + payLen))
        val shown = OpoProtocol.bytesToHex(payload.copyOfRange(0, minOf(payload.size, DETAIL_BYTES)))
        val more = if (payload.size > DETAIL_BYTES) " …+${payload.size - DETAIL_BYTES}" else ""
        return "0x%04X  seq %d  %d B%s".format(java.util.Locale.ROOT, OpoProtocol.u16(data, 4), data[6].toInt() and 0xFF, payload.size,
            if (payload.isEmpty()) "" else "  $shown$more")
    }
}
