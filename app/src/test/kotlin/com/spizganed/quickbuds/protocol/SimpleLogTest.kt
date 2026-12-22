package com.spizganed.quickbuds.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SimpleLogTest {
    private fun kind(msg: String) = SimpleLog.of(msg)?.kind

    @Test fun datesStartsAndTouchLockShow() {
        assertEquals("DAY 2026-12-22", SimpleLog.of("DAY 2026-12-22")?.text)
        assertEquals(SimpleLog.Kind.CONNECTION, kind("APP START: QuickBuds 6.6.4, Android 16"))
        assertEquals("Touch lock: on, 4 gestures, hold {}", SimpleLog.of("TOUCH LOCK: on, 4 gestures, hold {}")?.text)
        assertEquals(SimpleLog.Kind.RECEIVED, kind("TOUCH LOCK: on, not confirmed: 0"))
        assertEquals(SimpleLog.Kind.PROBLEM, kind("TOUCH LOCK: on, not confirmed: 2"))
        assertEquals(SimpleLog.Kind.PROBLEM, kind("TOUCH LOCK: refused, no gesture table yet"))
    }

    @Test fun aFiredGestureShowsAndAReadDoesNot() {
        assertEquals("Gesture fired: L hold = ANC cycle",
            SimpleLog.of("RX: AA 0A 00 00 04 02 05 03 00 01 02 03 (Gesture fired: L hold = ANC cycle)")?.text)
        assertNull(SimpleLog.of("TX: AA 07 00 00 06 01 05 00 00 (Query battery)"))
    }
}
