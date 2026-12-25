package com.spizganed.quickbuds.ui

import android.content.Context
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.Feature as ProtoFeature
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.ModelProfile
import com.spizganed.quickbuds.protocol.OpoProtocol
import com.spizganed.quickbuds.protocol.RowRules
import org.json.JSONArray
import org.json.JSONObject

/**
 * Test my earbuds ([ModelTestActivity]): the automatic test ([ModelTestAuto]) sets and reads back each feature it can
 * and marks it [SETTING], the owner can try a feature and mark it, and one report with the log goes to the Worker as category "Test". A model's `confirmed` list in `models.json` names the features an owner
 * confirmed; a model whose list covers every feature shown gets no prompt. The desktop app does the same
 * (desktop-tauri/src/modeltest.rs), with the same keys and the same report text.
 */
object ModelTest {

    /** One feature: its key (also in `confirmed`), its label, its name in the report, and whether the buds have it. */
    class Feature(val key: String, val label: Int, val english: String, val shown: (Context) -> Boolean)

    /** The home rows, noise control, and the three Earbud settings rows most models have. */
    val FEATURES = listOf(
        Feature("battery", R.string.problem_cat_battery, "Battery") { true },
        Feature("anc", R.string.anc_section, "Noise control") {
            Soundcore.active(it) || Capabilities.supports(it, OpoProtocol.CMD_SET_ANC) && !AncModes.of(it).isEmpty
        },
        Feature("wind", R.string.row_wind_noise_title, "Wind noise reduction") { MainActivity.rowSupported(it, "wind") },
        Feature("game", R.string.row_game_title, "Low latency") { MainActivity.rowSupported(it, "game") },
        Feature("hires", R.string.row_hires_title, "High-quality audio") { MainActivity.rowSupported(it, "hires") },
        Feature("spatial", R.string.row_spatial_title, "3D audio") { MainActivity.rowSupported(it, "spatial") },
        Feature("golden", R.string.row_golden_title, "Hearing profile") { MainActivity.rowSupported(it, "golden") },
        Feature("eq", R.string.row_eq_title, "Equalizer") { MainActivity.rowSupported(it, "eq") },
        Feature("dual", R.string.row_dual_title, "Dual connection") { MainActivity.rowSupported(it, "dual") },
        Feature("gestures", R.string.row_gesture_title, "Gestures") {
            if (Soundcore.active(it)) Soundcore.state(it)?.has("buttons") == true
            else Capabilities.supports(it, OpoProtocol.CMD_SET_KEY_FUNCTION) && !GestureModel.of(it).isEmpty
        },
        Feature("wear", R.string.row_wear_title, "Wear detection") {
            if (Soundcore.active(it)) Soundcore.state(it)?.optJSONArray("switches")
                ?.let { a -> (0 until a.length()).any { i -> a.getJSONObject(i).optString("key") == "wearDetection" } } == true
            else Capabilities.hasFeature(it, com.spizganed.quickbuds.protocol.Feature.AUTO_PLAY_PAUSE)
        },
        Feature("find", R.string.row_find_title, "Find my earbuds") {
            !Soundcore.active(it) && Capabilities.supports(it, OpoProtocol.CMD_FIND_BUDS) && !ModelCatalog.profile(it).noFind
        },
    )

    /** The report's category; the Worker requires the log with it (report-worker/src/index.js). */
    const val CATEGORY = "Test"

    /** A feature's mark. */
    const val WORKS = "works"
    const val BROKEN = "broken"
    const val SKIP = "skip"
    /**
     * The automatic test changed the setting, the buds confirmed it, and it went back. Nobody heard or felt the effect, so
     * it does not confirm the feature: only a person's [WORKS] does.
     */
    const val SETTING = "setting"

    /** The automatic check: (key, label, name in the report). */
    val CHECKS = listOf(
        Triple("battery", R.string.test_check_battery, "battery level"),
        Triple("features", R.string.test_check_features, "feature list"),
        Triple("states", R.string.test_check_states, "feature states"),
    )

