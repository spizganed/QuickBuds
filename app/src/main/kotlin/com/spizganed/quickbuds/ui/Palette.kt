package com.spizganed.quickbuds.ui

import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import android.util.TypedValue
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/**
 * The six colour tokens of one preset.
 *
 * Built-in presets are NOT stored as literals here: their values live once, in
 * values/themes.xml, and are read back from the compiled style (see [PaletteStore.builtIn]).
 * Custom presets exist only at runtime and are stored as JSON.
 */
data class Palette(
    val id: String,
    val name: String,
    val builtIn: Boolean,
    val background: Int,
    val card: Int,
    val accent: Int,
    val text: Int,
    val textSecondary: Int,
    val outline: Int,
    /** Glass style: the surfaces are translucent whites over the gradient window ([ThemeRes.glassify]). */
    val glass: Boolean = false,
    /** Glass in light mode: dark text over a light gradient ([ThemeRes.glassify]). */
    val glassLight: Boolean = false
) {
    val isLight get() = if (glass) glassLight else luminance(background) > 0.5

    /** Glass: the ink the surfaces, tracks and rims are drawn in: white on dark, deep blue-black on light. */
    val ink: Int get() = if (glassLight) 0xFF14152B.toInt() else Color.WHITE

    /** The six tokens in display order, for swatches and the colour editor. */
    val tokens get() = intArrayOf(background, card, accent, text, textSecondary, outline)

    fun withToken(index: Int, color: Int): Palette = when (index) {
        0 -> copy(background = color)
        1 -> copy(card = color)
        2 -> copy(accent = color)
        3 -> copy(text = color)
        4 -> copy(textSecondary = color)
        else -> copy(outline = color)
    }

    // ---- Derived colours: computed, never user-editable ----

    /**
     * Label on an accent fill: the lighter of text / background when it reaches 3:1 (WCAG for
     * large text and icons), else whichever reads better. A plain "better" rule put black labels
     * on pure red (#FF0000: black 5.3, white 4.0), which reads as a mistake.
     */
    val onAccent: Int get() {
        if (glass) return glassOnAccent(accent)   // the background is transparent there
        val (light, dark) = if (luminance(text) > luminance(background)) text to background else background to text
        return if (contrast(light, accent) >= 3.0 || contrast(light, accent) >= contrast(dark, accent)) light else dark
    }

    /** Glass: the label on an accent fill: white when it reads (3:1), else the deep ink, or near-black on a grey accent (the ink's blue looked like a mistake there). */
    private fun glassOnAccent(a: Int): Int {
        if (contrast(Color.WHITE, a) >= 3.0) return Color.WHITE
        val hsv = FloatArray(3).also { Color.colorToHSV(a, it) }
        return if (hsv[1] < 0.1f) 0xFF1A1A1A.toInt() else 0xFF14152B.toInt()
    }

    /**
     * Toggle track in a preset's preview: outline, lightened a little on dark themes (mockup #2E2E30 -> #3A3A3C). On a
     * light theme the outline is too faint to hold a white thumb, so it is darkened toward text.
     */
    val track get() = if (isLight) blend(outline, text, 0.14f) else blend(outline, text, 0.06f)

    /** Disabled / empty elements: empty ring, placeholder glyphs. */
    val disabled get() = withAlpha(textSecondary, 0.5f)

    /** Background of an expanded row. */
    val expanded get() = blend(card, text, 0.05f)

    /**
     * Material style: a card's tonal surface (M3 surface container), the card tinted by the accent.
     * A black card (OLED Black) is also lifted toward the text, or the cards vanish into the page.
     */
    val container get() = if (glass) (if (glassLight) 0x80FFFFFF.toInt() else GLASS_FILL) else blend(blend(card, text, if (!isLight && luminance(card) < 0.005) 0.09f else 0f), accent, if (isLight) 0.05f else 0.08f)

    /** Material style: a selected element's fill (M3 secondary container); its label is [text]. */
    val tonal get() = if (glass) withAlpha(accent, 0.4f) else blend(container, accent, if (isLight) 0.18f else 0.28f)

    fun toJson(): JSONObject = JSONObject()
        .put("id", id).put("name", name)
        .put("background", background).put("card", card).put("accent", accent)
        .put("text", text).put("textSecondary", textSecondary).put("outline", outline)

    /**
     * A preset has solid colours. Up to 7.0.0 a new preset made in the Glass style stored Glass's see-through ones: no background,
     * and a card, text and outline to lay over it. The page is the light or dark built-in's, to suit the text.
     */
    fun opaque(): Palette {
        val solid = { c: Int -> c ushr 24 == 0xFF }
        if (tokens.all(solid)) return this
        val darkText = ((text shr 16 and 0xFF) + (text shr 8 and 0xFF) + (text and 0xFF)) / 3 < 128
        val page = over(background, if (darkText) 0xFFECECF0.toInt() else 0xFF121214.toInt())
        return copy(background = page, card = over(card, page), accent = over(accent, page), text = over(text, page),
            textSecondary = over(textSecondary, page), outline = over(outline, page))
    }

    companion object {
        /** [top] laid over the solid colour [under]. */
        private fun over(top: Int, under: Int): Int {
            val a = top ushr 24
            fun ch(shift: Int) = ((top shr shift and 0xFF) * a + (under shr shift and 0xFF) * (255 - a) + 127) / 255 shl shift
            return (0xFF shl 24) or ch(16) or ch(8) or ch(0)
        }

        /** Glass: a surface (white at 10%) and a selected surface (white at 22%). */
        const val GLASS_FILL = 0x1AFFFFFF
        const val GLASS_SELECTED = 0x38FFFFFF
        fun fromJson(o: JSONObject) = Palette(
            o.getString("id"), o.getString("name"), false,
            o.getInt("background"), o.getInt("card"), o.getInt("accent"),
            o.getInt("text"), o.getInt("textSecondary"), o.getInt("outline")
        ).opaque()

        /** WCAG 2 relative luminance. */
        fun luminance(c: Int): Double {
            fun ch(v: Int): Double {
                val s = v / 255.0
                return if (s <= 0.03928) s / 12.92 else ((s + 0.055) / 1.055).pow(2.4)
            }
            return 0.2126 * ch(Color.red(c)) + 0.7152 * ch(Color.green(c)) + 0.0722 * ch(Color.blue(c))
        }

        /** WCAG 2 contrast ratio, 1..21. */
        fun contrast(a: Int, b: Int): Double {
            val la = luminance(a); val lb = luminance(b)
            return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
        }

        /** Alpha included, so a translucent glass surface keeps its alpha when it is blended. */
        fun blend(from: Int, to: Int, t: Float): Int = Color.argb(
            (Color.alpha(from) + (Color.alpha(to) - Color.alpha(from)) * t).toInt(),
            (Color.red(from) + (Color.red(to) - Color.red(from)) * t).toInt(),
            (Color.green(from) + (Color.green(to) - Color.green(from)) * t).toInt(),
            (Color.blue(from) + (Color.blue(to) - Color.blue(from)) * t).toInt()
        )

        fun withAlpha(c: Int, a: Float): Int = (c and 0x00FFFFFF) or ((a * 255).toInt() shl 24)
    }
}

