package com.spizganed.quickbuds.widget

import android.content.Context
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.protocol.EqSnapshot
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.RowRules
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.ui.EqActivity
import com.spizganed.quickbuds.ui.Rows
import com.spizganed.quickbuds.ui.SoundcoreEqActivity
import com.spizganed.quickbuds.ui.ThemeRes
import org.json.JSONObject

/** The equalizer presets of the current buds as a list of (id, name), for the Equalizer tile and its cycle. */
object EqPresets {

    private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
    private fun snapshot(c: Context) = EqSnapshot.decode(prefs(c).getString(EqSnapshot.KEY, null))

    fun available(c: Context) = RowRules.EQ in Rows.of(c) && all(c).size > 1

    /** The built-in presets, then the person's own, in the order of the Equalizer screen. */
    fun all(c: Context): List<Pair<Int, String>> {
        if (Soundcore.active(c)) {
            val a = Soundcore.state(c)?.optJSONArray("eqPresets") ?: return emptyList()
            return (0 until a.length()).map { a.getJSONObject(it) }.map { it.getInt("id") to c.getString(SoundcoreEqActivity.presetName(it.getString("name"))) }
        }
        return EqActivity.builtInPresets(c).map { it.first to c.getString(it.second) } +
            if (EqActivity.hasCustom(c)) snapshot(c)?.custom.orEmpty().map { it.id to it.name } else emptyList()
    }

    /** The preset the buds last reported. Null: not read yet. */
    fun current(c: Context): Int? = if (Soundcore.active(c)) Soundcore.state(c)?.takeIf { it.has("eqPreset") }?.optInt("eqPreset") else snapshot(c)?.current

    fun name(c: Context, id: Int?): String? = id?.let { all(c).firstOrNull { p -> p.first == id }?.second ?: c.getString(R.string.eq_custom) }

    /** The presets left out of the cycle, by model: a new preset of the person is in it from the start. */
    private fun key(c: Context) = "eqCycleOff_" + ModelCatalog.reportModel(c)?.first.orEmpty()
    private fun off(c: Context) = prefs(c).getString(key(c), null)?.split(',')?.mapNotNull { it.toIntOrNull() }.orEmpty().toSet()

    fun cycle(c: Context): List<Int> {
        val ids = all(c).map { it.first }
        val off = off(c)
        return ids.filter { it !in off }.takeIf { it.size >= 2 } ?: ids
    }

    fun setCycle(c: Context, on: Collection<Int>) =
        prefs(c).edit().putString(key(c), all(c).map { it.first }.filter { it !in on }.joinToString(",")).apply()

    fun next(list: List<Int>, current: Int?): Int? = if (list.isEmpty()) null else list[(list.indexOf(current) + 1) % list.size]

    /**
     * Selects the preset [id]: a built-in one by its id, the person's own as it is. False, and nothing is sent, for an id in
     * neither list: the buds' own list is not read yet, or the preset is gone.
     */
    fun select(c: Context, m: BudsConnectionManager, id: Int): Boolean {
        if (Soundcore.active(c)) {
            if (all(c).none { it.first == id }) return false
            m.soundcoreSet("eq", JSONObject().put("preset", id))
            return true
        }
        val custom = m.eqCustom.firstOrNull { it.id == id }
        when {
            EqActivity.builtInPresets(c).any { it.first == id } -> m.selectBuiltInEq(id)
            custom != null -> m.selectCustomEq(custom)
            else -> return false
        }
        return true
    }
}