    /** The start of the machine-readable line. The Worker and `scripts/import-model-test.py` find the JSON after it. */
    const val JSON_PREFIX = "MODEL TEST JSON "

    /**
     * The one machine-readable line of this test, for the packet log. It carries the model, the firmware,
     * the two replies that decide the rows, the rows the app showed and expected, the marks, and the commands
     * the app did not decode. A report then needs no heuristics: `scripts/import-model-test.py` reads this line
     * and makes a row fixture from it.
     */
    fun jsonLine(c: Context, s: State, features: List<Feature>, log: String): String = jsonLine(
        id = ModelCatalog.current(c)?.let { Capabilities.productId(c) } ?: ModelCatalog.reportModel(c)?.first.orEmpty(),
        name = ModelCatalog.reportModel(c)?.second ?: "unknown model",
        // A Soundcore link has no OPPO bitmap or status reply: the saved ones belong to the last OPPO buds.
        firmware = if (Soundcore.active(c)) Soundcore.state(c)?.optJSONArray("firmware")?.optString(0).orEmpty() else Capabilities.firmware(c).orEmpty(),
        caps = if (Soundcore.active(c)) emptySet() else Capabilities.commands(c).orEmpty(),
        status = if (Soundcore.active(c)) emptyMap() else Capabilities.reply(c).orEmpty(),
        shown = features.map { it.key },
        expected = MainActivity.rowsOf(c),
        marks = features.mapNotNull { f -> s.marks[f.key]?.let { f.key to it } }.toMap(),
        unknownRx = unknownRx(log),
        auto = s.autoJson()
    )

    /**
     * [jsonLine] from plain values, so a unit test can call it. `caps` and `status` are sorted; `marks` keeps its order.
     * [auto] is the automatic test ([ModelTestAuto.json]); a test without it writes no `auto` field.
     */
    fun jsonLine(
        id: String, name: String, firmware: String, caps: Set<Int>, status: Map<Int, Int>,
        shown: List<String>, expected: Set<String>, marks: Map<String, String>, unknownRx: Set<Int>,
        auto: JSONObject? = null
    ): String = JSON_PREFIX + JSONObject()
        .put("id", id)
        .put("name", name)
        .put("fw", firmware)
        .put("caps", caps.sorted().joinToString(" ") { "%04X".format(it) })
        .put("status", JSONObject(status.toSortedMap().mapKeys { "%02X".format(it.key) }))
        .put("shown", JSONArray(shown))
        .put("expected", JSONArray(expected.sorted()))
        .put("marks", JSONObject(marks))
        .put("unknownRx", JSONArray(unknownRx.sorted().map { "0x%04X".format(it) }))
        .apply { if (auto != null) put("auto", auto) }

    /** The part of the packet log since the last test started: the log also holds what came before. */
    fun log(): String = sinceStart(com.spizganed.quickbuds.bluetooth.PacketLogger.getFileContent())

    fun sinceStart(log: String): String = log.substring(log.lastIndexOf(START).coerceAtLeast(0))

    const val START = "MODEL TEST: start"

    /** The commands of the RX lines in [log] that the core did not decode ([LogDecoder.unknownCommand]). */
    fun unknownRx(log: String): Set<Int> = log.lineSequence()
        .filter { it.contains("  RX: ") }
        .mapNotNull { com.spizganed.quickbuds.protocol.LogDecoder.unknownCommand(it) }
        .toSet()

    /** The row key of a feature key, where the two differ. A feature without a row (battery) is absent. */
    private val ROW_KEY = mapOf(
        "wind" to RowRules.WIND, "game" to RowRules.GAME, "hires" to RowRules.HIRES,
        "spatial" to RowRules.SPATIAL, "golden" to RowRules.GOLDEN, "eq" to RowRules.EQ,
        "dual" to RowRules.DUAL, "anc" to RowRules.ANC, "gestures" to RowRules.CONTROLS,
        "wear" to RowRules.WEAR, "find" to RowRules.FIND,
    )

