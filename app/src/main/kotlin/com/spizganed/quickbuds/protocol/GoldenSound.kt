package com.spizganed.quickbuds.protocol

import android.content.Context
import com.spizganed.quickbuds.ui.ThemeRes
import org.json.JSONArray
import org.json.JSONObject

/**
 * Golden Sound records (OPPO-PROTOCOL.md §20). The buds hold only the active one; the list lives on the
 * phone, as in HeyMelody, which keeps up to 10 per buds.
 */
object GoldenSound {

    /** The hearing test slider's 25 stops. `[VENDOR]`. */
    val STOPS = intArrayOf(-120, -88, -55, -52, -49, -45, -41, -38, -35, -30, -25, -22, -19, -15, -11, -8, -5, -1, 3, 5, 7, 10, 13, 15, 17)
    /** The values a result can hold; a stop is saved as the nearest one. */
    val RESULTS = intArrayOf(-55, -49, -41, -35, -25, -19, -11, -5, 3, 7, 13, 17)
    /** Where each frequency starts: `-30`, as HeyMelody's slider does. */
    const val START_STOP = 9
    /** HeyMelody warns about loudness from this stop (value 10) up. */
    const val LOUD_STOP = 21

    fun snap(value: Int): Int = RESULTS.minByOrNull { Math.abs(it - value) }!!

    /**
     * Picks a random description id from the enhance type's group (0 low 1..6, 1 middle 7..12,
     * else high 13..20). The buds only store it.
     */
    fun descId(enhanceType: Int): Int = when (enhanceType) {
        0 -> (1..6).random()
        1 -> (7..12).random()
        else -> (13..20).random()
    }

    /** One result: 12 values (left 1..6, right 1..6), the ear scan (may be empty) and its id. */
    class Record(val uid: Int, val name: String, val values: IntArray, val scan: ByteArray, val descId: Int) {
        fun toJson() = JSONObject().put("uid", uid).put("name", name)
            .put("values", JSONArray(values.toList())).put("scan", OpoProtocol.bytesToHex(scan).replace(" ", ""))
            .put("desc", descId)

        companion object {
            fun fromJson(o: JSONObject) = Record(
                o.getInt("uid"), o.getString("name"),
                o.getJSONArray("values").let { a -> IntArray(a.length()) { a.getInt(it) } },
                hex(o.optString("scan")), o.optInt("desc")
            )
        }
    }

    private fun hex(s: String) = ByteArray(s.length / 2) { s.substring(it * 2, it * 2 + 2).toInt(16).toByte() }

    private const val KEY = "goldenRecords"
    private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)

    fun records(c: Context): List<Record> = runCatching {
        val a = JSONArray(prefs(c).getString(KEY, "[]"))
        (0 until a.length()).map { Record.fromJson(a.getJSONObject(it)) }
    }.getOrDefault(emptyList())

    private fun save(c: Context, list: List<Record>) =
        prefs(c).edit().putString(KEY, JSONArray(list.map { it.toJson() }).toString()).apply()

    /** Adds or replaces (same uid) a record, newest first, at most 10. */
    fun put(c: Context, r: Record) = save(c, (listOf(r) + records(c).filter { it.uid != r.uid }).take(10))

    fun delete(c: Context, uid: Int) = save(c, records(c).filter { it.uid != uid })

    /** HeyMelody's radar axes (Hz), in its order, and each one's scale in dB. `[VENDOR]`. */
    val AXES = intArrayOf(80, 10000, 4800, 2400, 1200, 250)
    private val AXIS_SCALE = floatArrayOf(7.5f, 15f, 15f, 12.5f, 12.5f, 7.5f)

    /** The summed response of biquads (a0 a1 a2 b0 b1 b2 each) at [freq], in dB. */
    fun responseDb(c: FloatArray, fs: Int, freq: Int): Double? {
        if (c.isEmpty() || c.size % 6 != 0 || freq <= 0 || freq >= fs / 2.0) return null
        val w = 2 * Math.PI * freq / fs
        var db = 0.0
        for (k in c.indices step 6) {
            fun mag(x0: Float, x1: Float, x2: Float): Double {
                val re = x0 + x1 * Math.cos(w) + x2 * Math.cos(2 * w)
                val im = -x1 * Math.sin(w) - x2 * Math.sin(2 * w)
                return Math.hypot(re, im)
            }
            val den = mag(c[k], c[k + 1], c[k + 2])
            val num = mag(c[k + 3], c[k + 4], c[k + 5])
            if (den <= 0 || num <= 0) return null
            db += 20 * Math.log10(num / den)
        }
        return db.takeIf { it.isFinite() }
    }

    /** Keep the signed response before the radar removes the sign and clips the radius. */
    data class Band(val hz: Int, val hearing: Double?, val scan: Double?, val total: Double?)

    fun bands(hearing: FloatArray, scan: FloatArray?, scanFs: Int, expectScan: Boolean): List<Band> =
        AXES.map { hz ->
            val test = responseDb(hearing, 44100, hz)
            val ear = scan?.let { responseDb(it, scanFs, hz) }
            val total = when {
                test == null -> null
                ear != null -> test + ear
                expectScan || scan != null -> null
                else -> test
            }
            Band(hz, test, ear, total)
        }

    /** Preserve the existing hearing-only preview while the scan is pending. */
    fun radar(bands: List<Band>): FloatArray? {
        val radii = FloatArray(AXES.size)
        for ((i, band) in bands.withIndex()) {
            val db = band.total ?: band.hearing ?: return null
            radii[i] = maxOf(2f, (-Math.abs(db) * 10 / AXIS_SCALE[i] + 10).toFloat())
        }
        return radii
    }
}
