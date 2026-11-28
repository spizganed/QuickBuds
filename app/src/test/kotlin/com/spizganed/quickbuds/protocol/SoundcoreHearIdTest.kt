package com.spizganed.quickbuds.protocol

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundcoreHearIdTest {
    /** Answers as an ear with this threshold at every frequency: heard at or above it. */
    private fun run(threshold: (Int) -> Int): SoundcoreHearId {
        val t = SoundcoreHearId()
        var steps = 0
        while (!t.done && steps++ < 500) if (t.level >= threshold(t.frequency)) t.heard() else t.notHeard()
        return t
    }

    @Test fun downTenUpFiveFindsTheLevelHeardTwice() {
        val t = run { 22 }
        // 40 heard, 30 heard, 20 not, 25 heard, 15 not, 20 not, 25 heard again: 25.
        assertEquals(25, t.thresholds[0])
        assertTrue(t.done)
        assertFalse(t.varies)
    }

    @Test fun theLevelStaysInItsRange() {
        assertEquals(SoundcoreHearId.MIN_DB, run { -50 }.thresholds[0])
        assertEquals(SoundcoreHearId.MAX_DB, run { 200 }.thresholds[0])
    }

    @Test fun differentOneKilohertzResultsFailTheTest() {
        val t = SoundcoreHearId()
        while (!t.done) {
            val limit = if (t.index == 0) 0 else if (t.index == SoundcoreHearId.RECHECK) 40 else 20
            if (t.level >= limit) t.heard() else t.notHeard()
        }
        assertTrue(t.varies)
    }

    @Test fun gainsAreHalfTheDistanceToTheBestBand() {
        val flat = IntArray(8) { 20 }
        val (l, r) = SoundcoreHearId.gains(flat, flat)
        assertArrayEquals(IntArray(8), l)
        assertArrayEquals(IntArray(8), r)
        // Left 8 kHz 20 dB worse: +10 dB at 12.8 kHz; 6.4 kHz on the line between 6 and 8 kHz.
        val worse = flat.copyOf().also { it[7] = 40 }
        val (l2, _) = SoundcoreHearId.gains(worse, flat)
        assertEquals(100, l2[7])
        assertTrue(l2[6] in 5..30)
        assertEquals(0, l2[0])
        // Capped at +12 dB.
        val (l3, _) = SoundcoreHearId.gains(IntArray(8) { 90 }, flat)
        assertTrue(l3.all { it == SoundcoreHearId.MAX_GAIN })
    }

    @Test fun bandThresholdsTakeTheOneKilohertzRecheck() {
        val t = run { if (it == 250) 60 else 10 }
        val b = t.bandThresholds()
        assertEquals(60, b[0])
        assertEquals(t.thresholds[SoundcoreHearId.RECHECK], b[2])
    }
}