    /**
     * What the buds' answers do not match ([diff]):
     *  - `missing`: a switch the app asked for in `0x010D`, and the reply did not list;
     *  - `extra`: a switch in the reply that the app did not ask for;
     *  - `hidden`: a feature the person marked `works`, but the app showed no row for it. The row rule then hides
     *    something that works.
     */
    class Diff(val missing: List<Int>, val extra: List<Int>, val hidden: List<String>) {

        val empty: Boolean get() = missing.isEmpty() && extra.isEmpty() && hidden.isEmpty()

        /** One line for the report's description, in English for the developer. */
        fun text(): String = listOfNotNull(
            missing.takeIf { it.isNotEmpty() }?.let { "asked, no answer: " + it.joinToString(" ") { "0x%02X".format(it) } },
            extra.takeIf { it.isNotEmpty() }?.let { "answered, not asked: " + it.joinToString(" ") { "0x%02X".format(it) } },
            hidden.takeIf { it.isNotEmpty() }?.let { keys ->
                "marked works, no row: " + FEATURES.filter { it.key in keys }.joinToString(", ") { it.english }
            },
        ).joinToString("; ")
    }

    /** [diff] from the saved replies and the marks of the test in progress. */
    /** Soundcore buds have no OPPO ask list or bitmap: their diff is empty. */
    fun diff(c: Context, s: State): Diff = if (Soundcore.active(c)) Diff(emptyList(), emptyList(), emptyList()) else diff(
        ModelCatalog.current(c)?.json, Capabilities.reply(c), Capabilities.commands(c),
        AncModes.of(c).slots().takeIf { it.isNotEmpty() }, s.marks
    )

    /** The features whose effect the log shows by itself, with the line that proves it ([stepObserved]). */
    private val EVIDENCE = mapOf(
        "anc" to "ANC EVT:",
        "wear" to "WEAR ",
        "game" to "GAME EVT:",
        "golden" to "GOLDEN STATUS:",
        "eq" to "EQ: current=",
    )

    /** The features a step can mark `works` for ([autoMark]). */
    val OBSERVABLE: Set<String> get() = EVIDENCE.keys

    /** A tour step: the screen where the feature is tried, and the instruction. */
    class Step(val screen: Class<*>, val hint: Int)

    /** The step for [key], or null for a key with no step. Every feature in [FEATURES] has one. */
    fun step(key: String): Step? = STEPS[key]

    /** The Soundcore screen of a step, where it differs from the OPPO one ([step]). Null: the step's own screen. */
    fun screen(c: Context, key: String): Class<*>? = if (!Soundcore.active(c)) null else when (key) {
        "eq" -> SoundcoreEqActivity::class.java
        "gestures" -> SoundcoreButtonsActivity::class.java
        "wear" -> SoundcoreSettingsActivity::class.java
        else -> null
    }

    private val STEPS = mapOf(
        "battery" to Step(MainActivity::class.java, R.string.test_step_battery),
        "anc" to Step(MainActivity::class.java, R.string.test_step_anc),
        "wind" to Step(MainActivity::class.java, R.string.test_step_wind),
        "game" to Step(MainActivity::class.java, R.string.test_step_game),
        "hires" to Step(MainActivity::class.java, R.string.test_step_hires),
        "spatial" to Step(MainActivity::class.java, R.string.test_step_spatial),
        "golden" to Step(GoldenSoundActivity::class.java, R.string.test_step_golden),
        "eq" to Step(EqActivity::class.java, R.string.test_step_eq),
        "dual" to Step(MainActivity::class.java, R.string.test_step_dual),
        "gestures" to Step(GestureActivity::class.java, R.string.test_step_gestures),
        "wear" to Step(EarbudSettingsActivity::class.java, R.string.test_step_wear),
        "find" to Step(EarbudSettingsActivity::class.java, R.string.test_step_find),
    )

