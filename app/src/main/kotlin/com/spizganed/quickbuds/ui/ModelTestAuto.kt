package com.spizganed.quickbuds.ui

import org.json.JSONArray
import org.json.JSONObject

/**
 * The rules of the automatic part of Test my earbuds ([ModelTestActivity]), without Android types, so a unit test
 * can call them. The desktop app has the same rules, keys and report format (desktop-tauri/src/modeltest.rs).
 *
 * A write step sets a different value from the model's own option list, waits for the value the buds confirm, then
 * sets the first value again and waits for it. A read step checks that a value arrived. A physical step waits for
 * a wear or case event, or a Skip.
 */
object ModelTestAuto {

    const val WORKS = "works"
    const val BROKEN = "broken"
    const val SKIPPED = "skipped"

    /** The time a write has to show its confirmed value. */
    const val CONFIRM_MS = 4000L

    enum class Kind { PHYSICAL, READ, WRITE }

    /** One step: its key in the report, its kind, and its name in the report. */
    data class Spec(val key: String, val kind: Kind, val english: String)

    /** The result of one step, as the report writes it. */
    data class Result(val result: String, val why: String = "")

    /**
     * The `0x0403` switches a write step can flip: (feature id, row key, name in the report). The rows are the
     * ones the screens show ([com.spizganed.quickbuds.protocol.RowRules]). Not here: power saving and high-quality
     * audio (the buds restart), Personalized ANC (on starts a test), the hearing profile (it needs a result), and the
     * write-only rows (no read back).
     */
    val SWITCHES = listOf(
        Triple(0x1A, "wind", "Wind noise reduction"),
        Triple(0x04, "wear", "Auto play/pause"),
        Triple(0x09, "voiceBoost", "Voice boost"),
        Triple(0x27, "gameSound", "Game sound effects"),
        Triple(0x21, "gameEq", "Game equalizer"),
        Triple(0x36, "virtualBass", "Virtual bass"),
        Triple(0x1C, "autoVolume", "Smart volume"),
        Triple(0x30, "adaptiveVolume", "Adaptive volume"),
        Triple(0x31, "adaptiveEar", "Adaptive ear"),
        Triple(0x3A, "sleepPause", "Sleep pause"),
        Triple(0x16, "lostReminder", "Lost reminder"),
        Triple(0x32, "speechPerception", "Speech perception"),
        Triple(0x38, "hearingOptimize", "Adaptive sound"),
        Triple(0x35, "holdVolume", "Hold for volume"),
        Triple(0x3B, "headGesture", "Head gestures"),
        Triple(0x37, "fastPair", "Swift pair"),
        Triple(0x26, "findPhone", "Find my phone"),
    )

    /** The report key of a switch: `sw_` and the id. The home switches have their feature key ([switchKey]). */
    fun switchKey(id: Int): String = when (id) {
        0x1A -> "wind"
        else -> "sw_%02X".format(id)
    }

    /**
     * The order of the steps. Both buds go in first: some buds refuse a noise mode with no bud in an ear. The
     * other physical steps come last, so the writes run with the buds in the ears.
     */
    private val ORDER = listOf(
        "wear_in", "battery", "firmware", "anc", "eq", "bass", "game", "wind", "spatial", "dual",
        "alert", "tap", "gameSoundType", "headMotionType",
    )
    private val TAIL = listOf("wear_out", "case")

    /** [specs] in step order: the fixed ones, then the switches by id, then the tail. */
    fun plan(specs: List<Spec>): List<Spec> {
        fun rank(k: String): Int = ORDER.indexOf(k).takeIf { it >= 0 }
            ?: if (k in TAIL) 1000 + TAIL.indexOf(k) else 500
        return specs.distinctBy { it.key }.sortedWith(compareBy({ rank(it.key) }, { it.key }))
    }

    /**
     * The value a write step sets: the first option that differs from [current]. Null when [current] is unknown
     * (nothing to set back) or no other option exists.
     */
    fun <T> pick(options: List<T>, current: T?): T? =
        if (current == null) null else options.firstOrNull { it != current }

    /** How one write ended: confirmed, or the reason it did not. */
    data class Outcome(val ok: Boolean, val why: String = "")

    /**
     * The outcome of a write from what the step saw. [last] is the value at the end, [before] the value before the
     * write, [refused] true when the buds refused it or the write ended with no change.
     */
    fun outcome(target: Any, before: Any?, last: Any?, refused: Boolean): Outcome = when {
        last == target -> Outcome(true)
        refused -> Outcome(false, "refused")
        last != null && last != before -> Outcome(false, "read back $last, wanted $target")
        else -> Outcome(false, "no confirmed reply in ${CONFIRM_MS / 1000} s")
    }

