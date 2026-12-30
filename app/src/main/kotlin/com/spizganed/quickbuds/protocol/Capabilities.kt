package com.spizganed.quickbuds.protocol

import android.content.Context
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * What the connected buds can do, from their own replies (OPPO-PROTOCOL.md §5 and §16):
 *
 *  - the `0x8100` handshake reply is a bitmap of the commands the firmware accepts. HeyMelody
 *    refuses to send a command outside it (apart from [ALWAYS]), so a row whose command
 *    is missing is hidden here the same way;
 *  - the `0x810D` status reply lists only the `0x0403` feature switches the firmware has, so a
 *    feature id missing from it is a switch these buds do not have.
 *
 * Both are persisted, so a screen can ask before the service binds. A row needs the buds' answer:
 * nothing read yet shows no conditional row ([RowRules]).
 */
object Capabilities {

    // The saved answers of the last buds. Only this object reads or writes them; callers get typed values.
    private const val KEY_COMMANDS = "budsCommands"
    private const val KEY_PRODUCT_ID = "budsProductId"
    /** The last `0x810D` reply, as `id=value,...`. */
    private const val KEY_FEATURES = "lastFeatureStates"
    private const val KEY_FIRMWARE = "firmwareVersion"
    private const val KEY_SPATIAL_TYPE = "spatialType"
    /** The buds answered the custom preset list read (`0x0122`). */
    private const val KEY_EQ_CUSTOM_READ = "eqCustomRead"

    /** The 24-bit product id as text, colour variants folded. */
    fun productId(id: Int): String = "%06X".format(ModelCatalog.normalise(id))

    /** The saved product id ("065414"), or null when the buds have not said it. */
    fun productId(context: Context): String? = prefs(context).getString(KEY_PRODUCT_ID, null)

    /** Saves [id]. True when it differs from the saved one: other buds than last time. */
    fun saveProductId(context: Context, id: String): Boolean {
        val changed = productId(context) != id
        prefs(context).edit().putString(KEY_PRODUCT_ID, id).apply()
        return changed
    }

    /** The last firmware version read, as HeyMelody shows it (the core reads `0x8105`). */
    fun firmware(context: Context): String? = prefs(context).getString(KEY_FIRMWARE, null)

    fun saveFirmware(context: Context, version: String) = prefs(context).edit().putString(KEY_FIRMWARE, version).apply()

    /** The buds answered the custom preset list read, even with no preset. */
    fun eqCustomRead(context: Context): Boolean = prefs(context).getBoolean(KEY_EQ_CUSTOM_READ, false)

    fun saveEqCustomRead(context: Context) = prefs(context).edit().putBoolean(KEY_EQ_CUSTOM_READ, true).apply()

    /** Saves the last `0x810D` reply. */
    fun saveReply(context: Context, reply: Map<Int, Int>) =
        prefs(context).edit().putString(KEY_FEATURES, reply.entries.joinToString(",") { "${it.key}=${it.value}" }).apply()

    /** Other buds: their product id, bitmap and reply go, so no saved row of the old buds shows ([RowRules]). */
    fun forget(context: Context) =
        prefs(context).edit().remove(KEY_PRODUCT_ID).remove(KEY_COMMANDS).remove(KEY_FEATURES).remove(KEY_EQ_CUSTOM_READ).remove(KEY_SPATIAL_TYPE).apply()

    /** The last spatial type the buds reported (0 off), for the 3D audio tile; 0 when never read. */
    fun spatialType(context: Context): Int = prefs(context).getInt(KEY_SPATIAL_TYPE, 0)

    fun saveSpatialType(context: Context, type: Int) = prefs(context).edit().putInt(KEY_SPATIAL_TYPE, type).apply()

    /** Switch [id] is on in the last `0x810D` reply. */
    fun featureOn(context: Context, id: Int): Boolean = reply(context)?.get(id) == 1

    fun supports(context: Context, cmd: Int): Boolean {
        val saved = prefs(context).getString(KEY_COMMANDS, null) ?: return true
        return saved.split(',').any { it.toIntOrNull() == cmd }
    }

    /** The saved `0x8100` commands, or null when the bitmap is not read yet. */
    fun commands(context: Context): Set<Int>? {
        val saved = prefs(context).getString(KEY_COMMANDS, null) ?: return null
        return saved.split(',').mapNotNull { it.toIntOrNull() }.toSet()
    }

    /** The saved `0x810D` reply, or null when no reply is saved yet. */
    fun reply(context: Context): Map<Int, Int>? {
        val saved = prefs(context).getString(KEY_FEATURES, null).orEmpty()
        if (saved.isEmpty()) return null
        return saved.split(',').mapNotNull { e ->
            val k = e.substringBefore('=').toIntOrNull()
            val v = e.substringAfter('=', "").toIntOrNull()
            if (k != null && v != null) k to v else null
        }.toMap()
    }

    /** The game mode switch: `0x28` on buds with game sound types, else `0x06`. */
    fun gameModeId(context: Context) = RowRules.gameModeId(commands(context), ModelCatalog.current(context)?.json)

    /** The buds listed [id] in their last `0x810D` reply. Nothing read yet means no. */
    fun hasFeature(context: Context, id: Int): Boolean = reply(context)?.containsKey(id) == true

    fun save(context: Context, commands: Set<Int>) {
        prefs(context).edit().putString(KEY_COMMANDS, commands.sorted().joinToString(",")).apply()
    }

    private fun prefs(context: Context) = context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
}
