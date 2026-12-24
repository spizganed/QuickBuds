package com.spizganed.quickbuds.ui

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.animation.DecelerateInterpolator
import com.spizganed.quickbuds.R
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * One finger on a horizontal slider in a scrolling page. The first move past the touch slop decides: sideways is a
 * drag and the slider keeps it; up or down belongs to the page, and that touch changes nothing. A tap acts on release.
 */
internal class SliderTouch(private val view: View) {
    enum class Step { NONE, DRAG, RELEASE, TAP, CANCEL }
    private enum class State { IDLE, PENDING, DRAGGING }

    private val slop = ViewConfiguration.get(view.context).scaledTouchSlop
    private var state = State.IDLE
    private var downX = 0f
    private var downY = 0f

    fun read(e: MotionEvent): Step {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> { downX = e.x; downY = e.y; state = State.PENDING }
            MotionEvent.ACTION_MOVE -> {
                val dx = abs(e.x - downX)
                val dy = abs(e.y - downY)
                if (state == State.PENDING && maxOf(dx, dy) > slop) {
                    state = if (dx > dy) State.DRAGGING else State.IDLE
                    if (state == State.DRAGGING) view.parent?.requestDisallowInterceptTouchEvent(true)
                }
                if (state == State.DRAGGING) return Step.DRAG
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                val last = state
                state = State.IDLE
                val up = e.actionMasked == MotionEvent.ACTION_UP
                if (last == State.DRAGGING) return if (up) Step.RELEASE else Step.CANCEL
                if (last == State.PENDING && up) return Step.TAP
            }
        }
        return Step.NONE
    }
}

/**
 * A stepped horizontal slider in [EqCurveView]'s visual language: accent track fill, a ringed
 * knob and the value above the knob. Like the curve, the knob follows
 * the finger continuously and glides onto the nearest step on release; [onRelease] fires once. [SliderTouch] tells a drag from a scroll.
 */