    /** A write step works when the change and the restore both confirm. */
    fun result(change: Outcome, restore: Outcome?): Result = when {
        !change.ok -> Result(BROKEN, "change: ${change.why}")
        restore == null || !restore.ok -> Result(BROKEN, "restore: ${restore?.why ?: "not sent"}")
        else -> Result(WORKS)
    }

    /** A read step works when a value arrived. */
    fun read(value: Any?): Result = if (value != null) Result(WORKS) else Result(BROKEN, "no value")

    /** The keys whose value now differs from the snapshot: the final restore writes them again. */
    fun differs(snapshot: Map<String, Any>, now: Map<String, Any?>): List<String> =
        snapshot.keys.filter { now[it] != snapshot[it] }

    /**
     * The mark an automatic result gives a feature of [ModelTest.FEATURES]. Null: no automatic result, so the person
     * marks it. A feature can have several write steps (the wear setting and the wear events): all must work.
     */
    fun mark(featureKey: String, results: Map<String, Result>): Pair<String, String>? {
        val keys = MARK_KEYS[featureKey] ?: return null
        val rs = keys.mapNotNull { results[it] }.filter { it.result != SKIPPED }
        if (rs.isEmpty()) return null
        val bad = rs.firstOrNull { it.result == BROKEN }
        return if (bad != null) ModelTest.BROKEN to bad.why else ModelTest.WORKS to ""
    }

    /** The automatic steps behind each feature key of [ModelTest.FEATURES]. */
    private val MARK_KEYS = mapOf(
        "battery" to listOf("battery"), "anc" to listOf("anc"), "wind" to listOf("wind"), "game" to listOf("game"),
        "spatial" to listOf("spatial"), "eq" to listOf("eq"), "dual" to listOf("dual"),
        "wear" to listOf("wear_in", "wear_out", "sw_04"),
    )

    /** The features no step can test: the effect needs a person (a sound, a tap, a test, a restart). */
    val MANUAL = setOf("hires", "golden", "gestures", "find")

    /**
     * The `auto` object of the `MODEL TEST JSON` line: one `{"result", "why"}` per step, and `restore`: its
     * result, its reason and the keys it wrote again.
     */
    fun json(results: Map<String, Result>, restore: Result, restored: List<String>): JSONObject {
        val o = JSONObject()
        for ((k, r) in results) o.put(k, JSONObject().put("result", r.result).put("why", r.why))
        o.put("restore", JSONObject().put("result", restore.result).put("why", restore.why).put("restored", JSONArray(restored)))
        return o
    }

    /** The description line of the automatic part, in English for the developer. */
    fun line(specs: List<Spec>, results: Map<String, Result>, restore: Result): String {
        val parts = specs.mapNotNull { s ->
            results[s.key]?.let { r -> "${s.english} ${r.result}" + if (r.why.isEmpty()) "" else " (${r.why})" }
        }
        val back = "restore ${restore.result}" + if (restore.why.isEmpty()) "" else " (${restore.why})"
        return "Automatic test: " + (parts + back).joinToString(", ")
    }

    /** A step time or the total as `m:ss`. */
    fun clock(ms: Long): String {
        val s = (ms.coerceAtLeast(0) / 1000).toInt()
        return "%d:%02d".format(s / 60, s % 60)
    }

    /**
     * The `0x0406` ids of the model's built-in EQ presets, in the order the Equalizer screen lists them: the
     * `eqPresetsCompat`, `eqPresetsByFirmware` and `eqPresets` entries of `models.json` whose `minFirmware` the buds
     * reach, sorted by `order`. [firmware] counts as the Equalizer screen counts it (the lower of the first two parts).
     */
    fun eqSlots(model: JSONObject?, firmware: String?): List<Int> {
        if (model == null) return emptyList()
        val parts = firmware?.split('.')?.map { it.toIntOrNull() ?: 0 }.orEmpty()
        val version = if (parts.size == 3) parts.take(2).filter { it != 0 }.minOrNull() ?: 0 else parts.firstOrNull() ?: 0
        return listOf("eqPresetsCompat", "eqPresetsByFirmware", "eqPresets")
            .flatMap { key -> model.optJSONArray(key)?.let { a -> (0 until a.length()).map { a.getJSONObject(it) } }.orEmpty() }
            .filter { it.optInt("minFirmware") <= version }
            .sortedBy { it.optInt("order") }
            .map { it.getInt("slot") }
            .distinct()
    }

    /** A wear state (OPPO-PROTOCOL.md §13): 2 (realme Buds Air Pro), 3 and 7 in the ear, as the core's `wear`. */
    fun inEar(raw: Int): Boolean = raw == 2 || raw == 3 || raw == 7

    /** 0 and 4: in the case. */
    fun inCase(raw: Int): Boolean = raw == 0 || raw == 4
}