    /** The log line for a step: `MODEL TEST: step <key> start`, or `end observed=<bool>` on the return. */
    fun stepLine(key: String, end: Boolean, observed: Boolean): String =
        "MODEL TEST: step $key " + if (end) "end observed=$observed" else "start"

    /**
     * True when the log shows [key]'s effect between its last `start` line and its `end` line. The log is the only
     * evidence that survives: the home screen is `singleTask`, so opening it destroys this activity and no callback
     * of this screen runs while the person tries the feature.
     */
    fun stepObserved(log: String, key: String): Boolean {
        val marker = EVIDENCE[key] ?: return false
        val lines = log.lines()
        val start = lines.indexOfLast { "MODEL TEST: step $key start" in it }
        if (start < 0) return false
        for (i in start + 1 until lines.size) {
            if ("MODEL TEST: step $key end" in lines[i]) return false
            if (marker in lines[i]) return true
        }
        return false
    }

    /** The mark a returning step writes: `works` when the log shows the effect, null when it shows nothing. */
    fun autoMark(key: String, observed: Boolean): String? =
        if (observed && key in EVIDENCE) WORKS else null

    /** The step the person has not returned from yet; it survives the home screen's `singleTask` clear. */
    fun pendingStep(c: Context): String? = prefs(c).getString(KEY_STEP, null)

    fun saveStep(c: Context, key: String) {
        prefs(c).edit().putString(KEY_STEP, key).apply()
    }

    fun clearStep(c: Context) {
        prefs(c).edit().remove(KEY_STEP).apply()
    }

    /** [diff] from plain values, so a unit test can call it. */
    fun diff(
        model: JSONObject?, reply: Map<Int, Int>?, bitmap: Set<Int>?, productAnc: Map<String, Int>?,
        marks: Map<String, String>
    ): Diff {
        val asked = RowRules.liveAskIds(model, bitmap)
        val rows = RowRules.rows(model, reply, bitmap, productAnc)
        return Diff(
            missing = reply?.keys?.let { answered ->
                val declared = declaredIds(model)
                asked.filter { it !in answered && !otherGameId(answered, it) && (declared == null || it in declared) }.sorted()
            }.orEmpty(),
            extra = reply?.keys?.filter { it !in asked }?.sorted().orEmpty(),
            hidden = FEATURES.filter { marks[it.key] == WORKS }
                .filter { ROW_KEY[it.key]?.let { row -> row !in rows } == true }
                .map { it.key }
        )
    }

    /**
     * The ids the model's own `statusQuery` promises. A flag such as `autoVolume` adds `0x1C` to the ask list, but a
     * model that does not answer it is no missing answer: the diagnosis reports only what the model declares. Null when
     * the model has no list, so the whole ask list counts.
     */
    private fun declaredIds(model: JSONObject?): Set<Int>? = ModelProfile(model).statusQuery?.split(' ')?.mapNotNull { it.toIntOrNull(16) }?.toSet()

    /**
     * The two game-mode ids are alternatives: a model answers one of them. When the reply holds one, the other is
     * not a missing answer, so the diagnosis does not report it (OnePlus Buds 4 answers `06`, not `28`).
     */
    private fun otherGameId(answered: Set<Int>, id: Int): Boolean = when (id) {
        ProtoFeature.GAME_MODE -> ProtoFeature.GAME_MODE_MAIN in answered
        ProtoFeature.GAME_MODE_MAIN -> ProtoFeature.GAME_MODE in answered
        else -> false
    }

    /** The test in progress, as JSON: model id, checks, marks and notes. Kept while the person tries features. */
    private const val KEY_STATE = "modelTestState"
    /** The tour step in progress, by feature key. It outlives this activity when the home screen clears the task. */
    private const val KEY_STEP = "modelTestStep"
    /** Model ids the launch prompt has asked about, comma-separated. It asks once per model. */
    private const val KEY_ASKED = "modelTestAsked"
    /**
     * The settings a test changed and the buds have not confirmed back yet, by model: `{"<model>": {"values": {..}, "tries": n}}`.
     * A test cut off by a lost link or a closed screen sets them back on the next link.
     */
    private const val KEY_UNDO = "modelTestUndo"
    /** After this many restores that did not confirm, the values go: they must not undo the person's later changes forever. */
    private const val UNDO_TRIES = 5

