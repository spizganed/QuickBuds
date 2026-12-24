package com.spizganed.quickbuds.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.net.Uri
import android.util.Log
import android.view.View
import android.widget.RemoteViews
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.ui.BudsStatusView
import com.spizganed.quickbuds.ui.MainActivity
import com.spizganed.quickbuds.ui.Palette
import com.spizganed.quickbuds.ui.Rows
import com.spizganed.quickbuds.ui.GlassArt
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * The home-screen widgets. One provider per size, so each
 * has its own picker entry and cell size, and the old class names keep placed widgets alive:
 *
 *  - [BatteryOnlyWidgetProvider] 2x2, battery page only
 *  - [BatteryStripWidgetProvider] 3x1, battery strip, resizes to a column
 *  - [ControlsWidgetProvider]    2x2, controls page only
 *  - [AncWidgetProvider]         4x2, three battery panels in a row, and controls
 *
 * Every widget is resizable: [fit] picks a [Shape] for the size, the pages or a one-row or one-column layout that
 * shows battery and controls at once. A widget with a controls page has a setup screen ([WidgetSetupActivity]) for its buttons.
 *
 * Drawn in the ACTIVE palette at update time: white shapes tinted with ImageView.setColorFilter
 * (every API level) and ring bitmaps drawn here. Disconnected, every size shows only the main
 * screen's Connect chip. The mode list is a ViewFlipper child, opened and closed by
 * [WidgetActionReceiver] (stamp in [WidgetSettings]); it never opens an Activity.
 *
 * The two-page widgets keep their page per widget id and swap it on a double tap. The
 * pages slide (`w_slide0` battery on the left, `w_slide1` controls on the right); the level picker slides over them (`w_pages`).
 */
open class QuickBudsWidget(private val kind: Kind) : AppWidgetProvider() {

    /**
     * The provider. BATTERY and CONTROLS double as the page names ([WidgetSettings.page]).
     * [fixed]: the one page a single-page widget shows; null for the two-page widgets.
     */
    enum class Kind(val fixed: Kind? = null) {
        BATTERY, CONTROLS, COMBINED, BATTERY_ONLY(BATTERY), BATTERY_RINGS(BATTERY);

        /** The page shown; CONTROLS is a single-page widget too (its own [fixed] would be a forward reference). */
        val page get() = if (this == CONTROLS) CONTROLS else fixed
    }

    /**
     * A widget's arrangement at its current size ([fit]). The PAGES shapes: battery and controls are two pages on the
     * two-page widgets. S: three rings in a triangle, buttons in a 2x2 grid. M: both in one row. W: rings in a row,
     * buttons in a grid. The others show both at once.
     */
    enum class Shape(private val nothing: Int, private val material: Int, val paged: Boolean = false) {
        PAGES_S(R.layout.widget_pages_n, R.layout.widget_pages_md, paged = true),
        PAGES_M(R.layout.widget_pages_m_n, R.layout.widget_pages_m_md, paged = true),
        PAGES_W(R.layout.widget_pages_w_n, R.layout.widget_pages_w_md, paged = true),
        STRIP(R.layout.widget_strip_n, R.layout.widget_strip_md),
        COLUMN(R.layout.widget_column_n, R.layout.widget_column_md),
        LIST(R.layout.widget_list_n, R.layout.widget_list_md);

        /** The layout for the chosen style ([WidgetSettings.nothingStyle]); Glass takes Material's. */
        fun layout(c: Context) = if (WidgetSettings.nothingStyle(c)) nothing else material
    }

    /**
     * [shape] at the widget's size. Sizes in dp: [ring] and [font] (the number; 0: the layout's own size); [tiles] control
     * tiles shown, each [tileW] x [tileH]; [units] battery panels shown (0, 2 buds, or 3 with the case). [bare]: rings
     * only, no number and no panel. [vPad]: the controls page's extra space above and below, which caps the tile height.
     * [pagePad]: the space above and below the triangle, which centres it.
     */
    class Fit(val shape: Shape, val ring: Float = 0f, val font: Float = 0f, val tiles: Int = 4, val units: Int = 3, val tileW: Float = 0f, val tileH: Float = 99f, val bare: Boolean = false, val vPad: Float = 0f, val pagePad: Float = 0f)

    override fun onUpdate(context: Context, mgr: AppWidgetManager, ids: IntArray) {
        for (id in ids) update(context, mgr, id, kind, force = true)
    }

    /** Resized or first sized: the layout and every size follow the real size ([fit]). */
    override fun onAppWidgetOptionsChanged(context: Context, mgr: AppWidgetManager, id: Int, options: android.os.Bundle) {
        update(context, mgr, id, kind, force = true)
    }

    override fun onDeleted(context: Context, ids: IntArray) {
        for (id in ids) WidgetSettings.forget(context, id)
    }

    /** A button's view ids: the tappable frame, its fill and stroke, its icon and its text. */
    private class Btn(val root: Int, val bg: Int, val stroke: Int, val icon: Int, val label: Int)

    companion object {

        /** The kind of widget [id], from its provider; null for an unknown id. */
        fun kindOf(c: Context, id: Int): Kind? {
            val cls = AppWidgetManager.getInstance(c).getAppWidgetInfo(id)?.provider?.className ?: return null
            return providers.firstOrNull { it.first.name == cls }?.second
        }

        private val providers = listOf(
            BatteryOnlyWidgetProvider::class.java to Kind.BATTERY_ONLY,
            BatteryStripWidgetProvider::class.java to Kind.BATTERY_RINGS,
            ControlsWidgetProvider::class.java to Kind.CONTROLS,
            NoiseCycleWidgetProvider::class.java to Kind.CONTROLS,
            AncWidgetProvider::class.java to Kind.COMBINED
        )

        private val CONN = Btn(R.id.w_conn, R.id.w_conn_bg, R.id.w_conn_stroke, R.id.w_conn_dot, R.id.w_conn_text)
        /** Connect on a widget narrower than the 2x2's minimum (the 1x1): a flat icon over text on the widget's own box, with no chip (issue 75). */
        private val CONNV = Btn(R.id.w_connv, 0, 0, R.id.w_connv_dot, R.id.w_connv_text)
        private const val COMPACT_DP = 110

        /** The Glass chip's view ids: its capsule bitmap, its dot and its label. It has its own size (44dp), so it needs its own views. */
        private class GlassBtn(val root: Int, val bg: Int, val dot: Int, val label: Int)
        private val GCON = GlassBtn(R.id.w_gconn, R.id.w_gconn_bg, R.id.w_gconn_dot, R.id.w_gconn_text)

        /** The Connect chip's look, one per style: Glass the app's pill, Material a tonal fill, Pixel art a dashed outline. */
        private enum class ConnStyle { GLASS, MATERIAL, PIXEL }

        /**
         * The chip's one text size: 14sp when the widget is narrower than 175dp, 18sp above it.
         * "Connecting…" at 18sp needs about 169dp with the chip's padding, so a 2x2 uses 14sp and never
         * ellipsizes. An unknown width takes the safe small size.
         */
        private fun connTextSp(c: Context, id: Int): Float {
            val w = AppWidgetManager.getInstance(c).getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
            return if (w >= 175) 18f else 14f
        }

        private fun isCompact(c: Context, id: Int): Boolean {
            val w = AppWidgetManager.getInstance(c).getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
            return w in 1 until COMPACT_DP
        }

        private fun connStyle(c: Context, p: Palette) = when {
            p.glass -> ConnStyle.GLASS
            WidgetSettings.nothingStyle(c) -> ConnStyle.PIXEL
            else -> ConnStyle.MATERIAL
        }

        private val CELLS = listOf(
            Btn(R.id.w_cell0, R.id.w_cell0_bg, R.id.w_cell0_stroke, R.id.w_cell0_icon, R.id.w_cell0_label),
            Btn(R.id.w_cell1, R.id.w_cell1_bg, R.id.w_cell1_stroke, R.id.w_cell1_icon, R.id.w_cell1_label),
            Btn(R.id.w_cell2, R.id.w_cell2_bg, R.id.w_cell2_stroke, R.id.w_cell2_icon, R.id.w_cell2_label),
            Btn(R.id.w_cell3, R.id.w_cell3_bg, R.id.w_cell3_stroke, R.id.w_cell3_icon, R.id.w_cell3_label),
            Btn(R.id.w_cell4, R.id.w_cell4_bg, R.id.w_cell4_stroke, R.id.w_cell4_icon, R.id.w_cell4_label),
            Btn(R.id.w_cell5, R.id.w_cell5_bg, R.id.w_cell5_stroke, R.id.w_cell5_icon, R.id.w_cell5_label)
        )

        /** The controls page's quick buttons: ANC, T, A, LL ([controls]). */
        private val QUICK = listOf(
            Btn(R.id.w_q0, R.id.w_q0_bg, R.id.w_q0_stroke, R.id.w_q0_icon, R.id.w_q0_label),
            Btn(R.id.w_q1, R.id.w_q1_bg, R.id.w_q1_stroke, R.id.w_q1_icon, R.id.w_q1_label),
            Btn(R.id.w_q2, R.id.w_q2_bg, R.id.w_q2_stroke, R.id.w_q2_icon, R.id.w_q2_label),
            Btn(R.id.w_q3, R.id.w_q3_bg, R.id.w_q3_stroke, R.id.w_q3_icon, R.id.w_q3_label)
        )

        /** Button 0 with its second content. */
        private val QUICK0_B = Btn(R.id.w_q0, R.id.w_q0_bg, R.id.w_q0_stroke, R.id.w_r0_icon, R.id.w_r0_label)

        private val FRAME_VIEWS = intArrayOf(
            R.id.w_f0, R.id.w_f1, R.id.w_f2, R.id.w_f3, R.id.w_f4, R.id.w_f5, R.id.w_f6, R.id.w_f7, R.id.w_f8,
            R.id.w_f9, R.id.w_f10, R.id.w_f11, R.id.w_f12, R.id.w_f13, R.id.w_f14, R.id.w_f15, R.id.w_f16, R.id.w_f17,
            R.id.w_f18, R.id.w_f19, R.id.w_f20, R.id.w_f21, R.id.w_f22, R.id.w_f23, R.id.w_f24, R.id.w_f25, R.id.w_f26,
            R.id.w_f27, R.id.w_f28, R.id.w_f29, R.id.w_f30, R.id.w_f31, R.id.w_f32, R.id.w_f33, R.id.w_f34, R.id.w_f35,
            // The holds of the last picture.
            R.id.w_hold0, R.id.w_hold1, R.id.w_hold2, R.id.w_hold3, R.id.w_hold4, R.id.w_hold5, R.id.w_hold6, R.id.w_hold7)

        /** The box over each ring for its frames ([sweep]). */
        private val FRAMES = intArrayOf(R.id.w_frames_left, R.id.w_frames_case, R.id.w_frames_right)

        /** Battery panel frames per slot (0 left, 1 case, 2 right). */
        private val PANEL_ROOTS = intArrayOf(R.id.w_panel_left, R.id.w_panel_case, R.id.w_panel_right)

        /** Battery panel ids per slot (0 left, 1 case, 2 right): panel fill, ring, percentage, label, outline. */
        private val PANELS = listOf(
            intArrayOf(R.id.w_panel_left_bg, R.id.w_ring_left, R.id.w_pct_left, R.id.w_label_left, R.id.w_panel_left_stroke),
            intArrayOf(R.id.w_panel_case_bg, R.id.w_ring_case, R.id.w_pct_case, R.id.w_label_case, R.id.w_panel_case_stroke),
            intArrayOf(R.id.w_panel_right_bg, R.id.w_ring_right, R.id.w_pct_right, R.id.w_label_right, R.id.w_panel_right_stroke)
        )

        /** Repaints every placed widget of every size: state, palette or settings changed. */
        fun refreshAll(context: Context) {
            // The first levels after a connect start the fill-in sweep.
            if (awaitLevels) {
                val st = WidgetStateStore.read(context)
                if (st.leftBattery >= 0 || st.caseBattery >= 0 || st.rightBattery >= 0) { awaitLevels = false; return sweep(context, true, null) }
            }
            LiveTileService.refresh(context)
            val mgr = AppWidgetManager.getInstance(context)
            for ((cls, kind) in providers) {
                for (id in mgr.getAppWidgetIds(ComponentName(context, cls))) update(context, mgr, id, kind)
            }
        }

        /**
         * ViewFlipper.setDisplayedChild replays its animation even for the child already shown, and
         * the service resends the whole cached views to the host on every update (partial ones too),
         * so sending it each time made every refresh flash. Each child's visibility is set directly
         * instead (no animation, right after a host re-inflation too); setDisplayedChild goes out
         * only in the update that changes that flipper's child: `w_slide0` / `w_slide1` slide the pages,
         * `w_pages` fades the mode list in and out. Shown child: 0 battery, 1 controls, 2 list.
         */
        /** What each widget last showed: an update that would draw the same is not sent (a resend made the widget blink). */
        private val lastSig = java.util.concurrent.ConcurrentHashMap<Int, String>()

        private fun update(context: Context, mgr: AppWidgetManager, id: Int, declared: Kind, force: Boolean = false) {
            val kind = declared
            // A throw here would leave the host showing "Can't load widget" with no trace.
            try {
                val fit = fit(context, kind, id)
                // The launcher plays the rings now; the update at the end shows the rest.
                if (sweeping && kind != Kind.CONTROLS) return
                val st = WidgetStateStore.read(context)
                // The Connect chip shows only while disconnected. A connect from the kept sleep state (unlock) must not resend every tick: each resend flashes.
                val chipLoad = if (st.connected) "" else "$connecting $connectTick"
                val sig = listOf(kind, fit.shape, fit.ring, fit.tiles, fit.units, fit.vPad, fit.pagePad, st, WidgetSettings.palette(context).tokens.toList(),
                    context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).all.toSortedMap().toString(),
                    chipLoad, awaitLevels).joinToString("|")
                if (!force && lastSig[id] == sig) return
                lastSig[id] = sig
                // A running glide ends with a full update, which shows what changed meanwhile.
                if (glides.containsKey(id)) return
                if (startGlide(context, kind, id, fit, st)) return
                val (v, child) = build(context, WidgetStateStore.read(context), kind, id, fit)
                send(context, mgr, id, fit, v, child)
            } catch (t: Throwable) {
                Log.e("BudsWidget", "update failed for $kind #$id", t)
            }
        }

