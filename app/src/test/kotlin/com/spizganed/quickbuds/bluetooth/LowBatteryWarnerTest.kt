package com.spizganed.quickbuds.bluetooth

import com.spizganed.quickbuds.bluetooth.LowBatteryWarner.Part
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LowBatteryWarnerTest {

    private fun LowBatteryWarner.buds(left: Int?, right: Int?, charging: Boolean = false, at: Int = 20) =
        update(left, null, right, charging, false, charging, at, 20)

    private fun LowBatteryWarner.case(level: Int, charging: Boolean = false, at: Int = 20) =
        update(null, level, null, false, charging, false, 20, at)

    @Test
    fun noWarningAboveTheThreshold() {
        assertTrue(LowBatteryWarner().buds(80, 70).isEmpty())
    }

    @Test
    fun theLowerEarbudDecides() {
        val w = LowBatteryWarner().buds(80, 15)
        assertEquals(listOf(LowBatteryWarner.Warning(Part.BUDS, 15)), w)
    }

    @Test
    fun theThresholdItselfWarns() {
        assertEquals(1, LowBatteryWarner().buds(20, 50).size)
    }

    @Test
    fun warnsOncePerDischarge() {
        val w = LowBatteryWarner()
        assertEquals(1, w.buds(18, 40).size)
        assertTrue(w.buds(17, 40).isEmpty())
        assertTrue(w.buds(5, 40).isEmpty())
    }

    @Test
    fun warnsAgainOnlyAfterFivePercentAboveTheThreshold() {
        val w = LowBatteryWarner()
        w.buds(18, 18)
        assertTrue(w.buds(24, 24).isEmpty())
        assertTrue(w.buds(18, 18).isEmpty())
        w.buds(25, 25)
        assertEquals(1, w.buds(19, 19).size)
    }

    @Test
    fun aChargingPartDoesNotWarn() {
        val w = LowBatteryWarner()
        assertTrue(w.buds(10, 10, charging = true).isEmpty())
        // The charge stops while still low: the warning was not used up.
        assertEquals(1, w.buds(10, 10, charging = false).size)
    }

    @Test
    fun aCoarseStepJumpStillRearms() {
        val w = LowBatteryWarner()
        w.buds(20, 20)
        assertTrue(w.buds(100, 100).isEmpty())
        assertEquals(1, w.buds(20, 20).size)
    }

    @Test
    fun theCaseHasItsOwnThresholdAndState() {
        val w = LowBatteryWarner()
        assertEquals(listOf(LowBatteryWarner.Warning(Part.CASE, 10)), w.case(10))
        assertTrue(w.case(9).isEmpty())
        // Earbuds are still armed.
        assertEquals(listOf(LowBatteryWarner.Warning(Part.BUDS, 12)), w.buds(12, 50))
    }

    @Test
    fun caseCharging() {
        assertTrue(LowBatteryWarner().case(10, charging = true).isEmpty())
    }

    @Test
    fun anUnknownLevelKeepsTheLastOne() {
        val w = LowBatteryWarner()
        w.update(50, 10, 50, false, true, false, 20, 20)
        // The case reports no level now; the earbud event must not warn for the charging case.
        assertTrue(w.update(50, null, 50, false, false, false, 20, 20).isEmpty())
    }

    @Test
    fun resetArmsAgain() {
        val w = LowBatteryWarner()
        w.buds(10, 10)
        w.reset()
        assertEquals(1, w.buds(10, 10).size)
    }
}
