package com.spizganed.quickbuds.bluetooth

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LowBatteryWarnerTest {

    private fun LowBatteryWarner.buds(left: Int?, right: Int?, charging: Boolean = false, at: Int = 20) =
        update(left, right, charging, charging, at)

    @Test
    fun nothingAboveTheThreshold() { assertNull(LowBatteryWarner().buds(50, 40)) }

    @Test
    fun theLowerEarbudDecides() { assertEquals(15, LowBatteryWarner().buds(60, 15)) }

    @Test
    fun theThresholdItselfWarns() { assertEquals(20, LowBatteryWarner().buds(20, 30)) }

    @Test
    fun oncePerDischarge() {
        val w = LowBatteryWarner()
        assertEquals(20, w.buds(20, 20))
        assertNull(w.buds(15, 15))
        assertNull(w.buds(10, 10))
    }

    @Test
    fun rearmOnlyAtFiveAbove() {
        val w = LowBatteryWarner()
        assertEquals(20, w.buds(20, 20))
        assertNull(w.buds(24, 24))
        assertNull(w.buds(20, 20))
        assertNull(w.buds(25, 25))
        assertEquals(20, w.buds(20, 20))
    }

    @Test
    fun chargingDoesNotWarn() { assertNull(LowBatteryWarner().buds(10, 10, charging = true)) }

    @Test
    fun aCoarseJumpRearms() {
        val w = LowBatteryWarner()
        assertEquals(20, w.buds(20, 20))
        assertNull(w.buds(100, 100))
        assertEquals(20, w.buds(20, 20))
    }

    @Test
    fun aNullLevelKeepsTheLastOne() {
        val w = LowBatteryWarner()
        assertNull(w.buds(50, 40))
        assertEquals(10, w.buds(null, 10))
    }

    @Test
    fun resetArmsAgain() {
        val w = LowBatteryWarner()
        assertEquals(20, w.buds(20, 20))
        w.reset()
        assertEquals(20, w.buds(20, 20))
    }
}
