package com.spizganed.quickbuds.ui

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.view.animation.OvershootInterpolator
import android.widget.ScrollView
import com.spizganed.quickbuds.R
import java.util.WeakHashMap

/**
 * Glass motion for every screen in every style but the dot style: the screen rises and fades in, its cards follow one after the other, and a tapped
 * row sinks a little under the finger. Other styles keep the platform's. Nothing runs when the system removes animations.
 */
object Entrance : Application.ActivityLifecycleCallbacks {
    private val staged = WeakHashMap<Activity, Boolean>()

    fun install(app: Application) = app.registerActivityLifecycleCallbacks(this)

    private fun on(a: Activity) = !ThemeRes.nothing(a) && android.provider.Settings.Global.getFloat(
        a.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) != 0f

    override fun onActivityCreated(a: Activity, b: Bundle?) {
        if (on(a)) a.window.setWindowAnimations(R.style.GlassWindowAnim)
    }

    override fun onActivityResumed(a: Activity) {
        if (!on(a)) return
        val content = a.findViewById<ViewGroup>(android.R.id.content) ?: return
        // A screen rebuilt by a theme change fades in from its own picture: no second entrance on top of it.
        val rebuilt = ThemeRes.justRecreated
        if (rebuilt) { ThemeRes.justRecreated = false; staged[a] = true }
        content.post {
            if (staged.put(a, true) == null) stagger(a, content)
            content.postDelayed({ feel(content) }, 450)
        }
    }

    /** The cards of the first scrolling column fade and rise in turn. */
    private fun stagger(a: Activity, content: ViewGroup) {
        val column = firstColumn(content) ?: return
        // Glass floats up and settles; Material only rises a little, as its window already moves.
        val glass = ThemeRes.glass(a)
        val rise = ThemeRes.dp(a, if (glass) 16f else 12f).toFloat()
        val curve = if (glass) OvershootInterpolator(0.8f) else Motion.STANDARD
        val kids = (0 until column.childCount).map { column.getChildAt(it) }.filter { it.visibility == View.VISIBLE }.take(6)
        kids.forEachIndexed { i, v ->
            // Fade in to the card's own alpha: a dimmed card (home screen with no buds) stays dimmed.
            // A card taller than the screen would fade through an offscreen layer, which small GPUs cannot make
            // ("Unable to create layer for LinearLayout", D1 #344-346): it only rises.
            val rest = v.alpha
            val fade = v.height <= a.resources.displayMetrics.heightPixels
            if (fade) v.alpha = 0f
            v.translationY = rise
            v.animate().apply { if (fade) alpha(rest) }.translationY(0f).setStartDelay(i * 20L).setDuration(Motion.STANDARD_MS)
                .setInterpolator(curve).start()
        }
    }

    private fun firstColumn(root: ViewGroup): ViewGroup? {
        fun find(v: View): ScrollView? {
            if (v is ScrollView) return v
            if (v is ViewGroup) for (i in 0 until v.childCount) find(v.getChildAt(i))?.let { return it }
            return null
        }
        val scroll = find(root) ?: return null
        return scroll.getChildAt(0) as? ViewGroup
    }

    /** Clickable views that [SettingRowFactory] did not build sink on press too ([Motion.press]). */
    private fun feel(v: View) {
        if (v.hasOnClickListeners() && v.getTag(R.id.glass_feel) == null && v.width > ThemeRes.dp(v.context, 40f)) Motion.press(v)
        if (v is ViewGroup) for (i in 0 until v.childCount) feel(v.getChildAt(i))
    }

    override fun onActivityStarted(a: Activity) {}
    override fun onActivityPaused(a: Activity) {}
    override fun onActivityStopped(a: Activity) {}
    override fun onActivitySaveInstanceState(a: Activity, b: Bundle) {}
    override fun onActivityDestroyed(a: Activity) {}
}