        private fun send(context: Context, mgr: AppWidgetManager, id: Int, fit: Fit, v: RemoteViews, child: Int) {
            if (child >= 0) {
                val prev = WidgetSettings.shownChild(context, id)
                show(v, fit, prev, child)
                if (prev != child) WidgetSettings.setShownChild(context, id, child)
            }
            mgr.updateAppWidget(id, v)
        }

        /** Sets which page of [v] shows; the flippers slide only when [child] differs from [prev]. */
        private fun show(v: RemoteViews, fit: Fit, prev: Int, child: Int) {
            // The list opens from the controls page, so under it the slide shows controls.
            val outer = if (child == 2) 1 else 0
            val inner = if (child == 2) 1 else child
            if (prev < 0 || (prev == 2) != (child == 2)) v.setDisplayedChild(R.id.w_pages, outer)
            v.setViewVisibility(R.id.w_content, if (outer == 0) View.VISIBLE else View.GONE)
            v.setViewVisibility(R.id.w_page2, if (outer == 1) View.VISIBLE else View.GONE)
            // The sized shapes have no pages: battery and controls show together.
            if (!fit.shape.paged) return
            // One flipper per page (child 1 = the page, 0 = empty), so battery moves on the left, controls on the right.
            if (prev < 0 || (if (prev == 2) 1 else prev) != inner) {
                v.setDisplayedChild(R.id.w_slide0, if (inner == 0) 1 else 0)
                v.setDisplayedChild(R.id.w_slide1, if (inner == 1) 1 else 0)
            }
            v.setViewVisibility(R.id.w_page0, if (inner == 0) View.VISIBLE else View.GONE)
            v.setViewVisibility(R.id.w_page1, if (inner == 1) View.VISIBLE else View.GONE)
        }

        /**
         * A change of the lit button on screen. The highlight moves from button [from] to [to] (-1: it grows or shrinks in place), on
         * the level picker ([list]) or the controls page. It draws [state] to its end; a pick meanwhile gets its own glide after it.
         */
        private class Glide(val state: WidgetStateStore.State, val list: Boolean, val from: Int, val to: Int) {
            /** Past the middle: the texts and icons take their new colours. */
            var half = false
            /** The content colour of button [i], which has no fill of its own while the highlight moves; null: not part of it. */
            fun lit(i: Int): Boolean? = if (i == to) half else if (i == from) !half else null
        }

        /** The launcher's own move of a highlight: 300 ms (LayoutTransition), after the frames it needs to place it first. */
        private const val GLIDE_WAIT_MS = 40L
        private const val GLIDE_MS = 300L
        /** Which of button 0's two contents shows, per widget: a new mode of a one-button widget goes into the other one. */
        private val content0 = java.util.concurrent.ConcurrentHashMap<Int, Int>()
        private val glides = java.util.concurrent.ConcurrentHashMap<Int, Glide>()
        /** The lit buttons and the noise mode each widget last showed. */
        private val lastLit = java.util.concurrent.ConcurrentHashMap<Int, Pair<Set<Int>, String>>()
        private val NOISE_KEYS = setOf("anc", "trans", "adapt", "off", "cycle")

        private fun isLit(context: Context, state: WidgetStateStore.State, key: String): Boolean {
            val mode = WidgetSettings.modeOf(context, state.shownAnc).key
            return when (key) {
                "anc" -> WidgetSettings.ancPicker(context).any { it.key == mode }
                "trans", "adapt", "off" -> mode == key
                "cycle" -> mode != "off"
                "ll" -> state.gameMode
                "app" -> false
                else -> WidgetSettings.featureOn(context, WidgetSettings.FEATURE_BUTTONS.getValue(key))
            }
        }

        /** Every update that draws [state]'s buttons notes them, so the next glide starts from what shows. Returns the last note. */
        private fun noteLit(context: Context, id: Int, state: WidgetStateStore.State): Pair<Set<Int>, String>? {
            val keys = WidgetSettings.buttons(context, id)
            return lastLit.put(id, keys.indices.filter { isLit(context, state, keys[it]) }.toSet() to WidgetSettings.modeOf(context, state.shownAnc).key)
        }

        /** Starts a glide when the lit button changed since the last update of a widget whose buttons show now. */
        private fun startGlide(context: Context, kind: Kind, id: Int, fit: Fit, state: WidgetStateStore.State): Boolean {
            val keys = WidgetSettings.buttons(context, id)
            val before = noteLit(context, id, state)
            val (lit, mode) = lastLit.getValue(id)
            val (was, wasMode) = before ?: return false
            val page = kind.page ?: WidgetSettings.page(context, id, Kind.BATTERY)
            val child = if (page == Kind.BATTERY) 0 else 1
            val visible = if (fit.shape.paged) child == 1 else fit.tiles > 0
            if (!state.connected || !visible || WidgetSettings.listOpen(context, id) || WidgetSettings.shownChild(context, id) != child) return false
            fun noise(i: Int) = keys[i] in NOISE_KEYS
            val on = (lit - was).minByOrNull { if (noise(it)) 0 else 1 }
            val off = (was - lit).filter { it in keys.indices }.minByOrNull { if (noise(it)) 0 else 1 }
            // One button: its new mode slides in with the update itself ([controls]).
            if (keys.size == 1 && noise(0)) { if (mode != wasMode) newContent = id; return false }
            if (on == null && off == null) return false
            // Two noise buttons: the highlight travels. Anything else fades in place.
            val travels = on != null && off != null && noise(on) && noise(off)
            return glide(context, kind, id, Glide(state, false, if (on == null || travels) off ?: -1 else -1, on ?: -1), child)
        }

        /** The widget whose next update slides button 0's new content in. */
        @Volatile private var newContent = -1

        /** A pick on the open level picker: the highlight glides to [target] first, then the next update closes the list. */
        fun pick(context: Context, id: Int, target: String) {
            val kind = kindOf(context, id) ?: return
            if (WidgetSettings.shownChild(context, id) != 2 || glides.containsKey(id)) return
            val state = WidgetStateStore.read(context)
            val modes = WidgetSettings.ancPicker(context).map { it.key }
            val from = modes.indexOf(WidgetSettings.modeOf(context, state.shownAnc).key)
            val to = modes.indexOf(target)
            if (state.connected && from != to) glide(context.applicationContext, kind, id, Glide(state, true, from, to), 2)
        }

        /**
         * Runs [g]. The launcher does the move: one update puts the highlight on the old button, one gives it the new place, one in the
         * middle gives the texts their new colours, and a full update at the end paints the real fill. So it runs at the screen's own rate.
         */
        private fun glide(context: Context, kind: Kind, id: Int, g: Glide, child: Int): Boolean {
            val app = context.applicationContext
            // The highlight's colour is a background tint, which a widget can set from Android 12.
            if (android.os.Build.VERSION.SDK_INT < 31 || !animates(app)) return false
            val mgr = AppWidgetManager.getInstance(app)
            val fit = fit(app, kind, id)
            glides[id] = g
            val to = if (g.to >= 0) cell(app, kind, id, fit, g.list, g.to) else null
            val from = if (g.from >= 0) cell(app, kind, id, fit, g.list, g.from) else point(to!!, app, kind, id, fit, g.list)
            val box = if (g.list) R.id.w_csel else R.id.w_qsel
            // Each step is timed from the one before: a busy main thread delays the whole glide and does not cut it short.
            fun step(ms: Long, block: () -> Unit) { sweepHandler.postDelayed({ if (glides[id] === g) block() }, ms) }
            fun send(block: (RemoteViews) -> Unit) =
                mgr.partiallyUpdateAppWidget(id, RemoteViews(app.packageName, fit.shape.layout(app)).also(block))
            val v = build(app, g.state, kind, id, fit, g).first
            show(v, fit, child, child)
            place(app, v, box, from)
            v.setViewVisibility(box, View.VISIBLE)
            mgr.updateAppWidget(id, v)
            step(GLIDE_WAIT_MS) {
                send {
                    place(app, it, box, to ?: point(from, app, kind, id, fit, g.list))
                    it.setViewVisibility(if (g.list) R.id.w_csel_go else R.id.w_qsel_go, View.VISIBLE)
                }
                // The move slows down toward its end, so the highlight is past the middle early.
                step(GLIDE_MS / 3) {
                    g.half = true
                    val p = WidgetSettings.palette(app)
                    send {
                        if (g.list) grid(app, it, p, g.state, fit, id, g)
                        else controls(app, it, p, g.state, fit, id, if (kind.page == null) Kind.BATTERY else null, g)
                    }
                    step(GLIDE_MS * 2 / 3 + 20L) { glides.remove(id, g); update(app, mgr, id, kind, force = true) }
                }
            }
            return true
        }

        private fun place(c: Context, v: RemoteViews, box: Int, at: FloatArray) =
            v.setViewPadding(box, ThemeRes.dp(c, at[0]), ThemeRes.dp(c, at[1]), ThemeRes.dp(c, at[2]), ThemeRes.dp(c, at[3]))

        /** The middle of [at], 2dp large: where a highlight grows from or shrinks to. The launcher does not animate a view with no size. */
        private fun point(at: FloatArray, c: Context, kind: Kind, id: Int, fit: Fit, list: Boolean): FloatArray {
            val (w, h) = page(c, kind, id, fit, list)
            val x = (w - at[0] - at[2]) / 2 - 1f; val y = (h - at[1] - at[3]) / 2 - 1f
            return floatArrayOf(at[0] + x, at[1] + y, at[2] + x, at[3] + y)
        }

        /** The buttons' page inside its padding, in dp. */
        private fun page(c: Context, kind: Kind, id: Int, fit: Fit, list: Boolean): Pair<Float, Float> {
            val (w, h) = size(c, kind, id)
            val g = geo(c)
            val dots = if (list || !fit.shape.paged) 0f else 2 * fit.vPad + if (kind.page == null) DOTS_DP else 0f
            return w - 2 * g.side to h - 2 * g.vert - dots
        }

        /**
         * The insets (left, top, right, bottom in dp) of button [i] in its page, from the widget's size: the same rows, columns and gaps
         * as scripts/widget-layouts.py.
         */
        private fun cell(c: Context, kind: Kind, id: Int, fit: Fit, list: Boolean, i: Int): FloatArray {
            val (boxW, boxH) = page(c, kind, id, fit, list)
            var gap = geo(c).gap
            var col = i; var row = 0; var cols: Int; var rows = 1
            if (list) {
                val n = WidgetSettings.ancPicker(c).size
                when (fit.shape) {
                    Shape.STRIP -> cols = n
                    Shape.COLUMN -> { cols = 1; rows = n; col = 0; row = i }
                    else -> { cols = if (fit.shape != Shape.PAGES_M && n <= 4) 2 else 3; rows = if (n > cols) 2 else 1; col = i % cols; row = i / cols }
                }
            } else if (fit.shape.paged) {
                val n = WidgetSettings.buttons(c, id).size
                if (fit.shape == Shape.PAGES_M) cols = n
                else { rows = if (n > 2) 2 else 1; row = i / 2; col = i % 2; cols = if (row == 0) minOf(n, 2) else n - 2 }
            } else {
                // One row or column: the battery panels first.
                gap = 5f
                val units = if (fit.units > 0 && ModelCatalog.profile(c).oneButton) 1 else fit.units
                if (fit.shape == Shape.STRIP) { cols = units + fit.tiles; col = units + i } else { cols = 1; rows = units + fit.tiles; col = 0; row = units + i }
            }
            if (c.resources.configuration.layoutDirection == View.LAYOUT_DIRECTION_RTL) col = cols - 1 - col
            val cw = (boxW - (cols - 1) * gap) / cols
            val ch = (boxH - (rows - 1) * gap) / rows
            val l = col * (cw + gap); val t = row * (ch + gap)
            return floatArrayOf(l, t, boxW - l - cw, boxH - t - ch)
        }

        /** The padding in px (sides, top and bottom) of button 0's content. */
        private fun singlePad(c: Context, fit: Fit): Pair<Int, Int> {
            if (!fit.shape.paged || !WidgetSettings.nothingStyle(c)) return ThemeRes.dp(c, 4f).let { it to it }
            // The dot icon takes the free height: keep it and its label together in the middle of a tall button.
            return ThemeRes.dp(c, 8f) to ThemeRes.dp(c, maxOf(8f, (fit.tileH - 140f) / 2))
        }

        /** A timed animation makes sense: the screen is on and the system does not remove animations. */
        private fun animates(c: Context) = c.getSystemService(android.os.PowerManager::class.java).isInteractive &&
            android.provider.Settings.Global.getFloat(c.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) != 0f