    private fun undo(c: Context) = runCatching { JSONObject(prefs(c).getString(KEY_UNDO, null) ?: "{}") }.getOrDefault(JSONObject())

    /** Changes the saved values and the tries of the current model; no values left removes the entry. */
    private fun editUndo(c: Context, change: (values: JSONObject, entry: JSONObject) -> Unit) {
        val model = ModelCatalog.reportModel(c)?.first ?: return
        val all = undo(c)
        val entry = all.optJSONObject(model) ?: JSONObject().put("values", JSONObject())
        val values = entry.getJSONObject("values")
        change(values, entry)
        if (values.length() == 0) all.remove(model) else all.put(model, entry)
        prefs(c).edit().putString(KEY_UNDO, all.toString()).apply()
    }

    /** Before the test changes [key]: keeps its first value. A value still waiting from an earlier test is the person's own and stays. */
    fun keepOriginal(c: Context, key: String, value: Any) = editUndo(c) { v, e -> if (!v.has(key)) v.put(key, value); e.remove("tries") }

    /** The buds have the first value of [key] again. */
    fun originalBack(c: Context, key: String) = editUndo(c) { v, _ -> v.remove(key) }

    /** A restore starts: counts it, and drops the values after [UNDO_TRIES]. */
    fun countRestore(c: Context) = editUndo(c) { v, e ->
        val tries = e.optInt("tries") + 1
        e.put("tries", tries)
        if (tries > UNDO_TRIES) v.keys().asSequence().toList().forEach { v.remove(it) }
    }

    /** The values to set back for the current model; empty when no test left any. */
    fun pendingRestore(c: Context): Map<String, Any> {
        val model = ModelCatalog.reportModel(c)?.first ?: return emptyMap()
        val v = undo(c).optJSONObject(model)?.optJSONObject("values") ?: return emptyMap()
        return v.keys().asSequence().associateWith { v.get(it) }
    }

    fun shown(c: Context): List<Feature> = FEATURES.filter { it.shown(c) }

    /** The features an owner confirmed on [model] (`models.json` `confirmed`). */
    fun confirmed(model: ModelCatalog.Model): Set<String> {
        return model.profile.confirmed.toSet()
    }

    /** The launch prompt asks: a known model, not asked before, with a feature shown that nobody confirmed. */
    fun shouldAsk(c: Context): Boolean {
        val model = ModelCatalog.current(c) ?: return false
        if (model.id in asked(c)) return false
        val done = confirmed(model)
        return shown(c).any { it.key !in done }
    }

    fun markAsked(c: Context) {
        val model = ModelCatalog.current(c) ?: return
        prefs(c).edit().putString(KEY_ASKED, (asked(c) + model.id).joinToString(",")).apply()
    }

    private fun asked(c: Context) = prefs(c).getString(KEY_ASKED, null)?.split(',').orEmpty().toSet()

    /** One automatic step's result: its key, its name in the report, its label on the screen, and its time. */
    class AutoEntry(val key: String, val english: String, val label: String, val result: String, val why: String, val ms: Long)

    /** The test in progress for the current model; null before Start, or when the model changed. */
    class State(val model: String, val checks: Map<String, Boolean>, val marks: MutableMap<String, String>,
                val notes: MutableMap<String, String>,
                val auto: MutableList<AutoEntry> = mutableListOf(),
                var restore: ModelTestAuto.Result? = null, var restored: List<String> = emptyList()) {

        fun autoResults(): Map<String, ModelTestAuto.Result> = auto.associate { it.key to ModelTestAuto.Result(it.result, it.why) }

        /** The `auto` object of the JSON line, or null before the automatic test ends. */
        fun autoJson(): JSONObject? = restore?.let { ModelTestAuto.json(autoResults(), it, restored) }

        /** Each feature without a mark of the person gets the automatic result's mark, or [SKIP] when no step tested it. */
        fun markFromAuto(features: List<Feature>) {
            val results = autoResults()
            for (f in features) {
                if (marks[f.key] != null) continue
                val (mark, why) = ModelTestAuto.mark(f.key, results) ?: (SKIP to "")
                marks[f.key] = mark
                if (mark == BROKEN) notes[f.key] = why
            }
        }
    }

