package com.spizganed.quickbuds.protocol

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GoldenSoundTest {
    @Test fun frequencyPhaseDelayAndCsv() = SoundChecks.filters()
    @Test fun externalMeasurementsAndCsv() = SoundChecks.measurements()

    private fun gain(g: Float) = floatArrayOf(1f, 0f, 0f, g, 0f, 0f)

    @Test fun signedGainSurvivesRadarClipping() {
        val boost = GoldenSound.bands(gain(4f), null, 0, false)
        val cut = GoldenSound.bands(gain(0.25f), null, 0, false)
        assertEquals(listOf(80, 250, 1200, 2400, 4800, 10000), boost.map { it.hz }.sorted())
        assertEquals(12.0411998, boost.first().total!!, 1e-6)
        assertEquals(-12.0411998, cut.first().total!!, 1e-6)
        assertArrayEquals(GoldenSound.radar(boost)!!, GoldenSound.radar(cut)!!, 1e-5f)
        assertEquals(2f, GoldenSound.radar(boost)!![0], 1e-5f)
    }

    @Test fun cascadeAndScanUseTheirOwnRates() {
        // At 4800 Hz and 28800 Hz sampling, |1 - exp(-i*pi/3)| = 1.
        val scan = floatArrayOf(1f, 0f, 0f, 1f, -1f, 0f)
        val band = GoldenSound.bands(gain(4f) + gain(0.5f), scan, 28800, true).first { it.hz == 4800 }
        assertEquals(6.0205999, band.hearing!!, 1e-6)
        assertEquals(0.0, band.scan!!, 1e-6)
        assertEquals(6.0205999, band.total!!, 1e-6)
    }

    @Test fun cancellingFiltersAreDifferentFromAMissingScan() {
        val full = GoldenSound.bands(gain(2f), gain(0.5f), 48000, true)
        assertArrayEquals(FloatArray(6) { 10f }, GoldenSound.radar(full)!!, 1e-5f)
        for (band in full) assertEquals(0.0, band.total!!, 1e-6)
        val pending = GoldenSound.bands(gain(2f), null, 0, true)
        for (band in pending) {
            assertEquals(6.0205999, band.hearing!!, 1e-6)
            assertNull(band.scan)
            assertNull(band.total)
        }
    }

    @Test fun malformedFiltersCannotMasqueradeAsFlatGain() {
        for (c in listOf(floatArrayOf(), floatArrayOf(1f), gain(0f), gain(Float.NaN),
                gain(Float.POSITIVE_INFINITY), FloatArray(6))) {
            assertNull(GoldenSound.responseDb(c, 44100, 250))
        }
        assertNull(GoldenSound.responseDb(gain(1f), 0, 80))
        assertNull(GoldenSound.responseDb(gain(1f), 20000, 10000))
        assertNull(GoldenSound.bands(gain(1f), gain(0f), 44100, true).first().total)
    }
}
