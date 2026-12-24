package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.bluetooth.BudsDevice
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.bluetooth.PacketLogger
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.RowRules
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.ui.ModelTestAuto.Kind
import com.spizganed.quickbuds.ui.ModelTestAuto.Spec

/**
 * Settings › Test my earbuds, and the launch prompt's action ([ModelTest]). Start clears the packet log and reconnects,
 * so the log starts with a clean handshake. The automatic check notes which reads the buds answered. The automatic
 * test ([ModelTestAuto]) then saves the settings, sets and reads back each feature it can, asks the person only to
 * move the buds, and sets every saved setting back. The person marks the rest. Send posts one "Test" report, always
 * with the log. The marks survive leaving the screen.
 */
class ModelTestActivity : Activity(), BudsConnectionManager.Listener {

    private var manager: BudsConnectionManager? = null
    private var bound = false
    private val main = Handler(Looper.getMainLooper())
    private lateinit var p: Palette
    private lateinit var status: TextView
    private lateinit var start: TextView
    private lateinit var results: LinearLayout
    private lateinit var checkCard: LinearLayout
    private lateinit var autoSection: View
    private lateinit var autoCard: LinearLayout
    private lateinit var restoreNote: TextView
    private lateinit var featureCard: LinearLayout
    private lateinit var diffSection: View
    private lateinit var diffCard: LinearLayout
    private lateinit var sendNote: TextView
    private lateinit var send: TextView
    private lateinit var runBox: LinearLayout
    private lateinit var runTitle: TextView
    private lateinit var runTime: TextView
    private lateinit var runPrompt: TextView
    private lateinit var runSkip: TextView
    private lateinit var runStop: TextView
    private lateinit var runCard: LinearLayout
    private var features = emptyList<ModelTest.Feature>()
    private var state: ModelTest.State? = null
    private var sending = false

    /** Set while Start runs: the reads the buds answered since the reconnect. */
    private var running = false
    private var answered = mutableSetOf<String>()

    /** What the buds reported since the reconnect, for the values no field of the manager holds. */
    private var firmware: String? = null
    private var wear = intArrayOf(-1, -1, -1)
    private val busyStarted = mutableMapOf<Int, Long>()
    private val busyEnded = mutableMapOf<Int, Long>()
    /** The keys the sync engine still writes. */
    private val busyKeys = mutableSetOf<Int>()
    /** The time of the last core refusal notice of each setting. */
    private val refusedAt = mutableMapOf<Int, Long>()

    /** The time of the last write the buds answered with a non-zero status. */
    private var nakAt = 0L

    /** The automatic test in progress, or null. */
    private var run: Run? = null

