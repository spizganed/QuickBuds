package com.spizganed.quickbuds.ui

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.drawable.Drawable
import android.view.View
import android.view.animation.DecelerateInterpolator
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.widget.QuickBudsWidget
import kotlin.math.min

/**
 * The home screen's battery tile: left bud, case and right bud, each in a
 * battery ring of up to 90dp, with the percentage and a wear label under it. Drawn in one view, in the
 * same language as [EqCurveView] / [LevelSliderView].
 *
 * Wear, from the buds' status codes (same meaning the widget uses):
 *   3 / 7 = in ear  -> glyph accent,                              label "In ear" in `text`, semibold
 *   4 / 0 = in case -> glyph card blended 28% toward accent,       label "In case" (no badge)
 *   other known     -> glyph card blended 55% toward accent,       label "Out of ear"
 *
 * The case glyph is always visible and takes the accent, like a bud in the ear.
 *
 * Disconnected ([connected] false) keeps exactly the same size: track-only rings, glyphs in the
 * disabled colour, "—" and the bare names. Rings animate to a new level.
 */
class BudsStatusView(context: Context) : View(context) {

    private class Slot(val icon: Drawable, val iconRatio: Float, val boxW: Float, val boxH: Float, val glassW: Float, val glassH: Float, budZone: Float = 0f) {
        var level = -1
        var shown = 0f          // animated ring fraction 0..1
        var status = -1
        var charging = false
        var anim: ValueAnimator? = null
        var dots: android.graphics.Bitmap? = null   // Nothing: the dot-matrix ring, redrawn when [dotsKey] changes
        var dotsKey = ""
        val glyph = GlassArt.Glyph(icon, budZone)   // Glass: the glyph with depth
    }

    private fun dp(v: Float) = ThemeRes.dp(context, v).toFloat()

    private val p = ThemeRes.palette(context)

    /** Nothing style: dot-matrix rings (the widget's, [QuickBudsWidget.dotRing]), Doto numbers without `%`. */
    private val nothing = ThemeRes.nothing(context)

    /** False draws the disconnected state. */
    var connected = true
        set(v) {
            if (field == v) return
            field = v
            connAnim?.cancel()
            val to = if (v) 1f else 0f
            val scale = android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
            // Before the first draw nobody saw the old state: no transition.
            if (!drawn || scale == 0f) { conn = to; invalidate(); return }
            connAnim = ValueAnimator.ofFloat(conn, to).apply {
                duration = 175
                addUpdateListener { conn = it.animatedValue as Float; postInvalidateOnAnimation() }
                start()
            }
        }

    /** 1 connected, 0 disconnected; the glyph colours blend between the two so a disconnect fades like a connect. */
    private var conn = 1f
    private var connAnim: ValueAnimator? = null
    private var drawn = false

    // Glyphs keep their SVG's true ratio (buds 176x272, case 496x400), fitted inside the
    // boxes (bud 42x56, case 58x42). The right bud is its own mirrored drawable.
    private val budSlots = listOf(
        Slot(context.getDrawable(R.drawable.ic_bud_left)!!.mutate(), 176f / 272f, 42f, 56f, 31f, 42f),
        Slot(context.getDrawable(R.drawable.ic_case)!!.mutate(), 496f / 400f, 58f, 42f, 52f, 42f),
        Slot(context.getDrawable(R.drawable.ic_bud_right)!!.mutate(), 176f / 272f, 42f, 56f, 31f, 42f)
    )
    /** A neckband: its own glyph (320 x 349) in the first slot. Only the first slot draws. */
    private val neckSlots = listOf(
        Slot(context.getDrawable(R.drawable.ic_neckband)!!.mutate(), 320f / 349f, 62f, 58f, 52f, 48f, QuickBudsWidget.NECK_BUD_ZONE), budSlots[1], budSlots[2]
    )
    private val slots get() = if (neckband) neckSlots else budSlots
    private val names = listOf(
        context.getString(R.string.status_left),
        context.getString(R.string.status_case),
        context.getString(R.string.status_right)
    )

