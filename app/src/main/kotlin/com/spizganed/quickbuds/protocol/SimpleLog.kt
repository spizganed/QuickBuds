package com.spizganed.quickbuds.protocol

/**
 * Dev tools › Simple: a log line in plain words, or null when it is protocol plumbing (queries, acks,
 * handshake). Packet lines carry the core's text (`TX: <hex> (<text>)`, [LogDecoder]); the other lines come from
 * [com.spizganed.quickbuds.bluetooth.BudsConnectionManager]. A new log line shows here only once it gets a case
 * below. Dev tools stay English-only.
 */
object SimpleLog {

    /** What the line is about; Dev tools gives each its own colour. */
    enum class Kind { SENT, RECEIVED, CONNECTION, PROBLEM }

    class Entry(val text: String, val kind: Kind)

    fun of(msg: String): Entry? {
        fun got(t: String) = Entry(t, Kind.RECEIVED)
        fun link(t: String) = Entry(t, Kind.CONNECTION)
        fun problem(t: String) = Entry(t, Kind.PROBLEM)
        return when {
            msg.startsWith("TX: ") || msg.startsWith("RX: ") -> packet(msg)
            msg.startsWith("Initiating RFCOMM connection") -> link("Connecting")
            msg.startsWith("Connected via") -> link("Connected")
            msg == "Disconnected" -> link("Disconnected")
            msg.startsWith("Connection lost") -> link("Connection lost")
            msg == "Case closed" -> link("Case closed, the buds disconnected")
            msg.startsWith("Reconnect after loss") -> Regex("(\\d+)/8").find(msg)?.let { link("Reconnecting, try ${it.groupValues[1]} of 8") }
                ?: problem("Stopped reconnecting after 8 tries")
            msg.startsWith("Giving up") || msg.startsWith("All connection methods failed") -> problem("Could not connect to the buds")
            msg.startsWith("Bridge on") -> link("Bridge on")
            msg == "Bridge off" -> link("Bridge off")
            msg.startsWith("DAY ") || msg.startsWith("APP START") -> link(msg)
            msg.startsWith("TOUCH LOCK: ") -> msg.removePrefix("TOUCH LOCK: ").let { t ->
                if ("refused" in t || "nothing" in t || ("not confirmed" in t && !t.endsWith(": 0"))) problem("Touch lock: $t") else got("Touch lock: $t") }
            msg.startsWith("PRODUCT ID:") -> got("Buds: " + (Regex("model: ([^,]+)").find(msg)?.groupValues?.get(1) ?: "unknown model"))
            msg.startsWith("KEYFN DIFF:") && "NO CHANGE" !in msg -> got("Gestures differ from the last reading")
            msg.startsWith("FEATURE ") -> problem(msg)
            msg.startsWith("DISCARDED") -> problem("The buds sent something QuickBuds does not understand (see Detailed)")
            "failed" in msg || "error" in msg || "refused" in msg || "missing" in msg ||
                "no active connection" in msg || "not connected" in msg -> problem("Problem: $msg")
            else -> null
        }
    }

    /**
     * A packet line: a write (`0x04xx`) the app sent, a refused write, the battery, a mode or switch the buds report,
     * or a frame the core does not decode. Reads and the other replies are plumbing.
     */
    private fun packet(msg: String): Entry? {
        val d = LogDecoder.decode("  $msg")
        val hex = d.hexPayload ?: return null
        val b = hex.split(' ').filter { it.isNotEmpty() }.map { it.toInt(16) }
        if (b.size < 9) return null
        val cmd = b[4] or (b[5] shl 8)
        return when {
            d.unknown && d.direction == LogDecoder.Direction.RX ->
                Entry("The buds sent something QuickBuds does not understand (see Detailed)", Kind.PROBLEM)
            d.direction == LogDecoder.Direction.TX -> if (cmd and 0xFF00 == 0x0400) Entry(d.description, Kind.SENT) else null
            "FAILED" in d.description -> Entry(d.description, Kind.PROBLEM)
            listOf("Battery", "ANC ", "Low latency push", "Switch push", "Find phone", "Gesture fired", "EQ preset", "Case").any { d.description.startsWith(it) } ->
                Entry(d.description, Kind.RECEIVED)
            else -> null
        }
    }
}