        /** The views and the flipper child to show (-1: the disconnected layout, no flippers); [update] decides whether to send the child. */
        private fun build(context: Context, state: WidgetStateStore.State, provider: Kind, id: Int, fit: Fit, glide: Glide? = null, sweep: Boolean = false): Pair<RemoteViews, Int> {
            val p = WidgetSettings.palette(context)
            val live = state.connected
            // [k]: 1, or 0 while a connect waits for its levels. [sweep]: the first update of a connect or disconnect ([sweep]).
            val k = if (sweep || (live && !awaitLevels)) 1f else 0f
            val ghost = !live && !sweep
            val shown = if (live) state else sweepState ?: state.also { it.leftStatus = -1; it.rightStatus = -1 }

            val page = if (!live) Kind.BATTERY else provider.page ?: WidgetSettings.page(context, id, Kind.BATTERY)
            // A glide on the list keeps it open until the highlight has arrived.
            val list = live && (glide?.list == true || page == Kind.CONTROLS && WidgetSettings.listOpen(context, id))
            val v = RemoteViews(context.packageName, fit.shape.layout(context))
            // The host reapplies an update with the same layout onto the views it has, so switching
            // a flipper's child animates. The flip side: every state set here must be set both ways
            // (visibility, click), or the previous update's sticks.
            val child = if (list) 2 else if (page == Kind.BATTERY) 0 else 1
            boxBg(context, v, p, id)
            // Every tap on a two-page widget carries the other page, so a second tap swaps.
            val other = if (page == Kind.BATTERY) Kind.CONTROLS else Kind.BATTERY
            val swap = if (live && !list && provider.page == null) other else null
            v.setOnClickPendingIntent(R.id.w_root, swap?.let { receiverPI(context, WidgetActions.ACTION_OPEN_APP, id, swap = it) }
                ?: if (!BudsService.backgroundAllowed(context) || (!list && WidgetSettings.tapOpens(context, id))) openAppPI(context) else null)
            // The two-page widgets' dots, in their own strip under the pages: the shown page is a pill in the accent.
            val strip = if (provider.page == null) ThemeRes.dp(context, DOTS_DP) else 0
            // The triangle leaves its bottom corner free for them.
            v.setViewPadding(R.id.w_slide0, 0, 0, 0, if (fit.shape == Shape.PAGES_S) 0 else strip)
            v.setViewPadding(R.id.w_slide1, 0, 0, 0, strip)
            v.setImageViewResource(R.id.w_dot0, if (page == Kind.BATTERY) R.drawable.widget_dot_on else R.drawable.widget_dot)
            v.setImageViewResource(R.id.w_dot1, if (page == Kind.CONTROLS) R.drawable.widget_dot_on else R.drawable.widget_dot)
            v.setViewVisibility(R.id.w_dots, if (live && provider.page == null) View.VISIBLE else View.GONE)
            v.setInt(R.id.w_dot0, "setColorFilter", if (page == Kind.BATTERY) p.accent else dim(p))
            v.setInt(R.id.w_dot1, "setColorFilter", if (page == Kind.CONTROLS) p.accent else dim(p))

            // Disconnected: the Connect chip over the dimmed battery page. Both ways, see above.
            val chip = ghost
            val style = connStyle(context, p)
            // Glass has its own chip (a 44dp capsule); the other styles share the 56dp frame.
            val compact = isCompact(context, id)
            val showGlass = chip && style == ConnStyle.GLASS && !compact
            val showPanel = chip && !showGlass && !compact
            val showCompact = chip && compact
            v.setViewVisibility(CONN.root, if (showPanel) View.VISIBLE else View.GONE)
            v.setViewVisibility(CONNV.root, if (showCompact) View.VISIBLE else View.GONE)
            v.setViewVisibility(GCON.root, if (showGlass) View.VISIBLE else View.GONE)
            if (chip) {
                // Each style has its own Connect button.
                val label = context.getString(if (connecting) R.string.conn_connecting else R.string.conn_action_connect)
                // Loading: the dot pulses until the link is up (or 15 s pass).
                val dot = if (connecting && connectTick % 2 == 0) R.drawable.ic_status_dot_filled else R.drawable.ic_status_dot_empty
                val root = if (showGlass) GCON.root else if (compact) CONNV.root else CONN.root
                val btn = CONN
                val sp = connTextSp(context, id)
                if (compact) {
                    content(context, v, CONNV, p, false, R.drawable.ic_bluetooth, label, 24f, textSp = 11f)
                    // Loading: the icon pulses, as the chip's dot does.
                    v.setInt(CONNV.icon, "setImageAlpha", if (connecting && connectTick % 2 == 0) 110 else 255)
                } else when (style) {
                    ConnStyle.GLASS -> glassChip(context, v, p, label, dot, sp)
                    ConnStyle.MATERIAL -> {
                        // Material: the chip is the widget's only control, so it keeps its tonal fill (with or without the box).
                        paint(context, v, btn, p, true)
                        content(context, v, btn, p, true, dot, label, 12f, 12f / 5, sp)
                    }
                    ConnStyle.PIXEL -> {
                        // Pixel art: the dashed outline, as the other buttons have it.
                        paint(context, v, btn, p, false)
                        content(context, v, btn, p, false, dot, label, 12f, 12f / 5, sp)
                    }
                }
                v.setContentDescription(root, if (connecting) label else context.getString(R.string.conn_off) + ". " + label)
                v.setOnClickPendingIntent(root, if (connecting) null else connectPI(context))
            } else {
                v.setOnClickPendingIntent(CONN.root, null)
                v.setOnClickPendingIntent(CONNV.root, null)
                v.setOnClickPendingIntent(GCON.root, null)
            }

            // Behind the chip: the empty rings, softened and faint (issue 23). While a connect waits for levels the page is blank.
            // It fades in with the sweep. Set both ways.
            // The 1x1 shows only the Connect icon and text.
            v.setFloat(R.id.w_content, "setAlpha", if (ghost) (if (compact) 0f else GHOST_ALPHA) else k)

            // Both pages and the list are filled every time, so the one sliding or fading out still
            // shows current values (a pick's highlight while the list closes).
            if (live) grid(context, v, p, state, fit, id, glide?.takeIf { it.list })
            battery(context, v, p, shown, fit, id, k, ghost)
            if (live && !list) controls(context, v, p, state, fit, id, swap, glide)
            else QUICK.forEach { v.setViewVisibility(it.root, View.GONE) }
            for ((box, img) in listOf(R.id.w_qsel to R.id.w_qsel_img, R.id.w_csel to R.id.w_csel_img)) {
                v.setViewVisibility(box, View.GONE)
                v.setViewVisibility(if (box == R.id.w_qsel) R.id.w_qsel_go else R.id.w_csel_go, View.GONE)
                v.setInt(img, "setBackgroundResource", if (p.glass) R.drawable.widget_pill_sel else if (WidgetSettings.nothingStyle(context)) R.drawable.widget_panel_select_n else R.drawable.widget_panel)
                if (android.os.Build.VERSION.SDK_INT >= 31) v.setColorStateList(img, "setBackgroundTintList",
                    android.content.res.ColorStateList.valueOf(if (p.glass || WidgetSettings.nothingStyle(context)) p.accent else selectedFill(context, p)))
            }
            return v to child
        }

        /** The page dots' strip in dp: the pages end this much higher ([build]). With the page padding, the dots get a gap on both sides. */
        private const val DOTS_DP = 8f

        /**
         * The shape and sizes for widget [id] at its size (portrait: min width, max height).
         * One row high is a STRIP, one cell wide a COLUMN or a LIST; every other size has the pages.
         * Tiles fill the space the battery leaves, in setup order.
         * Falls back to about the provider's own size when the host gives none.
         */
        fun fit(c: Context, kind: Kind, id: Int): Fit {
            val (w, h) = size(c, kind, id)
            val g = geo(c)
            val nothing = WidgetSettings.nothingStyle(c)
            val neck = ModelCatalog.profile(c).oneButton
            val battery = kind != Kind.CONTROLS
            val rings = kind == Kind.BATTERY_RINGS
            val controls = kind != Kind.BATTERY_ONLY && !rings
            val keys = if (controls) WidgetSettings.buttons(c, id).size.coerceAtLeast(1) else 0
            // Mirrors scripts/widget-layouts.py: PP the panel padding, GAP between panels and tiles.
            val pp = if (nothing) 4f else 2f
            val gap = 5f
            val iw = w - 2 * g.side
            val ih = h - 2 * g.vert
            fun num(d: Float) = (d * 0.3f).coerceIn(13f, 36f)
            // A battery panel's height: ring, number line, paddings.
            fun unitH(d: Float) = d + 2f + num(d) * 1.3f + 2 * pp
            // The largest ring whose panel fits [avail] high.
            fun byH(avail: Float): Float { var d = avail; while (d > 16f && unitH(d) > avail) d -= 1f; return d }
            // Three equal rings in a triangle, both buds on top and the case below. The buds' numbers sit beside the case ring's top
            // and the case's number beside it, so the rings take the whole height. A neckband has one ring.
            fun triangle(bare: Boolean): Fit {
                if (neck) return Fit(Shape.PAGES_S, (if (bare) minOf(iw, ih) else minOf(iw, byH(ih))).coerceIn(16f, 120f), if (bare) 0f else num(byH(ih)), bare = bare)
                val d = minOf((iw - gap) / 2, (ih - gap) / 2, 120f).coerceAtLeast(16f)
                val free = (ih - 2 * d).coerceAtLeast(0f)
                return Fit(Shape.PAGES_S, d, if (bare) 0f else num(d), bare = bare, pagePad = (free - minOf(free, num(d) * 1.3f)) / 2)
            }
            // Rings widget: only the three rings and their glyphs, in the arrangement with the largest ring. No number, no panel.
            if (rings) {
                val pad = 2f
                val row = minOf((w - 2 * pad - gap * 2) / 3, h - 2 * pad)
                val col = if (w < 110f) minOf(w - 2 * pad, (h - 2 * pad - gap * 2) / 3) else 0f
                val tri = triangle(bare = true)
                if (tri.ring >= maxOf(row, col) - 2 * pp) return tri
                return Fit(if (col > row) Shape.COLUMN else Shape.STRIP, (maxOf(row, col) - 2 * pp).coerceIn(16f, 120f), 0f, 0, 3, bare = true)
            }
            // The one-row and one-column shapes start below the 2x2's own minimum (110dp), so the pages keep their size.
            if (h < 110f) {
                if (!battery) return Fit(Shape.STRIP, tiles = keys, units = 0, tileW = (iw - gap * (keys - 1)) / keys, tileH = ih)
                // Units and tiles share the row equally. Up to 4 tiles, while each is 44dp or wider and the
                // rings shrink by 8dp at most.
                fun slot(n: Int) = (iw - gap * (2 + n)) / (3 + n)
                fun ring(n: Int) = minOf(slot(n) - 2 * pp, byH(ih), 60f)
                val n = (keys downTo 0).first { it == 0 || (slot(it) >= 44f && ring(it) >= ring(0) - 8f) }
                return Fit(Shape.STRIP, ring(n), num(ring(n)), n, 3, slot(n), ih)
            }
            if (w < 110f) {
                if (!battery) return Fit(Shape.COLUMN, tiles = keys, units = 0, tileW = iw, tileH = (ih - gap * (keys - 1)) / keys)
                // With tiles, the case needs about 3 rows.
                val k = if (!controls || h >= 250f) 3 else 2
                fun slot(n: Int) = (ih - gap * (k + n - 1)) / (k + n)
                fun ring(n: Int) = minOf(iw - 2 * pp, byH(slot(n)), 56f)
                if (!controls) {
                    // The number beside the ring, where that gives a larger ring than the number under it (the 1x2).
                    val font = 14f
                    val number = pctPaint(c, font).measureText(pctLabel(100)) / c.resources.displayMetrics.density
                    val across = minOf(iw - 2 * pp - 8f - number, slot(0) - 2 * pp, 56f)
                    if (across > ring(0)) return Fit(Shape.LIST, across, font, 0)
                }
                val n = (keys downTo 0).first { it == 0 || (slot(it) >= 44f && ring(it) >= ring(0) - 8f) }
                return Fit(Shape.COLUMN, ring(n), num(ring(n)), n, k, iw, slot(n))
            }
            // Battery, then the buttons on a double tap (a one-page widget has only its own). The two-page widgets keep a strip for the dots.
            val ph = ih - if (kind.page == null) DOTS_DP else 0f
            // One button fills the page. A row needs a wide and low widget; the 3x2's buttons get a grid when two rows fit.
            val shape = if (w < 250f || h >= 250f || (!battery && keys == 1)) Shape.PAGES_S
                else if (w < 340f && ph >= 140f) Shape.PAGES_W else Shape.PAGES_M
            val cols = keys.coerceIn(1, if (shape == Shape.PAGES_M) 4 else 2)
            val rows = if (shape == Shape.PAGES_M || keys <= 2) 1 else 2
            val tileH = (ph - (rows - 1) * g.gap) / rows
            val cap = if (keys == 1) tileH else if (w < 250f) maxOf(96f, h * 0.3f) else 132f
            val vPad = if (shape == Shape.PAGES_S) ((tileH - cap) * rows / 2).coerceAtLeast(0f) else 0f
            val tri = if (shape == Shape.PAGES_S) triangle(bare = false) else null
            return Fit(shape, tri?.ring ?: rowRing(c, w, h - (ih - ph)), tri?.font ?: 0f, pagePad = tri?.pagePad ?: 0f,
                tileW = (iw - (cols - 1) * g.gap) / cols - 2 * (if (nothing) 8f else 4f), tileH = tileH - 2 * vPad / rows, vPad = vPad)
        }

