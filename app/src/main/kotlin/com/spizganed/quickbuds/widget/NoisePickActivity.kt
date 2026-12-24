package com.spizganed.quickbuds.widget

import android.animation.ObjectAnimator
import android.app.Activity
import android.content.ComponentName
import android.content.Intent
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.window.OnBackInvokedDispatcher
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.ui.BottomSheetDialog
import com.spizganed.quickbuds.ui.MainActivity
import com.spizganed.quickbuds.ui.Motion
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * A long press on the Noise control or Equalizer tile: a sheet with every noise mode (in the Noise cycle order) or
 * every preset the buds have. A pick sends it, as the widget does. With no buds connected or the app closed
 * without the background service, and for the other tiles, the long press
 * opens QuickBuds.
 */
class NoisePickActivity : Activity() {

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
        // Android sends the long press of every QuickBuds tile here; only Noise control and Equalizer have one.
        @Suppress("DEPRECATION")
        val tile = intent.getParcelableExtra<ComponentName>(Intent.EXTRA_COMPONENT_NAME)
        val eq = tile?.className == EqTileService::class.java.name
        val noise = tile?.className == NoiseTileService::class.java.name
        if (LiveTileService.appClosed(this) || !WidgetStateStore.read(this).connected ||
            !(eq && EqPresets.available(this) || noise && WidgetSettings.available(this, "cycle"))) {
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            finish()
            return
        }
        val items = if (eq) presets() else modes()
        val dp = { v: Float -> ThemeRes.dp(this, v) }
        val sheet = BottomSheetDialog(this).title(getString(if (eq) R.string.row_eq_title else R.string.anc_section)).items(items).view(::close)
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
    private fun close() {
        if (closing) return
        closing = true
        page?.animate()?.alpha(0f)?.setDuration(Motion.FAST_MS)?.withEndAction {
            finish()
            @Suppress("DEPRECATION")
            overridePendingTransition(0, 0)
        }
    }

    @Suppress("DEPRECATION", "GestureBackNavigation") // Android 12 and older call this; 13 and newer use the callback in onCreate.
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() = close()

    private fun modes(): List<BottomSheetDialog.Item> {
        val current = WidgetSettings.modeOf(this, WidgetStateStore.read(this).shownAnc)
        return WidgetSettings.cycleOffered(this).map { key ->
            val mode = WidgetSettings.modes(this).first { it.key == key }
            BottomSheetDialog.Item(getString(mode.name), key == current.key) {
                sendBroadcast(Intent(WidgetActions.ACTION_ANC_SELECT)
                    .setClass(this, WidgetActionReceiver::class.java)
                    .putExtra(WidgetActions.EXTRA_ANC_TARGET, key))
            }
        }
    }

    private fun presets(): List<BottomSheetDialog.Item> {
        val current = EqPresets.current(this)
        return EqPresets.all(this).map { (id, name) ->
            BottomSheetDialog.Item(name, id == current) {
                sendBroadcast(Intent(WidgetActions.ACTION_EQ_SELECT)
                    .setClass(this, WidgetActionReceiver::class.java)
                    .putExtra(WidgetActions.EXTRA_EQ, id))
            }
        }
    }
}