class LevelSliderView(
    context: Context,
    private val min: Int,
    private val max: Int
) : View(context) {

    var onRelease: ((Int) -> Unit)? = null
    /** Fires on every step change during a drag, before [onRelease]. */
    var onChange: ((Int) -> Unit)? = null
    /** False = no number over the knob (HeyMelody's alert-volume bar), and a shorter view. */
    var showValue = true

    /** The step value. Setting it from code while the user is not dragging glides the knob there, or places it when hidden. */
    var value: Int = min
        set(v) {
            val step = v.coerceIn(min, max)
            val changed = step != field
            field = step
            if (dragging) return
            // A repeated read of the same value leaves a running glide alone.
            if (!isShown || width == 0) { settle?.cancel(); pos = step.toFloat(); invalidate() }
            else if (changed) glide(240)
        }

    var dragging = false
        private set

    private var pos = min.toFloat()
    private var settle: ValueAnimator? = null

    private fun dp(v: Float) = ThemeRes.dp(context, v).toFloat()
    private val accent = ThemeRes.color(context, R.attr.appColorAccent)
    private val secondary = ThemeRes.color(context, R.attr.appColorTextSecondary)

    private val trackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = secondary; alpha = 60; strokeWidth = dp(6f); strokeCap = Paint.Cap.ROUND
    }
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = accent; strokeWidth = dp(6f); strokeCap = Paint.Cap.ROUND
    }
    private val dotFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ThemeRes.color(context, R.attr.appColorBg) }
    private val dotRing = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = accent; style = Paint.Style.STROKE; strokeWidth = dp(2.5f)
    }
    private val nothing = ThemeRes.nothing(context)

    /** Material style: the M3 slider. A 16dp track (tonal past the handle), a gap, and a 4dp bar handle that thins while dragged. */
    private val material = ThemeRes.material(context)
    private val tonal = ThemeRes.palette(context).tonal

    /** Glass: Apple's slider. A thin translucent track, a white fill and a round white thumb with a soft shadow that grows while held. */
    private val glass = ThemeRes.palette(context).glass && !nothing
    private val shadowPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val barPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val bar = android.graphics.RectF()
    private val valuePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = if (ThemeRes.palette(context).glass && !nothing) ThemeRes.palette(context).text else accent; textSize = dp(14f); textAlign = Paint.Align.CENTER
        if (nothing) typeface = ThemeRes.headline(context) else isFakeBoldText = true
    }

    private val left get() = dp(22f)
    private val right get() = width - dp(22f)
    private val trackY get() = if (showValue) dp(if (material) 46f else 40f) else dp(22f)

    private fun x(v: Float) = left + (v - min) * (right - left) / (max - min)

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        // The parent's exact height counts: a fold ([Motion.slide]) animates it.
        val h = dp(if (showValue) (if (material) 68f else 58f) else 44f).toInt() + paddingBottom
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), resolveSize(h, heightMeasureSpec))
    }

    override fun onDraw(canvas: Canvas) {
        // Nothing style: the same drawing as dots (DotArt); the value stays text.
        if (nothing) DotArt.draw(context, canvas, width, height) { shapes(it) } else shapes(canvas)
        val shown = pos.roundToInt()
        if (showValue) canvas.drawText(if (shown > 0 && min < 0) "+$shown" else "$shown", x(pos), trackY - dp(if (material) 26f else 18f), valuePaint)
    }

    private fun shapes(canvas: Canvas) {
        if (glass) { ios(canvas); return }
        if (material) { m3(canvas); return }
        canvas.drawLine(left, trackY, right, trackY, trackPaint)
        canvas.drawLine(left, trackY, x(pos), trackY, fillPaint)
        if (nothing) { DotArt.knob(context, canvas, x(pos), trackY, accent); return }
        val r = if (dragging) dp(10f) else dp(8f)
        canvas.drawCircle(x(pos), trackY, r, dotFill)
        canvas.drawCircle(x(pos), trackY, r, dotRing)
    }

    private fun ios(canvas: Canvas) {
        val x = x(pos)
        val h = dp(2.5f)
        barPaint.color = if (ThemeRes.palette(context).glassLight) 0x2614152B else 0x40FFFFFF
        bar.set(left - h * 2, trackY - h, right + h * 2, trackY + h)
        canvas.drawRoundRect(bar, h, h, barPaint)
        barPaint.color = accent
        bar.set(left - h * 2, trackY - h, x, trackY + h)
        canvas.drawRoundRect(bar, h, h, barPaint)
        val r = if (dragging) dp(15f) else dp(13f)
        val cy = trackY
        shadowPaint.shader = android.graphics.RadialGradient(x, cy + dp(2f), r + dp(7f),
            intArrayOf(0x59000000, 0x59000000, 0), floatArrayOf(0f, r / (r + dp(7f)), 1f), android.graphics.Shader.TileMode.CLAMP)
        canvas.drawCircle(x, cy + dp(2f), r + dp(7f), shadowPaint)
        barPaint.color = Color.WHITE
        canvas.drawCircle(x, cy, r, barPaint)
    }

    private fun m3(canvas: Canvas) {
        val x = x(pos)
        val half = dp(8f)
        val gap = dp(6f)
        // Outer ends fully round, the ends next to the handle 2dp, as in M3.
        val outer = half
        val inner = dp(2f)
        if (x - gap > left - half) part(canvas, left - half, x - gap, fillPaint.color, outer, inner)
        if (x + gap < right + half) part(canvas, x + gap, right + half, tonal, inner, outer)
        barPaint.color = fillPaint.color
        val w = if (dragging) dp(1f) else dp(2f)
        bar.set(x - w, trackY - dp(22f), x + w, trackY + dp(22f))
        canvas.drawRoundRect(bar, w, w, barPaint)
    }

    private val path = android.graphics.Path()

    /** One track segment from [from] to [to], with radius [l] on the left ends and [r] on the right. */
    private fun part(canvas: Canvas, from: Float, to: Float, color: Int, l: Float, r: Float) {
        val max = (to - from) / 2
        val lr = minOf(l, max); val rr = minOf(r, max)
        bar.set(from, trackY - dp(8f), to, trackY + dp(8f))
        path.reset()
        path.addRoundRect(bar, floatArrayOf(lr, lr, rr, rr, rr, rr, lr, lr), android.graphics.Path.Direction.CW)
        barPaint.color = color
        canvas.drawPath(path, barPaint)
    }

    private val touch = SliderTouch(this)
    /** The value when the drag began: a cancelled drag goes back to it. */
    private var start = min

    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (!isEnabled) return false
        when (touch.read(e)) {
            SliderTouch.Step.DRAG -> {
                if (!dragging) { settle?.cancel(); start = value; dragging = true }
                follow(e.x)
            }
            SliderTouch.Step.RELEASE -> {
                dragging = false
                glide(120)
                onRelease?.invoke(value); Haptics.commit(this)
            }
            SliderTouch.Step.TAP -> {
                move(at(e.x).roundToInt())
                onRelease?.invoke(value); Haptics.commit(this)
            }
            SliderTouch.Step.CANCEL -> {
                dragging = false
                move(start)
                glide(240)
            }
            SliderTouch.Step.NONE -> {}
        }
        return true
    }

    private fun at(px: Float) = (min + (px - left) * (max - min) / (right - left)).coerceIn(min.toFloat(), max.toFloat())

    private fun move(step: Int) {
        if (step != value) { value = step; onChange?.invoke(step) }
    }

    private fun follow(px: Float) {
        pos = at(px)
        val step = pos.roundToInt()
        if (step != value) { move(step); Haptics.step(this) }
        postInvalidateOnAnimation()
    }

    private fun glide(ms: Long) {
        settle?.cancel()
        settle = ValueAnimator.ofFloat(pos, value.toFloat()).apply {
            duration = ms
            interpolator = DecelerateInterpolator()
            addUpdateListener { pos = it.animatedValue as Float; postInvalidateOnAnimation() }
            start()
        }
    }
}