/**
 * Stores the custom presets (at most [MAX_CUSTOM]) and the active preset id, in the one
 * prefs file ([ThemeRes.PREFS_NAME]).
 */
object PaletteStore {
    const val OLED = "oled"
    const val DARK = "dark"
    const val WHITE = "white"
    const val MAX_CUSTOM = 3

    private const val KEY_ACTIVE = "paletteActive"
    private const val KEY_CUSTOM = "paletteCustom"
    private const val KEY_ACCENT = "paletteAccent_"
    private const val KEY_ACCENT_LAST = "paletteAccentLast"
    /** Match system: White in light mode, [KEY_AUTO_DARK] in dark mode. */
    private const val KEY_AUTO = "paletteAuto"
    private const val KEY_AUTO_DARK = "paletteAutoDark"
    /** The pre-preset theme index (0 OLED, 1 Dark, 2 Light), migrated once. */
    private const val KEY_THEME_INT = "theme"
    private const val KEY_WALLPAPER = "paletteWallpaper"

    /** Wallpaper colours exist on Android 12+ (the system's tonal palettes). */
    fun wallpaperSupported() = android.os.Build.VERSION.SDK_INT >= 31

    /**
     * Wallpaper colours: the built-in presets take the system's tonal palettes, accent included.
     * A custom preset is the other colour source: picking one turns this off, and turning this on
     * leaves the custom preset for Match system.
     */
    fun wallpaper(c: Context) = wallpaperSupported() && prefs(c).getBoolean(KEY_WALLPAPER, false)