    fun load(c: Context): State? {
        val model = ModelCatalog.reportModel(c)?.first ?: return null
        val j = runCatching { JSONObject(prefs(c).getString(KEY_STATE, null) ?: return null) }.getOrNull() ?: return null
        if (j.optString("model") != model) return null
        fun map(name: String) = j.optJSONObject(name)?.let { o -> o.keys().asSequence().associateWith { o.get(it) } }.orEmpty()
        val auto = j.optJSONArray("auto")?.let { a ->
            (0 until a.length()).map { a.getJSONObject(it) }.map { e ->
                AutoEntry(e.optString("key"), e.optString("english"), e.optString("label"), e.optString("result"),
                    e.optString("why"), e.optLong("ms"))
            }
        }.orEmpty()
        val restore = j.optJSONObject("restore")?.let { ModelTestAuto.Result(it.optString("result"), it.optString("why")) }
        val restored = j.optJSONArray("restored")?.let { a -> (0 until a.length()).map { a.getString(it) } }.orEmpty()
        return State(model, map("checks").mapValues { it.value == true },
            map("marks").mapValues { it.value.toString() }.toMutableMap(),
            map("notes").mapValues { it.value.toString() }.toMutableMap(),
            auto.toMutableList(), restore, restored)
    }

    fun save(c: Context, s: State) {
        val j = JSONObject().put("model", s.model).put("checks", JSONObject(s.checks))
            .put("marks", JSONObject(s.marks.toMap())).put("notes", JSONObject(s.notes.toMap()))
            .put("auto", JSONArray(s.auto.map { e ->
                JSONObject().put("key", e.key).put("english", e.english).put("label", e.label)
                    .put("result", e.result).put("why", e.why).put("ms", e.ms)
            }))
            .put("restored", JSONArray(s.restored))
        s.restore?.let { j.put("restore", JSONObject().put("result", it.result).put("why", it.why)) }
        prefs(c).edit().putString(KEY_STATE, j.toString()).apply()
    }

    fun clear(c: Context) = prefs(c).edit().remove(KEY_STATE).apply()

    /** Every feature shown has a mark, and every "does not work" has a note. */
    fun complete(s: State, features: List<Feature>) = features.all { f ->
        val mark = s.marks[f.key] ?: return@all false
        mark != BROKEN || !s.notes[f.key].isNullOrBlank()
    }

    /** The report's description, in English for the developer: the check, the diagnosis, then one line per feature. */
    fun description(s: State, features: List<Feature>, platform: String, diff: Diff): String {
        val check = CHECKS.joinToString(", ") { (key, _, name) ->
            "$name ${if (s.checks[key] == true) "answered" else "no answer"}"
        }
        val lines = features.map { f ->
            when (s.marks[f.key]) {
                WORKS -> "${f.english}: works"
                SETTING -> "${f.english}: setting works, no person checked the effect"
                BROKEN -> "${f.english}: does not work: ${s.notes[f.key].orEmpty().trim()}"
                else -> "${f.english}: skipped"
            }
        }
        val diagnosis = listOfNotNull(diff.takeIf { !it.empty }?.let { "Diagnosis: " + it.text() })
        val auto = listOfNotNull(s.restore?.let { r ->
            ModelTestAuto.line(s.auto.map { ModelTestAuto.Spec(it.key, ModelTestAuto.Kind.WRITE, it.english) }, s.autoResults(), r)
        })
        return (listOf("Model test ($platform)", "Automatic check: $check") + auto + diagnosis + lines).joinToString("\n")
    }

    private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
}
