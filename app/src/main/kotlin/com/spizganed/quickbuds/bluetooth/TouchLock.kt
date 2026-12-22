package com.spizganed.quickbuds.bluetooth

import android.content.Context
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.KeyFunctionParser
import com.spizganed.quickbuds.protocol.KeyFunctionParser.Entry
import com.spizganed.quickbuds.ui.Gesture
import com.spizganed.quickbuds.ui.GestureAction
import com.spizganed.quickbuds.ui.GestureModel
import com.spizganed.quickbuds.ui.GestureSide
import com.spizganed.quickbuds.ui.ThemeRes
import org.json.JSONArray
import org.json.JSONObject

/**
 * Touch lock (issue 89): the gestures do nothing until it is off. The buds have no command for it, so it sets each
 * gesture that offers None to None and keeps the old values here, per earbuds, until the buds report them back.
 * Call gestures stay. A hold with no None keeps only the current noise mode in its cycle, where the model allows one mode.
 */
class TouchLock private constructor(
    val on: Boolean,
    /** The gestures as they were, only the ones the lock changes. */
    val entries: List<Entry>,
    /** The hold cycle's masks as they were, by noise type, and the masks while locked. */
    val masks: Map<Int, Int>,
    val lockedMasks: Map<Int, Int>,
) {
    /** One write that brings the buds to this lock's state. */
    sealed class Write {
        data class Gesture(val dev: Int, val act: Int, val fn: Int) : Write()
        data class Hold(val type: Int, val mask: Int) : Write()
    }

    /** The writes left: what the buds report ([table], [holdMasks]) against what this lock wants. */
    fun todo(table: List<Entry>, holdMasks: Map<Int, Int>): List<Write> =
        // By bud and action, not by button: the Buds 4 move a slide from button 1 to 2 and 3 when it is set to None.
        entries.map { Write.Gesture(it.deviceType, it.action, if (on) 0 else it.function) }.distinct().filter { want ->
            table.any { it.deviceType == want.dev && it.action == want.act && it.button != KeyFunctionParser.BUTTON_ON_CALL && it.function != want.fn }
        } +
            (if (on) lockedMasks else masks).filter { (type, mask) -> holdMasks[type] != null && holdMasks[type] != mask }
                .map { Write.Hold(it.key, it.value) }

    fun with(on: Boolean) = TouchLock(on, entries, masks, lockedMasks)

    /** A change made in the app while locked: it applies when the lock ends. Null when the lock does not hold this gesture. */
    fun edit(dev: Int, act: Int, fn: Int): TouchLock? =
        if (entries.none { it.deviceType == dev && it.action == act }) null
        else TouchLock(on, entries.map { if (it.deviceType == dev && it.action == act) it.copy(function = fn) else it }, masks, lockedMasks)

    fun editMask(type: Int, mask: Int): TouchLock? =
        if (type !in masks) null else TouchLock(on, entries, masks + (type to mask), lockedMasks)

    fun save(c: Context, address: String) {
        val o = JSONObject().put("on", on)
            .put("entries", JSONArray(entries.map { JSONArray(listOf(it.deviceType, it.button, it.action, it.function)) }))
            .put("masks", json(masks)).put("lockedMasks", json(lockedMasks))
        // commit: these are the only copy of the gestures once the first write goes out.
        prefs(c).edit().putString(KEY + address, o.toString()).putBoolean(KEY_ON, on).commit()
    }

    companion object {
        private const val KEY = "touchLock_"
        /** Whether the connected earbuds are locked, for the tile and the gesture screen. */
        const val KEY_ON = "touchLockOn"

        private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
        private fun json(m: Map<Int, Int>) = JSONObject().apply { m.forEach { (k, v) -> put(k.toString(), v) } }
        private fun ints(o: JSONObject) = o.keys().asSequence().associate { it.toInt() to o.getInt(it) }

        fun isOn(c: Context) = prefs(c).getBoolean(KEY_ON, false)
        fun setOn(c: Context, on: Boolean) { if (isOn(c) != on) prefs(c).edit().putBoolean(KEY_ON, on).apply() }

        fun load(c: Context, address: String): TouchLock? = prefs(c).getString(KEY + address, null)?.let { s ->
            val o = JSONObject(s)
            val a = o.getJSONArray("entries")
            TouchLock(o.getBoolean("on"), (0 until a.length()).map { i -> a.getJSONArray(i).let { Entry(it.getInt(0), it.getInt(1), it.getInt(2), it.getInt(3)) } },
                ints(o.getJSONObject("masks")), ints(o.getJSONObject("lockedMasks")))
        }

        fun clear(c: Context, address: String) = prefs(c).edit().remove(KEY + address).putBoolean(KEY_ON, false).apply()

        /** Whether [model] has a gesture the lock can turn off. A sparse table is out: its Off gestures have no entry to read back. */
        fun available(model: GestureModel) = !model.sparseTable && lockable(model).isNotEmpty()

        /** The table actions of the gestures that offer None. */
        private fun lockable(model: GestureModel): Set<Int> = model.rows.filter { (g, actions) ->
            if (g == Gesture.TAP_HOLD) model.perBudHold && GestureAction.NONE.supportBit in model.holdChoices else GestureAction.NONE in actions
        }.keys.map { it.keyFnAction }.toSet()

        /** A new lock over what the buds report now, or null when it would change nothing. */
        fun of(model: GestureModel, table: List<Entry>, holdMasks: Map<Int, Int>, ancMode: String): TouchLock? {
            if (model.sparseTable) return null
            val acts = lockable(model)
            val entries = table.filter { it.button != KeyFunctionParser.BUTTON_ON_CALL && it.function != 0 }
                .filter { it.deviceType == GestureSide.LEFT.deviceType || it.deviceType == GestureSide.RIGHT.deviceType }
                .filter { it.action in acts }
                // One write sets every slot a bud has for the action, so slots with different values could not go back.
                .groupBy { it.deviceType to it.action }.values.filter { g -> g.map { it.function }.distinct().size == 1 }.flatten()
            val hold = Gesture.TAP_HOLD
            val shared = hold in model.rows && !model.perBudHold && model.holdMin == 1
            val type = model.holdType(GestureSide.LEFT)
            val mask = holdMasks[type]?.takeIf { shared && it != 0 }
            val current = when (ancMode) {
                AncModes.OFF -> GestureAction.ANC_OFF
                AncModes.TRANSPARENCY -> GestureAction.ANC_TRANSPARENCY
                AncModes.ADAPTIVE -> GestureAction.ANC_ADAPTIVE
                else -> GestureAction.ANC_ON
            }
            val one = model.holdMask(listOf(current)).takeIf { mask != null && it != 0 && it != mask }
            if (entries.isEmpty() && one == null) return null
            return TouchLock(true, entries, if (one != null) mapOf(type to mask!!) else emptyMap(), if (one != null) mapOf(type to one) else emptyMap())
        }
    }
}
