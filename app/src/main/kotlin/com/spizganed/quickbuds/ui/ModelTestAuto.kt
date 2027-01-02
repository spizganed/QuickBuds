package com.spizganed.quickbuds.ui

import org.json.JSONArray
import org.json.JSONObject

/**
 * The rules of the automatic part of Test my earbuds ([ModelTestActivity]), without Android types, so a unit test
 * can call them. The desktop app has the same rules, keys and report format (desktop-tauri/src/modeltest.rs).
 *
 * A write step sets a different value from the model's own option list, waits for the value the buds confirm, then
 * sets the first value again and waits for it. A read step checks that a value arrived. The steps at the end
 * need the person ([Kind.PERSON]): the earbuds in and out, the hearing test, and the sound of Find my earbuds.
 */
object ModelTestAuto {

    const val WORKS = "works"
    const val BROKEN = "broken"
    const val SKIPPED = "skipped"

    /** The time a write has to show its confirmed value. realme Buds Air7 Pro report a new noise mode after up to 8 s (report 392). */
    const val CONFIRM_MS = 10_000L
    /** The saved id of the hearing profile the test replaced. It sorts before "golden": a profile turns the switch on. */
    const val PROFILE = "gold_profile"

    /** The time high-quality audio has: the buds restart, and the link comes back after one or more tries. */
    const val RESTART_CONFIRM_MS = 40_000L

    enum class Kind { READ, WRITE, PERSON }

    /** One step: its key in the report, its kind, and its name in the report. */
    data class Spec(val key: String, val kind: Kind, val english: String)

    /** The result of one step, as the report writes it. */
    data class Result(val result: String, val why: String = "")

    /**
     * The `0x0403` switches a write step can flip: (feature id, row key, name in the report). The rows are the
     * ones the screens show ([com.spizganed.quickbuds.protocol.RowRules]). Not here: power saving
     * (the buds restart), Personalized ANC (on starts a test), the write-only rows (no read back), and high-quality
     * audio and the hearing profile, which have steps of their own.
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
     * The order of the steps. High-quality audio comes last of the automatic ones, because the buds restart. The steps with
     * the person follow: both buds in, one out, both out, one in the case.
     */
    private val ORDER = listOf(
        "battery", "firmware", "wearReport", "anc", "eq", "bass", "game", "wind", "spatial", "dual",
        "alert", "tap", "gameSoundType", "headMotionType", "gesture", "golden",
    )
    private val TAIL = listOf("hires", "wear_in", "hearing_test", "wear_out", "find", "case")

    /** The key of a gesture step names its slot, so the restore finds it: `gesture_<side>_<action>`. */
    const val GESTURE = "gesture_"
    /** The key of a Soundcore switch or choice: `sc_` and its state key. */
    const val SOUNDCORE = "sc_"

    /** The step kind behind a key: every gesture slot is `gesture`. */
    private fun base(key: String) = if (key.startsWith(GESTURE)) "gesture" else key

    /** [specs] in step order: the fixed ones, then the switches by id, then the tail. */
    fun plan(specs: List<Spec>): List<Spec> {
        fun rank(k: String): Int = ORDER.indexOf(base(k)).takeIf { it >= 0 }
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

    /**
     * The order of the restore. High-quality audio and 3D audio exclude each other: the one that goes off comes before the
     * one that goes on. High-quality audio restarts the buds, so it is first or last.
     */
    fun restoreOrder(saved: Map<String, Any>): List<String> =
        saved.keys.sortedWith(compareBy({ if (it != "hires") 1 else if (saved[it] == 0) 0 else 2 }, { it }))

    /**
     * The mark an automatic result gives a feature of [ModelTest.FEATURES]: [ModelTest.WORKS] when a step
     * with the person worked, else [ModelTest.SETTING], because no person checked the effect. Null: no step tested it.
     */
    fun mark(featureKey: String, results: Map<String, Result>): Pair<String, String>? {
        val keys = MARK_KEYS[featureKey] ?: return null
        val rs = results.filterKeys { base(it) in keys }.values.filter { it.result != SKIPPED }
        if (rs.isEmpty()) return null
        val bad = rs.firstOrNull { it.result == BROKEN }
        val seen = keys.any { it in PERSON && results[it]?.result == WORKS }
        return if (bad != null) ModelTest.BROKEN to bad.why else (if (seen) ModelTest.WORKS else ModelTest.SETTING) to ""
    }

    /** The steps with the person. */
    private val PERSON = setOf("wear_in", "wear_out", "case", "hearing_test", "find")

    /** The automatic steps behind each feature key of [ModelTest.FEATURES]. */
    private val MARK_KEYS = mapOf(
        "battery" to listOf("battery"), "anc" to listOf("anc"), "wind" to listOf("wind"), "game" to listOf("game"),
        "spatial" to listOf("spatial"), "eq" to listOf("eq"), "dual" to listOf("dual"),
        "wear" to listOf("sw_04", "sc_wearDetection", "wear_in", "wear_out", "case"), "hires" to listOf("hires"), "golden" to listOf("golden", "hearing_test"),
        "gestures" to listOf("gesture"), "find" to listOf("find"),
    )

    /** A step that moves the buds is done when the wear report shows it. */
    fun moved(key: String, left: Int, right: Int): Boolean = when (key) {
        "wear_in" -> inEar(left) && inEar(right)
        "wear_out" -> (inEar(left) && right >= 0 && !inEar(right)) || (inEar(right) && left >= 0 && !inEar(left))
        "case" -> inCase(left) || inCase(right)
        else -> false
    }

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
