package com.spizganed.quickbuds

/**
 * One OPPO frame for a test: `AA <len LEB128> 00 00 <cmd LE> <seq> <payload len LE> <payload>` (OPPO-PROTOCOL.md §2).
 * The core builds the real frames (`core/src/wire.rs`); this is the same layout.
 */
fun testFrame(cmd: Int, seq: Int, payload: ByteArray = ByteArray(0)): ByteArray {
    var total = 7 + payload.size
    val len = mutableListOf<Byte>()
    do {
        val b = total and 0x7F
        total = total shr 7
        len += (if (total != 0) b or 0x80 else b).toByte()
    } while (total != 0)
    return byteArrayOf(0xAA.toByte(), *len.toByteArray(), 0, 0, cmd.toByte(), (cmd shr 8).toByte(), seq.toByte(),
        payload.size.toByte(), (payload.size shr 8).toByte()) + payload
}