        /** The widget's size in dp in portrait. */
        private fun size(c: Context, kind: Kind, id: Int): Pair<Float, Float> {
            val o = AppWidgetManager.getInstance(c).getAppWidgetOptions(id)
            return (o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH).takeIf { it > 0 } ?: if (kind == Kind.COMBINED) 340 else 160).toFloat() to
                (o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT).takeIf { it > 0 } ?: 160).toFloat()
        }

        /** The widget box: Nothing's own widgets' radius in the Nothing style, else per size. */
        private fun bgRes(c: Context) =
            if (WidgetSettings.nothingStyle(c)) R.drawable.widget_bg_n else R.drawable.widget_bg

        /** Widget [id]'s box; Material without [WidgetSettings.background]: none, the content on the wallpaper. */
        private fun boxBg(c: Context, v: RemoteViews, p: Palette, id: Int) {
            if (!WidgetSettings.background(c, id)) return v.setImageViewResource(R.id.w_bg, android.R.color.transparent)
            if (p.glass) {
                // Glass: the plate drawn at the widget's size: translucent, in the app's chosen background colours, with a rim.
                v.setImageViewBitmap(R.id.w_bg, glassPlate(c, p, id))
                return v.setInt(R.id.w_bg, "setColorFilter", 0)
            }
            v.setImageViewResource(R.id.w_bg, bgRes(c))
            v.setInt(R.id.w_bg, "setColorFilter", boxColor(p))
        }

        /**
         * Glass: the widget's plate at its real size (so the corners stay round), about 0.7 of the screen's pixels to keep the
         * RemoteViews bitmap small: a 60% base, so the wallpaper shows through (sharp: a launcher gives no blur behind a widget),
         * the app's background colours as soft blobs (tinted by the accent for the Accent background), a diagonal sheen and
         * a hairline rim. The blobs and the sheen colour the base and keep its alpha (SRC_ATOP).
         */
        private fun glassPlate(c: Context, p: Palette, id: Int): Bitmap {
            val o = AppWidgetManager.getInstance(c).getAppWidgetOptions(id)
            val wDp = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH).takeIf { it > 0 } ?: 160
            val hDp = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT).takeIf { it > 0 } ?: 160
            val k = c.resources.displayMetrics.density * 0.7f
            val w = (wDp * k).toInt().coerceIn(40, 900); val h = (hDp * k).toInt().coerceIn(40, 900)
            val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val cv = Canvas(bmp)
            val rad = 26f * k
            val shape = RectF(0.5f, 0.5f, w - 0.5f, h - 0.5f)
            val clip = android.graphics.Path().apply { addRoundRect(shape, rad, rad, android.graphics.Path.Direction.CW) }
            cv.save(); cv.clipPath(clip)
            val light = p.glassLight
            val oled = p.id == com.spizganed.quickbuds.ui.PaletteStore.OLED
            val base = if (light) 0x99F7F8FF.toInt() else if (oled) 0x99060609.toInt() else 0x992A2D3B.toInt()
            cv.drawColor(base)
            val atop = android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.SRC_ATOP)
            val bg = ThemeRes.glassBg(c)
            val blobs = bg.blobs ?: if (bg == ThemeRes.GlassBg.ACCENT) intArrayOf(p.accent, Palette.blend(p.accent, 0xFF4A6DFF.toInt(), 0.5f), Palette.blend(p.accent, 0xFFFF9D6B.toInt(), 0.5f), Palette.blend(p.accent, Color.WHITE, 0.35f)) else null
            if (blobs != null) {
                val at = arrayOf(floatArrayOf(0.12f, 0.18f), floatArrayOf(0.88f, 0.12f), floatArrayOf(0.78f, 0.92f), floatArrayOf(0.08f, 0.95f))
                val alpha = if (light) floatArrayOf(0.5f, 0.42f, 0.36f, 0.4f) else floatArrayOf(0.42f, 0.3f, 0.24f, 0.28f)
                val r = maxOf(w, h) * 0.8f
                for (i in 0..3) {
                    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        xfermode = atop
                        shader = android.graphics.RadialGradient(at[i][0] * w, at[i][1] * h, r, Palette.withAlpha(blobs[i], alpha[i]), Palette.withAlpha(blobs[i], 0f), android.graphics.Shader.TileMode.CLAMP)
                    }
                    cv.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
                }
            }
            val sheen = Paint().apply {
                xfermode = atop
                shader = android.graphics.LinearGradient(0f, 0f, w * 0.8f, h * 0.8f, if (light) 0x55FFFFFF else 0x22FFFFFF, 0, android.graphics.Shader.TileMode.CLAMP)
            }
            cv.drawRect(0f, 0f, w.toFloat(), h.toFloat(), sheen)
            cv.restore()
            val rim = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = k; color = if (light) 0x2814152B else 0x40FFFFFF }
            cv.drawRoundRect(shape, rad, rad, rim)
            return bmp
        }

        /** A battery panel. Material and Glass draw none (one background). */
        private fun panelBg(c: Context, v: RemoteViews, id: Int, p: Palette) {
            if (!WidgetSettings.nothingStyle(c)) return v.setImageViewResource(id, android.R.color.transparent)
            v.setImageViewResource(id, panelRes(c))
            v.setInt(id, "setColorFilter", panelColor(p))
        }

        private fun panelRes(c: Context) =
            if (WidgetSettings.nothingStyle(c)) R.drawable.widget_panel_n else R.drawable.widget_panel

        /** The widget box: the card colour, lifted toward the text when the card is near black (OLED Black), or it vanishes on a dark wallpaper. */
        private fun boxColor(p: Palette) =
            if (Palette.luminance(p.card) < 0.005) Palette.blend(p.card, p.text, 0.11f) else p.card

        /** The Nothing style's panel colour: the box lightened 7% toward `text`. */
        private fun panelColor(p: Palette) = Palette.blend(boxColor(p), p.text, 0.07f)

        /** Dot style: the panel's dashed grey outline, as the buttons have it. The other styles draw none, so it is hidden (set both ways). */
        private fun panelOutline(c: Context, v: RemoteViews, id: Int, p: Palette) {
            val n = WidgetSettings.nothingStyle(c)
            v.setViewVisibility(id, if (n) View.VISIBLE else View.GONE)
            if (!n) return
            v.setImageViewResource(id, R.drawable.widget_panel_dots_n)
            v.setInt(id, "setColorFilter", Palette.blend(boxColor(p), p.text, 0.2f))
        }

        /** Material's fill of a selected button. */
        private fun selectedFill(c: Context, p: Palette) =
            if (WidgetSettings.systemRoles(c) && android.os.Build.VERSION.SDK_INT >= 31) WidgetSettings.systemSelected(c, p.isLight)
            else Palette.blend(boxColor(p), p.accent, 0.35f)

        /**
         * Material: only a selected button is filled (tonal). Glass: every button a faint capsule, the lit one the accent.
         * Nothing: every button and battery panel has a slightly lighter fill and a dashed grey outline, the selected one an accent one.
         */
        private fun paint(c: Context, v: RemoteViews, b: Btn, p: Palette, selected: Boolean) {
            if (p.glass) {
                // Glass, as the app's noise control: every button a faint capsule, the lit one the accent.
                v.setImageViewResource(b.stroke, android.R.color.transparent)
                if (selected) {
                    v.setImageViewResource(b.bg, R.drawable.widget_pill_sel)
                    v.setInt(b.bg, "setColorFilter", p.accent)
                } else {
                    v.setImageViewResource(b.bg, if (p.glassLight) R.drawable.widget_pill_glass_l else R.drawable.widget_pill_glass)
                    v.setInt(b.bg, "setColorFilter", 0)
                }
                return
            }
            v.setImageViewResource(b.bg, panelRes(c))
            if (!WidgetSettings.nothingStyle(c)) {
                // Material: only a selected button is filled (tonal); no outline, no box otherwise.
                v.setImageViewResource(b.stroke, android.R.color.transparent)
                if (!selected) return v.setImageViewResource(b.bg, android.R.color.transparent)
                v.setInt(b.bg, "setColorFilter", selectedFill(c, p))
                return
            }
            v.setInt(b.bg, "setColorFilter", panelColor(p))
            v.setImageViewResource(b.stroke, if (selected) R.drawable.widget_panel_select_n else R.drawable.widget_panel_dots_n)
            v.setInt(b.stroke, "setColorFilter", if (selected) p.accent else Palette.blend(boxColor(p), p.text, 0.2f))
        }

        /** Paints [b] with [icon] and [text]: selected `text` (Material), on-accent (Glass) or accent (Nothing outline), else secondary. Returns the text colour. */
        private fun content(context: Context, v: RemoteViews, b: Btn, p: Palette, selected: Boolean, icon: Int, text: CharSequence?, iconDp: Float, pitch: Float = DOT_DP, textSp: Float? = null): Int {
            val fg = if (!selected) p.textSecondary else if (WidgetSettings.nothingStyle(context)) p.accent
                else if (p.glass) p.onAccent else p.text
            if (p.glass) {
                // Glass: the icon with depth, as in the app (a bitmap; no colour filter).
                val h = ThemeRes.dp(context, iconDp).coerceAtLeast(1)
                val d = context.getDrawable(icon)!!.mutate()
                val w = if (d.intrinsicHeight > 0) Math.round(h * d.intrinsicWidth.toFloat() / d.intrinsicHeight).coerceAtLeast(1) else h
                val pad = Math.round(h * 0.2f)
                val bmp = Bitmap.createBitmap(w + 2 * pad, h + 2 * pad, Bitmap.Config.ARGB_8888)
                GlassArt.Glyph(d).draw(Canvas(bmp), bmp.width / 2f, bmp.height / 2f - 1f, w.toFloat(), h.toFloat(), fg, h / 30f, p.glassLight)
                v.setImageViewBitmap(b.icon, bmp)
                v.setInt(b.icon, "setColorFilter", 0)
            } else {
                icon(context, v, b.icon, icon, iconDp, pitch)
                v.setInt(b.icon, "setColorFilter", fg)
            }
            if (text == null) v.setViewVisibility(b.label, View.GONE)
            else {
                v.setViewVisibility(b.label, View.VISIBLE)
                setText(context, v, b.label, text, fg, sizeDp = textSp)
            }
            return fg
        }

        /**
         * Glass: the Connect chip as the app's own pill, drawn as a bitmap like the widget's plate: a capsule 44dp tall,
         * as wide as its content (18dp padding, a 6dp dot, an 8dp gap) and 200dp at most. Disconnected it is the accent
         * fill of a selected pill; while connecting it is neutral glass. The dot pulses and the label is the app's text.
         */
        private fun glassChip(context: Context, v: RemoteViews, p: Palette, text: String, dotRes: Int, textSp: Float) {
            val d = context.resources.displayMetrics.density
            // The label as setText draws it, at the chip's one text size ([connTextSp]).
            val label = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = materialFont(context, false); textSize = textSp * d }
            val textDp = Math.ceil(label.measureText(text).toDouble()).toFloat() / d
            // 18dp + 6dp dot + 8dp gap + label + 18dp; the capsule never passes 200dp.
            val widthDp = (50f + textDp).coerceAtMost(200f)
            // The plate's 0.7 scale: the host scales the bitmap up to the chip's size.
            val k = d * 0.7f
            val w = Math.round(widthDp * k).coerceAtLeast(1)
            val h = Math.round(44f * k).coerceAtLeast(1)
            v.setImageViewBitmap(GCON.bg, glassCapsule(context, p, w, h, connecting))
            v.setInt(GCON.bg, "setColorFilter", 0)
            v.setImageViewResource(GCON.dot, dotRes)
            v.setInt(GCON.dot, "setColorFilter", if (connecting) 0xFFFFC857.toInt() else p.textSecondary)
            v.setViewVisibility(GCON.label, View.VISIBLE)
            setText(context, v, GCON.label, text, if (connecting) p.textSecondary else p.onAccent, sizeDp = textSp)
        }

        /**
         * Glass: the chip's capsule. Disconnected, the accent tint of a selected pill (`selected = !connected`),
         * 0.5 to 0.3 from top to bottom. Connecting, neutral glass over the plate. Both have the plate's diagonal
         * sheen at 6% white and a 1dp flat rim.
         */
        private fun glassCapsule(context: Context, p: Palette, w: Int, h: Int, connecting: Boolean): Bitmap {
            val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val c = Canvas(bmp)
            // The plate's scale: a 1dp rim and hairline stay crisp when the host scales the bitmap up.
            val d = context.resources.displayMetrics.density * 0.7f
            val box = RectF(0.5f * d, 0.5f * d, w - 0.5f * d, h - 0.5f * d)
            val r = box.height() / 2f
            val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                shader = if (connecting) android.graphics.LinearGradient(box.left, box.top, box.right, box.bottom,
                    ThemeRes.glassAlpha(context, if (p.glassLight) 0x99FFFFFF.toInt() else 0x1CFFFFFF),
                    ThemeRes.glassAlpha(context, if (p.glassLight) 0x66FFFFFF else 0x0FFFFFFF), android.graphics.Shader.TileMode.CLAMP)
                else android.graphics.LinearGradient(0f, box.top, 0f, box.bottom,
                    Palette.withAlpha(p.accent, 0.5f), Palette.withAlpha(p.accent, 0.3f), android.graphics.Shader.TileMode.CLAMP)
            }
            c.drawRoundRect(box, r, r, fill)
            // One diagonal white sheen from the top-left third, as on the plate.
            val capsule = android.graphics.Path().apply { addRoundRect(box, r, r, android.graphics.Path.Direction.CW) }
            c.save(); c.clipPath(capsule)
            c.drawRect(0f, 0f, w.toFloat(), h.toFloat(), Paint().apply {
                shader = android.graphics.LinearGradient(0f, 0f, w / 3f, h / 3f, 0x0FFFFFFF, 0, android.graphics.Shader.TileMode.CLAMP)
            })
            c.restore()
            val rim = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE; strokeWidth = d
                color = if (p.glassLight) 0x1A14152B else 0x2EFFFFFF
            }
            c.drawRoundRect(box, r, r, rim)
            return bmp
        }

        /** [ghost]: disconnected. The empty rings are softened and the texts hide, so the Connect chip reads on top. */
        private fun battery(context: Context, v: RemoteViews, p: Palette, state: WidgetStateStore.State, fit: Fit, id: Int, k: Float, ghost: Boolean = false) {
            // The sized shapes set the ring's and the number's size; the row pages keep the layout's number size.
            val sized = fit.bare || fit.font > 0f
            // k < 1: rings drawn to k of their level and the glyphs part-way to their ghost colour.
            val levels = intArrayOf(state.leftBattery, state.caseBattery, state.rightBattery).map { if (it < 0) -1 else Math.round(it * k) }.toIntArray()
            // A neckband (`oneButton`): one panel with the neckband glyph and the left level; no wear state (report 223).
            val neck = ModelCatalog.profile(context).oneButton
            val statuses = if (neck) intArrayOf(-1, -1, -1) else intArrayOf(state.leftStatus, -1, state.rightStatus)
            val names = intArrayOf(if (neck) R.string.problem_cat_battery else R.string.status_left, R.string.status_case, R.string.status_right)
            // The sized shapes show 3 units, 2 (the buds, no case) or none (controls only).
            val shown = if (neck) listOf(0).filter { fit.units > 0 }
                else listOf(0, 1, 2).filter { fit.units == 3 || (fit.units == 2 && it != 1) }
            if (fit.bare && !fit.shape.paged) { val pd = ThemeRes.dp(context, 2f); v.setViewPadding(R.id.w_content, pd, pd, pd, pd) }
            if (fit.shape == Shape.PAGES_S) {
                val g = geo(context)
                val side = ThemeRes.dp(context, g.side); val y = ThemeRes.dp(context, g.vert + fit.pagePad)
                v.setViewPadding(R.id.w_page0, side, y, side, y)
                // The numbers move out of the case ring's way: the buds' to the outer side, the case's to the right.
                val out = if (neck) 0 else ThemeRes.dp(context, fit.ring * 0.24f)
                v.setViewPadding(R.id.w_pct_left, 0, 0, out, 0)
                v.setViewPadding(R.id.w_pct_right, out, 0, 0, 0)
                v.setViewPadding(R.id.w_pct_case, ThemeRes.dp(context, fit.ring * 0.52f), 0, 0, 0)
            }
            // Always set: a partial update keeps a panel that a neckband hid.
            for (slot in 0..2) v.setViewVisibility(PANEL_ROOTS[slot], if (slot in shown) View.VISIBLE else View.GONE)
            for (slot in shown) {
                val (bgId, ringId, pct, label, strokeId) = PANELS[slot].toList()
                if (fit.bare) { v.setViewVisibility(bgId, View.GONE); v.setViewVisibility(strokeId, View.GONE) }
                else { panelBg(context, v, bgId, p); panelOutline(context, v, strokeId, p) }
                v.setImageViewBitmap(ringId, ring(context, p, levels[slot], if (neck) SLOT_NECK else slot, statuses[slot], fit.ring, k).let { if (ghost && GHOST_BLUR) soften(context, it) else it })
                v.setViewVisibility(ringId, View.VISIBLE)
                v.removeAllViews(FRAMES[slot])
                pctText(context, v, pct, p, levels[slot], if (sized) fit.font else null)
                v.setViewVisibility(pct, if (fit.bare) View.GONE else if (ghost) View.INVISIBLE else View.VISIBLE)
                val text = if (slot == 1 || neck) context.getString(names[slot]) else wearLabel(context, statuses[slot]) ?: context.getString(names[slot])
                // No wear text: the glyph's shade says it ([glyphTint]) and the ring's content description reads it.
                v.setViewVisibility(label, View.GONE)
                v.setContentDescription(ringId, if (slot == 1 || neck) text else context.getString(names[slot]) + ", " + text)
            }
        }

        /** The ring's size in dp on the pages with three panels in a row (4x2, 3x2), for a widget [w] x [h] dp. */
        private fun rowRing(context: Context, w: Float, h: Float): Float {
            if (WidgetSettings.nothingStyle(context)) {
                // Mirrors scripts/widget-layouts.py: widget inset 3 (7 top and bottom), gaps 4, panel paddings 3 outside /
                // 1 inside and 3 top and bottom, percentage margin 5: the rings 6dp from the sides and apart.
                val pct = pctPaint(context, 20f).fontMetrics.let { it.descent - it.ascent } / context.resources.displayMetrics.density
                return minOf(h - 20f - 5f - pct, (w - 6f - 8f) / 3 - 4f).coerceIn(28f, 160f)
            }
            // Page padding 12 across, 20 down; panel padding 8; texts: the percentage line.
            val texts = 24f * 1.3f + 2f
            val byHeight = h - 20f - 8f - texts - 6f
            val byWidth = (w - 12f - 6f * 2) / 3 - 8f
            return minOf(byHeight, byWidth).coerceIn(28f, 120f)
        }

        /** Percentage, always `text`: nothing in the battery display changes colour by level. [sizeDp]: the sized shapes' number size. */
        private fun pctText(context: Context, v: RemoteViews, id: Int, p: Palette, level: Int, sizeDp: Float? = null) {
            setText(context, v, id, pctLabel(level), p.text, strong = true, sizeDp = sizeDp)
        }

        /**
         * A widget text: an ImageView showing the text drawn in Doto (dot matrix) or
         * Google Sans Flex ([strong]: semibold), because launchers ignore `@font/` in widget XML. The layout sets the view's
         * height (sp x 1.2) and the bitmap scales to it, so this draws at one fixed size. With [sizeDp] (the sized shapes),
         * the text is drawn at that size and the view wraps it.
         */
        private fun setText(context: Context, v: RemoteViews, id: Int, text: CharSequence, color: Int, strong: Boolean = false, sizeDp: Float? = null) {
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                typeface = if (WidgetSettings.nothingStyle(context)) ThemeRes.dotFont(context) else materialFont(context, strong)
                textSize = (sizeDp ?: 32f) * context.resources.displayMetrics.density
                this.color = color
            }
            val s = text.toString()
            val fm = paint.fontMetrics
            val bmp = Bitmap.createBitmap(maxOf(1, Math.ceil(paint.measureText(s).toDouble()).toInt()),
                Math.ceil((fm.descent - fm.ascent).toDouble()).toInt(), Bitmap.Config.ARGB_8888)
            Canvas(bmp).drawText(s, 0f, -fm.ascent, paint)
            v.setImageViewBitmap(id, bmp)
            v.setContentDescription(id, s)
        }

        /** Material's widget font, like Google's widgets: Google Sans Flex (SIL OFL, bundled in res/font), medium or semibold. */
        private fun materialFont(context: Context, strong: Boolean): android.graphics.Typeface =
            androidx.core.content.res.ResourcesCompat.getFont(context, if (strong) R.font.google_sans_flex_semibold else R.font.google_sans_flex_medium)
                ?: android.graphics.Typeface.DEFAULT

        private fun wearLabel(context: Context, status: Int): String? = when (status) {
            2, 3, 7 -> context.getString(R.string.status_in_ear)
            4, 0 -> context.getString(R.string.status_in_case)
            -1 -> null
            else -> context.getString(R.string.status_out)
        }

        /**
         * The controls page: up to four buttons, as widget [id]'s setup screen picked them ([WidgetSettings.buttons]).
         * ANC opens the level picker (the mode list with [WidgetSettings.ancPicker]) and shows the current level's
         * icon, Medium's while not in ANC; T, A and Off select their mode, or Off when lit; LL toggles low latency;
         * a feature button toggles its `0x0403` switch. A button the buds do not have stays as an empty cell; a slot
         * with no button picked is gone and the others take its space, so one button (Noise cycle) fills the page.
         * Everything set both ways, see [build].
         */
        private fun controls(context: Context, v: RemoteViews, p: Palette, state: WidgetStateStore.State, fit: Fit, id: Int, swap: Kind?, glide: Glide? = null) {
            val current = WidgetSettings.modeOf(context, state.shownAnc)
            val levels = WidgetSettings.ancPicker(context)
            val inAnc = levels.any { it.key == current.key }
            fun mode(key: String) = WidgetSettings.MODES.first { it.key == key }
            /** First letters of the words, capitals: "Low latency" -> "LL" (translated names too). */
            fun initials(res: Int) = context.getString(res).split(' ').filter { it.isNotEmpty() }.joinToString("") { it.take(1) }.uppercase()
            /** [label] the short label (initials), [full] the whole name ([tileLabels] picks one). */
            class Q(val lit: Boolean, val icon: Int, val label: String, val desc: String, val pi: PendingIntent, val full: String = desc)
            fun quick(target: String) = receiverPI(context, WidgetActions.ACTION_QUICK, id, target, swap)
            fun q(key: String): Q = when (key) {
                "anc" -> Q(isLit(context, state, key), if (inAnc) current.icon else R.drawable.ic_mode_anc_medium,
                    if (inAnc && levels.size > 1) "ANC " + context.getString(current.short).take(1).uppercase() else "ANC",
                    context.getString(if (inAnc) current.name else R.string.anc_section), quick("anc"),
                    if (inAnc) context.getString(current.name) else "ANC")
                "trans", "adapt" -> Q(isLit(context, state, key), mode(key).icon, initials(mode(key).name),
                    context.getString(mode(key).name), quick(key))
                "off" -> Q(isLit(context, state, key), mode("off").icon, context.getString(R.string.anc_seg_off),
                    context.getString(R.string.anc_seg_off), quick("off"))
                "ll" -> Q(isLit(context, state, key), R.drawable.ic_low_latency, initials(R.string.widget_low_latency),
                    context.getString(R.string.row_game_title), receiverPI(context, WidgetActions.ACTION_GAME_TOGGLE, id, swap = swap),
                    context.getString(R.string.widget_low_latency))
                "cycle" -> Q(isLit(context, state, key), current.icon, context.getString(current.short),
                    context.getString(R.string.widget_cycle) + ": " + context.getString(current.name), quick("cycle"),
                    context.getString(current.name))
                // An activity intent, not the receiver: Android blocks an app start from a receiver after the double tap wait (issue 26).
                "app" -> Q(false, R.drawable.ic_earbud, "QB", context.getString(R.string.widget_open_app), openAppPI(context))
                else -> {
                    val f = WidgetSettings.FEATURE_BUTTONS.getValue(key)
                    val name = WidgetSettings.featureName(context, key)
                    Q(isLit(context, state, key), WidgetSettings.featureIcon(key), initials(name),
                        context.getString(name),
                        receiverPI(context, WidgetActions.ACTION_FEATURE_TOGGLE, id, key, swap, f))
                }
            }
            val keys = WidgetSettings.buttons(context, id)
            // The sized shapes show the tiles that fit ([Fit.tiles]); the rest are left out.
            val shown = if (fit.shape.paged) QUICK.size else fit.tiles
            val rows = Rows.of(context)
            val qs = QUICK.indices.map { i -> keys.getOrNull(i)?.takeIf { i < shown && WidgetSettings.available(context, it, rows) }?.let { q(it) } }
            // One button fills the page: a larger icon, the name, and the ANC level under it.
            val single = fit.shape.paged && keys.size == 1
            val level = if (single && (keys[0] == "cycle" || keys[0] == "anc") && inAnc && current.name != current.short) context.getString(current.short) else null
            val (labels, labelDp) = qs.filterNotNull().let { l ->
                tileLabels(context, l.map { if (level != null) context.getString(R.string.anc_seg_anc) else it.full }, l.map { it.label }, fit)
            }
            if (fit.shape.paged) {
                val g = geo(context)
                val side = ThemeRes.dp(context, g.side); val pad = ThemeRes.dp(context, g.vert + fit.vPad)
                v.setViewPadding(R.id.w_page1, side, pad, side, pad)
                v.setViewVisibility(R.id.w_row1, if (keys.size > 2) View.VISIBLE else View.GONE)
                if (!WidgetSettings.nothingStyle(context) && android.os.Build.VERSION.SDK_INT >= 31) {
                    // Older Android keeps the layout's size.
                    val dp = if (single) 48f else 36f
                    for (icon in intArrayOf(R.id.w_q0_icon, R.id.w_r0_icon)) {
                        v.setViewLayoutWidth(icon, dp, android.util.TypedValue.COMPLEX_UNIT_DIP)
                        v.setViewLayoutHeight(icon, dp, android.util.TypedValue.COMPLEX_UNIT_DIP)
                    }
                }
            }
            // Button 0 has two contents; a new mode of a one-button widget goes into the hidden one, which slides in.
            val old0 = content0[id] ?: 0
            val slot0 = if (newContent == id) 1 - old0 else old0
            if (newContent == id) { newContent = -1; content0[id] = slot0; v.setDisplayedChild(R.id.w_q0_flip, slot0) }
            val in0 = if (slot0 == 0) R.id.w_q0_in else R.id.w_r0_in
            val sub0 = if (slot0 == 0) R.id.w_q0_sub else R.id.w_r0_sub
            v.setViewVisibility(in0, View.VISIBLE)
            v.setViewVisibility(if (slot0 == 0) R.id.w_r0_in else R.id.w_q0_in, View.GONE)
            v.setViewVisibility(sub0, if (level != null && labels != null) View.VISIBLE else View.GONE)
            val (inX, inY) = if (single || !WidgetSettings.nothingStyle(context) || !fit.shape.paged) singlePad(context, fit) else ThemeRes.dp(context, 8f).let { it to it }
            v.setViewPadding(in0, inX, inY, inX, inY)
            var next = 0
            QUICK.forEachIndexed { i, button ->
                val b = if (i == 0 && slot0 == 1) QUICK0_B else button
                val q = qs[i]
                v.setViewVisibility(b.root, if (q != null) View.VISIBLE else if (i < shown && i < keys.size) View.INVISIBLE else View.GONE)
                if (q == null) return@forEachIndexed
                val moving = glide?.lit(i)
                val lit = moving ?: q.lit
                paint(context, v, b, p, moving == null && q.lit)
                // Nothing: the bolt on 25 rows keeps its 2-dot lines close to the mode icons' weight; mode icons have their own grid.
                val fg = content(context, v, b, p, lit, q.icon, labels?.get(next++), if (single) 36f else 25f, 1f, labelDp)
                if (level != null) setText(context, v, sub0, level, fg, sizeDp = 13f)
                v.setContentDescription(b.root, q.desc)
                v.setOnClickPendingIntent(b.root, q.pi)
            }
        }

        /**
         * The tile labels, one choice for the whole widget so they match, and their size in dp (null: the layout's own):
         * the [full] names at the largest size that fits every tile, else the [short] labels (initials), else none (a tile
         * under 40dp high, or not even the short ones fit). Measured in the label's own font, so it holds in every language.
         */
        private fun tileLabels(context: Context, full: List<String>, short: List<String>, fit: Fit): Pair<List<String>?, Float?> {
            if (fit.tileH < 40f) return null to null
            // The sized shapes' layouts set 12sp.
            val sizes = if (!fit.shape.paged) listOf(12f) else listOf(if (WidgetSettings.nothingStyle(context)) 15f else 17f, 14f, 12f, 11f)
            val paint = Paint().apply {
                typeface = if (WidgetSettings.nothingStyle(context)) ThemeRes.dotFont(context) else materialFont(context, false)
            }
            // The tile's padding and a margin.
            val room = (fit.tileW * 0.9f - 4f) * context.resources.displayMetrics.density
            fun fits(names: List<String>, dp: Float): Boolean {
                paint.textSize = dp * context.resources.displayMetrics.density
                return names.all { paint.measureText(it) <= room }
            }
            val size = sizes.firstOrNull { fits(full, it) }
            val names = if (size != null) full else short.takeIf { fits(it, sizes[0]) }
            return names to (size ?: sizes[0]).takeIf { fit.shape.paged }
        }

        /**
         * The ANC button's level picker ([controls]): 2x2 for <= 4 levels, 3x2 for more and on the 4x2.
         * No Off: the lit level turns ANC off.
         */
        private fun grid(context: Context, v: RemoteViews, p: Palette, state: WidgetStateStore.State, fit: Fit, id: Int, glide: Glide? = null) {
            val modes = WidgetSettings.ancPicker(context)
            val current = WidgetSettings.modeOf(context, state.shownAnc)
            // STRIP and COLUMN: every level in one row or column (widget_grid_row / _col), no empty cells.
            val line = fit.shape == Shape.STRIP || fit.shape == Shape.COLUMN
            val twoCols = !line && fit.shape != Shape.PAGES_M && modes.size <= 4
            // Nothing: a one-letter label (L, M, H, S), since the ANC levels' fine rings blur at dot resolution.
            val letters = WidgetSettings.nothingStyle(context)
            val slots = if (twoCols) listOf(0, 1, 3, 4) else (0..5).toList()
            if (!line) listOf(2, 5).forEach { v.setViewVisibility(CELLS[it].root, if (twoCols) View.GONE else View.VISIBLE) }
            // Modes that fit one row: the first row takes the whole height.
            v.setViewVisibility(R.id.w_grid_row1, if (!line && modes.size > slots.size / 2) View.VISIBLE else View.GONE)
            slots.forEachIndexed { i, slot ->
                val b = CELLS[slot]
                val mode = modes.getOrNull(i)
                v.setViewVisibility(b.root, if (mode != null) View.VISIBLE else if (line) View.GONE else View.INVISIBLE)
                if (mode == null) return@forEachIndexed
                val selected = mode.key == current.key
                val moving = glide?.lit(i)
                paint(context, v, b, p, moving == null && selected)
                content(context, v, b, p, moving ?: selected, mode.icon, when {
                    letters -> context.getString(mode.short).take(1).uppercase()
                    else -> context.getString(mode.short)
                }, 26f)
                v.setContentDescription(b.root, context.getString(mode.name))
                v.setOnClickPendingIntent(b.root, receiverPI(context, WidgetActions.ACTION_ANC_SELECT, id, if (selected) "off" else mode.key))
            }
        }

        /**
         * One battery ring as a bitmap: outline track, accent arc from 12 o'clock, and the glyph at
         * its true ratio, tinted by wear (BudsStatusView.wearTint). Small on purpose: RemoteViews
         * bitmaps count against the host's memory limit.
         */
        private fun ring(context: Context, p: Palette, level: Int, slot: Int, status: Int, sizeDp: Float, k: Float = 1f): Bitmap {
            val px = ThemeRes.dp(context, sizeDp).coerceAtLeast(1)
            val tint = glyphTint(context, p, slot, status, k)
            if (WidgetSettings.nothingStyle(context)) return dotRing(context, p, level, slot, tint, px)
            val bmp = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
            drawRing(context, Canvas(bmp), px.toFloat(), p, level, slot, tint)
            return bmp
        }

        /**
         * One battery ring for the service notification. The notification sits on the system's shade, not on the
         * app's background, so the track and the glyph take the system's light or dark shade.
         */
        fun notificationRing(context: Context, level: Int, slot: Int, status: Int): Bitmap {
            val night = (context.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) ==
                android.content.res.Configuration.UI_MODE_NIGHT_YES
            val ink = if (night) Color.WHITE else Color.BLACK
            val p = ThemeRes.palette(context).copy(glass = false, glassLight = false,
                background = if (night) Color.BLACK else Color.WHITE, card = if (night) Color.BLACK else Color.WHITE,
                text = ink, textSecondary = Palette.withAlpha(ink, 0.6f), outline = Palette.withAlpha(ink, 0.2f))
            return ring(context, p, level, slot, status, 40f)
        }

        /** How visible the empty battery page is behind the Connect chip. */
        private const val GHOST_ALPHA = 0.42f

        /** Blur the empty page behind the Connect chip. Off: the 2026-10-28 blur never looked good enough on the phone, so the rings stay crisp and faint. */
        private const val GHOST_BLUR = false

        /**
         * A blurred copy of [src]: three box passes on the premultiplied channels, which closely match a Gaussian. The radius
         * is the same 2.5dp for every part (rings, bar, case), so they look alike. [src] is drawn a little smaller first, so
         * the blur has room (3 x the radius) and is not cut flat at the bitmap's edge. (A scale-down and scale-up blurs into visible blocks.)
         */
        private fun soften(context: Context, src: Bitmap): Bitmap {
            val r = ThemeRes.dp(context, 2.5f).coerceAtLeast(3)
            val w = src.width
            val h = src.height
            val framed = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            // Three box passes reach about 3r from the edge of the drawing, so that is the room (at most a quarter of the size).
            val ix = (3f * r).coerceAtMost(w / 4f)
            val iy = (3f * r).coerceAtMost(h / 4f)
            Canvas(framed).drawBitmap(src, null, RectF(ix, iy, w - ix, h - iy), Paint(Paint.FILTER_BITMAP_FLAG))
            val px = IntArray(w * h)
            framed.getPixels(px, 0, w, 0, 0, w, h)
            val ch = Array(4) { IntArray(w * h) }
            for (i in px.indices) {
                val c = px[i]
                val a = c ushr 24
                ch[0][i] = a
                ch[1][i] = (c shr 16 and 0xFF) * a / 255
                ch[2][i] = (c shr 8 and 0xFF) * a / 255
                ch[3][i] = (c and 0xFF) * a / 255
            }
            val tmp = IntArray(w * h)
            for (c in ch) repeat(3) {
                boxPass(c, tmp, w, h, r, true)
                boxPass(tmp, c, w, h, r, false)
            }
            for (i in px.indices) {
                val a = ch[0][i]
                if (a == 0) { px[i] = 0; continue }
                val rr = (ch[1][i] * 255 / a).coerceAtMost(255)
                val gg = (ch[2][i] * 255 / a).coerceAtMost(255)
                val bb = (ch[3][i] * 255 / a).coerceAtMost(255)
                px[i] = (a shl 24) or (rr shl 16) or (gg shl 8) or bb
            }
            val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            out.setPixels(px, 0, w, 0, 0, w, h)
            return out
        }

        /** One box blur pass of radius [r] along a row ([horizontal]) or a column; the edges count as empty. */
        private fun boxPass(src: IntArray, dst: IntArray, w: Int, h: Int, r: Int, horizontal: Boolean) {
            val n = if (horizontal) w else h
            val lines = if (horizontal) h else w
            val step = if (horizontal) 1 else w
            val div = 2 * r + 1
            for (line in 0 until lines) {
                val base = if (horizontal) line * w else line
                var sum = 0
                for (k in 0..minOf(r, n - 1)) sum += src[base + k * step]
                for (i in 0 until n) {
                    dst[base + i * step] = sum / div
                    val add = i + r + 1
                    val drop = i - r
                    if (add < n) sum += src[base + add * step]
                    if (drop >= 0) sum -= src[base + drop * step]
                }
            }
        }

        /** A bud's or the case's glyph colour by wear, [k] of the way from the disconnected (ghost) colour. */
        private fun glyphTint(context: Context, p: Palette, slot: Int, status: Int, k: Float): Int {
            val nothing = WidgetSettings.nothingStyle(context)
            val live = if (nothing) nothingTint(p, slot == 1, status)
                else if (p.glass) Palette.withAlpha(p.ink, if (slot == 1 || status < 0 || com.spizganed.quickbuds.ui.ModelTestAuto.inEar(status)) 0.95f else if (status == 4 || status == 0) 0.45f else 0.7f)
                else BudsStatusView.wearTint(p, slot == 1, status)
            if (k >= 1f) return live
            val ghost = if (nothing) nothingTint(p, false, 4) else Palette.withAlpha(p.textSecondary, 0.45f)
            return androidx.core.graphics.ColorUtils.blendARGB(ghost, live, k)
        }

        @Volatile private var awaitLevels = false
        /** The levels a disconnect empties from. */
        @Volatile private var sweepState: WidgetStateStore.State? = null
        /** The Connect chip's loading state: set while a connect from the widget (or the app) is under way. */
        @Volatile private var connecting = false
        @Volatile private var connectTick = 0
        private val connectHandler = android.os.Handler(android.os.Looper.getMainLooper())
        private var connectTicker: Runnable? = null

        /** Starts or ends the chip's loading state. It ends by itself after 15 s. */
        fun setConnecting(context: Context, on: Boolean) {
            val app = context.applicationContext
            connectTicker?.let { connectHandler.removeCallbacks(it) }
            connecting = on
            connectTick = 0
            refreshAll(app)
            if (!on) return
            val started = System.currentTimeMillis()
            val r = object : Runnable {
                override fun run() {
                    if (System.currentTimeMillis() - started > 15_000) return setConnecting(app, false)
                    connectTick++
                    refreshAll(app)
                    connectHandler.postDelayed(this, 450)
                }
            }
            connectTicker = r
            connectHandler.postDelayed(r, 450)
        }

        /** A connect or disconnect plays: the battery widgets take no other update until it ends. */
        @Volatile private var sweeping = false
        private var sweepEnd: Runnable? = null
        private val sweepHandler = android.os.Handler(android.os.Looper.getMainLooper())
        /** A connect or disconnect: this many pictures of each ring, this far apart. The dot style moves in 8 steps, as in the app. */
        private const val SWEEP_FRAMES = 26
        /** One picture takes a frame of a 60 Hz screen, and the first one a little longer. */
        private const val SWEEP_MS = SWEEP_FRAMES * 17L + 80L
        private const val SWEEP_STEP_MS = 15L
        /**
         * The pictures' size limit in px. The system takes 6 bytes per screen pixel in one update; three rings' frames get
         * three quarters of that.
         */
        private fun sweepMaxPx(c: Context): Int {
            val size = android.graphics.Point()
            @Suppress("DEPRECATION")
            (c.getSystemService(Context.WINDOW_SERVICE) as android.view.WindowManager).defaultDisplay.getRealSize(size)
            return minOf(160, kotlin.math.sqrt(6.0 * size.x * size.y * 0.75 / (SWEEP_FRAMES * 3 * 4)).toInt())
        }
        /**
         * Connect: the rings fill from 0 to their level and the glyphs take their colour. Disconnect: the reverse, from
         * [last] (the levels before the link dropped). One update carries all the pictures and the launcher plays them by itself
         * (widget_frames.xml), only while the screen is on; the chip shows when it ends.
         */
        fun animate(context: Context, connecting: Boolean, last: WidgetStateStore.State?) {
            val app = context.applicationContext
            // A connect has no levels yet (the buds report a moment later): the page stays blank until they do, or for 4 s.
            if (connecting) {
                val st = WidgetStateStore.read(app)
                if (st.leftBattery < 0 && st.caseBattery < 0 && st.rightBattery < 0) {
                    stopSweep()
                    awaitLevels = true
                    sweepHandler.postDelayed({ if (awaitLevels) { awaitLevels = false; sweep(app, true, null) } }, 4000)
                    return refreshAll(app)
                }
            }
            awaitLevels = false
            sweep(app, connecting, last)
        }

        private fun stopSweep() {
            sweepEnd?.let { sweepHandler.removeCallbacks(it) }
            sweepEnd = null; sweeping = false; sweepState = null
        }

        private fun sweep(context: Context, connecting: Boolean, last: WidgetStateStore.State?) {
            val app = context.applicationContext
            stopSweep()
            if (!animates(app) || (!connecting && last == null)) return refreshAll(app)
            sweepState = last
            sweeping = true
            glides.clear()
            // The controls widgets have no rings to play: they update at once.
            refreshAll(app)
            val end = Runnable { stopSweep(); lastSig.clear(); refreshAll(app) }
            sweepEnd = end
            // The pictures take a moment to draw: not on the main thread.
            Thread {
                try {
                    val pictures = HashMap<String, List<Bitmap>>()
                    val mgr = AppWidgetManager.getInstance(app)
                    for ((cls, kind) in providers) if (kind != Kind.CONTROLS) for (id in mgr.getAppWidgetIds(ComponentName(app, cls))) {
                        if (sweepEnd === end) sendSweep(app, mgr, id, kind, connecting, pictures)
                    }
                } catch (t: Throwable) {
                    Log.e("BudsWidget", "sweep failed", t)
                }
                sweepHandler.post { if (sweepEnd === end) sweepHandler.postDelayed(end, SWEEP_MS) }
            }.start()
        }

        private fun sendSweep(c: Context, mgr: AppWidgetManager, id: Int, kind: Kind, connecting: Boolean, pictures: HashMap<String, List<Bitmap>>) {
            val fit = fit(c, kind, id)
            val state = WidgetStateStore.read(c)
            val (v, child) = build(c, state, kind, id, fit, sweep = true)
            // The controls page of a two-page widget shows no rings.
            if (fit.units > 0 && (child == 0 || !fit.shape.paged)) {
                val shown = if (state.connected) state else sweepState ?: state
                val p = WidgetSettings.palette(c)
                val neck = ModelCatalog.profile(c).oneButton
                val levels = intArrayOf(shown.leftBattery, shown.caseBattery, shown.rightBattery)
                val statuses = if (neck) intArrayOf(-1, -1, -1) else intArrayOf(shown.leftStatus, -1, shown.rightStatus)
                for (slot in if (neck) 0..0 else 0..2) {
                    val list = pictures.getOrPut("$slot ${fit.ring}") { ringPictures(c, p, levels[slot], if (neck) SLOT_NECK else slot, statuses[slot], fit.ring, connecting) }
                    val f = RemoteViews(c.packageName, R.layout.widget_frames)
                    f.setInt(R.id.w_frames, "setFlipInterval", SWEEP_STEP_MS.toInt())
                    FRAME_VIEWS.forEachIndexed { i, view -> f.setImageViewBitmap(view, list[minOf(i, list.lastIndex)]) }
                    v.addView(FRAMES[slot], f)
                    v.setViewVisibility(PANELS[slot][1], View.INVISIBLE)
                }
            }
            noteLit(c, id, state)
            send(c, mgr, id, fit, v, child)
        }

        /** The pictures of a ring that fills from empty and fades in, or the reverse. */
        private fun ringPictures(c: Context, p: Palette, level: Int, slot: Int, status: Int, sizeDp: Float, connecting: Boolean): List<Bitmap> {
            val dots = WidgetSettings.nothingStyle(c)
            val px = ThemeRes.dp(c, sizeDp).coerceAtLeast(1)
            // The dot grid needs its own size; the others scale up on screen.
            val max = sweepMaxPx(c)
            val scale = if (dots || px <= max) 1f else max / px.toFloat()
            val steps = if (dots) 8 else SWEEP_FRAMES
            val made = HashMap<Int, Bitmap>()
            return List(SWEEP_FRAMES) { i ->
                val step = (i + 1) * steps / SWEEP_FRAMES
                made.getOrPut(step) {
                    val t = step / steps.toFloat()
                    val eased = 1f - (1f - t) * (1f - t)
                    val k = if (connecting) eased else 1f - eased
                    val full = ring(c, p, if (level < 0) -1 else Math.round(level * k), slot, status, sizeDp * scale, k)
                    Bitmap.createBitmap(full.width, full.height, Bitmap.Config.ARGB_8888).also {
                        Canvas(it).drawBitmap(full, 0f, 0f, Paint().apply { alpha = (255 * k).toInt() })
                    }
                }
            }
        }

        /**
         * Nothing style: ring and glyph drawn as one, then turned into one dot matrix, so the ring's dots sit on the
         * glyph's grid, [px] square. The same [RING_CELLS] on every size, so each ring is the 2x2's image scaled.
         * [tint] opaque, since a dot is either there or not. Also the app's home rings (BudsStatusView).
         */
        /** The ring slot of a neckband's one level: its own glyph ([R.drawable.ic_neckband]). */
        const val SLOT_NECK = 3

        /** Glass: the neckband glyph's highlight runs over its top 35%, the earbuds and the top of the cables ([GlassArt.Glyph] budZone). */
        const val NECK_BUD_ZONE = 0.35f

        private fun glyphRes(slot: Int) = when (slot) {
            0 -> R.drawable.ic_bud_left; 1 -> R.drawable.ic_case; SLOT_NECK -> R.drawable.ic_neckband; else -> R.drawable.ic_bud_right
        }

        fun dotRing(context: Context, p: Palette, level: Int, slot: Int, tint: Int, px: Int): Bitmap {
            val n = RING_CELLS
            val stroke = { size: Float -> size * 2.6f / n }
            val fill = if (slot == 1) 1.22f else 1.18f
            if (slot == SLOT_NECK) {
                // The neckband's cables are a third of a cell wide: its glyph has its own pass, where the whole cell
                // counts and 30% cover lights a dot. The ring keeps the normal pass, so it matches the other rings.
                val out = matrix(n, n, px / n.toFloat(), despeckle = true) { c, size -> drawRing(context, c, size, p, level, slot, tint, stroke(size), dim(p), fill, withGlyph = false) }
                val glyph = matrix(n, n, px / n.toFloat(), min = 76, centre = false, despeckle = true) { c, size -> drawRing(context, c, size, p, level, slot, tint, stroke(size), dim(p), fill, ring = false) }
                Canvas(out).drawBitmap(glyph, 0f, 0f, null)
                return out
            }
            return matrix(n, n, px / n.toFloat(), despeckle = slot != 1) { c, size ->
                val g = drawRing(context, c, size, p, level, slot, tint, stroke(size), dim(p), fill)
                if (slot == 1) clearLed(c, g, size / n)
            }
        }

        /** Outline track, accent arc from 12 o'clock, and the glyph in [tint] at its true ratio, in a [size] square. */
        /** [fill] scales the glyph's box: Nothing's thin ring sits closer around a bigger glyph. */
        /** [ring] and [withGlyph] (Material and Nothing only): draw just the ring or just the glyph, for the dot grid's separate passes. */
        private fun drawRing(context: Context, c: Canvas, size: Float, p: Palette, level: Int, slot: Int, tint: Int, stroke: Float = size * 0.085f, track: Int = p.outline, fill: Float = 1f, ring: Boolean = true, withGlyph: Boolean = true): android.graphics.Rect {
            if (p.glass) {
                // Glass: the same ring and glyph as the app's home tile.
                GlassArt.ring(c, size / 2, size / 2, size, if (level in 1..100) level / 100f else 0f, p.accent, p.ink, p.glassLight)
                val bud = slot == 0 || slot == 2
                val d = context.getDrawable(glyphRes(slot))!!.mutate()
                val gw = size * (if (bud) 31f else 52f) / 90f * fill
                val gh = size * (if (slot == SLOT_NECK) 56.7f else 42f) / 90f * fill
                GlassArt.Glyph(d, if (slot == SLOT_NECK) NECK_BUD_ZONE else 0f).draw(c, size / 2, size / 2, gw, gh, tint, size / 90f, p.glassLight)
                return android.graphics.Rect(((size - gw) / 2).toInt(), ((size - gh) / 2).toInt(), ((size + gw) / 2).toInt(), ((size + gh) / 2).toInt())
            }
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = stroke; strokeCap = Paint.Cap.ROUND }
            val box = RectF(stroke / 2, stroke / 2, size - stroke / 2, size - stroke / 2)
            if (ring) {
                paint.color = track
                c.drawOval(box, paint)
                if (level in 1..100) {
                    paint.color = p.accent
                    c.drawArc(box, -90f, 360f * level / 100f, false, paint)
                }
            }
            val isCase = slot == 1
            val neck = slot == SLOT_NECK
            val glyph = context.getDrawable(glyphRes(slot))!!.mutate()
            val ratio = if (isCase) 496f / 400f else if (neck) 320f / 349f else 176f / 272f
            // Largest boxes whose corners still clear the ring's inner edge.
            val boxH = size * (if (isCase) 0.46f else if (neck) 0.56f else 0.6f) * fill
            val boxW = size * (if (isCase || neck) 0.62f else 0.42f) * fill
            val (w, h) = if (ratio < boxW / boxH) boxH * ratio to boxH else boxW to boxW / ratio
            val gl = android.graphics.Rect(((size - w) / 2).toInt(), ((size - h) / 2).toInt(), ((size + w) / 2).toInt(), ((size + h) / 2).toInt())
            glyph.setTint(tint)
            glyph.setBounds(gl)
            if (withGlyph) glyph.draw(c)
            return glyph.bounds
        }

        /**
         * Nothing: clears the dot-matrix cells ([cell] px) of the case glyph drawn in [g] that hold its details, so they
         * always show: the LED (a 9-unit hole at 247.6, 316.5 of 496 x 400) empties one dot, the lid cut (y 137 to
         * 152.6) one row. Both are under a cell tall and fell between cell centres at some sizes.
         */
        private fun clearLed(c: Canvas, g: android.graphics.Rect, cell: Float) {
            val clear = Paint().apply { xfermode = android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.CLEAR) }
            fun cellOf(v: Float) = Math.floor(v / cell.toDouble()).toFloat() * cell
            val x = cellOf(g.left + 247.6f / 496 * g.width())
            val y = cellOf(g.top + 316.5f / 400 * g.height())
            c.drawRect(x, y, x + cell, y + cell, clear)
            val lid = cellOf(g.top + 144.8f / 400 * g.height())
            c.drawRect(g.left.toFloat(), lid, g.right.toFloat(), lid + cell, clear)
        }

        /**
         * The mode icons and the bolt as dot art. White. Null: not one of them.
         *
         * Mode icons are drawn like the battery rings: strokes 1.5 cells, gaps 1.5+
         * (2 cells merged High's rings), on a [MODE_GRID] grid, one dot per covered cell ([matrix]). Thin one-dot rings read as lines,
         * not dots, and grid-snapped thin circles came out square. Each icon fills its box: the outer ring
         * touches the edge. Sizes in cells from the centre.
         *
         * The bolt: pixel art on its own grid (the rows asked for), lines two dots thick.
         */
        private fun gridIcon(res: Int, rowsIn: Int): Bitmap? {
            if (res != R.drawable.ic_low_latency) return modeIcon(res)
            val n = rowsIn or 1                          // odd
            val k = n / 24f                              // cells per vector unit
            val cells = HashSet<Int>()
            fun set(x: Int, y: Int) { if (x in 0 until n && y in 0 until n) cells.add(y * n + x) }
            fun cx(u: Float) = Math.round(u * k - 0.5f + (n - 24 * k) / 2f)
            /** Two dots thick: the second dot beside a steep line, under a flat one. */
            fun line(x1: Float, y1: Float, x2: Float, y2: Float) {
                val dx = cx(x2) - cx(x1); val dy = cx(y2) - cx(y1)
                val steps = Math.max(Math.abs(dx), Math.abs(dy)).coerceAtLeast(1)
                val steep = Math.abs(dy) > Math.abs(dx)
                for (i in 0..steps) {
                    val x = Math.round(cx(x1) + dx * i / steps.toFloat()); val y = Math.round(cx(y1) + dy * i / steps.toFloat())
                    set(x, y); if (steep) set(x + 1, y) else set(x, y + 1)
                }
            }
            line(15f, 1.5f, 6.5f, 12.5f); line(6.5f, 12.5f, 17.5f, 11.5f); line(17.5f, 11.5f, 9f, 22.5f)
            val pitch = 8f
            val out = Bitmap.createBitmap((n * pitch).toInt(), (n * pitch).toInt(), Bitmap.Config.ARGB_8888)
            val cv = Canvas(out)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
            for (i in cells) cv.drawCircle((i % n + 0.5f) * pitch, (i / n + 0.5f) * pitch, pitch * 0.42f, paint)
            return out
        }

        /**
         * A mode icon (see [gridIcon]), or null. Also the app's noise-control segments (AncSegmentedView). Sizes in cells of the [MODE_GRID] grid, from the centre (15.5).
         * Rings are 2 cells wide on radii of k + 0.5, so each covers exactly the dots k and k + 1 out along an
         * axis: edges on cell boundaries left stray dots between rings. Gaps are 2+ cells.
         */
        fun modeIcon(res: Int, pitch: Float = 8f): Bitmap? {
            val n = MODE_GRID
            val m = n / 2f
            val out = m - 1f                             // the outer ring: dots 14 and 15, the last ones in the box
            val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE; style = Paint.Style.STROKE; strokeWidth = 2f; strokeCap = Paint.Cap.ROUND }
            val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
            val draw: (Canvas) -> Unit = when (res) {
                R.drawable.ic_mode_anc_low -> { c -> c.drawCircle(m, m, 5.4f, fill); c.drawCircle(m, m, out, stroke) }
                R.drawable.ic_mode_anc_medium -> { c -> c.drawCircle(m, m, 3.9f, fill); c.drawCircle(m, m, out - 5f, stroke); c.drawCircle(m, m, out, stroke) }
                R.drawable.ic_mode_anc_high -> { c -> c.drawCircle(m, m, 3.4f, fill); for (r in 0..2) c.drawCircle(m, m, out - 4f * r, stroke) }
                // The outer arc leaves the top-right open for the sparkle, as in the vector.
                R.drawable.ic_mode_anc_smart -> { c ->
                    c.drawCircle(m, m, 3.9f, fill); c.drawCircle(m, m, out - 5f, stroke)
                    c.drawArc(RectF(m - out, m - out, m + out, m + out), -20f, 280f, false, stroke)
                    sparkle(c, n - 5.5f, 5.5f, 3.7f, stroke)
                }
                // Identical 3x3-dot blocks spaced evenly (8 inner, 12 outer), half a step off the axes so the pattern is
                // symmetric: grid-sampled dashes each came out a different shape.
                R.drawable.ic_mode_transparency -> { c ->
                    c.drawCircle(m, m, 3.9f, fill)
                    for ((r, count) in listOf(9.2f to 8, 13.9f to 12)) for (i in 0 until count) {
                        val a = 2 * Math.PI * (i + 0.5) / count
                        // Snapped to whole cells, so every block covers the same 3x3 dots.
                        val x = Math.round(m + r * Math.cos(a).toFloat() - 1.5f).toFloat()
                        val y = Math.round(m + r * Math.sin(a).toFloat() - 1.5f).toFloat()
                        c.drawRect(x, y, x + 3f, y + 3f, fill)
                    }
                }
                R.drawable.ic_mode_adaptive -> { c ->
                    val x = m - 2f; val y = m + 2f; val r = out - 2f
                    c.drawCircle(x, y, 3.9f, fill); c.drawCircle(x, y, r, stroke)
                    sparkle(c, n - 5.5f, 5.5f, 3.7f, stroke)
                }
                R.drawable.ic_mode_off -> { c ->
                    c.drawCircle(m, m, out, stroke)
                    val d = out * 0.7071f
                    c.drawLine(m - d, m - d, m + d, m + d, stroke)
                }
                else -> return null
            }
            return matrix(n, n, pitch) { c, size -> c.save(); c.scale(size / n, size / n); draw(c); c.restore() }
        }

        /** A plus-shaped sparkle centred on ([x], [y]), arms [arm] cells long. */
        private fun sparkle(c: Canvas, x: Float, y: Float, arm: Float, stroke: Paint) {
            c.drawLine(x - arm, y, x + arm, y, stroke)
            c.drawLine(x, y - arm, x, y + arm, stroke)
        }

        /**
         * The Nothing style's icon dot pitch, the same on every size: finer on the 2x2 made the mode
         * icons stop reading as dots.
         */
        private const val DOT_DP = 1.87f

        /**
         * Dots per icon, the same on every size: the 2x2 is the baseline and the bigger widgets show
         * the same icons with bigger dots. Battery rings: cells across; the rest:
         * rows of the icon.
         */
        private const val RING_CELLS = 42
        /**
         * The mode icons' grid, the same in the list and on the controls page of every size: per-size grids
         * rounded the rings differently, so the same icon changed shape between screens.
         * 31: 21 made the icons' circles square once they filled their boxes. High's ball and
         * three 2-cell rings with 2-cell gaps fit.
         */
        private const val MODE_GRID = 31

        /**
         * The Nothing style's glyph shade, which replaces the wear text: in ear `text`, out of
         * ear `textSecondary` at 65% over the card, in case a third, darker grey, below the ring's unlit dots ([dim]) so it is not
         * mistaken for them. Opaque, since a dot is either there or not. The case glyph is always `text`.
         */
        fun nothingTint(p: Palette, isCase: Boolean, status: Int): Int = when {
            // The accent for a bud in the ear and the case; darker out of the ear, darkest in the case (as in the other styles).
            isCase || status < 0 || com.spizganed.quickbuds.ui.ModelTestAuto.inEar(status) -> p.accent
            status == 4 || status == 0 -> Palette.blend(boxColor(p), p.accent, 0.3f)
            else -> Palette.blend(boxColor(p), p.accent, 0.6f)
        }

        /** Unlit dots (a ring's empty part): halfway to the secondary text, the outline was too faint. */
        private fun dim(p: Palette) = Palette.blend(boxColor(p), p.textSecondary, 0.5f)

        /**
         * An icon: the drawable itself (Material), or its dot-matrix version (Nothing), [dp] tall on the
         * widget. Tinted by the caller's colour filter. Dots [pitch] dp apart ([dotDp]).
         */
        private fun icon(context: Context, v: RemoteViews, id: Int, res: Int, dp: Float, pitch: Float = DOT_DP) {
            if (!WidgetSettings.nothingStyle(context)) return v.setImageViewResource(id, res)
            val rows = Math.round(dp / pitch).coerceAtLeast(5)
            gridIcon(res, rows)?.let { return v.setImageViewBitmap(id, it) }
            val d = context.getDrawable(res)!!.mutate()
            // Transparency's dashed rings: only cells whose centre sits well inside a dash, so each
            // dash becomes a clean dot instead of noise from dashes straddling cells.
            val cols = Math.round(rows * d.intrinsicWidth.toFloat() / d.intrinsicHeight).coerceAtLeast(1)
            v.setImageViewBitmap(id, when (res) {
                R.drawable.ic_mode_transparency -> dots(d, cols, rows, 8, min = 220, centre = true)
                // Plain shapes: whole-cell coverage keeps thin diagonals (the bolt's tips).
                else -> dots(d, cols, rows, 8, min = 90)
            })
        }

        /** [d] as a dot matrix ([matrix]), every dot in [color]. */
        private fun dots(d: android.graphics.drawable.Drawable, cols: Int, rows: Int, pitch: Int, color: Int = Color.WHITE, min: Int = 90, centre: Boolean = false): Bitmap =
            matrix(cols, rows, pitch.toFloat(), min, color, centre) { c, _ ->
                d.setTint(Color.WHITE)
                d.setBounds(0, 0, c.width, c.height)
                d.draw(c)
            }

        /**
         * A drawing as a dot matrix like Nothing's own widgets. [draw] paints a [cols] x [rows] grid at
         * 8 px per cell (its size argument is the width in px); each cell at least [min] / 255 covered
         * gets one round dot, [pitch] px apart. With [centre], only the cell's middle quarter counts:
         * a thin cut through it (the bud head's ring, the case lid) empties the dot instead of being
         * averaged away. Without, the whole cell: a thin stroke (the bolt's tips) keeps its dots. The dot takes [color], or when null the colour of the most
         * opaque pixel there (an antialiased edge pixel would give a dark dot).
         */
        private fun matrix(cols: Int, rows: Int, pitch: Float, min: Int = 128, color: Int? = null, centre: Boolean = true, despeckle: Boolean = false, draw: (Canvas, Float) -> Unit): Bitmap {
            val ss = 8
            val bw = cols * ss
            val big = Bitmap.createBitmap(bw, rows * ss, Bitmap.Config.ARGB_8888)
            draw(Canvas(big), bw.toFloat())
            val px = IntArray(bw * rows * ss).also { big.getPixels(it, 0, bw, 0, 0, bw, rows * ss) }
            val out = Bitmap.createBitmap(Math.round(cols * pitch).coerceAtLeast(1), Math.round(rows * pitch).coerceAtLeast(1), Bitmap.Config.ARGB_8888)
            val c = Canvas(out)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            val lit = BooleanArray(cols * rows)
            val colors = IntArray(cols * rows)
            for (y in 0 until rows) for (x in 0 until cols) {
                var sum = 0
                var solid = 0
                val a = if (centre) ss / 4 else 0
                val b = if (centre) ss * 3 / 4 else ss
                for (j in a until b) for (i in a until b) {
                    val v = px[(y * ss + j) * bw + x * ss + i]
                    sum += v ushr 24
                    if (v ushr 24 > solid ushr 24) solid = v
                }
                if (sum / ((b - a) * (b - a)) < min) continue
                lit[y * cols + x] = true
                colors[y * cols + x] = color ?: (solid or 0xFF000000.toInt())
            }
            // [despeckle]: a lone dot (the bud's tip over the head) is left out.
            fun on(x: Int, y: Int) = x in 0 until cols && y in 0 until rows && lit[y * cols + x]
            for (y in 0 until rows) for (x in 0 until cols) {
                if (!lit[y * cols + x]) continue
                if (despeckle && !on(x - 1, y) && !on(x + 1, y) && !on(x, y - 1) && !on(x, y + 1)) continue
                paint.color = colors[y * cols + x]
                c.drawCircle((x + 0.5f) * pitch, (y + 0.5f) * pitch, pitch * 0.42f, paint)
            }
            return out
        }

        /** The pages' spacing in dp, per style. Mirrors scripts/widget-layouts.py `GEO`; keep them equal. */
        private class Geo(val side: Float, val vert: Float, val gap: Float)
        private val GEO_NOTHING = Geo(3f, 7f, 4f)
        private val GEO_MATERIAL = Geo(5f, 8f, 4f)
        private fun geo(c: Context) = if (WidgetSettings.nothingStyle(c)) GEO_NOTHING else GEO_MATERIAL

        /** A percentage's font at [sizeDp], for measuring. */
        private fun pctPaint(context: Context, sizeDp: Float) = Paint().apply {
            typeface = if (WidgetSettings.nothingStyle(context)) android.graphics.Typeface.create(ThemeRes.dotFont(context), android.graphics.Typeface.BOLD)
                else materialFont(context, true)
            textSize = sizeDp * context.resources.displayMetrics.density
        }

        /** The level as the widgets show it: just the number, or a dash. */
        private fun pctLabel(level: Int) = if (level !in 0..100) "—" else "$level"

        private fun openAppPI(context: Context): PendingIntent = PendingIntent.getActivity(
            context, 400, Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        /**
         * The main screen's Connect, from the widget. With the background service off the widget
         * does not start the service ([BudsService.backgroundAllowed]), so it opens the app instead.
         */
        private fun connectPI(context: Context): PendingIntent {
            if (!BudsService.backgroundAllowed(context)) return openAppPI(context)
            val intent = Intent(context, BudsService::class.java)
                .setAction(BudsService.ACTION_FORCE_CONNECT)
                .putExtra(BudsService.EXTRA_WITH_AUDIO, true)
                .putExtra(BudsService.EXTRA_USER_CONNECT, true)
            return PendingIntent.getForegroundService(context, 401, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }

        /**
         * A tap for [WidgetActionReceiver]. The data URI makes each (widget, action, target) its own
         * PendingIntent. [swap] is the page to switch to ([WidgetActions.EXTRA_PAGE]). Background service off: no service
         * takes the tap when the app is closed, so it opens the app (an activity intent; a receiver may not start one).
         */
        private fun receiverPI(context: Context, action: String, id: Int, target: String? = null, swap: Kind? = null, feature: Int = -1): PendingIntent {
            if (!BudsService.backgroundAllowed(context)) return openAppPI(context)
            val intent = Intent(context, WidgetActionReceiver::class.java).apply {
                this.action = action
                data = Uri.parse("quickbuds-widget://$id/$action/${target.orEmpty()}")
                putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
                if (target != null) putExtra(WidgetActions.EXTRA_ANC_TARGET, target)
                if (swap != null) putExtra(WidgetActions.EXTRA_PAGE, swap.name)
                if (feature >= 0) putExtra(WidgetActions.EXTRA_FEATURE, feature)
            }
            return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }
    }
}

