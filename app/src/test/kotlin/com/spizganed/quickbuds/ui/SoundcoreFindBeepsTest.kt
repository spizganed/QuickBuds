package com.spizganed.quickbuds.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class SoundcoreFindBeepsTest {
    private val rate = SoundcoreFindSheet.RATE

    /** The loudest sample of one channel in second [s]. */
    private fun peak(pcm: ShortArray, s: Int, ch: Int) =
        (s * rate until (s + 1) * rate).maxOf { abs(pcm[it * 2 + ch].toInt()) }

    @Test
    fun oneSideStaysSilentOnTheOther() {
        val left = SoundcoreFindSheet.beeps(SoundcoreFindSheet.LEFT)
        val right = SoundcoreFindSheet.beeps(SoundcoreFindSheet.RIGHT)
        for (s in SoundcoreFindSheet.STEPS.indices) {
            assertTrue(peak(left, s, 0) > 0); assertEquals(0, peak(left, s, 1))
            assertTrue(peak(right, s, 1) > 0); assertEquals(0, peak(right, s, 0))
        }
    }

    @Test
    fun bothSidesPlayTheSameAndGetLouderEachSecond() {
        val both = SoundcoreFindSheet.beeps(SoundcoreFindSheet.BOTH)
        val peaks = SoundcoreFindSheet.STEPS.indices.map { peak(both, it, 0) }
        assertEquals(peaks, SoundcoreFindSheet.STEPS.indices.map { peak(both, it, 1) })
        assertTrue(peaks.zipWithNext().all { (a, b) -> b > a })
        assertTrue(peaks.last() > Short.MAX_VALUE * 0.85)
    }
}
