package com.spizganed.quickbuds.widget

import android.animation.ObjectAnimator
import android.app.Activity
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.window.OnBackInvokedDispatcher
import com.spizganed.quickbuds.ui.BottomSheetDialog
import com.spizganed.quickbuds.ui.Motion
import com.spizganed.quickbuds.ui.ThemeRes

/** One sheet over the Quick Settings panel, for a tile (theme Theme.App.SheetHost). */
abstract class SheetHostActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        window.setBackgroundDrawable(ColorDrawable(Color.BLACK))
        // ThemeRes.select paints the system bars in the app colour; here the scrim runs under them.
        @Suppress("DEPRECATION")
        window.statusBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION")
        window.navigationBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION")
        window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
    }

    /** Puts [dialog] in this window; a tap outside it or Back closes it. */
    protected fun show(dialog: BottomSheetDialog) {
        val dp = { v: Float -> ThemeRes.dp(this, v) }
        val sheet = dialog.view(::close)
        sheet.isClickable = true
        page = FrameLayout(this).apply {
            background = scrim
            setPadding(dp(24f), dp(24f), dp(24f), dp(24f))
            setOnClickListener { close() }
            addView(sheet, FrameLayout.LayoutParams(minOf(resources.displayMetrics.widthPixels - dp(48f), dp(420f)),
                FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER))
        }
        setContentView(page)
        if (Build.VERSION.SDK_INT >= 33) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, ::close)
        // In case the system reports no end of its animation.
        page?.postDelayed(::reveal, 1200)
    }

    /**
     * The screen behind the sheet. The system UI grows the held tile into this window, takes the panel away in one frame at
     * the end, and the home screen or app behind shows at once. Over a see-through window the tile also keeps its own colour
     * to the end: a white card that vanished (Nothing OS). So the window opens solid black (Theme.App.SheetHost), and only
     * after the animation it turns see-through and the scrim fades to the dialogs' dim.
     */
    private val scrim = ColorDrawable(Color.BLACK)
    private var page: FrameLayout? = null
    private var revealed = false
    private var closing = false

    override fun onEnterAnimationComplete() {
        super.onEnterAnimationComplete()
        // The panel goes a moment after the animation.
        page?.postDelayed(::reveal, 80)
    }

    private fun reveal() {
        if (revealed || closing) return
        revealed = true
        // Android 10 and older cannot change it: the sheet stays on black.
        if (Build.VERSION.SDK_INT < 30 || !setTranslucent(true)) return
        window.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        ObjectAnimator.ofInt(scrim, "alpha", 255, if (ThemeRes.nothing(this)) 184 else 140).setDuration(Motion.STANDARD_MS).start()
    }

    /** The sheet and the scrim fade together, then the activity goes with no animation of its own. */
    protected fun close() {
        if (closing) return
        closing = true
        page?.animate()?.alpha(0f)?.setDuration(Motion.FAST_MS)?.withEndAction {
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }
    }

    @Suppress("DEPRECATION", "GestureBackNavigation") // Android 12 and older call this; 13 and newer use the callback in show.
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() = close()
}
