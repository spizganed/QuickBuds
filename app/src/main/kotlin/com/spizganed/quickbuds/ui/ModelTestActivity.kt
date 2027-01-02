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
import com.spizganed.quickbuds.protocol.GoldenSound
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.RowRules
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.ui.ModelTestAuto.Kind
import com.spizganed.quickbuds.ui.ModelTestAuto.Spec

/**
 * Settings › Test my earbuds, and the launch prompt's action ([ModelTest]). Start clears the packet log and reconnects,
 * so the log starts with a clean handshake. The automatic check notes which reads the buds answered. The automatic
 * test ([ModelTestAuto]) then saves the settings, sets and reads back each feature it can, and sets every saved
 * setting back. It asks the person nothing. A tap on a feature opens it, and the person can mark what they saw. Send posts one "Test" report, always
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
    private lateinit var sendNote: TextView
    private lateinit var send: TextView
    private lateinit var runBox: LinearLayout
    private lateinit var runTitle: TextView
    private lateinit var runTime: TextView
    private lateinit var runStop: TextView
    /** A step with the person: what to do, its button, and Skip. */
    private lateinit var runPrompt: TextView
    private lateinit var runButtons: LinearLayout
    private lateinit var runDo: TextView
    private lateinit var runSkip: TextView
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
        root.addView(note(R.string.test_warning).apply { setTextColor(p.text) })

        start = button(R.string.test_start, false) { begin() }
        root.addView(LinearLayout(this).apply { setPadding(0, dp(12f), 0, 0); addView(start) })
        status = note(0).apply { visibility = View.GONE }
        root.addView(status)

        // The live step: its name and number, its time and the total, and Stop.
        runBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; visibility = View.GONE }
        runBox.addView(SettingRowFactory.sectionLabel(this, R.string.test_auto_section))
        runCard = SettingRowFactory.card(this).apply { setPadding(dp(16f), dp(14f), dp(16f), dp(14f)) }
        runTitle = TextView(this).apply {
            setTextColor(p.text); textSize = 16f; typeface = ThemeRes.medium(context)
        }
        runTime = TextView(this).apply { setTextColor(p.textSecondary); textSize = 13f; setPadding(0, dp(2f), 0, 0) }
        runStop = button(R.string.test_stop, false) { stopRun() }
        runPrompt = TextView(this).apply { setTextColor(p.text); textSize = 16f; setPadding(0, dp(12f), 0, 0) }
        runDo = button(R.string.test_start, true) { run?.act() }
        runSkip = button(R.string.test_skip, false) { run?.skip() }
        runButtons = LinearLayout(this).apply {
            setPadding(0, dp(12f), 0, 0)
            addView(runDo)
            addView(runSkip.apply { (layoutParams as LinearLayout.LayoutParams).marginStart = dp(12f) })
        }
        runCard.addView(runTitle)
        runCard.addView(runTime)
        runCard.addView(runPrompt)
        runCard.addView(runButtons)
        runCard.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(12f), 0, 0)
            addView(runStop)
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

    /** Logs the step's end. The person marks the feature. */
    private fun finishStep(key: String) {
        ModelTest.clearStep(this)
        PacketLogger.log(ModelTest.stepLine(key, end = true))
        render()
    }

    /** Opens the screen where [f] is tried; the return ends the step ([finishStep]). */
    private fun openStep(f: ModelTest.Feature) {
        val st = ModelTest.step(f.key) ?: return
        PacketLogger.log(ModelTest.stepLine(f.key, end = false))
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

    /** Drops the link and connects again; [finishCheck] runs once the buds have answered. */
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
        PacketLogger.log("${ModelTest.START}, ${ModelCatalog.reportModel(this)?.second ?: "unknown model"}")
        m.disconnect()
        main.postDelayed({ m.connect(device) }, RECONNECT_GAP_MS)
        main.postDelayed({ if (running && "connected" !in answered) fail() }, CONNECT_TIMEOUT_MS)
    }

    private fun setStartEnabled(on: Boolean) {
        start.isEnabled = on
        start.alpha = if (on) 1f else 0.4f
        // Off while a test or its restore runs. Nobody touches the phone then, and a screen that goes off closes the link.
        start.keepScreenOn = !on
    }

    override fun onConnected(connected: Boolean) {
        if (!connected) {
            // High-quality audio restarts the buds: that step waits for the link to come back.
            if (run != null && run?.current?.restarts != true) linkLost()
            // The link dropped before the test began: with no link every step would fail.
            else if (running && "connected" in answered) fail()
            return
        }
        if (!running || "connected" in answered) return
        answered += "connected"
        // The reads the Earbud settings and Dual connection screens do: alert volume, tap level, device list.
        main.postDelayed({ manager?.refreshAlertVolume(); manager?.refreshDevices(); manager?.refreshCodec() }, EXTRA_READS_MS)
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
    override fun onWearState(left: Int, right: Int, caseSt: Int) {
        wear = intArrayOf(left, right, caseSt)
        // A bud goes into an ear while the find tone plays: the tone stops at once.
        if (inEar()) run?.stopTone()
    }

    private fun inEar() = ModelTestAuto.inEar(wear[0]) || ModelTestAuto.inEar(wear[1])

    /** The hearing test of the step in progress, and the profile the buds use. */
    private var hearing: GoldenTestSheet? = null
    private var profile = 0

    override fun onGoldenActive(uid: Int, name: String, values: IntArray) {
        profile = uid
        run?.let { if (it.made == 0 && uid == it.profileBefore) ModelTest.originalBack(this, ModelTestAuto.PROFILE) }
        // A profile only the buds have is saved: the hearing test replaces it there, and it goes back after.
        if (GoldenSound.records(this).none { it.uid == uid }) GoldenSound.put(this, GoldenSound.Record(uid, name, values, ByteArray(0), 0))
    }

    override fun onGoldenActiveScan(uid: Int, data: ByteArray) {
        val r = GoldenSound.records(this).firstOrNull { it.uid == uid && it.scan.isEmpty() } ?: return
        GoldenSound.put(this, GoldenSound.Record(r.uid, r.name, r.values, data, r.descId))
    }

    override fun onGoldenStatus(kind: Int, status: Int) { hearing?.status(kind, status) }
    override fun onGoldenRefused(status: Int) { hearing?.refused(status) }
    override fun onEarScan(uid: Int, data: ByteArray) { hearing?.earScan(uid, data) }
    override fun onGoldenFilter(uid: Int, enhanceType: Int) { hearing?.filter(uid, enhanceType) }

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
     * (its busy mark came and went). High-quality audio [restarts] the buds: the core's mark ends before the link is back,
     * which is no refusal.
     */
    private fun refusedSince(key: Int?, since: Long, now: Long, restarts: Boolean): Boolean {
        if (nakAt >= since) return true
        if (key == null) return false
        val notice = refusedAt[key]
        return (notice != null && notice >= since) || (!restarts && busyRefused(key, since, now))
    }

    private fun busyRefused(key: Int, since: Long, now: Long): Boolean {
        val on = busyStarted[key] ?: return false
        val off = busyEnded[key] ?: return false
        return on >= since && off >= on && now - off > REFUSE_GRACE_MS
    }

    private fun fail() {
        // The timers of this start must not act on the next one.
        main.removeCallbacksAndMessages(null)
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
        // A new test starts with no marks: the ones of the last test are not its results.
        state = ModelTest.State(model.first, checks, mutableMapOf(), mutableMapOf()).also { ModelTest.save(this, it) }
        status.visibility = View.GONE
        startRun()
    }

    private fun showStatus(text: Int) {
        status.setText(text)
        status.visibility = View.VISIBLE
    }

    // ---- The automatic test ----

    /**
     * One step on these buds: how to read the value and set it ([ModelTestRestore.Io]), and the values the model offers.
     * [skip]: why the step does not run now. [refusedWhy]: a refusal that says nothing about the feature, with its reason.
     * [restarts]: the write restarts the buds. [inner]: a step that runs while this one has its setting off, because the
     * two exclude each other (3D audio and high-quality audio).
     */
    private class Probe(
        val spec: Spec, val label: String,
        val read: () -> Any? = { null }, val reads: (() -> Int)? = null, val write: (Any) -> Unit = {},
        val options: List<Any> = emptyList(), val busyKey: Int? = null,
        val prompt: Int = 0, val skip: String? = null, val refusedWhy: () -> String? = { null }, val restarts: Boolean = false,
        val inner: Probe? = null
    )

    /**
     * The steps these buds support. A write step needs a row the screens show, a value the buds reported, and the
     * model's own option list.
     */
    private fun probes(m: BudsConnectionManager): List<Probe> {
        val c = this
        val rows = MainActivity.rowsOf(c)
        val out = mutableListOf<Probe>()
        fun skipped(key: String, english: String, label: Int, why: String) {
            out += Probe(Spec(key, Kind.WRITE, english), getString(label), skip = why)
        }
        out += Probe(Spec("battery", Kind.READ, "Battery"), getString(R.string.problem_cat_battery),
            read = { if ("battery" in answered) true else null })
        // The read and the write of each setting are the restore's ([ModelTestRestore.io]): one definition.
        fun write(key: String, english: String, label: String, options: List<Any>, busy: Int? = null,
                  restarts: Boolean = false, refusedWhy: () -> String? = { null }) {
            val io = ModelTestRestore.io(c, m, key) ?: return
            out += Probe(Spec(key, Kind.WRITE, english), label, io.read, io.reads, { io.write(it) }, options, busy,
                refusedWhy = refusedWhy, restarts = restarts)
        }
        // The person moves the buds, and the wear report shows it.
        val seen = wear.any { it >= 0 }
        fun person(key: String, english: String, label: Int, prompt: Int) {
            out += Probe(Spec(key, Kind.PERSON, english), getString(label), prompt = prompt)
        }
        if (seen && ModelTest.FEATURES.first { it.key == "wear" }.shown(c)) {
            person("wear_in", "Both buds in the ears", R.string.row_wear_title, R.string.test_put_both)
            if (!ModelCatalog.profile(c).oneButton) person("wear_out", "One bud out", R.string.row_wear_title, R.string.test_take_one)
            if (!ModelCatalog.profile(c).oneButton) person("case", "A bud in the case", R.string.row_wear_title, R.string.test_put_case)
        }
        if (Soundcore.active(c)) {
            m.soundcore?.let { soundcoreProbes(it, out, ::write, ::skipped) }
            return out
        }
        if (RowRules.FIRMWARE in rows) out += Probe(Spec("firmware", Kind.READ, "Firmware"), getString(R.string.row_firmware_title),
            read = { firmware ?: Capabilities.firmware(c) })

        if (ModelTest.FEATURES.first { it.key == "wear" }.shown(c)) {
            out += Probe(Spec("wearReport", Kind.READ, "Wear report"), getString(R.string.row_wear_title),
                read = { true }, skip = if (seen) null else "these earbuds sent none")
        }
        val states = { m.featureStates }
        fun switch(id: Int, key: String, english: String, label: String) = write(key, english, label, listOf(0, 1), id)

        if (RowRules.ANC in rows) {
            val modes = AncModes.of(c).slots().keys.toList<Any>()
            if (modes.size > 1) write("anc", "Noise control", getString(R.string.anc_section), modes, ANC_KEY, refusedWhy = {
                // Some buds take a noise mode only in an ear.
                if ((wear[0] >= 0 || wear[1] >= 0) && !ModelTestAuto.inEar(wear[0]) && !ModelTestAuto.inEar(wear[1])) "refused with no earbud in an ear" else null
            })
        }
        if (RowRules.EQ in rows) {
            val slots = ModelTestAuto.eqSlots(ModelCatalog.current(c)?.json, Capabilities.firmware(c))
            if (slots.size > 1) write("eq", "Equalizer", getString(R.string.row_eq_title), slots)
        }
        if (RowRules.BASS_WAVE in rows && states()[Feature.BASSWAVE] == 1)
            write("bass", "Bass boost level", getString(R.string.eq_basswave), (-5..5).toList())
        if (RowRules.GAME in rows) switch(Capabilities.gameModeId(c), "game", "Low latency", getString(R.string.row_game_title))
        if (RowRules.WIND in rows) switch(Feature.WIND_NOISE, "wind", "Wind noise reduction", getString(R.string.row_wind_noise_title))
        // Dual connection off drops another connected device, and the restore does not bring it back.
        if (RowRules.DUAL in rows && m.devices.any { it.connected && !it.thisPhone })
            skipped("dual", "Dual connection", R.string.row_dual_title, "another device is connected")
        else if (RowRules.DUAL in rows) switch(Feature.DUAL_DEVICE, "dual", "Dual connection", getString(R.string.row_dual_title))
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
        if (RowRules.CONTROLS in rows) {
            val slot = gestureSlot(m)
            if (slot != null) write(slot.first, "Gestures", getString(R.string.row_gesture_title), slot.second)
            else skipped(ModelTestAuto.GESTURE + "none", "Gestures", R.string.row_gesture_title,
                if (m.touchLocked()) "touch lock is on" else "no gesture to change")
        }
        if (RowRules.GOLDEN in rows) {
            // On needs a profile on the buds: with it off and none on this phone, there is nothing to turn on.
            if (states()[Feature.GOLDEN_SOUND] != 1 && GoldenSound.records(c).isEmpty())
                skipped("golden", "Hearing profile", R.string.row_golden_title, "no hearing profile")
            else {
                val wasOn = states()[Feature.GOLDEN_SOUND] == 1
                write("golden", "Hearing profile", getString(R.string.row_golden_title), listOf(0, 1), Feature.GOLDEN_SOUND,
                    refusedWhy = { if (wasOn) null else "no hearing profile on the earbuds" })
            }
        }
        if (RowRules.GOLDEN in rows && Capabilities.supports(c, com.spizganed.quickbuds.protocol.OpoProtocol.CMD_GOLDEN_DETECT)) {
            person("hearing_test", "Hearing test", R.string.golden_test_title, R.string.golden_prepare)
            m.golden(com.spizganed.quickbuds.protocol.GoldenOps.readActive())
        }
        exclusiveProbes(m, rows, out, ::skipped)
        if (ModelTest.FEATURES.first { it.key == "find" }.shown(c))
            person("find", "Find my earbuds", R.string.row_find_title, R.string.test_take_both)
        return out
    }

    /**
     * 3D audio and high-quality audio. They exclude each other on most models: then the step of the one that is on turns
     * it off, the other one runs inside it, and the first one comes back. The phone's own 3D audio is no buds write.
     */
    private fun exclusiveProbes(m: BudsConnectionManager, rows: Set<String>, out: MutableList<Probe>, skipped: (String, String, Int, String) -> Unit) {
        val states = m.featureStates
        val phoneSpatial = MainActivity.phoneSpatial(this)
        val exclusive = !MainActivity.spatialSwitchOnly(this)
        val byType = MainActivity.spatialByType(this)
        val hiresOn = states[Feature.HIRES_CODEC] == 1
        val spatialOn = if (phoneSpatial) com.spizganed.quickbuds.bluetooth.PhoneSpatial.isOn(this)
            else if (byType) (m.spatialType ?: 0) != 0 else states[Feature.SPATIAL_SOUND] == 1

        fun probe(key: String, english: String, label: Int, options: List<Any>, busy: Int?, restarts: Boolean, inner: Probe?): Probe {
            val io = ModelTestRestore.io(this, m, key)!!
            return Probe(Spec(key, Kind.WRITE, english), getString(label), io.read, io.reads, { io.write(it) }, options, busy, restarts = restarts, inner = inner)
        }
        fun spatial(inner: Probe? = null) = probe("spatial", "3D audio", R.string.row_spatial_title,
            if (byType && MainActivity.spatialHeadTracking(this)) listOf(0, 1, 2) else listOf(0, 1), if (byType) null else Feature.SPATIAL_SOUND, false, inner)
        fun hires(inner: Probe? = null) = probe("hires", "High-quality audio", R.string.row_hires_title, listOf(0, 1), Feature.HIRES_CODEC, true, inner)

        val spatialWhy = if (RowRules.SPATIAL in rows && phoneSpatial) "the phone makes it" else null
        val hiresWhy = when {
            RowRules.HIRES !in rows -> null
            MainActivity.codecPicker(this) -> "it follows the codec picker"
            // Buds with a codec list take the switch only while the phone plays LDAC or LHDC (codecs 3, 7, 8).
            m.codecs.isNotEmpty() && ModelCatalog.hiresBestCodec(this, m.codecs) != null && m.codec !in setOf(3, 7, 8) -> "the phone plays no LDAC or LHDC"
            phoneSpatial && spatialOn && exclusive -> "3D audio is on"
            else -> null
        }
        val testSpatial = RowRules.SPATIAL in rows && spatialWhy == null
        val testHires = RowRules.HIRES in rows && hiresWhy == null
        if (spatialWhy != null) skipped("spatial", "3D audio", R.string.row_spatial_title, spatialWhy)
        if (hiresWhy != null) skipped("hires", "High-quality audio", R.string.row_hires_title, hiresWhy)
        when {
            testSpatial && testHires && exclusive && hiresOn -> out += hires(spatial())
            testSpatial && testHires && exclusive && spatialOn -> out += spatial(hires())
            else -> {
                if (testSpatial && exclusive && hiresOn) skipped("spatial", "3D audio", R.string.row_spatial_title, "high-quality audio is on")
                else if (testSpatial) out += spatial()
                if (testHires) out += hires()
            }
        }
    }

    /**
     * The gesture the test changes: its step key and the functions the model offers for it. One where all the bud's slots
     * have the same function, so one value sets it back. Not the hold (it has a noise cycle too), and not a gesture on the
     * voice assistant: "Open app" keeps its app on the phone.
     */
    private fun gestureSlot(m: BudsConnectionManager): Pair<String, List<Any>>? {
        if (m.touchLocked()) return null
        val model = GestureModel.of(this)
        for (g in listOf(Gesture.TRIPLE_TAP, Gesture.DOUBLE_TAP, Gesture.SINGLE_TAP)) for (side in GestureSide.values()) {
            val options = model.rows[g].orEmpty().map { model.functionByte(it) }.distinct().filter { it != GestureAction.VOICE_ASSISTANT.functionByte }
            val now = ModelTestRestore.gestureFunction(m, side.deviceType, g.keyFnAction) ?: continue
            if (now == GestureAction.VOICE_ASSISTANT.functionByte || options.none { it != now }) continue
            return "${ModelTestAuto.GESTURE}${side.deviceType}_${g.keyFnAction}" to options
        }
        return null
    }

    /** The steps of Soundcore buds, from the settings their state lists (docs/SOUNDCORE-PROTOCOL.md section 8). */
    private fun soundcoreProbes(
        s: org.json.JSONObject, out: MutableList<Probe>,
        write: (String, String, String, List<Any>, Int?, Boolean, () -> String?) -> Unit,
        skipped: (String, String, Int, String) -> Unit
    ) {
        fun items(o: org.json.JSONObject, name: String) = o.optJSONArray(name).let { a -> (0 until (a?.length() ?: 0)).map { a!!.getJSONObject(it) } }
        fun list(name: String) = items(s, name)
        fun ints(o: org.json.JSONObject, name: String) = o.optJSONArray(name).let { a -> (0 until (a?.length() ?: 0)).map { a!!.getInt(it) } }
        fun set(key: String, english: String, label: String, options: List<Any>) {
            // The driver refuses a value the model does not list: such a value could not go back.
            val now = manager?.let { ModelTestRestore.io(this, it, key)?.read?.invoke() }
            if (now in options) write(key, english, label, options, null, false) { null }
            else out += Probe(Spec(key, Kind.WRITE, english), label, skip = "the value now is not on the model's list")
        }
        val onOff = listOf<Any>(false, true)
        list("modes").firstOrNull { it.optString("key") == "noise" }?.let { set("anc", "Noise control", getString(R.string.anc_section), ints(it, "values")) }
        if (s.has("eqPresets")) {
            val ids = list("eqPresets").map { it.getInt("id") }
            // A preset write also changes the custom curve and the HearID block: neither comes back with a preset id.
            if (s.optInt("eqPreset") !in ids) skipped("eq", "Equalizer", R.string.row_eq_title, "a custom curve is on")
            else if (s.optJSONObject("hearId")?.optBoolean("on") == true) skipped("eq", "Equalizer", R.string.row_eq_title, "HearID is on")
            else set("eq", "Equalizer", getString(R.string.row_eq_title), ids)
        }
        if (s.has("gaming")) set("game", "Low latency", getString(R.string.row_game_title), onOff)
        if (s.has("ldac")) skipped("hires", "High-quality audio", R.string.row_hires_title, "the earbuds restart")
        if (s.has("dual")) {
            if (list("devices").count { it.optBoolean("connected") } > 1) skipped("dual", "Dual connection", R.string.row_dual_title, "another device is connected")
            else set("dual", "Dual connection", getString(R.string.row_dual_title), onOff)
        }
        // One press with an action: on or off can change the other earbud too.
        list("buttons").firstOrNull { b ->
            !b.isNull(s.optString("buttonsHalf").takeIf { b.has(it) } ?: "action") && items(b, "actions").size > 1
        }?.let { b ->
            val half = s.optString("buttonsHalf").takeIf { b.has(it) }.orEmpty()
            set("${ModelTestAuto.GESTURE}${b.optString("group")}:${b.optString("press")}:${b.optInt("side")}:$half", "Gestures",
                getString(R.string.row_gesture_title), items(b, "actions").map { it.getInt("id") })
        }
        for (sw in list("switches")) {
            val key = sw.optString("key")
            // Personalized ANC needs a test, as on OPPO.
            if (key == "personalizedAnc") continue
            set(ModelTestAuto.SOUNDCORE + key, key, SoundcoreSettingsActivity.SWITCH_KEYS.firstOrNull { it.first == key }?.let { getString(it.second) } ?: key, onOff)
        }
        for (ch in list("choices")) {
            val key = ch.optString("key")
            // The listening mode moves the buds from Bluetooth to their own storage: the link can end.
            if (key.contains("istening")) continue
            set(ModelTestAuto.SOUNDCORE + key, key, SoundcoreSettingsActivity.CHOICE_KEYS.firstOrNull { it.first == key }?.let { getString(it.second) } ?: key, ints(ch, "values"))
        }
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
        /** The buds' reports before the write ([Probe.reads]). */
        var readsBefore = 0
        /** The find tone plays, and the buds' answer to its start. [asked]: it played, and the person says if it was heard. */
        var tone = false
        var toneStatus: Int? = null
        var asked = false
        var played = false
        /** The profile the hearing test made, and the one before it (0: none). */
        var made = 0
        var profileBefore = 0
        var change: ModelTestAuto.Outcome? = null

        /** The step around the inner one in progress ([Probe.inner]), and how its change went. */
        var outer: Pair<Probe, ModelTestAuto.Outcome>? = null

        /** The one check loop: a button can end a step between two checks, and the old loop must not run on into the next step. */
        private val ticker = Runnable { tick() }
        /** The step in progress has its result: a second one (a double tap) does not count. */
        private var ended = false

        val current: Probe? get() = outer?.first?.inner ?: steps.getOrNull(index)

        fun next() {
            // A drop during high-quality audio's step ends no test at once: the buds did not come back.
            if (!m.isConnected()) return linkLost()
            index++
            start(current ?: return finishRun())
        }

        private fun start(probe: Probe) {
            stepAt = SystemClock.elapsedRealtime()
            ended = false
            target = null; change = null; asked = false; played = false; toneStatus = null
            paintRun()
            if (probe.skip != null) return end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, probe.skip))
            when (probe.spec.kind) {
                Kind.READ -> end(ModelTestAuto.read(probe.read()))
                Kind.PERSON -> tick()
                Kind.WRITE -> {
                    val original = snapshot[probe.spec.key]
                        ?: return end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, "no value read"))
                    // An earlier step can have changed it: 3D audio on turns high-quality audio off on some firmware (report 417).
                    val now = if (probe.inner == null) probe.read() ?: original else original
                    val value = ModelTestAuto.pick(probe.options, now)
                        ?: return end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, "one option only"))
                    ModelTest.keepOriginal(this@ModelTestActivity, probe.spec.key, original)
                    send(probe, value, now)
                }
            }
        }

        fun send(probe: Probe, value: Any, from: Any?) {
            ended = false
            target = value
            before = from
            writeAt = SystemClock.elapsedRealtime()
            deadline = writeAt + if (probe.restarts) ModelTestAuto.RESTART_CONFIRM_MS else ModelTestAuto.CONFIRM_MS
            readsBefore = probe.reads?.invoke() ?: 0
            PacketLogger.log("MODEL TEST: auto ${probe.spec.key} set $value (was $from)")
            probe.write(value)
            tick()
        }

        /** The step's button: play the sound, take the hearing test, or the person's answer. */
        fun act() {
            when (current?.spec?.key) {
                "find" -> if (asked) end(ModelTestAuto.Result(ModelTestAuto.WORKS)) else play()
                "hearing_test" -> if (made == 0) hear()
                // The bud moved, and no report came.
                "wear_in", "wear_out", "case" -> end(ModelTestAuto.Result(ModelTestAuto.BROKEN, "no value"))
            }
        }

        fun skip() {
            if (current?.spec?.kind != Kind.PERSON) return
            stopTone()
            if (asked) end(ModelTestAuto.Result(ModelTestAuto.BROKEN, NOT_HEARD))
            else if (made == 0) end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, "skipped by the person"))
        }

        /** Plays the buds' locator tone for [TONE_MS]. It is loud: not with a bud in an ear. */
        private fun play() {
            if (tone) return
            if (inEar()) return android.widget.Toast.makeText(this@ModelTestActivity, R.string.test_take_both, android.widget.Toast.LENGTH_SHORT).show()
            readsBefore = m.findAnswer.second
            tone = true
            played = true
            toneStatus = null
            m.setFindTone(true)
            main.postDelayed({ stopTone() }, TONE_MS)
        }

        /** The hearing test itself, as on its own page. Its profile goes on the buds, and the buds must report it. */
        private fun hear() {
            val scan = ModelCatalog.profile(this@ModelTestActivity).hearingScan &&
                Capabilities.supports(this@ModelTestActivity, com.spizganed.quickbuds.protocol.OpoProtocol.CMD_GOLDEN_SCAN_DATA)
            hearing = GoldenTestSheet(this@ModelTestActivity, scan, { m.golden(*it) }) { r ->
                ModelTest.keepOriginal(this@ModelTestActivity, "golden", snapshot["golden"] ?: m.featureStates[Feature.GOLDEN_SOUND] ?: 0)
                profileBefore = profile
                made = r.uid
                if (profileBefore != 0 && profileBefore != made) ModelTest.keepOriginal(this@ModelTestActivity, ModelTestAuto.PROFILE, profileBefore)
                deadline = SystemClock.elapsedRealtime() + PROFILE_MS
                applyProfile(r)
                paintRun()
            }.also { it.show() }
        }

        private fun applyProfile(r: GoldenSound.Record) {
            m.golden(com.spizganed.quickbuds.protocol.GoldenOps.apply(r.uid, r.name, r.values, r.scan, r.descId))
            main.postDelayed({ m.golden(com.spizganed.quickbuds.protocol.GoldenOps.readActive()) }, PROFILE_READ_MS)
        }

        /** The person's own profile goes back on the buds; the new one stays in the list. True when there was one. */
        fun profileBack(): Boolean {
            if (made == 0 || profileBefore == made) return false
            made = 0
            val own = GoldenSound.records(this@ModelTestActivity).firstOrNull { it.uid == profileBefore } ?: return false
            applyProfile(own)
            return true
        }

        fun stopTone() {
            if (!tone) return
            tone = false
            m.setFindTone(false)
        }

        /** Checks the step in progress, then again after [TICK_MS]. */
        fun tick() {
            main.removeCallbacks(ticker)
            if (run !== this || ended) return
            val probe = current ?: return
            paintTime()
            when (probe.spec.kind) {
                Kind.PERSON -> {
                    val now = SystemClock.elapsedRealtime()
                    if (ModelTestAuto.moved(probe.spec.key, wear[0], wear[1])) return end(ModelTestAuto.Result(ModelTestAuto.WORKS))
                    // The first answer is the one to the start of the tone; the question comes after the stop went out.
                    m.findAnswer.let { (status, count) -> if (tone && toneStatus == null && count > readsBefore) toneStatus = status }
                    // No answer from the buds: the person still says if it was heard.
                    if (!tone && !asked && played) {
                        if ((toneStatus ?: 0) != 0) return end(ModelTestAuto.Result(ModelTestAuto.BROKEN, "change: refused"))
                        asked = true
                        paintRun()
                    }
                    if (made != 0 && (profile == made || now >= deadline)) {
                        val r = if (profile == made) ModelTestAuto.Result(ModelTestAuto.WORKS) else ModelTestAuto.Result(ModelTestAuto.BROKEN, "no value")
                        // The switch goes on with the profile: the next step waits for that.
                        val back = profileBack()
                        made = 0
                        target = null
                        main.postDelayed({ if (run === this) end(r) }, if (back) PROFILE_READ_MS else 0)
                        return
                    }
                }
                Kind.WRITE -> {
                    val want = target ?: return
                    val now = SystemClock.elapsedRealtime()
                    val value = probe.read()
                    // The buds refused it, or the write ended with no change: the busy mark went off and no value came.
                    val reported = probe.reads == null || probe.reads.invoke() > readsBefore
                    val refused = refusedSince(probe.busyKey, writeAt, now, probe.restarts) || (now >= deadline && probe.reads != null && reported && value == before)
                    val linked = !probe.restarts || m.isConnected()
                    if (!linked && (refused || now >= deadline)) return linkLost()
                    // The value can show before the sync engine ends the write (a read-confirmed key), and the engine
                    // drops a write to a busy key: the next write waits for the end.
                    if ((value == want && reported && linked && probe.busyKey.let { it == null || it !in busyKeys }) || refused || now >= deadline) {
                        // A value the buds did not report is only the core's own copy: it does not count.
                        val outcome = ModelTestAuto.outcome(want, before, if (reported) value else null, refused && value != want)
                        val first = change
                        // The first value is on the buds again, or never left them. After no answer a write can still land: the restore writes it again.
                        if (if (first == null) (refused || outcome.ok) && value == snapshot[probe.spec.key] else outcome.ok) ModelTest.originalBack(this@ModelTestActivity, probe.spec.key)
                        if (first == null) {
                            change = outcome
                            val why = if (refused && !outcome.ok) probe.refusedWhy() else null
                            if (why != null) return end(ModelTestAuto.Result(ModelTestAuto.SKIPPED, why))
                            // The first value goes back even after a failed change: a wrong value can have stuck.
                            val original = snapshot.getValue(probe.spec.key)
                            if (value == original) return end(ModelTestAuto.result(outcome, ModelTestAuto.Outcome(true)))
                            val inner = probe.inner
                            return settled(probe) {
                                if (inner != null && outcome.ok) { outer = probe to outcome; start(inner) } else send(probe, original, value)
                            }
                        }
                        return end(ModelTestAuto.result(first, outcome))
                    }
                }
                Kind.READ -> return
            }
            main.postDelayed(ticker, TICK_MS)
        }

        /** Runs [next] after [probe]'s change. After a restart the link still reads the buds' state: the next write waits for its end. */
        private fun settled(probe: Probe, next: () -> Unit) {
            target = null
            main.postDelayed({ if (run === this) next() }, if (probe.restarts) HANDSHAKE_MS else STEP_GAP_MS)
        }

        fun end(r: ModelTestAuto.Result) {
            val probe = current ?: return
            if (ended) return
            ended = true
            // Its setting did not go off, so the step inside it had no chance.
            probe.inner?.let { i -> if (results.none { it.key == i.spec.key })
                results += ModelTest.AutoEntry(i.spec.key, i.spec.english, i.label, ModelTestAuto.SKIPPED, "${probe.spec.english} did not turn off", 0) }
            val ms = SystemClock.elapsedRealtime() - stepAt
            results += ModelTest.AutoEntry(probe.spec.key, probe.spec.english, probe.label, r.result, r.why, ms)
            PacketLogger.log("MODEL TEST: auto ${probe.spec.key} ${r.result}${if (r.why.isEmpty()) "" else " (${r.why})"}")
            paintResults(results)
            val (around, changed) = outer ?: return main.postDelayed({ if (run === this) next() }, STEP_GAP_MS).let {}
            // The step inside is done: the setting around it goes back on.
            settled(probe) {
                outer = null
                change = changed
                send(around, snapshot.getValue(around.spec.key), around.read())
            }
        }

        /** The steps not run get `skipped` with [why]. */
        fun skipRest(why: String) {
            for (s in steps.drop(index.coerceAtLeast(0)).flatMap { listOfNotNull(it, it.inner) }) {
                if (results.none { it.key == s.spec.key })
                    results += ModelTest.AutoEntry(s.spec.key, s.spec.english, s.label, ModelTestAuto.SKIPPED, why, 0)
            }
        }
    }

    private fun startRun() {
        val m = manager ?: return fail()
        val all = probes(m)
        val read = all.flatMap { listOfNotNull(it, it.inner) }.filter { it.spec.kind == Kind.WRITE }.mapNotNull { pr -> pr.read()?.let { pr.spec.key to it } }.toMap()
        // A test cut off before its restore left the person's own values: they win over the values read now.
        val snapshot = read + ModelTest.pendingRestore(this).filterKeys { it in read }
        PacketLogger.log("MODEL TEST: snapshot ${snapshot.entries.joinToString { "${it.key}=${it.value}" }}")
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
        r.stopTone()
        hearing?.close()
        r.skipRest("link lost")
        run = null
        ModelTestRestore.testActive = false
        saveResults(r.results, if (ModelTest.pendingRestore(this).isEmpty()) ModelTestAuto.Result(ModelTestAuto.WORKS)
            else ModelTestAuto.Result(ModelTestAuto.BROKEN, "link lost, waits for the link"))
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
        r.stopTone()
        hearing?.close()
        val back = r.profileBack()
        run = null
        ModelTestRestore.testActive = false
        saveResults(r.results, null)
        // A profile turns its switch on: the restore of the switch comes after it, also when this screen closes.
        val app = applicationContext
        if (back) Handler(Looper.getMainLooper()).postDelayed({ ModelTestRestore.start(app, r.m) }, PROFILE_READ_MS)
        else ModelTestRestore.start(app, r.m)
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
            runStop.visibility = View.GONE
            runPrompt.visibility = View.GONE
            runButtons.visibility = View.GONE
            setStartEnabled(false)
        } else {
            runBox.visibility = View.GONE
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

    /** The live step: "2/7 · Noise control". */
    private fun paintRun() {
        val r = run ?: return
        val probe = r.current ?: return
        runTitle.text = getString(R.string.test_step_of, r.index + 1, r.steps.size, probe.label)
        val person = if (probe.spec.kind == Kind.PERSON) View.VISIBLE else View.GONE
        runPrompt.visibility = person
        // The hearing test is done: its profile is on its way.
        runButtons.visibility = if (r.made == 0) person else View.GONE
        if (person == View.VISIBLE) {
            runPrompt.setText(if (r.asked) R.string.test_heard else probe.prompt)
            runDo.setText(when {
                r.asked -> R.string.test_works
                probe.spec.key == "find" -> R.string.find_play
                probe.spec.key == "hearing_test" -> R.string.golden_start
                else -> R.string.test_broken
            })
            runSkip.setText(if (r.asked) R.string.test_broken else R.string.test_skip)
        }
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
            row.findViewWithTag<TextView>(SettingRowFactory.TITLE_TAG)?.text = e.label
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
        ModelTestAuto.BROKEN -> broken(why)
        else -> getString(R.string.test_skipped)
    }

    private fun broken(why: String) = getString(R.string.test_broken) + if (why == NOT_HEARD) "" else ": " + whyText(why)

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
            val ok = when (s.marks[f.key]) { ModelTest.WORKS, ModelTest.SETTING -> true; ModelTest.BROKEN -> false; else -> null }
            val row = SettingRowFactory.build(this, 0, f.label, 0, SettingRowFactory.buildChevron(this), statusIcon(ok)) { mark(f) }
            SettingRowFactory.subtitle(this, row).text = when (s.marks[f.key]) {
                ModelTest.WORKS -> getString(R.string.test_works)
                // The battery has no setting: its level came.
                ModelTest.SETTING -> getString(if (f.key == "battery") R.string.test_answered else R.string.test_setting_works)
                ModelTest.BROKEN -> broken(s.notes[f.key].orEmpty())
                ModelTest.SKIP -> getString(R.string.test_skipped)
                else -> getString(R.string.test_not_marked)
            }
            SettingRowFactory.addRow(featureCard, row)
        }
        paintSend()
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
            ModelTest.log().lines().any { it.contains("  RX") }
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
        PacketLogger.log(ModelTest.jsonLine(this, s, features, ModelTest.log()))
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
        /** How long the find tone plays: long enough to hear, short because it is loud. */
        private const val TONE_MS = 3000L
        /** The person heard no find tone: the answer itself, so the screen adds no reason. */
        private const val NOT_HEARD = "the person heard no sound"
        /** The time the buds need to take a profile, and to report it. */
        private const val PROFILE_READ_MS = 2500L
        private const val PROFILE_MS = 8000L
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
