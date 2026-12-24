package com.spizganed.quickbuds.ui

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Paint
import android.graphics.drawable.Drawable
import android.graphics.drawable.LayerDrawable
import android.util.AttributeSet
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.graphics.PorterDuff
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.Switch
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.spizganed.quickbuds.R

/**
 * Builds the rows inside the main screen's settings card.
 *
 * WHY ROWS ARE BUILT IN CODE AND NOT IN XML
 * Every row is the same shape (icon, title + subtitle, control) and only the
 * control differs. Six near-identical blocks in XML would mean six places to edit
 * on any change, and — more importantly — the theme has to tint each icon and
 * switch, which XML cannot do for a vector drawable. Building them here keeps
 * "what a row looks like" in exactly one place.
 *
 * The row is a plain LinearLayout rather than a custom View class: it needs no
 * state of its own, so a custom ViewGroup would be ceremony with no payoff.
 */
object SettingRowFactory {

    /**
     * One settings row: 62dp (56dp in Material), 16dp padding, 14dp gap, 24dp accent icon (none
     * when [iconRes] is 0), title + optional subtitle, optional [value] text, then [trailing],
     * each 12dp after the text and all on one right edge. On a narrow screen or at a large font a
     * [buildValue] text goes under the title. The whole row is the hit target, with a ripple.
     *
     * WRAP_CONTENT + minimumHeight, NOT a fixed height: a gesture binding can name several
     * actions, and a fixed height clipped it.
     */
    fun build(
        context: Context,
        iconRes: Int,
        titleRes: Int,
        subtitleRes: Int,
        trailing: View?,
        value: View? = null,
        minHeightDp: Float = 62f,
        leading: View? = null,
        onClick: (() -> Unit)? = null
    ): LinearLayout {
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        val row = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
            )
            // Material: the M3 list item heights (56dp two-line rows).
            minimumHeight = dp(if (ThemeRes.material(context)) minOf(minHeightDp, 56f) else minHeightDp)
            setPadding(dp(16f), dp(12f), dp(16f), dp(12f))
            if (onClick != null) {
                background = ThemeRes.ripple(context)
                setOnClickListener { onClick() }
                if (!ThemeRes.nothing(context)) Motion.press(this)
            }
        }

        // Keep the leading view's own size: a plain View (the colour swatch) forced to WRAP_CONTENT
        // takes the whole row width, squeezing the title to one letter per line.
        if (leading != null) row.addView(leading, (leading.layoutParams as? LinearLayout.LayoutParams
            ?: LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
        ).apply { marginEnd = dp(14f) })
        if (iconRes != 0) row.addView(ImageView(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(24f), dp(24f)).apply { marginEnd = dp(14f) }
            scaleType = ImageView.ScaleType.FIT_CENTER
            // Material: on-surface-variant (secondary text), as Google's lists.
            setImageDrawable(ThemeRes.tint(context, iconRes, ThemeRes.color(context,
                if (ThemeRes.material(context)) R.attr.appColorTextSecondary else R.attr.appColorAccent)))
            contentDescription = ""
            tag = ICON_TAG
        })

        val textColumn = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            tag = TEXT_TAG
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        textColumn.addView(WholeWords(context).apply {
            if (titleRes != 0) setText(titleRes)
            tag = TITLE_TAG
            setTextColor(ThemeRes.color(context, R.attr.appColorTextPrimary))
            textSize = 16f
            typeface = ThemeRes.medium(context)
        })
        if (subtitleRes != 0) {
            textColumn.addView(TextView(context).apply {
                setText(subtitleRes)
                setTextColor(ThemeRes.color(context, R.attr.appColorTextSecondary))
                textSize = 13f
                setPadding(0, dp(2f), 0, 0)
                // Tagged so a live row (hi-res codec) can swap its subtitle text
                // without rebuilding the row and losing its switch state.
                tag = SUBTITLE_TAG
            })
        }
        row.addView(textColumn)
        if (value is TextView && value.tag == VALUE_TAG && valueRoom(context) < dp(VALUE_MIN_ROOM * context.resources.configuration.fontScale)) {
            value.gravity = Gravity.START
            value.maxWidth = Int.MAX_VALUE
            value.setPadding(0, dp(2f), 0, 0)
            textColumn.addView(value)
        } else if (value != null) row.addView(value, ((value.layoutParams as? LinearLayout.LayoutParams)
            ?: LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT)
        ).apply { marginStart = dp(12f) })
        if (trailing != null) row.addView(FrameLayout(context).apply {
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { marginStart = dp(12f) }
            addView(trailing, FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.END or Gravity.CENTER_VERTICAL
            ))
        })
        return row
    }

    /**
     * The row's subtitle, created empty if the row was built without one, so a caller can fill
     * it at runtime (active preset name, installed version).
     */
    fun subtitle(context: Context, row: LinearLayout): TextView {
        row.findViewWithTag<TextView>(SUBTITLE_TAG)?.let { return it }
        val column = row.findViewWithTag<LinearLayout>(TEXT_TAG)
        return TextView(context).apply {
            setTextColor(ThemeRes.color(context, R.attr.appColorTextSecondary))
            textSize = 13f
            setPadding(0, ThemeRes.dp(context, 2f), 0, 0)
            tag = SUBTITLE_TAG
            column.addView(this)
        }
    }

    /**
     * Marks [row] as the selected one, or not: the one look for every list ([ThemeRes.SelectedFill], behind the text). The title
     * keeps its colour. [inList]: the row is a tile of a [card] or [splitList] (a dialog's rows are not).
     */
    fun select(row: View, on: Boolean, animate: Boolean = true, inList: Boolean = true) {
        row.isSelected = on
        if (row.background !is SelectedBackground) {
            if (!on) return
            // Taken off first: a view clears the callback of the background it drops, and the ripple stays in use.
            val under = row.background
            row.background = null
            row.background = SelectedBackground(ThemeRes.SelectedFill(row.context, inList), under)
        }
        (row.background as SelectedBackground).fill.show(on, animate)
    }

    private class SelectedBackground(val fill: ThemeRes.SelectedFill, under: Drawable?) :
        LayerDrawable(listOfNotNull(fill, under).toTypedArray<Drawable>())

    /** The tick box of a row in a multi-select list. [checkBox] paints its state. */
    fun checkBox(context: Context): ImageView = ImageView(context).apply {
        val size = ThemeRes.dp(context, 22f)
        layoutParams = LinearLayout.LayoutParams(size, size).apply { marginEnd = ThemeRes.dp(context, 14f) }
        val pad = ThemeRes.dp(context, 3f)
        setPadding(pad, pad, pad, pad)
        contentDescription = ""
    }

    fun checkBox(box: ImageView, on: Boolean) {
        val context = box.context
        val p = ThemeRes.palette(context)
        val nothing = ThemeRes.nothing(context)
        box.background = when {
            nothing -> DotArt.Box(context, p.card, if (on) p.accent else p.textSecondary, 4f)
            on -> ThemeRes.shape(context, p.accent, null, 6f)
            else -> ThemeRes.shape(context, android.graphics.Color.TRANSPARENT, p.textSecondary, 6f, 2f)
        }
        box.setImageDrawable(if (on) ThemeRes.tint(context, R.drawable.ic_check, if (nothing) p.accent else p.onAccent) else null)
    }

    /** The Left / Right choice of a page: one segmented control, the full width. [onPick] gets 0 or 1 after the control moved. */
    fun sides(context: Context, leftRes: Int, rightRes: Int, selected: Int, onPick: (Int) -> Unit): AncSegmentedView =
        AncSegmentedView(context, listOf(context.getString(leftRes), context.getString(rightRes))).apply {
            this.selected = selected
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
            onSegmentTapped = { i -> if (i != this.selected) { this.selected = i; onPick(i) } }
        }

    /** Six dots: this row can be dragged. Goes in as the row's `leading` view. */
    fun dragHandle(context: Context): View = View(context).apply {
        layoutParams = LinearLayout.LayoutParams(ThemeRes.dp(context, 12f), ThemeRes.dp(context, 18f))
        background = DotArt.Pattern(context, 2, 3, 6f) { _, _ -> true }.also { it.setTint(ThemeRes.color(context, R.attr.appColorTextSecondary)) }
    }

    /** The views [lockOffline] switched off, so that it switches on only those again. */
    private val lockedViews = java.util.WeakHashMap<View, Boolean>()
    private const val OFFLINE_TAG = "offline_note"

    /**
     * A page whose settings live in the buds: with no connection all of [root] ([screen]) under its title, the first child, is
     * dimmed and takes no input, and one line says why. Call it after each render and on each connection change.
     */
    fun lockOffline(root: LinearLayout, connected: Boolean) {
        var note = root.findViewWithTag<View>(OFFLINE_TAG)
        if (note == null && !connected) {
            note = sectionLabel(root.context, R.string.dual_not_connected).apply { tag = OFFLINE_TAG }
            root.addView(note, 1)
        }
        note?.visibility = if (connected) View.GONE else View.VISIBLE
        for (i in 1 until root.childCount) {
            val v = root.getChildAt(i)
            if (v === note) continue
            val alpha = if (connected) 1f else 0.35f
            // Before the first layout it is just there: [Entrance] fades a card in to the alpha it has then.
            if (!root.isLaidOut) v.alpha = alpha
            // Only on a change: a later call must not disturb a card that folds.
            else if (connected == v in lockedViews) v.animate().alpha(alpha)
                .setStartDelay(0).setDuration(Motion.FAST_MS).setInterpolator(Motion.STANDARD).start()
            lockDeep(v, !connected)
        }
    }

    private fun lockDeep(v: View, lock: Boolean) {
        if (lock) { if (v.isEnabled) { v.isEnabled = false; lockedViews[v] = true } }
        else if (lockedViews.remove(v) != null) v.isEnabled = true
        if (v is android.view.ViewGroup) for (i in 0 until v.childCount) lockDeep(v.getChildAt(i), lock)
    }

    /** Tag for the subtitle TextView, so callers can find and update it. */
    const val SUBTITLE_TAG = "setting_row_subtitle"

    /** A subtitle that says what the row does, then its current value: "How the app looks · OLED Black". */
    fun described(description: String, value: CharSequence): String = "${description.trimEnd('.')} · $value"

    /** A write shorter than this shows no "Applying…": most writes take about 0.4 s, and a swap would flash the row. */
    private const val APPLYING_DELAY_MS = 800L

    /** The subtitles that wait to show "Applying…", or show it: the pending swap and the text it replaced. */
    private class Applying(var swap: Runnable?, var replaced: CharSequence?)
    private val applying = java.util.WeakHashMap<TextView, Applying>()

    /**
     * A setting the buds apply ([on]) or have applied. The description stays. A write that takes longer than
     * [APPLYING_DELAY_MS] shows "Applying…" at the height of the description, so the row does not jump. The end
     * puts the description back; the caller then sets the text it wants. The row's switch shows the wait at once: its
     * thumb stretches ("activated" is the waiting state, see [styleMaterial]).
     */
    fun applying(sub: TextView, on: Boolean) {
        ((sub.parent as? View)?.parent as? android.view.ViewGroup)?.let { row -> findSwitch(row)?.isActivated = on }
        val state = applying.getOrPut(sub) { Applying(null, null) }
        state.swap?.let { sub.removeCallbacks(it) }
        state.swap = null
        if (on) {
            state.swap = Runnable {
                state.swap = null
                if (state.replaced == null) state.replaced = sub.text
                sub.minHeight = sub.height
                sub.setText(R.string.feature_applying)
            }.also { sub.postDelayed(it, APPLYING_DELAY_MS) }
            return
        }
        state.replaced?.let { sub.text = it }
        state.replaced = null
        sub.minHeight = 0
    }

    private fun findSwitch(v: View): Switch? = when (v) {
        is Switch -> v
        is android.view.ViewGroup -> (0 until v.childCount).firstNotNullOfOrNull { findSwitch(v.getChildAt(it)) }
        else -> null
    }

    /** Tag for the title TextView (rows whose title is not a resource, e.g. a preset name). */
    const val TITLE_TAG = "setting_row_title"

    /**
     * Material style: the noise control as its own card ([row] holds the switcher): a tonal card, no label, the
     * round buttons filling it (4dp at the sides, so the longest label fits). Other styles: unchanged.
     */
    fun noiseCard(row: LinearLayout) {
        val context = row.context
        if (!ThemeRes.material(context)) return
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        // Glass: the control is its own plate; no card round it.
        if (ThemeRes.glass(context)) { row.background = null; row.setPadding(0, 0, 0, 0); return }
        row.background = ThemeRes.card(context, ThemeRes.LIST_OUTER)
        row.setPadding(dp(4f), dp(12f), dp(4f), dp(12f))
    }

    /** Tag for the Material style's gap between row tiles ([buildDivider]). */
    const val GAP_TAG = "setting_row_gap"

    /** Tag for a [buildValue] text. */
    const val VALUE_TAG = "setting_row_value"

    /** Tag for the title + subtitle column. */
    const val TEXT_TAG = "setting_row_text"

    /** Tag for the leading icon ImageView. */
    const val ICON_TAG = "setting_row_icon"

    /**
     * Themed toggle: a plain android.widget.Switch (no Material dependency) with the
     * derived tints — `track` for the track, accent thumb when on, the `thumbOff` colour when off
     * (text at 90% on dark, the card colour on light); the dot style and Material draw their own parts.
     */
    fun buildSwitch(context: Context, checked: Boolean): Switch {
        val (thumb, track) = ThemeRes.switchTints(context)
        // performClick runs only for a user tap (the switch itself or its row), never for a
        // programmatic isChecked, so it is the one place a toggle's haptic belongs.
        return object : RequestSwitch(context) {
            override fun performClick(): Boolean = super.performClick().also { Haptics.commit(this) }
        }.apply {
            isChecked = checked
            text = ""
            showText = false
            thumbTintList = thumb
            trackTintList = track
            trackTintMode = PorterDuff.Mode.SRC_IN
            // No press halo: the stock ripple drew a see-through circle twice the knob's size.
            background = null
            if (ThemeRes.nothing(context)) styleNothing(context, this, track, thumb)
            if (ThemeRes.material(context)) styleMaterial(context, this)
        }
    }

    /**
     * Nothing style: a dotted pill track, filled when on and an outline when off, and a dot-disc thumb (DotArt), coloured by
     * the same tint lists. While the switch waits for the buds (activated) the thumb is a ring.
     */
    private fun styleNothing(context: Context, sw: Switch, track: ColorStateList, thumb: ColorStateList) = sw.apply {
        trackDrawable = DotArt.Part(context, 44f, 24f, track) { c, b, p ->
            p.style = if (sw.isChecked) Paint.Style.FILL else Paint.Style.STROKE
            val e = if (sw.isChecked) 0f else DotArt.pitchPx(context) / 2
            c.drawRoundRect(b.left + e, b.top + e, b.right - e, b.bottom - e, b.height() / 2 - e, b.height() / 2 - e, p)
        }
        thumbDrawable = DotArt.Part(context, 24f, 24f, thumb) { c, b, p ->
            // As tall as the track (no padding around the thumb).
            val pitch = DotArt.pitchPx(context)
            p.style = if (sw.isActivated) Paint.Style.STROKE else Paint.Style.FILL
            p.strokeWidth = pitch * 2
            c.drawCircle(b.centerX(), b.centerY(), b.height() / 2 - if (sw.isActivated) pitch else 0f, p)
        }
        thumbTintList = null
        trackTintList = null
        switchMinWidth = 0
    }

    // Material style: the M3 switch. A 52x32dp pill track (outlined when off) and a thumb
    // that grows from 16dp to 24dp when on. While the switch waits for the buds (activated) the thumb
    // stretches toward the other side.
    private fun styleMaterial(context: Context, sw: Switch) = sw.apply {
        val p = ThemeRes.palette(context)
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        val checkedState = intArrayOf(android.R.attr.state_checked)
        // Glass: a pale accent is darkened for the track, or the white thumb vanishes on it.
        val onTrack = if (p.glass && Palette.luminance(p.accent) > 0.45) Palette.blend(p.accent, android.graphics.Color.BLACK, 0.35f) else p.accent
        trackDrawable = android.graphics.drawable.StateListDrawable().apply {
            setEnterFadeDuration(160); setExitFadeDuration(160)
            // Glass: a tinted track and a white thumb that keeps its size, as the system's own glass switch.
            addState(checkedState, ThemeRes.shape(context, onTrack, null, ThemeRes.FULL).apply { setSize(dp(52f), dp(32f)) })
            addState(intArrayOf(), (if (p.glass) ThemeRes.shape(context, if (p.glassLight) 0x3314152B else 0x4D0A0A28, p.outline, ThemeRes.FULL, 1f)
                else ThemeRes.shape(context, p.container, p.textSecondary, ThemeRes.FULL, 2f)).apply { setSize(dp(52f), dp(32f)) })
        }
        // A plain disc with no padding: Switch shifts a thumb outward by its padding (an inset
        // drawable's knob passed the track's end). The box is half the track wide, as Switch makes
        // itself twice the thumb's width; the disc's centre is 16dp from the track end it sits at.
        // One thumb for both states, drawn from where the Switch's own animation has put its box: the disc glides
        // from 16dp to 36dp, grows and changes colour on the way (so a toggle animates, not snaps).
        val off = if (p.glass) android.graphics.Color.WHITE else p.textSecondary
        val on = if (p.glass) android.graphics.Color.WHITE else p.onAccent
        val offR = if (p.glass) 13f else 8f
        val onR = if (p.glass) 13f else 12f
        thumbDrawable = object : android.graphics.drawable.Drawable() {
            private val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
            private val shade = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
            private var waiting = false
            private var stretch = 0f
            private var anim: android.animation.ValueAnimator? = null
            override fun isStateful() = true
            override fun onStateChange(state: IntArray): Boolean {
                val wait = android.R.attr.state_activated in state
                if (wait == waiting) return false
                waiting = wait
                anim?.cancel()
                anim = android.animation.ValueAnimator.ofFloat(stretch, if (wait) dp(8f).toFloat() else 0f).apply {
                    duration = Motion.STANDARD_MS
                    interpolator = Motion.STANDARD
                    addUpdateListener { stretch = it.animatedValue as Float; invalidateSelf() }
                    start()
                }
                return true
            }
            override fun draw(c: android.graphics.Canvas) {
                val host = callback as? View
                val pad = host?.paddingLeft ?: 0
                // From the left edge; right to left, "on" is the left side.
                val at = ((bounds.left - pad) / dp(26f).toFloat()).coerceIn(0f, 1f)
                val t = if (host?.layoutDirection == View.LAYOUT_DIRECTION_RTL) 1f - at else at
                val cx = pad + dp(16f) + at * dp(20f)
                val cy = bounds.exactCenterY()
                val r = dp(offR + (onR - offR) * t).toFloat()
                if (p.glass) {
                    shade.shader = android.graphics.RadialGradient(cx, cy + dp(1.5f), r + dp(5f),
                        intArrayOf(0x4D000000, 0x4D000000, 0), floatArrayOf(0f, r / (r + dp(5f)), 1f), android.graphics.Shader.TileMode.CLAMP)
                    c.drawCircle(cx, cy + dp(1.5f), r + dp(5f), shade)
                }
                paint.color = androidx.core.graphics.ColorUtils.blendARGB(off, on, t)
                c.drawRoundRect(cx - r - stretch * at, cy - r, cx + r + stretch * (1f - at), cy + r, r, r, paint)
            }
            override fun getIntrinsicWidth() = dp(26f)
            override fun getIntrinsicHeight() = dp(32f)
            override fun setAlpha(alpha: Int) { paint.alpha = alpha }
            override fun setColorFilter(cf: android.graphics.ColorFilter?) { paint.colorFilter = cf }
            @Deprecated("Deprecated in Java")
            override fun getOpacity() = android.graphics.PixelFormat.TRANSLUCENT
        }
        thumbTintList = null
        trackTintList = null
        switchMinWidth = dp(52f)
    }

    /** A switch row bound to a boolean in the app prefs. It saves on change. */
    fun prefSwitch(context: Context, iconRes: Int, titleRes: Int, subRes: Int, key: String, default: Boolean): LinearLayout {
        val prefs = context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
        val sw = buildSwitch(context, prefs.getBoolean(key, default))
        sw.setOnCheckedChangeListener { _, on -> prefs.edit().putBoolean(key, on).apply() }
        return build(context, iconRes, titleRes, subRes, sw) { sw.performClick() }
    }

    /** A filled pill with a verb (Setup's "Add"). Without an action it is plain secondary text, aligned with the switches. */
    fun pillButton(context: Context, textRes: Int, action: (() -> Unit)?): TextView = TextView(context).apply {
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        val p = ThemeRes.palette(context)
        setText(textRes)
        textSize = 14f
        typeface = ThemeRes.bold(context)
        gravity = Gravity.CENTER
        isSingleLine = true
        minWidth = dp(72f)
        setPadding(dp(14f), 0, dp(14f), 0)
        // The state text has no pill: its right edge meets the switches' (the rows' 16dp padding), not 14dp inside it.
        if (action == null) { setTextColor(p.textSecondary); setPadding(0, 0, 0, 0); gravity = Gravity.CENTER_VERTICAL or Gravity.END; minWidth = 0 }
        else {
            setTextColor(ThemeRes.onFill(context))
            background = ThemeRes.ripple(context, ThemeRes.pill(context, p.accent, 18f))
            setOnClickListener { action() }
            if (!ThemeRes.nothing(context)) Motion.press(this)
        }
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, dp(36f))
    }

    /** Chevron for rows that open another screen: 20dp, secondary (it repeats on every row), no frame. */
    fun buildChevron(context: Context): ImageView {
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        return ImageView(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(20f), dp(20f))
            scaleType = ImageView.ScaleType.FIT_CENTER
            setImageDrawable(
                ThemeRes.tint(context, R.drawable.ic_chevron_right, ThemeRes.color(context, R.attr.appColorTextSecondary))
            )
            contentDescription = ""
        }
    }

    /**
     * A muted value label before the trailing slot, used by rows that report state (gesture
     * bindings). Capped at 55% of the row's text room and two lines, so a long binding wraps instead of
     * squeezing the title to nothing. [build] puts it under the title when that room is small.
     */
    fun buildValue(context: Context, text: String): TextView {
        return TextView(context).apply {
            setText(text)
            setTextColor(ThemeRes.color(context, R.attr.appColorTextSecondary))
            textSize = 13f
            gravity = Gravity.END
            tag = VALUE_TAG
            maxWidth = (valueRoom(context) * 0.55f).toInt()
            maxLines = 2
            ellipsize = android.text.TextUtils.TruncateAt.END
        }
    }

    /** The width a row has for its title and value: the screen without the page and row padding, the icon and the chevron. */
    private fun valueRoom(context: Context) = context.resources.displayMetrics.widthPixels - ThemeRes.dp(context, 32f + 32f + 38f + 32f)

    /** Less room than this (dp, at the normal font size) puts the value under the title. */
    private const val VALUE_MIN_ROOM = 200f

    /** 1dp `outline` divider between rows inside a card (Nothing: a row of dots). Not drawn after the last row. */
    fun buildDivider(context: Context): View = View(context).apply {
        if (ThemeRes.glass(context)) {
            // Glass: one plate per group, a hairline between its rows from the text's edge on.
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, ThemeRes.dp(context, 1f).coerceAtLeast(1))
                .apply { marginStart = ThemeRes.dp(context, 16f); marginEnd = marginStart }
            setBackgroundColor(hairline(context))
            return@apply
        }
        if (ThemeRes.material(context)) {
            // Material style: no line. A 2dp gap between the row tiles ([ThemeRes.Segments]).
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, ThemeRes.dp(context, 2f))
            tag = GAP_TAG
            return@apply
        }
        val outline = ThemeRes.color(context, R.attr.appColorOutline)
        if (ThemeRes.nothing(context)) {
            // Nothing style: one row of dots (DotArt), a dot tall, every third cell: lighter than the card's own outline.
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, DotArt.pitchPx(context).toInt())
            background = DotArt.Part(context, 0f, DotArt.PITCH_DP, android.content.res.ColorStateList.valueOf(outline)) { c, b, p ->
                val pitch = DotArt.pitchPx(context)
                var x = 0f
                while (x < b.right) { c.drawRect(x, b.top, x + pitch, b.bottom, p); x += pitch * 3 }
            }
            return@apply
        }
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, ThemeRes.dp(context, 1f))
        setBackgroundColor(outline)
    }

    private fun hairline(context: Context) = Palette.withAlpha(ThemeRes.palette(context).ink, 0.12f)

    /** The space between two cards of a page. */
    const val CARD_GAP = 12f

    /** Card: 24dp radius, `outline` stroke, rows clipped to the corners. The dot style draws the same outline in dots. A long one can be dimmed ([FlatLinearLayout]). */
    fun card(context: Context, radiusDp: Float = 24f): LinearLayout = FlatLinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        background = ThemeRes.group(context, radiusDp)
        clipToOutline = true
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        )
    }

    /** Corner radius of a split row's card: less than the 24dp cards, or a 52dp row reads as a pill. */
    const val SPLIT_RADIUS = 16f

    /** A column for [addSplit]: rows that are each their own card, with a gap (Glass: one plate, as [card]). */
    fun splitList(context: Context): LinearLayout = FlatLinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT
        )
        if (ThemeRes.glass(context)) { background = ThemeRes.group(context); clipToOutline = true }
        // Material: one segmented list, as [ThemeRes.Segments]. Corners follow the visible cards.
        else if (ThemeRes.material(context)) addOnLayoutChangeListener { v, _, _, _, _, _, _, _, _ ->
            val g = v as LinearLayout
            val shown = (0 until g.childCount).map { g.getChildAt(it) }.filter { it.visibility != View.GONE }
            val outer = ThemeRes.dp(context, ThemeRes.LIST_OUTER).toFloat(); val inner = ThemeRes.dp(context, ThemeRes.LIST_INNER).toFloat()
            shown.forEachIndexed { i, c ->
                val t = if (i == 0) outer else inner; val b = if (i == shown.lastIndex) outer else inner
                (c.background as? android.graphics.drawable.GradientDrawable)?.cornerRadii = floatArrayOf(t, t, t, t, b, b, b, b)
            }
        }
    }

    /** Adds [row] to [list] as a card of its own, 8dp under the one before (Material: 2dp, a segmented list; Glass: a hairline). */
    fun addSplit(list: LinearLayout, row: View) {
        if (ThemeRes.glass(list.context)) {
            list.addView(FlatLinearLayout(list.context).apply {
                orientation = LinearLayout.VERTICAL
                layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                background = TopLine(list, this)
                addView(row)
            })
            return
        }
        val material = ThemeRes.material(list.context)
        val c = card(list.context, SPLIT_RADIUS)
        if (material) c.background = ThemeRes.card(list.context, SPLIT_RADIUS)
        (c.layoutParams as LinearLayout.LayoutParams).topMargin = if (list.childCount > 0) ThemeRes.dp(list.context, if (material) 2f else 8f) else 0
        c.addView(row)
        list.addView(c)
    }

    /** Glass: the hairline above [item] in [list], for every item but the first: rows come and go, so it is decided when it is drawn. */
    private class TopLine(private val list: LinearLayout, private val item: View) : Drawable() {
        private val line = Paint().apply { color = hairline(list.context) }
        private val side = ThemeRes.dp(list.context, 16f)
        override fun draw(canvas: android.graphics.Canvas) {
            if (list.indexOfChild(item) > 0) canvas.drawRect((bounds.left + side).toFloat(), bounds.top.toFloat(),
                (bounds.right - side).toFloat(), bounds.top + ThemeRes.dp(list.context, 1f).coerceAtLeast(1).toFloat(), line)
        }
        override fun setAlpha(alpha: Int) {}
        override fun setColorFilter(cf: android.graphics.ColorFilter?) {}
        @Deprecated("Deprecated in Java")
        override fun getOpacity() = android.graphics.PixelFormat.TRANSLUCENT
    }

    /** Adds [row] to [card], with a divider before every row but the first. */
    fun addRow(card: LinearLayout, row: View) {
        if (card.childCount > 0) card.addView(buildDivider(card.context))
        card.addView(row)
    }

    /** Screen title: bold ([ThemeRes.headline]), 30sp in Material, 32sp in Glass, else 26sp; 4dp start inset, 12dp above what follows. */
    fun title(context: Context, textRes: Int): TextView = WholeWords(context).apply {
        setText(textRes)
        setTextColor(ThemeRes.color(context, R.attr.appColorTextPrimary))
        setTextSize(TypedValue.COMPLEX_UNIT_SP, if (ThemeRes.glass(context)) 32f else if (ThemeRes.material(context)) 30f else 26f)
        typeface = ThemeRes.headline(context)
        setPadding(ThemeRes.dp(context, 4f), 0, 0, ThemeRes.dp(context, 12f))
    }

    /** A text that breaks only where a line may break: when its longest word is wider than the room, the whole text gets smaller, down to 60%. */
    class WholeWords(context: Context) : TextView(context) {
        /** The size the caller set, in px. */
        private var full = paint.textSize

        override fun setTextSize(unit: Int, size: Float) {
            super.setTextSize(unit, size)
            full = paint.textSize
        }

        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            val room = MeasureSpec.getSize(widthMeasureSpec) - compoundPaddingLeft - compoundPaddingRight
            if (MeasureSpec.getMode(widthMeasureSpec) != MeasureSpec.UNSPECIFIED && room > 0) {
                val longest = longestWord()
                val size = if (longest > room) Math.floor((full * room / longest).toDouble()).toFloat().coerceAtLeast(full * 0.6f) else full
                if (size != paint.textSize) super.setTextSize(TypedValue.COMPLEX_UNIT_PX, size)
            }
            super.onMeasure(widthMeasureSpec, heightMeasureSpec)
        }

        /** The widest part between two legal line breaks, at the [full] size. A script without spaces breaks between its letters. */
        private fun longestWord(): Float {
            val s = text.toString()
            val probe = Paint(paint).apply { textSize = full }
            val breaks = android.icu.text.BreakIterator.getLineInstance().apply { setText(s) }
            var widest = 0f
            var start = 0
            var end = breaks.next()
            while (end != android.icu.text.BreakIterator.DONE) {
                widest = maxOf(widest, probe.measureText(s.substring(start, end).trim()))
                start = end
                end = breaks.next()
            }
            return widest
        }
    }

    /** Section label: 14sp, `textSecondary` (Material: accent, medium), 4dp start inset, 16dp under the card before, 8dp above its own. */
    fun sectionLabel(context: Context, textRes: Int): TextView = TextView(context).apply {
        setText(textRes)
        val material = ThemeRes.material(context)
        setTextColor(ThemeRes.color(context, if (material) R.attr.appColorAccent else R.attr.appColorTextSecondary))
        if (material) typeface = ThemeRes.medium(context)
        textSize = 14f
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        setPadding(dp(4f), dp(16f), 0, dp(8f))
    }

    /**
     * Screen root: vertical column on `background`, 16dp sides, 16dp top and
     * bottom plus the system bars (the app draws edge to edge on target SDK 35+).
     */
    fun screen(context: Context): LinearLayout = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundColor(ThemeRes.color(context, R.attr.appColorBg))
        ThemeRes.screenPadding(this)
    }

    /** The scrolling page round [root] ([screen]): the content of `setContentView`. Rows fade out under the status bar. */
    fun page(root: View): ScrollView = FadingScrollView(root.context).apply {
        setBackgroundColor(ThemeRes.color(context, R.attr.appColorBg))
        addView(root)
        ViewCompat.setOnApplyWindowInsetsListener(this) { v, insets ->
            v.setFadingEdgeLength(insets.getInsets(WindowInsetsCompat.Type.systemBars()).top + ThemeRes.dp(context, 16f))
            insets
        }
    }

    /** Icon button: 44dp, `card` fill, `outline` stroke, 14dp radius, 22dp accent icon. */
    fun iconButton(context: Context, iconRes: Int, descRes: Int, onClick: () -> Unit): ImageView {
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        return ImageView(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(44f), dp(44f))
            setPadding(dp(11f), dp(11f), dp(11f), dp(11f))
            scaleType = ImageView.ScaleType.FIT_CENTER
            background = ThemeRes.ripple(context, ThemeRes.iconButton(context))
            setImageDrawable(ThemeRes.tint(context, iconRes, ThemeRes.color(context, R.attr.appColorAccent)))
            contentDescription = context.getString(descRes)
            isClickable = true
            setOnClickListener { onClick() }
            if (!ThemeRes.nothing(context)) Motion.press(this)
        }
    }
}

/** A ScrollView whose content fades out over 16dp at the top edge (under a fixed header, or a page's status bar: [SettingRowFactory.page]). */
class FadingScrollView @JvmOverloads constructor(context: Context, attrs: AttributeSet? = null) : ScrollView(context, attrs) {
    init {
        isVerticalFadingEdgeEnabled = true
        setFadingEdgeLength(ThemeRes.dp(context, 16f))
    }
    override fun getBottomFadingEdgeStrength() = 0f
}
