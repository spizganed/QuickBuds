package com.spizganed.quickbuds.ui

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.bluetooth.PacketLogger
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.GoldenOps
import com.spizganed.quickbuds.protocol.GoldenSound
import com.spizganed.quickbuds.protocol.KeyFunctionParser
import com.spizganed.quickbuds.protocol.Soundcore
import org.json.JSONObject
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Sets back the settings a Test my earbuds run changed ([ModelTest.keepOriginal]). [com.spizganed.quickbuds.bluetooth.BudsService] owns it: it starts
 * when a test ends and when a link is ready while saved values wait. So a closed screen or a stopped app does not
 * leave the settings changed. A lost link ends it (not while high-quality audio restarts the buds); the next ready link starts it again. Main thread only.
 */
object ModelTestRestore {

    /**
     * One setting of the test: how to read it and how to write it. [write] is false when it sent nothing. [reads]: a write
     * of this setting shows in [read] at once, so it is confirmed only when this count of the buds' reports went up.
     */
    class Io(val read: () -> Any?, val reads: (() -> Int)? = null, val write: (Any) -> Boolean)

    /** A test run uses the buds ([ModelTestActivity]): no restore starts until it ends. */
    var testActive = false

    /** True while the saved values go back. */
    var running = false
        private set

    /** Called when [running] changes. */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    private val main = Handler(Looper.getMainLooper())
    /** Changes on each start and end, so the checks of an ended restore stop. */
    private var generation = 0
    /** High-quality audio goes back: the buds restart, and the restore waits for the link. */
    private var restarting = false

    /** The read and the write of the test setting [key]; null for a key with no write. */
    fun io(c: Context, m: BudsConnectionManager, key: String): Io? {
        if (Soundcore.active(c)) return soundcoreIo(m, key)
        if (key.startsWith(ModelTestAuto.GESTURE)) {
            val (side, action) = key.removePrefix(ModelTestAuto.GESTURE).split('_').map { it.toInt() }
            return Io({ gestureFunction(m, side, action) }, { m.gestureReads }) { v -> m.writeGestureBinding(side, action, v as Int) }
        }
        fun switch(id: Int, set: (Boolean) -> Unit = { m.setFeature(id, it) }) =
            Io({ m.featureStates[id] }) { v -> set(v == 1); true }
        fun int(read: () -> Int?, set: (Int) -> Unit) = Io(read) { v -> set(v as Int); true }
        return when (key) {
            "anc" -> Io({ m.ancMode }) { v -> m.sendAnc(v as String); true }
            "eq" -> Io({ m.eqCurrent }) { v -> com.spizganed.quickbuds.widget.EqPresets.select(c, m, v as Int) }
            "bass" -> int({ m.bassWaveLevel }) { m.setBassWaveLevel(it) }
            "game" -> switch(Capabilities.gameModeId(c))
            "spatial" -> if (MainActivity.spatialByType(c)) int({ m.spatialType }) { m.setSpatialType(it) }
                else switch(Feature.SPATIAL_SOUND)
            "dual" -> switch(Feature.DUAL_DEVICE) { m.setDualDevice(it) }
            "golden" -> switch(Feature.GOLDEN_SOUND)
            ModelTestAuto.PROFILE -> Io({ m.goldenActive.first }, { m.goldenActive.second }) { v ->
                val r = GoldenSound.records(c).firstOrNull { it.uid == v }
                if (r != null) {
                    m.golden(GoldenOps.apply(r.uid, r.name, r.values, r.scan, r.descId))
                    main.postDelayed({ m.golden(GoldenOps.readActive()) }, PROFILE_READ_MS)
                }
                r != null
            }
            "hires" -> switch(Feature.HIRES_CODEC)
            "alert" -> int({ m.alertVolume }) { m.setAlertVolume(it) }
            "tap" -> int({ m.tapLevel }) { m.setTapLevel(it) }
            "gameSoundType" -> int({ m.gameSoundType }) { m.setGameSoundType(it) }
            "headMotionType" -> int({ m.headMotionType }) { m.setHeadMotionType(it) }
            else -> ModelTestAuto.SWITCHES.firstOrNull { ModelTestAuto.switchKey(it.first) == key }?.let { switch(it.first) }
        }
    }