    fun setWallpaper(c: Context, on: Boolean) {
        val edit = prefs(c).edit().putBoolean(KEY_WALLPAPER, on)
        if (on && activeId(c) !in builtInIds()) edit.putBoolean(KEY_AUTO, true)
        edit.apply()
        ThemeRes.invalidate()
        com.spizganed.quickbuds.widget.AncWidgetProvider.refreshAll(c)
    }

    /**
     * A built-in preset's six tokens from the wallpaper (M3 tonal roles). Each keeps its own base:
     * OLED Black stays true black, Classic Dark dark, White light.
     */
    @android.annotation.TargetApi(31)
    private fun wallpaperTokens(c: Context, id: String): IntArray {
        fun s(res: Int) = c.getColor(res)
        return when (id) {
            WHITE -> intArrayOf(
                s(android.R.color.system_neutral2_50), s(android.R.color.system_neutral1_10), s(android.R.color.system_accent1_600),
                s(android.R.color.system_neutral1_900), s(android.R.color.system_neutral2_700), s(android.R.color.system_neutral2_200))
            DARK -> intArrayOf(
                s(android.R.color.system_neutral1_900), s(android.R.color.system_neutral1_800), s(android.R.color.system_accent1_200),
                s(android.R.color.system_neutral1_50), s(android.R.color.system_neutral2_200), s(android.R.color.system_neutral2_700))
            else -> intArrayOf(
                Color.BLACK, Color.BLACK, s(android.R.color.system_accent1_200),
                s(android.R.color.system_neutral1_50), s(android.R.color.system_neutral2_200), s(android.R.color.system_neutral2_800))
        }
    }

    /** Changes when the wallpaper's colours change, so a cached palette can tell it is stale. */
    fun wallpaperKey(c: Context): Int = if (wallpaper(c)) c.applicationContext.getColor(android.R.color.system_accent1_500) else 0

