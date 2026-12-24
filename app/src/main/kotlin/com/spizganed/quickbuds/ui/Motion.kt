package com.spizganed.quickbuds.ui

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.TimeInterpolator
import android.animation.ValueAnimator
import android.content.Context
import android.provider.Settings
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.animation.OvershootInterpolator
import android.view.animation.PathInterpolator
import com.spizganed.quickbuds.R
import java.util.WeakHashMap

/** Shared motion: one set of durations and curves, and the rows and panels that appear and go away. */
object Motion {
    /** A press going down. */
    const val PRESS_MS = 90L
    /** A colour, a fade. */
    const val FAST_MS = 150L
    /** A selection, a small move. */
    const val STANDARD_MS = 220L
    /** A fold, a dialog or a page: in and out. */
    const val OPEN_MS = 280L
    const val CLOSE_MS = 200L
    /** A release that settles with [SPRING]. */
    const val SPRING_MS = 320L

    val STANDARD: TimeInterpolator = PathInterpolator(0.2f, 0f, 0f, 1f)
    val ENTER: TimeInterpolator = PathInterpolator(0.05f, 0.7f, 0.1f, 1f)
    /** Something that leaves speeds up. */
    val EXIT: TimeInterpolator = PathInterpolator(0.3f, 0f, 0.8f, 0.15f)
    val SPRING: TimeInterpolator = OvershootInterpolator(1.2f)

    private const val STEPS = 8

    /** [curve]; Pixel art moves in [STEPS] steps instead of smoothly. */
    fun curve(context: Context, curve: TimeInterpolator): TimeInterpolator =
        if (ThemeRes.nothing(context)) TimeInterpolator { Math.round(curve.getInterpolation(it) * STEPS) / STEPS.toFloat() } else curve

    /**
     * [v] sinks a little under the finger and springs back; a wide row sinks less than a button. The listener returns
     * false, so clicks still work. The tag keeps [Entrance] from adding a second one.
     */
    fun press(v: View) {
        v.setTag(R.id.glass_feel, true)
        v.setOnTouchListener { view, e ->
            if (ValueAnimator.areAnimatorsEnabled()) when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    val to = if (view.width > ThemeRes.dp(view.context, 180f)) 0.975f else 0.93f
                    view.animate().scaleX(to).scaleY(to).setStartDelay(0).setDuration(PRESS_MS).setInterpolator(STANDARD).start()
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL ->
                    view.animate().scaleX(1f).scaleY(1f).setStartDelay(0).setDuration(STANDARD_MS).setInterpolator(SPRING).start()
            }
            false
        }
    }

    /**
     * A page of a step-by-step flow entering: it fades in and slides a little in from the side it came from ([forward]: the
     * next page comes from the right). One shared value for every flow. Nothing runs when the system removes animations.
     */
    fun page(v: View, forward: Boolean, ms: Long = OPEN_MS) {
        v.animate().cancel()
        v.alpha = 1f
        v.translationX = 0f
        if (Settings.Global.getFloat(v.context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f) return
        v.alpha = 0f
        v.translationX = ThemeRes.dp(v.context, 28f) * if (forward) 1f else -1f
        v.animate().alpha(1f).translationX(0f).setDuration(ms).setInterpolator(curve(v.context, ENTER)).start()
    }

    /** A running [slide]: its direction, and the view's own height and gap, which the running animation overwrites. */
    private class Slide(val open: Boolean, val height: Int, val gap: Int, var onEnd: (() -> Unit)?) {
        lateinit var anim: ValueAnimator
    }
    private val sliding = WeakHashMap<View, Slide>()

    /** True when [v] shows and is not on its way shut: a view that [slide] shuts stays VISIBLE until the end. */
    fun isOpen(v: View): Boolean = sliding[v]?.open ?: (v.visibility == View.VISIBLE)

    /**
     * Grows [v] open, or shuts it, by animating its height with a fade — used for a new preset
     * row, a deleted one, and the Bass boost slider. A shut view ends GONE; [onEnd] runs after.
     * A call during a slide the other way turns it round from the height on screen, and the first [onEnd] does not run.
     */
    fun slide(v: View, open: Boolean, ms: Long = if (open) OPEN_MS else CLOSE_MS, onEnd: (() -> Unit)? = null) {
        val old = sliding[v]
        if (old != null && old.open == open) { old.onEnd = onEnd ?: old.onEnd; return }
        val lp = v.layoutParams
        // A split row's card has a gap above it: it grows and shrinks with the card, or it snaps at the end.
        val mlp = lp as? ViewGroup.MarginLayoutParams
        val slide = Slide(open, old?.height ?: lp.height, old?.gap ?: mlp?.topMargin ?: 0, onEnd)
        val full = if (slide.height > 0) slide.height else {
            val parent = v.parent as? View
            val w = if (parent == null) 0 else
                parent.width - parent.paddingLeft - parent.paddingRight - (mlp?.leftMargin ?: 0) - (mlp?.rightMargin ?: 0)
            v.measure(View.MeasureSpec.makeMeasureSpec(w.coerceAtLeast(0), View.MeasureSpec.EXACTLY), View.MeasureSpec.UNSPECIFIED)
            v.measuredHeight
        }
        // Where it starts: the frame on screen when a slide is running, else fully shut or fully open.
        val from = if (old != null) lp.height else if (open) 0 else full
        val fromGap = if (old != null) mlp?.topMargin ?: 0 else if (open) 0 else slide.gap
        val fromAlpha = if (old != null) v.alpha else if (open) 0f else 1f
        old?.anim?.run { removeAllUpdateListeners(); removeAllListeners(); cancel() }
        v.visibility = View.VISIBLE
        slide.anim = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = ms
            interpolator = curve(v.context, if (open) ENTER else STANDARD)
            addUpdateListener {
                val t = it.animatedValue as Float
                fun mix(a: Int, b: Int) = a + ((b - a) * t).toInt()
                lp.height = mix(from, if (open) full else 0)
                mlp?.topMargin = mix(fromGap, if (open) slide.gap else 0)
                // The fade ends before the height does.
                v.alpha = fromAlpha + ((if (open) 1f else 0f) - fromAlpha) * (t * 1.5f).coerceAtMost(1f)
                v.requestLayout()
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(a: Animator) {
                    sliding.remove(v)
                    lp.height = slide.height
                    mlp?.topMargin = slide.gap
                    v.alpha = 1f
                    if (!open) v.visibility = View.GONE
                    v.requestLayout()
                    slide.onEnd?.invoke()
                }
            })
        }
        sliding[v] = slide
        slide.anim.start()
    }
}