    /** The function all of a gesture's slots on a bud have, or null when they differ or there is none. The on-call slots are other gestures. */
    fun gestureFunction(m: BudsConnectionManager, side: Int, action: Int): Int? = m.gestures
        .filter { it.deviceType == side && it.action == action && it.button != KeyFunctionParser.BUTTON_ON_CALL }
        .map { it.function }.distinct().singleOrNull()

    /**
     * A Soundcore setting. The core's copy takes a write at once, so each write asks the buds for their state after it, and
     * again until they report the value: right after the ack they can still report the old one (report 416).
     */
    private fun soundcoreIo(m: BudsConnectionManager, key: String): Io? {
        fun io(read: (JSONObject) -> Any?, write: (Any) -> Unit): Io {
            val value = { m.soundcore?.let(read)?.takeIf { it != JSONObject.NULL } }
            return Io(value, { m.soundcoreReads }) { v ->
                val reads = m.soundcoreReads
                val until = SystemClock.elapsedRealtime() + ModelTestAuto.CONFIRM_MS
                write(v)
                fun ask() {
                    if (m.soundcoreReads > reads && value() == v || SystemClock.elapsedRealtime() >= until) return
                    m.soundcoreRead()
                    main.postDelayed(::ask, SOUNDCORE_AGAIN_MS)
                }
                main.postDelayed(::ask, SOUNDCORE_READ_MS)
                true
            }
        }
        fun list(s: JSONObject, name: String) = s.optJSONArray(name).let { a -> (0 until (a?.length() ?: 0)).map { a!!.getJSONObject(it) } }
        if (key.startsWith(ModelTestAuto.SOUNDCORE)) {
            val k = key.removePrefix(ModelTestAuto.SOUNDCORE)
            return io({ s ->
                list(s, "switches").firstOrNull { it.optString("key") == k }?.opt("on") ?: list(s, "choices").firstOrNull { it.optString("key") == k }?.opt("value")
            }) { m.soundcoreSet(k, it) }
        }
        if (key.startsWith(ModelTestAuto.GESTURE)) {
            // gesture_<group>:<press>:<side>:<half>, the half empty on a model whose buttons have one.
            val (group, press, side, half) = key.removePrefix(ModelTestAuto.GESTURE).split(':')
            return io({ s ->
                list(s, "buttons").firstOrNull { it.optString("group") == group && it.optString("press") == press && it.optInt("side") == side.toInt() }
                    ?.opt(half.ifEmpty { "action" })
            }) { v ->
                m.soundcoreSet("button", JSONObject().put("group", group).put("press", press).put("side", side.toInt()).put("action", v)
                    .apply { if (half.isNotEmpty()) put("half", half) })
            }
        }
        return when (key) {
            "anc" -> io({ it.opt("noise") }) { m.soundcoreSet("noise", it) }
            "eq" -> io({ it.opt("eqPreset") }) { m.soundcoreSet("eq", JSONObject().put("preset", it)) }
            "game" -> io({ it.opt("gaming") }) { m.soundcoreSet("gaming", it) }
            "dual" -> io({ it.opt("dual") }) { m.soundcoreSet("dual", it) }
            else -> null
        }
    }