    /** The service's restore ([ModelTestRestore]) started or ended. */
    private val restoreChanged: () -> Unit = { paintRestore() }

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, service: IBinder?) {
            manager = (service as BudsService.LocalBinder).getService().manager
            manager?.addListener(this@ModelTestActivity)
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            manager = null
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        p = ThemeRes.palette(this)
        val dp = { v: Float -> ThemeRes.dp(this, v) }
        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.test_title))
        root.addView(note(R.string.test_intro))

        start = button(R.string.test_start, false) { begin() }
        root.addView(LinearLayout(this).apply { setPadding(0, dp(12f), 0, 0); addView(start) })
        status = note(0).apply { visibility = View.GONE }
        root.addView(status)

        // The live step: its name and number, its time and the total, the physical instruction, Skip and Stop.
        runBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; visibility = View.GONE }
        runBox.addView(SettingRowFactory.sectionLabel(this, R.string.test_auto_section))
        runCard = SettingRowFactory.card(this).apply { setPadding(dp(16f), dp(14f), dp(16f), dp(14f)) }
        runTitle = TextView(this).apply {
            setTextColor(p.text); textSize = 16f; typeface = ThemeRes.medium(context)
        }
        runTime = TextView(this).apply { setTextColor(p.textSecondary); textSize = 13f; setPadding(0, dp(2f), 0, 0) }
        runPrompt = TextView(this).apply {
            setTextColor(p.text); textSize = 15f; setPadding(0, dp(10f), 0, 0); visibility = View.GONE
        }
        runSkip = button(R.string.test_skip, false) { run?.skip() }
        runStop = button(R.string.test_stop, false) { stopRun() }
        runCard.addView(runTitle)
        runCard.addView(runTime)
        runCard.addView(runPrompt)
        runCard.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(12f), 0, 0)
            addView(runSkip)
            addView(runStop.apply { (layoutParams as LinearLayout.LayoutParams).marginStart = dp(12f) })
        })
        runBox.addView(runCard)
        root.addView(runBox)

        results = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        results.addView(SettingRowFactory.sectionLabel(this, R.string.test_section_check))
        checkCard = SettingRowFactory.card(this)
        results.addView(checkCard)
        autoSection = SettingRowFactory.sectionLabel(this, R.string.test_auto_section)
        results.addView(autoSection)
        autoCard = SettingRowFactory.card(this)
        results.addView(autoCard)
        restoreNote = note(0)
        results.addView(restoreNote)
        diffSection = SettingRowFactory.sectionLabel(this, R.string.test_section_diff)
        results.addView(diffSection)
        diffCard = SettingRowFactory.card(this)
        results.addView(diffCard)
        results.addView(SettingRowFactory.sectionLabel(this, R.string.test_section_features))
        featureCard = SettingRowFactory.card(this)
        results.addView(featureCard)
        send = button(R.string.problem_send, true) { submit() }
        results.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(20f), 0, 0)
            addView(button(R.string.problem_preview, false) { preview() })
            addView(send.apply { (layoutParams as LinearLayout.LayoutParams).marginStart = dp(12f) })
        })
        sendNote = note(R.string.test_mark_all)
        results.addView(sendNote)
        results.addView(View(this), LinearLayout.LayoutParams(1, dp(24f)))
        root.addView(results)

        setContentView(SettingRowFactory.page(root))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT) { goBack() }
        }
        bound = bindService(Intent(this, BudsService::class.java), connection, Context.BIND_AUTO_CREATE)
        ModelTestRestore.listeners += restoreChanged
    }

    private fun button(label: Int, primary: Boolean, onClick: () -> Unit) = TextView(this).apply {
        setText(label)
        textSize = 16f
        typeface = ThemeRes.medium(context)
        gravity = Gravity.CENTER
        setTextColor(if (primary) ThemeRes.onFill(context) else p.text)
        background = ThemeRes.ripple(this@ModelTestActivity,
            if (primary) ThemeRes.pill(this@ModelTestActivity, p.accent, 26f) else ThemeRes.quietPill(this@ModelTestActivity, 26f))
        // At least 52dp; a label that wraps makes both buttons of the row taller.
        minHeight = ThemeRes.dp(context, 52f)
        setPadding(ThemeRes.dp(context, 12f), ThemeRes.dp(context, 6f), ThemeRes.dp(context, 12f), ThemeRes.dp(context, 6f))
        layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1f)
        setOnClickListener { onClick() }
    }

    /** Back during the automatic test stops it; the service sets the settings back. */
    private fun goBack() {
        stopRun()
        finish()
    }

    @Suppress("DEPRECATION", "GestureBackNavigation") // Android 12 and older call this; 13 and newer use the callback in onCreate.
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() = goBack()

    override fun onResume() {
        super.onResume()
        // The features shown can change while the person tries them (a model picked by hand, a new read).
        val key = ModelTest.pendingStep(this)
        if (key != null) finishStep(key) else paintRestore()
    }

    /**
     * Logs the step's end and marks `works` when the log shows the effect. The evidence is in the log because the home
     * screen is `singleTask`: opening it destroys this activity, so no callback here runs while the person tries the
     * feature. The person's own mark always wins.
     */
    private fun finishStep(key: String) {
        ModelTest.clearStep(this)
        val observed = ModelTest.stepObserved(PacketLogger.getFileContent(), key)
        PacketLogger.log(ModelTest.stepLine(key, end = true, observed = observed))
        val s = state ?: ModelTest.load(this)
        val mark = ModelTest.autoMark(key, observed)
        if (s != null && mark != null && s.marks[key] == null) {
            s.marks[key] = mark
            ModelTest.save(this, s)
        }
        render()
    }

    /** Opens the screen where [f] is tried; the return ends the step ([finishStep]). */
    private fun openStep(f: ModelTest.Feature) {
        val st = ModelTest.step(f.key) ?: return
        PacketLogger.log(ModelTest.stepLine(f.key, end = false, observed = false))
        ModelTest.saveStep(this, f.key)
        startActivity(Intent(this, ModelTest.screen(this, f.key) ?: st.screen))
    }

    override fun onDestroy() {
        // The screen closes during the test: the test ends, and the service sets the settings back.
        if (running) {
            running = false
            ModelTestRestore.testActive = false
            manager?.let { ModelTestRestore.start(this, it) }
        }
        stopRun()
        ModelTestRestore.listeners -= restoreChanged
        main.removeCallbacksAndMessages(null)
        manager?.removeListener(this)
        if (bound) unbindService(connection)
        super.onDestroy()
    }

    private fun note(text: Int) = TextView(this).apply {
        if (text != 0) setText(text)
        setTextColor(p.textSecondary)
        textSize = 13f
        setPadding(ThemeRes.dp(context, 4f), ThemeRes.dp(context, 8f), 0, 0)
    }

    /** Clears the log, drops the link and connects again; [finishCheck] runs once the buds have answered. */
    private fun begin() {
        val m = manager ?: return
        if (run != null || running || ModelTestRestore.running) return
        val device = BudsDevice.find(this) ?: return showStatus(R.string.no_buds_paired)
        running = true
        // The test owns the buds until it ends: no restore starts on its reconnect.
        ModelTestRestore.testActive = true
        answered.clear()
        firmware = null; wear = intArrayOf(-1, -1, -1)
        setStartEnabled(false)
        results.visibility = View.GONE
        showStatus(R.string.test_reconnecting)
        PacketLogger.clear()
        PacketLogger.log("MODEL TEST: start, ${ModelCatalog.reportModel(this)?.second ?: "unknown model"}")
        m.disconnect()
        main.postDelayed({ m.connect(device) }, RECONNECT_GAP_MS)
        main.postDelayed({ if (running && "connected" !in answered) fail() }, CONNECT_TIMEOUT_MS)
    }

    private fun setStartEnabled(on: Boolean) {
        start.isEnabled = on
        start.alpha = if (on) 1f else 0.4f
    }

    override fun onConnected(connected: Boolean) {
        if (!connected) {
            if (run != null) linkLost()
            return
        }
        if (!running || "connected" in answered) return
        answered += "connected"
        // The reads the Earbud settings and Dual connection screens do: alert volume, tap level, device list.
        main.postDelayed({ manager?.refreshAlertVolume(); manager?.refreshDevices() }, EXTRA_READS_MS)
        main.postDelayed({ finishCheck() }, HANDSHAKE_MS)
    }

    override fun onBattery(left: Int?, case: Int?, right: Int?, chargingLeft: Boolean, chargingCase: Boolean, chargingRight: Boolean) {
        if (running && (left != null || right != null || case != null)) answered += "battery"
    }

    override fun onCapabilities() {
        if (running) answered += "features"
    }

    override fun onFeatureStates(states: Map<Int, Int>) {
        if (running && states.isNotEmpty()) answered += "states"
    }

    /** Soundcore buds answer the state packet: it is their feature list. */
    override fun onSoundcore(state: org.json.JSONObject) {
        if (running) answered += "features"
    }

    override fun onFirmware(version: String) { firmware = version }
    override fun onWearState(left: Int, right: Int, caseSt: Int) { wear = intArrayOf(left, right, caseSt) }
    override fun onSettingBusy(key: Int, on: Boolean) {
        (if (on) busyStarted else busyEnded)[key] = SystemClock.elapsedRealtime()
        if (on) busyKeys += key else busyKeys -= key
    }

    override fun onNotice(key: Int, kind: String) {
        if (kind.startsWith("refused")) refusedAt[key] = SystemClock.elapsedRealtime()
    }

    override fun onWriteNak() { nakAt = SystemClock.elapsedRealtime() }

    /**
     * The buds refused the write sent at [since]: the core's refusal notice came, or the write ended with no change
     * (its busy mark came and went).
     */
    private fun refusedSince(key: Int?, since: Long, now: Long): Boolean {
        if (nakAt >= since) return true
        if (key == null) return false
        val notice = refusedAt[key]
        return (notice != null && notice >= since) || busyRefused(key, since, now)
    }

    private fun busyRefused(key: Int, since: Long, now: Long): Boolean {
        val on = busyStarted[key] ?: return false
        val off = busyEnded[key] ?: return false
        return on >= since && off >= on && now - off > REFUSE_GRACE_MS
    }

    private fun fail() {
        running = false
        ModelTestRestore.testActive = false
        setStartEnabled(true)
        showStatus(R.string.test_failed)
    }

    private fun finishCheck() {
        if (!running) return
        running = false
        val model = ModelCatalog.reportModel(this) ?: return fail()
        val checks = ModelTest.CHECKS.associate { it.first to (it.first in answered) }
        PacketLogger.log("MODEL TEST: check ${checks.entries.joinToString { "${it.key}=${it.value}" }}")
        ModelTest.save(this, ModelTest.State(model.first, checks, mutableMapOf(), mutableMapOf()))
        status.visibility = View.GONE
        startRun()
    }

    private fun showStatus(text: Int) {
        status.setText(text)
        status.visibility = View.VISIBLE
    }

    // ---- The automatic test ----

    /** One step on these buds: how to read the value, set it, and the values the model offers. */
    private class Probe(
        val spec: Spec, val label: String,
        val read: () -> Any? = { null }, val write: (Any) -> Unit = {},
        val options: List<Any> = emptyList(), val busyKey: Int? = null
    )

    /**
     * The steps these buds support. A write step needs a row the screens show, a value the buds reported, and the
     * model's own option list. Soundcore buds get the read and physical steps only: their settings write through
     * other screens with their own value formats.
     */
    private fun probes(m: BudsConnectionManager): List<Probe> {
        val c = this
        val rows = MainActivity.rowsOf(c)
        val out = mutableListOf<Probe>()
        val wearShown = ModelTest.FEATURES.first { it.key == "wear" }.shown(c)
        if (wearShown) {
            out += Probe(Spec("wear_in", Kind.PHYSICAL, "Both buds in the ears"), getString(R.string.test_put_both))
            out += Probe(Spec("wear_out", Kind.PHYSICAL, "One bud out"), getString(R.string.test_take_one))
            out += Probe(Spec("case", Kind.PHYSICAL, "A bud in the case"), getString(R.string.test_put_case))
        }
        out += Probe(Spec("battery", Kind.READ, "Battery"), getString(R.string.problem_cat_battery),
            read = { if ("battery" in answered) true else null })
        if (Soundcore.active(c)) return out
        if (RowRules.FIRMWARE in rows) out += Probe(Spec("firmware", Kind.READ, "Firmware"), getString(R.string.row_firmware_title),
            read = { firmware ?: Capabilities.firmware(c) })

        // The read and the write of each setting are the restore's ([ModelTestRestore.io]): one definition.
        fun write(key: String, english: String, label: String, options: List<Any>, busy: Int? = null) {
            val io = ModelTestRestore.io(c, m, key) ?: return
            out += Probe(Spec(key, Kind.WRITE, english), label, io.read, { io.write(it) }, options, busy)
        }
        val states = { m.featureStates }
        fun switch(id: Int, key: String, english: String, label: String) = write(key, english, label, listOf(0, 1), id)

        if (RowRules.ANC in rows) {
            val modes = AncModes.of(c).slots().keys.toList<Any>()
            if (modes.size > 1) write("anc", "Noise control", getString(R.string.anc_section), modes, ANC_KEY)
        }
        if (RowRules.EQ in rows) {
            val slots = ModelTestAuto.eqSlots(ModelCatalog.current(c)?.json, Capabilities.firmware(c))
            if (slots.size > 1) write("eq", "Equalizer", getString(R.string.row_eq_title), slots)
        }
        if (RowRules.BASS_WAVE in rows && states()[Feature.BASSWAVE] == 1)
            write("bass", "Bass boost level", getString(R.string.eq_basswave), (-5..5).toList())
        if (RowRules.GAME in rows) switch(Capabilities.gameModeId(c), "game", "Low latency", getString(R.string.row_game_title))
        if (RowRules.WIND in rows) switch(Feature.WIND_NOISE, "wind", "Wind noise reduction", getString(R.string.row_wind_noise_title))
        // 3D audio and high-quality audio exclude each other on most models: with Hi-Res on, 3D audio on would
        // turn it off, and the restore would not turn it on again. The phone's own 3D audio is no buds write.
        val hiresFree = MainActivity.spatialSwitchOnly(c) || states()[Feature.HIRES_CODEC] != 1
        if (RowRules.SPATIAL in rows && hiresFree && !MainActivity.phoneSpatial(c)) {
            if (MainActivity.spatialByType(c)) {
                val types = if (MainActivity.spatialHeadTracking(c)) listOf<Any>(0, 1, 2) else listOf<Any>(0, 1)
                write("spatial", "3D audio", getString(R.string.row_spatial_title), types)
            } else switch(Feature.SPATIAL_SOUND, "spatial", "3D audio", getString(R.string.row_spatial_title))
        }
        // Dual connection off drops another connected device, and the restore does not bring it back.
        if (RowRules.DUAL in rows && m.devices.none { it.connected && !it.thisPhone })
            switch(Feature.DUAL_DEVICE, "dual", "Dual connection", getString(R.string.row_dual_title))
        if (RowRules.ALERT_VOLUME in rows)
            write("alert", "Alert sound volume", getString(R.string.row_alert_title), (1..10).toList())
        if (RowRules.TAP_LEVEL in rows)
            write("tap", "Tap sensitivity", getString(R.string.tap_level_title), (1..5).toList())
        if (RowRules.GAME_SOUND_TYPE in rows) {
            // The types the Earbud settings screen offers: Off and the named ones the buds list.
            val types = (listOf(0) + m.gameSoundTypes).distinct().filter { it in GAME_SOUND_NAMED }
            write("gameSoundType", "Game sound type", getString(R.string.game_sound_type_title), types)
        }
        if (RowRules.HEAD_GESTURE_TYPE in rows)
            write("headMotionType", "Head gesture type", getString(R.string.head_motion_type_title), listOf(0, 1))
        for ((id, row, english) in ModelTestAuto.SWITCHES) {
            if (id == Feature.WIND_NOISE || row !in rows || states()[id] == null) continue
            switch(id, ModelTestAuto.switchKey(id), english, SWITCH_LABELS[id]?.let { getString(it) } ?: english)
        }
        return out
    }

    /** One run of the automatic test: the steps, the saved values, the results, and the step in progress. */
    private inner class Run(val m: BudsConnectionManager, val steps: List<Probe>, val snapshot: Map<String, Any>) {
        val startedAt = SystemClock.elapsedRealtime()
        var index = -1
        var stepAt = 0L
        val results = mutableListOf<ModelTest.AutoEntry>()

        /** The write in progress: the value it waits for, the value before it, its deadline, and the restore flag. */
        var target: Any? = null
        var before: Any? = null
        var deadline = 0L
        var writeAt = 0L
        var change: ModelTestAuto.Outcome? = null

        val current: Probe? get() = steps.getOrNull(index)

        fun next() {
            index++
            val probe = current ?: return finishRun()
            stepAt = SystemClock.elapsedRealtime()
            target = null; change = null
            paintRun()
            when (probe.spec.kind) {
                Kind.READ -> end(ModelTestAuto.read(probe.read()))
                Kind.PHYSICAL -> tick()
                Kind.WRITE -> {
                    val original = snapshot[probe.spec.key]
                        ?: return end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, "no value read"))
                    val value = ModelTestAuto.pick(probe.options, original)
                        ?: return end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, "one option only"))
                    send(probe, value, original)
                }
            }
        }

        fun send(probe: Probe, value: Any, from: Any?) {
            target = value
            before = from
            writeAt = SystemClock.elapsedRealtime()
            deadline = writeAt + ModelTestAuto.CONFIRM_MS
            PacketLogger.log("MODEL TEST: auto ${probe.spec.key} set $value (was $from)")
            probe.write(value)
            tick()
        }

        /** Checks the step in progress, then again after [TICK_MS]. */
        fun tick() {
            if (run !== this) return
            val probe = current ?: return
            paintTime()
            when (probe.spec.kind) {
                Kind.PHYSICAL -> if (physicalDone(probe.spec.key)) return end(ModelTestAuto.Result(ModelTestAuto.WORKS))
                Kind.WRITE -> {
                    val want = target ?: return
                    val now = SystemClock.elapsedRealtime()
                    val value = probe.read()
                    // The buds refused it, or the write ended with no change: the busy mark went off and no value came.
                    val refused = refusedSince(probe.busyKey, writeAt, now)
                    // The value can show before the sync engine ends the write (a read-confirmed key), and the engine
                    // drops a write to a busy key: the next write waits for the end.
                    if ((value == want && probe.busyKey.let { it == null || it !in busyKeys }) || refused || now >= deadline) {
                        val outcome = ModelTestAuto.outcome(want, before, value, refused && value != want)
                        val first = change
                        if (first == null) {
                            change = outcome
                            // The first value goes back even after a failed change: a wrong value can have stuck.
                            val original = snapshot.getValue(probe.spec.key)
                            if (!outcome.ok && value == original) return end(ModelTestAuto.result(outcome, ModelTestAuto.Outcome(true)))
                            return send(probe, original, value)
                        }
                        return end(ModelTestAuto.result(first, outcome))
                    }
                }
                Kind.READ -> return
            }
            main.postDelayed({ tick() }, TICK_MS)
        }

        fun skip() {
            val probe = current ?: return
            if (probe.spec.kind != Kind.PHYSICAL) return
            end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, "skipped by the person"))
        }

        fun end(r: ModelTestAuto.Result) {
            val probe = current ?: return
            val ms = SystemClock.elapsedRealtime() - stepAt
            results += ModelTest.AutoEntry(probe.spec.key, probe.spec.english, probe.label, r.result, r.why, ms)
            PacketLogger.log("MODEL TEST: auto ${probe.spec.key} ${r.result}${if (r.why.isEmpty()) "" else " (${r.why})"}")
            paintResults(results)
            // The buds need a moment between two writes.
            main.postDelayed({ if (run === this) next() }, STEP_GAP_MS)
        }

        /** The steps not run get `skipped` with [why]. */
        fun skipRest(why: String) {
            for (i in (index.coerceAtLeast(0))..steps.lastIndex) {
                val s = steps[i]
                if (results.none { it.key == s.spec.key })
                    results += ModelTest.AutoEntry(s.spec.key, s.spec.english, s.label, ModelTestAuto.SKIPPED, why, 0)
            }
        }
    }

    /** A physical step is done when the wear report shows it. */
    private fun physicalDone(key: String): Boolean {
        val (l, r) = wear[0] to wear[1]
        return when (key) {
            "wear_in" -> ModelTestAuto.inEar(l) && ModelTestAuto.inEar(r)
            "wear_out" -> (ModelTestAuto.inEar(l) && r >= 0 && !ModelTestAuto.inEar(r)) ||
                (ModelTestAuto.inEar(r) && l >= 0 && !ModelTestAuto.inEar(l))
            "case" -> ModelTestAuto.inCase(l) || ModelTestAuto.inCase(r)
            else -> false
        }
    }

    private fun startRun() {
        val m = manager ?: return fail()
        val all = probes(m)
        val read = all.filter { it.spec.kind == Kind.WRITE }.mapNotNull { pr -> pr.read()?.let { pr.spec.key to it } }.toMap()
        // A test cut off before its restore left the person's own values: they win over the values read now.
        val snapshot = read + ModelTest.pendingRestore(this).orEmpty().filterKeys { it in read }
        PacketLogger.log("MODEL TEST: snapshot ${snapshot.entries.joinToString { "${it.key}=${it.value}" }}")
        ModelTest.saveRestore(this, snapshot)
        val order = ModelTestAuto.plan(all.map { it.spec }).map { s -> all.first { it.spec.key == s.key } }
        // Assign the run before its first step: the step paints from `run`.
        val r = Run(m, order, snapshot)
        run = r
        r.also {
            runBox.visibility = View.VISIBLE
            results.visibility = View.VISIBLE
            autoSection.visibility = View.VISIBLE
            autoCard.visibility = View.VISIBLE
            autoCard.removeAllViews()
            restoreNote.visibility = View.GONE
            setStartEnabled(false)
            it.next()
        }
    }

    /** The link dropped in the middle of the test: the rest is skipped, and the service restores on the next link. */
    private fun linkLost() {
        val r = run ?: return
        r.skipRest("link lost")
        run = null
        ModelTestRestore.testActive = false
        saveResults(r.results, ModelTestAuto.Result(ModelTestAuto.BROKEN, "link lost, waits for the link"))
        runBox.visibility = View.GONE
        showStatus(R.string.test_link_lost)
        setStartEnabled(true)
        render()
    }

    /** Stop: the rest is skipped, then the service sets the saved settings back. */
    private fun stopRun() {
        val r = run ?: return
        r.skipRest("stopped")
        endRun(r)
    }

    private fun finishRun() {
        endRun(run ?: return)
    }

    /** The test ends: its results are saved, and the service's restore ([ModelTestRestore]) takes the buds. */
    private fun endRun(r: Run) {
        run = null
        ModelTestRestore.testActive = false
        saveResults(r.results, null)
        ModelTestRestore.start(this, r.m)
        paintRestore()
    }

    /** The service's restore: the live box says so while it runs; the results show when it ends. */
    private fun paintRestore() {
        if (run != null || running) return
        render()
        if (ModelTestRestore.running) {
            runBox.visibility = View.VISIBLE
            runTitle.setText(R.string.test_restoring)
            runTime.text = ""
            runPrompt.visibility = View.GONE
            runSkip.visibility = View.GONE
            runStop.visibility = View.GONE
            setStartEnabled(false)
        } else {
            runBox.visibility = View.GONE
            runSkip.visibility = View.VISIBLE
            runStop.visibility = View.VISIBLE
            setStartEnabled(true)
        }
    }

    /**
     * The automatic results into the test's state; each feature without a mark of the person gets the result's.
     * [restore] null: the restore has not ended yet.
     */
    private fun saveResults(entries: List<ModelTest.AutoEntry>, restore: ModelTestAuto.Result?) {
        val s = state ?: ModelTest.load(this) ?: return
        s.auto.clear()
        s.auto += entries
        s.restore = restore
        s.restored = emptyList()
        s.markFromAuto(ModelTest.shown(this))
        ModelTest.save(this, s)
        state = s
    }

    /** The live step: "Step 2 of 7: Noise control", the instruction of a physical step, and Skip only there. */
    private fun paintRun() {
        val r = run ?: return
        val probe = r.current ?: return
        val physical = probe.spec.kind == Kind.PHYSICAL
        val name = when {
            !physical -> probe.label
            probe.spec.key == "case" -> getString(R.string.status_case)
            else -> getString(R.string.row_wear_title)
        }
        runTitle.text = getString(R.string.test_step_of, r.index + 1, r.steps.size, name)
        runPrompt.text = probe.label
        runPrompt.visibility = if (physical) View.VISIBLE else View.GONE
        runSkip.visibility = if (physical) View.VISIBLE else View.GONE
        paintTime()
    }

    private fun paintTime() {
        val r = run ?: return
        val now = SystemClock.elapsedRealtime()
        runTime.text = getString(R.string.test_times, ModelTestAuto.clock(now - r.stepAt), ModelTestAuto.clock(now - r.startedAt))
    }

    /** One row per finished step: its name, then the result, the reason and the time. */
    private fun paintResults(entries: List<ModelTest.AutoEntry>) {
        autoCard.removeAllViews()
        for (e in entries) {
            val ok = when (e.result) { ModelTestAuto.WORKS -> true; ModelTestAuto.BROKEN -> false; else -> null }
            val row = SettingRowFactory.build(this, 0, 0, 0, statusIcon(ok), minHeightDp = 52f)
            row.findViewWithTag<TextView>(SettingRowFactory.TITLE_TAG)?.text = when (e.key) {
                "wear_in", "wear_out" -> getString(R.string.row_wear_title) + " · " + e.label
                "case" -> getString(R.string.status_case) + " · " + e.label
                else -> e.label
            }
            SettingRowFactory.subtitle(this, row).text = resultText(e.result, e.why) + if (e.ms >= 1000) " · " + ModelTestAuto.clock(e.ms) else ""
            SettingRowFactory.addRow(autoCard, row)
        }
    }

    /** A row's status mark: a check, a warning sign, or nothing ([ok] null: skipped or not marked). */
    private fun statusIcon(ok: Boolean?): ImageView? = ok?.let {
        ImageView(this).apply {
            layoutParams = LinearLayout.LayoutParams(ThemeRes.dp(context, 20f), ThemeRes.dp(context, 20f))
            setImageDrawable(ThemeRes.tint(context, if (it) R.drawable.ic_check else R.drawable.ic_warning, if (it) p.accent else p.text))
        }
    }

    /** A result in the person's language; a broken one says why. */
    private fun resultText(result: String, why: String): String = when (result) {
        ModelTestAuto.WORKS -> getString(R.string.test_works)
        ModelTestAuto.BROKEN -> getString(R.string.test_broken) + ": " + whyText(why)
        else -> getString(R.string.test_skipped)
    }

    /** The reason of an automatic result in the person's language. A note the person wrote stays as it is. */
    private fun whyText(why: String): String = when {
        why.startsWith("restore:") -> getString(R.string.test_why_not_restored)
        why == "change: refused" -> getString(R.string.test_why_refused)
        why.startsWith("change: read back") -> getString(R.string.test_why_wrong)
        why.startsWith("change: no confirmed reply") || why == "no value" -> getString(R.string.test_why_no_reply)
        why.startsWith("link lost") -> getString(R.string.test_link_lost)
        else -> why
    }

    // ---- The results and the marks ----

    /** The check, the automatic results and one row per feature, from the saved state; hidden before Start. */
    private fun render() {
        state = ModelTest.load(this)
        val s = state
        start.setText(if (s == null) R.string.test_start else R.string.test_restart)
        results.visibility = if (s == null) View.GONE else View.VISIBLE
        if (s == null) return
        features = ModelTest.shown(this)

        checkCard.removeAllViews()
        for ((key, label, _) in ModelTest.CHECKS) {
            val row = SettingRowFactory.build(this, 0, label, 0, statusIcon(s.checks[key] == true))
            SettingRowFactory.subtitle(this, row).setText(if (s.checks[key] == true) R.string.test_answered else R.string.test_no_answer)
            SettingRowFactory.addRow(checkCard, row)
        }

        autoSection.visibility = if (s.auto.isEmpty()) View.GONE else View.VISIBLE
        autoCard.visibility = autoSection.visibility
        paintResults(s.auto)
        val restore = s.restore
        restoreNote.visibility = if (restore == null) View.GONE else View.VISIBLE
        if (restore != null) {
            val names = s.restored.map { k -> s.auto.firstOrNull { it.key == k }?.label ?: k }
            restoreNote.text = when {
                restore.result != ModelTestAuto.WORKS -> getString(R.string.test_restore_failed, whyText(restore.why))
                names.isEmpty() -> getString(R.string.test_restore_none)
                else -> getString(R.string.test_restored, names.joinToString(", "))
            }
        }

        featureCard.removeAllViews()
        for (f in features) {
            val ok = when (s.marks[f.key]) { ModelTest.WORKS -> true; ModelTest.BROKEN -> false; else -> null }
            val row = SettingRowFactory.build(this, 0, f.label, 0, SettingRowFactory.buildChevron(this), statusIcon(ok)) { mark(f) }
            SettingRowFactory.subtitle(this, row).text = when (s.marks[f.key]) {
                ModelTest.WORKS -> getString(R.string.test_works)
                ModelTest.BROKEN -> getString(R.string.test_broken) + ": " + whyText(s.notes[f.key].orEmpty())
                ModelTest.SKIP -> getString(R.string.test_skipped)
                else -> getString(R.string.test_not_marked)
            }
            SettingRowFactory.addRow(featureCard, row)
        }
        renderDiff(s)
        paintSend()
    }

    /** The diagnosis: the three mismatches of [ModelTest.diff]; the section is hidden when there are none. */
    private fun renderDiff(s: ModelTest.State) {
        val d = ModelTest.diff(this, s)
        val lines = listOfNotNull(
            d.missing.takeIf { it.isNotEmpty() }?.let {
                getString(R.string.test_diff_missing, it.joinToString(" ") { id -> "0x%02X".format(id) })
            },
            d.extra.takeIf { it.isNotEmpty() }?.let {
                getString(R.string.test_diff_extra, it.joinToString(" ") { id -> "0x%02X".format(id) })
            },
            d.hidden.takeIf { it.isNotEmpty() }?.let { keys ->
                getString(R.string.test_diff_hidden,
                    ModelTest.FEATURES.filter { it.key in keys }.joinToString(", ") { getString(it.label) })
            },
        )
        diffSection.visibility = if (lines.isEmpty()) View.GONE else View.VISIBLE
        diffCard.visibility = diffSection.visibility
        diffCard.removeAllViews()
        for (line in lines) diffCard.addView(TextView(this).apply {
            setText(line)
            setTextColor(p.textSecondary)
            textSize = 13f
            setPadding(ThemeRes.dp(context, 16f), ThemeRes.dp(context, 8f), ThemeRes.dp(context, 16f), ThemeRes.dp(context, 8f))
        })
    }

    /** Works / Does not work / Skip; Does not work asks what happened. */
    private fun mark(f: ModelTest.Feature) {
        val s = state ?: return
        if (run != null || ModelTestRestore.running) return
        val current = s.marks[f.key]
        fun set(mark: String) {
            s.marks[f.key] = mark
            ModelTest.save(this, s)
            render()
        }
        val st = ModelTest.step(f.key)
        val sheet = BottomSheetDialog(this).title(getString(f.label))
        st?.let { sheet.message(getString(it.hint)) }
        sheet
            .items(listOf(
                BottomSheetDialog.Item(getString(R.string.test_try), false) { sheet.close(); openStep(f) },
                BottomSheetDialog.Item(getString(R.string.test_works), current == ModelTest.WORKS) { set(ModelTest.WORKS) },
                BottomSheetDialog.Item(getString(R.string.test_broken), current == ModelTest.BROKEN) { askNote(f) },
                BottomSheetDialog.Item(getString(R.string.test_skip), current == ModelTest.SKIP) { set(ModelTest.SKIP) },
            ))
            .cancel(getString(R.string.dialog_close)) { sheet.close() }
            .show()
    }

    private fun askNote(f: ModelTest.Feature) {
        val s = state ?: return
        val sheet = BottomSheetDialog(this)
        sheet.title(getString(f.label))
            .message(getString(R.string.test_broken_hint))
            .input(s.notes[f.key].orEmpty(), 300)
            .confirm(getString(R.string.test_broken)) {
                val text = sheet.inputValue()
                if (text.isEmpty()) return@confirm
                sheet.close()
                s.marks[f.key] = ModelTest.BROKEN
                s.notes[f.key] = text
                ModelTest.save(this, s)
                render()
            }
            .cancel(getString(R.string.dialog_cancel)) { sheet.close() }
        // The sheet opens from another sheet's row: let that one close first.
        main.post { sheet.show() }
    }

    /** Send needs the automatic test ended, every feature marked, and a log with frames from the buds. */
    private fun ready(): Boolean {
        val s = state ?: return false
        return !sending && run == null && !ModelTestRestore.running && ModelTest.complete(s, features) &&
            PacketLogger.getFileContent().lines().any { it.contains("  RX") }
    }

    private fun paintSend() {
        send.isEnabled = ready()
        send.alpha = if (send.isEnabled) 1f else 0.4f
        sendNote.visibility = if (send.isEnabled || sending) View.GONE else View.VISIBLE
    }

    private fun report(): ProblemReport.Report? {
        val s = state ?: return null
        val model = ModelCatalog.reportModel(this) ?: return null
        return ProblemReport.Report(model.second, listOf(ModelTest.CATEGORY),
            ModelTest.description(s, features, "Android", ModelTest.diff(this, s)), ProblemReport.log(this), false)
    }

    private fun preview() {
        val r = report() ?: return
        val sheet = BottomSheetDialog(this)
        sheet.title(getString(R.string.problem_preview)).message(ProblemReport.preview(r))
        if (ready()) sheet.confirm(getString(R.string.problem_send)) { sheet.close(); submit() }
        sheet.cancel(getString(R.string.dialog_close)) { sheet.close() }
        sheet.show()
    }

    private fun submit() {
        if (!ready()) return
        val s = state ?: return
        if (ModelCatalog.reportModel(this) == null) return
        // The machine-readable line goes in first, so the log this report sends carries it.
        PacketLogger.log(ModelTest.jsonLine(this, s, features, PacketLogger.getFileContent()))
        val r = report() ?: return
        sending = true
        send.setText(R.string.problem_sending)
        paintSend()
        Thread {
            val (ok, refused) = ProblemReport.send(this, r)
            main.post {
                sending = false
                send.setText(R.string.problem_send)
                paintSend()
                val text = if (ok) getString(R.string.problem_sent) else refused ?: getString(R.string.problem_failed)
                Toast.makeText(this, text, Toast.LENGTH_LONG).show()
                if (ok) {
                    // A feature marked broken needs a snoop log in a GitHub issue.
                    val broken = s.marks.values.any { it == ModelTest.BROKEN }
                    ModelTest.clear(this)
                    if (broken) CaptureAsk.show(this) { finish() } else finish()
                }
            }
        }.start()
    }

    companion object {
        /** The buds need a moment between the drop and the new connect. */
        private const val RECONNECT_GAP_MS = 1500L
        /** No connection by then: the test says so and Start works again. */
        private const val CONNECT_TIMEOUT_MS = 25_000L
        /** After the connect, the handshake's reads (battery, `0x8100`, `0x810D`) arrive within this time. */
        private const val HANDSHAKE_MS = 6000L
        /** The extra reads go out after the handshake's own. */
        private const val EXTRA_READS_MS = 1500L
        /** How often a step checks the buds' state. */
        private const val TICK_MS = 100L
        /** The pause between two steps. */
        private const val STEP_GAP_MS = 400L
        /** A busy mark that ended this long ago with no new value: the buds refused the write. */
        private const val REFUSE_GRACE_MS = 600L
        /** The key of the noise mode's refusals in [refusedAt]: no feature id is negative. */
        private const val ANC_KEY = -1

        /** The game sound types the Earbud settings screen names: Off, peace, shooter. */
        private val GAME_SOUND_NAMED = setOf(0, 1, 3)

        /** The screen titles of the switches in [ModelTestAuto.SWITCHES]. */
        private val SWITCH_LABELS = mapOf(
            0x04 to R.string.wear_firmware_title,
            0x09 to R.string.row_vocal_title,
            0x27 to R.string.row_game_sound_title,
            0x21 to R.string.row_game_eq_title,
            0x36 to R.string.row_virtual_bass_title,
            0x1C to R.string.row_smart_volume_title,
            0x30 to R.string.row_adaptive_volume_title,
            0x31 to R.string.row_adaptive_ear_title,
            0x3A to R.string.row_sleep_title,
            0x16 to R.string.row_lost_title,
            0x32 to R.string.row_speech_title,
            0x38 to R.string.row_hearing_optimize_title,
            0x35 to R.string.row_long_press_volume_title,
            0x3B to R.string.row_head_motion_title,
            0x37 to R.string.row_swift_pair_title,
            0x26 to R.string.row_find_phone_title,
        )
    }
}