    /** Glass 4dp, Material 8dp with a gap between the arc and the track (the M3 progress ring). */
    private val stroke = dp(if (p.glass && !nothing) 4f else 8f)
    private val trackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        // Material: the M3 progress track (secondary container).
        style = Paint.Style.STROKE; strokeWidth = stroke; strokeCap = Paint.Cap.ROUND; color = p.tonal
    }
    private val arcPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeWidth = stroke; strokeCap = Paint.Cap.ROUND; color = p.accent
    }
    private val pctPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = dp(26f); textAlign = Paint.Align.CENTER
        typeface = ThemeRes.bold(context)
    }
    private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = dp(13f); textAlign = Paint.Align.CENTER; color = p.textSecondary
    }
    private val arcBox = RectF()

    private val charge = ChargingGlyph(dp(18f), p.accent, nothing)

    /** Glass: a lit glass disc in the ring, a soft light along the arc and a gradient arc, as the design's rings. */
    private val glass = p.glass && !nothing
    private val semibold = ThemeRes.medium(context)

    /** The three columns stand 8dp in from the card's edges. */
    private val side = dp(8f)

    /** 90dp, smaller on a narrow screen: 12dp stay between two rings, 14dp to the card's edge. */
    private fun ringSize(width: Int) = min(dp(90f), (width - side * 2) / 3f - dp(12f))

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = MeasureSpec.getSize(widthMeasureSpec)
        setMeasuredDimension(w, (ringSize(w) + dp(66f)).toInt())
    }

    /** A neckband (`oneButton`): one battery and no wear state. The buds still send a left, right and case state. */
    private var neckband = false
    private val batteryName = context.getString(R.string.problem_cat_battery)

    /** Feed the current store values; rings animate only when a level actually changes. */
    fun setState(
        left: Int, case: Int, right: Int, leftStatus: Int, rightStatus: Int,
        chargingLeft: Boolean, chargingCase: Boolean, chargingRight: Boolean
    ) {
        neckband = ModelCatalog.profile(context).oneButton
        val levels = intArrayOf(left, case, right)
        slots[0].status = if (neckband) -1 else leftStatus
        slots[2].status = rightStatus
        slots[0].charging = chargingLeft
        slots[1].charging = chargingCase
        slots[2].charging = chargingRight
        slots.forEachIndexed { i, s ->
            val target = if (levels[i] < 0) 0f else levels[i] / 100f
            if (s.level != levels[i]) {
                s.level = levels[i]
                s.anim?.cancel()
                s.anim = ValueAnimator.ofFloat(s.shown, target).apply {
                    // The first fill takes its time, a small change does not, and a ring empties fastest.
                    duration = if (target == 0f) 250 else if (s.shown == 0f) 600 else 300
                    interpolator = DecelerateInterpolator()
                    addUpdateListener { s.shown = it.animatedValue as Float; postInvalidateOnAnimation() }
                    start()
                }
            }
        }
        // The wear state is read out too.
        if (neckband) { contentDescription = "$batteryName ${pctText(left)}"; invalidate(); return }
        noWearLabel = !ModelCatalog.wearSensorSeen(context)
        val wear = { st: Int -> if (connected) wearLabel(st)?.let { " $it" } ?: "" else "" }
        contentDescription = "${names[0]} ${pctText(left)}${wear(leftStatus)}, ${names[1]} ${pctText(case)}, ${names[2]} ${pctText(right)}${wear(rightStatus)}"
        invalidate()
    }

    /** The number follows the ring while it sweeps (80, 70, ... 0), then a dash; on connect the reverse. */
    private fun pctFor(s: Slot): String {
        val shown = Math.round(s.shown * 100)
        if (s.level < 0 && shown <= 0) return "—"
        return if (nothing) "$shown" else "$shown%"
    }

    private fun pctText(level: Int) = if (level < 0 || !connected) "—" else if (nothing) "$level" else "$level%"

    /** Glass glyphs are white: bright in the ear and for the case, softer out of the ear, softest in the case. */
    private fun glassTint(isCase: Boolean, status: Int): Int = Palette.withAlpha(p.ink, when {
        isCase || status < 0 || ModelTestAuto.inEar(status) -> 0.95f
        status == 4 || status == 0 -> 0.45f
        else -> 0.7f
    })

    /** Before the model's first "in ear" the "in ear" shown may be a stand-in: no label. */
    private var noWearLabel = false

    private fun wearLabel(status: Int) = if (noWearLabel && status == 3) null else when (status) {
        2, 3, 7 -> context.getString(R.string.status_in_ear)
        4, 0 -> context.getString(R.string.status_in_case)
        -1 -> null
        else -> context.getString(R.string.status_out)
    }

    override fun onDraw(canvas: Canvas) {
        drawn = true
        val ring = ringSize(width)
        // Top padding keeps the outer glow of the arc inside the view.
        val top = dp(4f)
        val cy = top + ring / 2
        val colW = (width - side * 2) / 3f
        val scale = ring / dp(104f)
        // Until a bud reports its wear the buds draw dim, so the case does too (it would be the one bright glyph).
        val budsKnown = slots[0].status != -1 || slots[2].status != -1
        // The charging ring fills in a loop; full when the system's animations are off.
        val animate = ValueAnimator.areAnimatorsEnabled()
        var charging = false
        slots.forEachIndexed { i, s ->
            // A neckband: one ring in the middle, the left level (report 223).
            if (neckband && i != 0) return@forEachIndexed
            val cx = if (neckband) width / 2f else side + colW * i + colW / 2
            val isCase = i == 1 && budsKnown
            if (nothing) {
                // One bitmap per animation step (whole percents), so an animation redraws at most 100 of them.
                val level = if (s.shown > 0f || s.level >= 0) Math.round(s.shown * 100) else -1
                val tint = androidx.core.graphics.ColorUtils.blendARGB(p.disabled, QuickBudsWidget.nothingTint(p, isCase, s.status), conn)
                val key = "$level/$tint/${ring.toInt()}/$neckband"
                if (s.dotsKey != key) {
                    s.dots = QuickBudsWidget.dotRing(context, p, level, if (neckband) QuickBudsWidget.SLOT_NECK else i, tint, ring.toInt().coerceAtLeast(1))
                    s.dotsKey = key
                }
                canvas.drawBitmap(s.dots!!, cx - ring / 2, top, null)
            } else {
                val r = ring / 2 - trackPaint.strokeWidth / 2
                arcBox.set(cx - r, cy - r, cx + r, cy + r)
                if (glass) {
                    GlassArt.ring(canvas, cx, cy, ring, s.shown, p.accent, p.ink, p.glassLight, conn)
                } else {
                    val sweep = 360f * s.shown
                    // Material: 6dp free at both ends of the arc, round caps included. The gap grows with the arc from 0.
                    val gap = min(sweep, Math.toDegrees(((stroke + dp(6f)) / r).toDouble()).toFloat())
                    if (gap == 0f) canvas.drawOval(arcBox, trackPaint)
                    else if (sweep + gap * 2 < 360f) canvas.drawArc(arcBox, sweep - 90f + gap, 360f - sweep - gap * 2, false, trackPaint)
                    if (s.shown > 0f) canvas.drawArc(arcBox, -90f, sweep, false, arcPaint)
                }

                // Glyph: fit the glyph box, keeping the SVG's own ratio. Glass: the design's smaller glyph (bud 31x42 in a 90 ring).
                val gscale = if (glass) ring / dp(90f) else scale
                val bw = dp(if (glass) s.glassW else s.boxW) * gscale
                val bh = dp(if (glass) s.glassH else s.boxH) * gscale
                val (iw, ih) = if (s.iconRatio < bw / bh) bh * s.iconRatio to bh else bw to bw / s.iconRatio
                val tint = androidx.core.graphics.ColorUtils.blendARGB(p.disabled, if (glass) glassTint(isCase, s.status) else wearTint(p, isCase, s.status), conn)
                if (glass) {
                    s.glyph.draw(canvas, cx, cy, iw, ih, tint, ring / 90f, p.glassLight)
                } else {
                    s.icon.setTint(tint)
                    s.icon.setBounds((cx - iw / 2).toInt(), (cy - ih / 2).toInt(), (cx + iw / 2).toInt(), (cy + ih / 2).toInt())
                    s.icon.draw(canvas)
                }
            }

            pctPaint.color = p.text
            pctPaint.textSize = dp(26f)
            val pct = pctFor(s)
            val baseline = top + ring + dp(33f)
            if (connected && s.charging && s.level >= 0) {
                // The icon and the number are centred as one group.
                val iconAndGap = charge.size + dp(5f)
                var textW = pctPaint.measureText(pct)
                val room = colW - dp(6f) - iconAndGap
                if (textW > room) {
                    pctPaint.textSize = dp(26f) * room / textW
                    textW = room
                }
                val left = cx - (iconAndGap + textW) / 2
                // Centred on the digits' height.
                charge.draw(canvas, left, baseline - pctPaint.textSize * 0.36f - charge.size / 2, if (animate) drawingTime else null)
                canvas.drawText(pct, left + iconAndGap + textW / 2, baseline, pctPaint)
                charging = true
            } else {
                canvas.drawText(pct, cx, baseline, pctPaint)
            }

            val wear = if (neckband || i == 1 || !connected) null else wearLabel(s.status)
            val label = wear ?: if (neckband) batteryName else names[i]
            val inEar = wear != null && ModelTestAuto.inEar(s.status)
            labelPaint.color = if (inEar) p.text else p.textSecondary
            labelPaint.typeface = if (inEar) semibold else ThemeRes.regular(context)
            // "Out of ear" can be wider than a narrow column: shrink to fit, never clip.
            labelPaint.textSize = dp(13f)
            val room = colW - dp(6f)
            val w = labelPaint.measureText(label)
            if (w > room) labelPaint.textSize = dp(13f) * room / w
            canvas.drawText(label, cx, top + ring + dp(54f), labelPaint)
        }
        // Redraw only while a part charges: a hidden view gets no onDraw, so the loop stops by itself.
        // 30 frames a second are enough for a small ring.
        if (charging && animate) postInvalidateDelayed(33)
    }

    companion object {
        /**
         * Glyph colour by wear: accent in the ear (and the case), darker out of the ear, darkest in the case. Shared with the widgets.
         * An unknown wear state (-1) takes the accent: models with no wear query report wear only on a change (reports 211, 212).
         */
        fun wearTint(p: Palette, isCase: Boolean, status: Int): Int = when {
            // The accent for a bud in the ear and for the case; the bud out of the ear and in the case take it darker, in two steps.
            isCase || status < 0 || ModelTestAuto.inEar(status) -> p.accent
            status == 4 || status == 0 -> androidx.core.graphics.ColorUtils.blendARGB(p.card, p.accent, 0.28f)
            else -> androidx.core.graphics.ColorUtils.blendARGB(p.card, p.accent, 0.55f)
        }
    }
}

