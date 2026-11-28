package com.spizganed.quickbuds.protocol

import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.roundToInt

/**
 * The Soundcore HearID hearing test, one ear at a time (docs/SOUNDCORE-PROTOCOL.md, HearID). The steps are the
 * Soundcore app's: 9 tones in [ORDER] (1 kHz twice), each from [START_DB]; heard = 10 dB down, not heard = 5 dB up,
 * in [MIN_DB]..[MAX_DB]; a level heard twice is the threshold. The levels are this app's own scale, not calibrated
 * dB: [amplitude] maps them to the tone. The result is relative ([gains]), so the scale cancels out.
 */
class SoundcoreHearId {
    /** The tone in [ORDER] now (0..8), and its level. */
    var index = 0
        private set
    var level = START_DB
        private set
    /** The threshold of each tone in [ORDER]; null until found. */
    val thresholds = arrayOfNulls<Int>(ORDER.size)
    private val heard = mutableMapOf<Int, Int>()

    val done: Boolean get() = index >= ORDER.size
    val frequency: Int get() = ORDER[index]

    /** The two 1 kHz results differ by [VARY_DB] or more: the test is not reliable (the Soundcore app fails it). */
    val varies: Boolean get() {
        val a = thresholds[0] ?: return false
        val b = thresholds[RECHECK] ?: return false
        return abs(a - b) >= VARY_DB
    }

    fun heard() {
        val n = (heard[level] ?: 0) + 1
        heard[level] = n
        if (n >= 2 || level == MIN_DB) return found(level)
        level = maxOf(MIN_DB, level - 10)
    }

    fun notHeard() {
        if (level == MAX_DB) return found(MAX_DB)
        level = minOf(MAX_DB, level + 5)
    }

    private fun found(t: Int) {
        thresholds[index] = t
        index++
        heard.clear()
        level = START_DB
    }

    /** The threshold of each of the 8 frequencies in [BANDS_HZ]; the 1 kHz value is the recheck. */
    fun bandThresholds(): IntArray = IntArray(BANDS_HZ.size) { b ->
        val f = BANDS_HZ[b]
        val i = if (f == 1000) RECHECK else ORDER.indexOf(f)
        thresholds[i] ?: START_DB
    }

    companion object {
        /** The Soundcore app's tone order (Hz); index [RECHECK] is the second 1 kHz. */
        val ORDER = intArrayOf(1000, 2000, 4000, 3000, 8000, 6000, 1000, 500, 250)
        const val RECHECK = 6
        val BANDS_HZ = intArrayOf(250, 500, 1000, 2000, 3000, 4000, 6000, 8000)
        /** The equalizer bands of the HearID write (core `EQ_HZ`). */
        val EQ_HZ = intArrayOf(100, 200, 400, 800, 1600, 3200, 6400, 12800)
        const val START_DB = 40
        const val MIN_DB = -10
        const val MAX_DB = 90
        const val VARY_DB = 15
        /** The highest gain of a band, in tenths of a dB. */
        const val MAX_GAIN = 120

        /** The tone amplitude (0..1) of [level]: [MAX_DB] is full scale, at the full media volume. */
        fun amplitude(level: Int): Float = Math.pow(10.0, (level - MAX_DB) / 20.0).toFloat()

        /**
         * The gains (tenths of a dB) of the 8 equalizer bands of both ears, from the thresholds of the 8 test
         * frequencies per ear. A band gets half its distance to the ear pair's best threshold (the half-gain rule),
         * 0 to [MAX_GAIN], in 0.5 dB steps. An equalizer band takes the thresholds on a log-frequency line between
         * the nearest test frequencies; below 250 Hz and above 8 kHz it takes the end value.
         */
        fun gains(left: IntArray, right: IntArray): Pair<IntArray, IntArray> {
            val best = minOf(left.min(), right.min())
            fun ear(t: IntArray) = IntArray(EQ_HZ.size) { b ->
                val raw = (interpolate(t, EQ_HZ[b]) - best) / 2.0 * 10
                ((raw / 5).roundToInt() * 5).coerceIn(0, MAX_GAIN)
            }
            return ear(left) to ear(right)
        }

        private fun interpolate(t: IntArray, hz: Int): Double {
            if (hz <= BANDS_HZ.first()) return t.first().toDouble()
            if (hz >= BANDS_HZ.last()) return t.last().toDouble()
            val i = BANDS_HZ.indexOfFirst { it >= hz }
            val (f0, f1) = BANDS_HZ[i - 1] to BANDS_HZ[i]
            val x = (ln(hz.toDouble()) - ln(f0.toDouble())) / (ln(f1.toDouble()) - ln(f0.toDouble()))
            return t[i - 1] + (t[i] - t[i - 1]) * x
        }
    }
}