/** 4x2. Keeps the original class name so placed widgets still work. */
class AncWidgetProvider : QuickBudsWidget(Kind.COMBINED) {
    companion object {
        fun refreshAll(context: Context) = QuickBudsWidget.refreshAll(context)
        fun animate(context: Context, connecting: Boolean, last: WidgetStateStore.State?) = QuickBudsWidget.animate(context, connecting, last)
        fun setConnecting(context: Context, on: Boolean) = QuickBudsWidget.setConnecting(context, on)
    }
}

/** 2x2, battery page only. */
class BatteryOnlyWidgetProvider : QuickBudsWidget(Kind.BATTERY_ONLY)

/** 3x1, battery strip only. It resizes to a column. */
class BatteryStripWidgetProvider : QuickBudsWidget(Kind.BATTERY_RINGS)

/** 2x2, controls page only. */
class ControlsWidgetProvider : QuickBudsWidget(Kind.CONTROLS)

/** 1x1, the Noise cycle button only; it fills every size. Its button list is fixed. */
class NoiseCycleWidgetProvider : QuickBudsWidget(Kind.CONTROLS) {
    override fun onUpdate(context: Context, mgr: AppWidgetManager, ids: IntArray) {
        for (id in ids) WidgetSettings.setButtons(context, id, listOf("cycle"))
        super.onUpdate(context, mgr, ids)
    }

    override fun onAppWidgetOptionsChanged(context: Context, mgr: AppWidgetManager, id: Int, options: android.os.Bundle) {
        WidgetSettings.setButtons(context, id, listOf("cycle"))
        super.onAppWidgetOptionsChanged(context, mgr, id, options)
    }
}