/** The charging icon: a bolt in an open ring that fills, holds and fades in a loop. Same shape and timing as `charge` in the desktop app.js. */
private class ChargingGlyph(val size: Float, color: Int, private val dots: Boolean) {
    private val u = size / 24f
    private val alpha = Color.alpha(color)
    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 2.4f * u; strokeCap = Paint.Cap.ROUND; this.color = color }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL_AND_STROKE; strokeWidth = u; strokeJoin = Paint.Join.ROUND; this.color = color }
    private val dot = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }
    private val box = RectF(1.2f * u, 1.2f * u, 22.8f * u, 22.8f * u)
    private val bolt = android.graphics.Path().apply {
        moveTo(13.1f * u, 6.1f * u); lineTo(8.6f * u, 12.7f * u); lineTo(11.7f * u, 12.7f * u)
        lineTo(10.9f * u, 17.9f * u); lineTo(15.5f * u, 11.3f * u); lineTo(12.4f * u, 11.3f * u); close()
    }

    /** [time] in ms moves the ring; null draws it full. */
    fun draw(canvas: Canvas, x: Float, y: Float, time: Long?) {
        val t = if (time == null) 0.7f else (time % LOOP_MS) / LOOP_MS.toFloat()
        val part = min(t / 0.6f, 1f).let { 1f - (1f - it) * (1f - it) }
        val seen = min(t / 0.06f, 1f) * min((1f - t) / 0.18f, 1f)
        canvas.save()
        canvas.translate(x, y)
        if (dots) {
            val step = size / 9f
            for (c in BOLT_DOTS) dot(canvas, c, step, 1f)
            RING_DOTS.forEachIndexed { i, c -> dot(canvas, c, step, if (i < part * RING_DOTS.size) TRACK + (1f - TRACK) * seen else TRACK) }
        } else {
            canvas.drawPath(bolt, fill)
            ring.alpha = (alpha * TRACK).toInt()
            canvas.drawArc(box, -90f, SWEEP, false, ring)
            ring.alpha = (alpha * seen).toInt()
            canvas.drawArc(box, -90f, SWEEP * part, false, ring)
        }
        canvas.restore()
    }

    private fun dot(canvas: Canvas, cell: Int, step: Float, a: Float) {
        dot.alpha = (alpha * a).toInt()
        canvas.drawCircle((cell % 10 + 0.5f) * step, (cell / 10 + 0.5f) * step, step * 0.42f, dot)
    }

    private companion object {
        const val LOOP_MS = 2000L
        const val SWEEP = 321f
        const val TRACK = 0.25f
        /** Pixel art on 9 x 9 dots: row * 10 + column. The ring goes clockwise from the top. */
        val RING_DOTS = intArrayOf(4, 5, 6, 17, 28, 38, 48, 58, 68, 77, 86, 85, 84, 83, 82, 71, 60, 50, 40, 30, 20)
        val BOLT_DOTS = intArrayOf(25, 34, 43, 44, 45, 54, 63)
    }
}