    /**
     * Writes each saved value, one at a time, and waits for the buds to confirm it. The value now does not count: a write
     * of the test can still be on its way. The result goes in the test's state; a confirmed value is no longer saved.
     */
    fun start(c: Context, m: BudsConnectionManager) {
        if (running || testActive || !m.isConnected()) return
        val app = c.applicationContext
        val saved = ModelTest.pendingRestore(app)
        if (saved.isEmpty()) {
            // The test set everything back itself.
            if (ModelTest.load(app)?.let { it.auto.isNotEmpty() && it.restore == null } == true) finish(app, ModelTestAuto.Result(ModelTestAuto.WORKS), emptyList())
            return
        }
        ModelTest.countRestore(app)
        val gen = ++generation
        setRunning(true)
        val todo = ModelTestAuto.restoreOrder(saved)
        val restored = mutableListOf<String>()
        val failed = mutableListOf<String>()

        fun step(i: Int) {
            if (gen != generation) return
            restarting = false
            if (i > todo.lastIndex) {
                val result = if (failed.isEmpty()) ModelTestAuto.Result(ModelTestAuto.WORKS)
                    else ModelTestAuto.Result(ModelTestAuto.BROKEN, "not confirmed: " + failed.joinToString(" "))
                finish(app, result, restored + failed)
                return
            }
            val key = todo[i]
            val one = io(app, m, key) ?: run { ModelTest.originalBack(app, key); return step(i + 1) }
            val want = saved.getValue(key)
            restarting = key == "hires"
            val until = SystemClock.elapsedRealtime() + if (restarting) ModelTestAuto.RESTART_CONFIRM_MS else ModelTestAuto.CONFIRM_MS
            val reads = one.reads?.invoke()
            var sent = false
            fun check() {
                if (gen != generation) return
                // The sync engine drops a write to a setting it still writes.
                val settled = m.isConnected() && !m.settingBusy
                if (!sent && settled) {
                    sent = one.write(want)
                    if (sent) {
                        PacketLogger.log("MODEL TEST: restore $key to $want")
                        main.postDelayed({ check() }, TICK_MS)
                        return
                    }
                }
                when {
                    sent && settled && one.read() == want && (reads == null || one.reads.invoke() > reads) -> {
                        restored += key
                        ModelTest.originalBack(app, key)
                        // After a restart the link still reads the buds' state.
                        if (restarting) main.postDelayed({ step(i + 1) }, AFTER_RESTART_MS) else step(i + 1)
                    }
                    SystemClock.elapsedRealtime() >= until -> {
                        if (!m.isConnected()) { restarting = false; return linkLost(app) }
                        if (!sent) PacketLogger.log("MODEL TEST: restore $key to $want not sent")
                        failed += key; step(i + 1)
                    }
                    else -> main.postDelayed({ check() }, TICK_MS)
                }
            }
            check()
        }
        step(0)
    }

    /** The link dropped: the restore ends, and the saved values wait for the next ready link. */
    fun linkLost(c: Context) {
        if (!running || restarting) return
        generation++
        PacketLogger.log("MODEL TEST: restore cut off, the link is lost")
        finish(c.applicationContext, ModelTestAuto.Result(ModelTestAuto.BROKEN, "link lost, waits for the link"), emptyList())
    }

    private fun finish(c: Context, result: ModelTestAuto.Result, keys: List<String>) {
        PacketLogger.log("MODEL TEST: restore ${result.result} ${keys.joinToString(" ")} ${result.why}".trimEnd())
        ModelTest.load(c)?.let { s ->
            s.restore = result
            s.restored = keys
            ModelTest.save(c, s)
        }
        setRunning(false)
    }

    private fun setRunning(on: Boolean) {
        running = on
        listeners.forEach { it() }
    }

    /** The buds need a moment to take a write before they report it. */
    private const val SOUNDCORE_READ_MS = 400L
    /** The time between two reads while the buds still report another value. */
    private const val SOUNDCORE_AGAIN_MS = 1500L
    /** The buds take a profile in several writes. */
    private const val PROFILE_READ_MS = 2500L
    /** The time the link needs to read the buds after a restart. */
    private const val AFTER_RESTART_MS = 6000L
    /** The time between two checks of a confirmed value. */
    private const val TICK_MS = 100L
}