    private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).also { defaults(it) }

    @Volatile private var defaultsChecked = false

    /**
     * A new install starts with Match system and wallpaper colours on, so the
     * app looks like the phone. An install that ever picked a preset keeps its own choices.
     */
    private fun defaults(p: android.content.SharedPreferences) {
        if (defaultsChecked) return
        defaultsChecked = true
        if (p.contains(KEY_ACTIVE) || p.contains(KEY_THEME_INT) || p.contains(KEY_AUTO)) return
        p.edit().putString(KEY_ACTIVE, OLED).putBoolean(KEY_AUTO, true).putBoolean(KEY_WALLPAPER, true).apply()
    }

    fun builtInIds() = listOf(OLED, DARK, WHITE)

    fun activeId(c: Context): String {
        val p = prefs(c)
        if (p.getBoolean(KEY_AUTO, false)) return if (systemLight(c)) WHITE else autoDark(c)
        p.getString(KEY_ACTIVE, null)?.let { return it }
        val migrated = when (p.getInt(KEY_THEME_INT, 0)) { 1 -> DARK; 2 -> WHITE; else -> OLED }
        p.edit().putString(KEY_ACTIVE, migrated).remove(KEY_THEME_INT).apply()
        return migrated
    }

    /** The system's own light / dark setting, read from the application so it follows a change. */
    fun systemLight(c: Context) = (c.applicationContext.resources.configuration.uiMode and
        Configuration.UI_MODE_NIGHT_MASK) != Configuration.UI_MODE_NIGHT_YES

    fun auto(c: Context) = prefs(c).getBoolean(KEY_AUTO, false)

    /** The dark built-in Match system uses: OLED Black or Classic Dark. */
    fun autoDark(c: Context) = prefs(c).getString(KEY_AUTO_DARK, null)?.takeIf { it == DARK } ?: OLED

    /** Turning it on keeps the current dark built-in as the dark half; off keeps what shows now. */
    fun setAuto(c: Context, on: Boolean) {
        val current = activeId(c)
        prefs(c).edit().apply {
            if (on && current == DARK) putString(KEY_AUTO_DARK, DARK)
            if (!on) putString(KEY_ACTIVE, current)
            putBoolean(KEY_AUTO, on)
        }.apply()
        ThemeRes.invalidate()
        com.spizganed.quickbuds.widget.AncWidgetProvider.refreshAll(c)
    }

    /**
     * Picks a preset. Under Match system a dark built-in becomes its dark half; any other pick
     * (White, a custom preset) turns Match system off. A custom preset also turns wallpaper colours off.
     */
    fun setActive(c: Context, id: String) {
        val edit = prefs(c).edit()
        if (id !in builtInIds()) edit.putBoolean(KEY_WALLPAPER, false)
        if (auto(c) && (id == OLED || id == DARK)) edit.putString(KEY_AUTO_DARK, id)
        else edit.putBoolean(KEY_AUTO, false).putString(KEY_ACTIVE, id)
        edit.apply()
        ThemeRes.invalidate()
        com.spizganed.quickbuds.widget.AncWidgetProvider.refreshAll(c)
    }

    /** The active preset. A dangling custom id (deleted preset) falls back to OLED Black. */
    fun active(c: Context): Palette {
        val id = activeId(c)
        if (id in builtInIds()) return builtIn(c, id)
        return custom(c).firstOrNull { it.id == id } ?: builtIn(c, OLED)
    }

    /** Reads a built-in preset from its compiled style, so its values live only in themes.xml. */
    fun builtIn(c: Context, id: String): Palette {
        // Resolved attribute by attribute: obtainStyledAttributes() needs a sorted id array.
        val theme = c.resources.newTheme().apply { applyStyle(ThemeRes.styleFor(id), true) }
        val tv = TypedValue()
        val t = if (wallpaper(c)) wallpaperTokens(c.applicationContext, id).toList()
            else ThemeRes.TOKEN_ATTRS.map { theme.resolveAttribute(it, tv, true); tv.data }
        // Wallpaper colours replace the user's accent too: the override would hide them on OLED Black.
        val accent = if (wallpaper(c)) t[2] else accentOverride(c, id) ?: t[2]
        return Palette(id, ThemeRes.builtInName(c, id), true, t[0], t[1], accent, t[3], t[4], t[5])
    }

    /** The user's accent for a built-in preset, or null for the style's own. */
    fun accentOverride(c: Context, id: String): Int? {
        val p = prefs(c)
        // The last accent the user set follows them across the built-in themes; a theme's own override is the fallback.
        if (p.contains(KEY_ACCENT_LAST)) return p.getInt(KEY_ACCENT_LAST, 0)
        val key = KEY_ACCENT + id
        return if (p.contains(key)) p.getInt(key, 0) else null
    }

    /** Sets a built-in preset's accent; null (or the style's own value) removes the override. */
    fun setAccentOverride(c: Context, id: String, color: Int?) {
        val key = KEY_ACCENT + id
        prefs(c).edit().remove(key).remove(KEY_ACCENT_LAST).apply()
        // Read after the removal, so this is the style's own accent.
        val styleAccent = builtIn(c, id).accent
        if (color != null && color != styleAccent) prefs(c).edit().putInt(key, color).putInt(KEY_ACCENT_LAST, color).apply()
        ThemeRes.invalidate()
        com.spizganed.quickbuds.widget.AncWidgetProvider.refreshAll(c)
    }

    fun custom(c: Context): List<Palette> {
        val raw = prefs(c).getString(KEY_CUSTOM, null) ?: return emptyList()
        return try {
            val arr = JSONArray(raw)
            (0 until arr.length()).map { Palette.fromJson(arr.getJSONObject(it)) }
        } catch (e: Exception) {
            com.spizganed.quickbuds.bluetooth.PacketLogger.error("custom palettes", e)
            emptyList()
        }
    }

    /** Inserts or replaces [p] by id. Returns false when that would exceed [MAX_CUSTOM]. */
    fun saveCustom(c: Context, p: Palette): Boolean {
        val list = custom(c).toMutableList()
        val i = list.indexOfFirst { it.id == p.id }
        if (i >= 0) list[i] = p else if (list.size >= MAX_CUSTOM) return false else list.add(p)
        write(c, list)
        return true
    }

    /** Deletes a custom preset; if it was active, OLED Black takes over. */
    fun deleteCustom(c: Context, id: String) {
        write(c, custom(c).filterNot { it.id == id })
        if (activeId(c) == id) setActive(c, OLED)
    }

    private fun write(c: Context, list: List<Palette>) {
        val arr = JSONArray()
        list.forEach { arr.put(it.toJson()) }
        prefs(c).edit().putString(KEY_CUSTOM, arr.toString()).apply()
        ThemeRes.invalidate()
        com.spizganed.quickbuds.widget.AncWidgetProvider.refreshAll(c)
    }
}
