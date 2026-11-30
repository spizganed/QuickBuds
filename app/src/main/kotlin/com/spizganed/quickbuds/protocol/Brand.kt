package com.spizganed.quickbuds.protocol

import android.content.Context
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * Who made the buds: picks the driver before any frame goes out. The brand table is in the core
 * (`core/src/driver.rs`, `Brand`): this class asks it through [RustDriver]. [id] is the core's name of the brand.
 */
enum class Brand(val id: String) {
    OPPO("oppo"),
    SOUNDCORE("soundcore");

    /** The service UUIDs of one connect to these buds, in order, from the ones the buds list ([offered]). */
    fun services(offered: List<String>): List<String> = RustDriver.services(id, offered)

    companion object {
        private const val KEY_LAST = "linkBrand"
        /** The key of the earlier Soundcore-only flag: a phone that has it and no [KEY_LAST] had a Soundcore link. */
        private const val KEY_SOUNDCORE = "soundcoreActive"

        private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)

        /** The brand of the current or last link, kept on disk for the home screen, the widget and the tiles. */
        fun last(c: Context): Brand {
            val p = prefs(c)
            val id = p.getString(KEY_LAST, null) ?: return if (p.getBoolean(KEY_SOUNDCORE, false)) SOUNDCORE else OPPO
            return entries.firstOrNull { it.id == id } ?: OPPO
        }

        /** An OPPO link counts at once; a link of another brand when its driver knows the model. */
        fun setLast(c: Context, brand: Brand) {
            if (prefs(c).getString(KEY_LAST, null) != brand.id) prefs(c).edit().putString(KEY_LAST, brand.id).apply()
        }

        /**
         * The brand of buds from the services the system lists for them and their name. Null when no brand claims
         * them or the core library is missing. A connect then tries OPPO, which has no name rule.
         */
        fun detect(offered: List<String>, name: String?): Brand? =
            RustDriver.detect(offered, name ?: "")?.let { id -> entries.firstOrNull { it.id == id } }
    }
}
