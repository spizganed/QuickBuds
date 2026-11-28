package com.spizganed.quickbuds.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LogDecoderTest {
    @Test fun theCoreTextIsTheDescriptionAlsoWithBrackets() {
        val rx = LogDecoder.decode("22:58:43.612  RX: AA 09 00 00 14 81 0A 02 00 00 08 (bitmap [0100 0103])")
        assertEquals(LogDecoder.Direction.RX, rx.direction)
        assertEquals("bitmap [0100 0103]", rx.description)
        assertFalse(rx.unknown)
        assertEquals("0x8114  seq 10  2 B  00 08", rx.detail)
        val tx = LogDecoder.decode("22:58:43.579  TX: AA 07 00 00 14 01 0A 00 00 (Query codec)")
        assertEquals(LogDecoder.Direction.TX, tx.direction)
        assertEquals("Query codec", tx.description)
    }

    @Test fun aPacketWithoutCoreTextIsUnknown() {
        val line = "12:00:00.100  RX: AA 09 00 00 23 81 05 02 00 01 02"
        assertTrue(LogDecoder.decode(line).unknown)
        assertEquals(0x8123, LogDecoder.unknownCommand(line))
        assertNull(LogDecoder.unknownCommand("12:00:00.100  RX: AA 07 00 00 06 81 F0 00 00 (Battery L=70%)"))
    }

    @Test fun otherLinesPassThrough() {
        val d = LogDecoder.decode("12:00:00.100  NOTE: (battery on lid close)")
        assertEquals(LogDecoder.Direction.STATUS, d.direction)
        assertEquals("NOTE: (battery on lid close)", d.description)
        assertEquals("12:00:00", LogDecoder.displayTime(d.rawTimestamp))
    }
}
