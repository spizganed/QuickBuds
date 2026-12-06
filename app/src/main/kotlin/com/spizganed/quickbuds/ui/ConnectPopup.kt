package com.spizganed.quickbuds.ui

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.drawable.RippleDrawable
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.TextUtils
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowManager
import android.view.animation.DecelerateInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import com.spizganed.quickbuds.R

/**
 * Floating connection card shown at the bottom of the screen when earbuds connect while
 * [MainActivity] is not in the foreground. Styled after the active QuickBuds theme (Classic,
 * Material 3, Dot matrix, or Glass) and auto-dismisses after 6 seconds.
 */
class ConnectPopup(private val context: Context) {

    private val windowManager = context.getSystemService(WindowManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private val autoDismiss = Runnable { dismiss() }

    private var rootView: FrameLayout? = null
    private var cardView: LinearLayout? = null
    private var titleView: TextView? = null
    private var slotViews: List<BatterySlot>? = null
    private var dismissing = false

    val isShowing: Boolean
        get() = rootView != null && !dismissing

    private class BatterySlot(
        val column: LinearLayout,
        val icon: ImageView,
        val iconRes: Int,
        val pct: TextView,
        val label: String
    )

    /** Displays the popup (or updates it in place if already showing) and schedules auto-dismiss. */
    @SuppressLint("ClickableViewAccessibility")
    fun show(deviceName: String, left: Int?, case: Int?, right: Int?) {
        if (!Settings.canDrawOverlays(context)) return
        if (rootView != null && !dismissing) {
            titleView?.text = deviceName
            updateBattery(left, case, right)
            scheduleAutoDismiss()
            return
        }
        if (dismissing) removeImmediately()

        val p = ThemeRes.palette(context)
        val nothing = ThemeRes.nothing(context)
        val glass = p.glass && !nothing
        val dp = { v: Float -> ThemeRes.dp(context, v) }

        val root = FrameLayout(context).apply {
            clipChildren = false
            clipToPadding = false
            setOnTouchListener { _, event ->
                if (event.action == MotionEvent.ACTION_OUTSIDE || event.action == MotionEvent.ACTION_DOWN) {
                    dismiss()
                    true
                } else {
                    false
                }
            }
        }

        val cardBg = if (glass) {
            val rgb = if (p.glassLight) 0xF4F6FF else if (p.id == PaletteStore.DARK) 0x20222E else 0x181818
            ThemeRes.GlassDrawable(context, 28f, floating = true, base = rgb or 0xEB000000.toInt())
        } else {
            ThemeRes.card(context, 24f, solid = true, base = p.background)
        }

        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            background = cardBg
            if (!nothing) elevation = dp(8f).toFloat()
            clipToOutline = !nothing
            setPadding(dp(18f), dp(14f), dp(12f), dp(18f))
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Haptics.commit(it)
                openMain()
                dismiss()
            }
        }

        val header = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }

        val title = TextView(context).apply {
            text = deviceName
            setTextColor(p.text)
            textSize = 18f
            typeface = ThemeRes.bold(context)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                .apply { marginEnd = dp(8f) }
        }
        titleView = title
        header.addView(title)

        val closeMask = ThemeRes.shape(context, Color.WHITE, null, ThemeRes.FULL)
        val closeRipple = RippleDrawable(ColorStateList.valueOf(Palette.withAlpha(p.text, 0.12f)), null, closeMask)
        val closeBtn = ImageView(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(48f), dp(48f))
            setPadding(dp(12f), dp(12f), dp(12f), dp(12f))
            scaleType = ImageView.ScaleType.FIT_CENTER
            background = closeRipple
            setImageDrawable(ThemeRes.tint(context, R.drawable.ic_close, p.textSecondary))
            contentDescription = context.getString(R.string.dialog_close)
            isClickable = true
            isFocusable = true
            setOnClickListener {
                Haptics.commit(it)
                dismiss()
            }
        }
        header.addView(closeBtn)
        card.addView(header)

        val batteryRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = dp(10f)
                marginEnd = dp(6f)
            }
        }

        val specs = listOf(
            Triple(R.drawable.ic_bud_left, R.string.status_left, left),
            Triple(R.drawable.ic_case, R.string.status_case, case),
            Triple(R.drawable.ic_bud_right, R.string.status_right, right)
        )
        val slots = specs.map { (iconRes, labelRes, level) ->
            val slot = buildSlot(p, nothing, iconRes, context.getString(labelRes), level)
            val lp = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            batteryRow.addView(slot.column, lp)
            slot
        }
        slotViews = slots
        card.addView(batteryRow)

        val maxCardWidth = dp(420f)
        val width = minOf(context.resources.displayMetrics.widthPixels - dp(32f), maxCardWidth)
            .coerceAtLeast(LinearLayout.LayoutParams.WRAP_CONTENT)
        val cardLp = FrameLayout.LayoutParams(width, FrameLayout.LayoutParams.WRAP_CONTENT).apply {
            gravity = Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            leftMargin = dp(16f)
            rightMargin = dp(16f)
            topMargin = dp(12f)
            bottomMargin = dp(24f)
        }
        root.addView(card, cardLp)

        val wmParams = WindowManager.LayoutParams(
            WindowManager.LayoutParams.MATCH_PARENT,
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.BOTTOM
        }

        val animScale = animatorScale()
        if (animScale != 0f) card.alpha = 0f

        try {
            windowManager?.addView(root, wmParams)
        } catch (_: Exception) {
            return
        }

        rootView = root
        cardView = card
        dismissing = false

        if (animScale != 0f) {
            card.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
                override fun onPreDraw(): Boolean {
                    card.viewTreeObserver.removeOnPreDrawListener(this)
                    if (rootView !== root || dismissing) return true
                    card.translationY = (card.height + dp(24f)).toFloat()
                    card.animate()
                        .alpha(1f)
                        .translationY(0f)
                        .setDuration(ENTER_MS)
                        .setInterpolator(DecelerateInterpolator())
                        .start()
                    return true
                }
            })
        }

        scheduleAutoDismiss()
    }

    /** Updates the Left, Case, and Right battery cells while the popup is visible. */
    fun updateBattery(left: Int?, case: Int?, right: Int?) {
        val slots = slotViews ?: return
        val p = ThemeRes.palette(context)
        val levels = listOf(left, case, right)
        slots.forEachIndexed { i, slot -> bindSlot(slot, levels[i], p) }
    }

    /** Animates the card down and removes it from the window manager. */
    fun dismiss() {
        handler.removeCallbacks(autoDismiss)
        val root = rootView ?: return
        val card = cardView ?: return
        if (dismissing) return
        dismissing = true

        if (animatorScale() == 0f) {
            removeImmediately()
            return
        }
        val dp24 = ThemeRes.dp(context, 24f).toFloat()
        card.animate().cancel()
        card.animate()
            .alpha(0f)
            .translationY(card.height + dp24)
            .setDuration(EXIT_MS)
            .setInterpolator(DecelerateInterpolator())
            .withEndAction {
                if (rootView === root) removeImmediately()
            }
            .start()
    }

    private fun buildSlot(
        p: Palette,
        nothing: Boolean,
        iconRes: Int,
        labelText: String,
        level: Int?
    ): BatterySlot {
        val dp = { v: Float -> ThemeRes.dp(context, v) }
        val column = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
        }
        // Match BudsStatusView glyph proportions inside a shared 48dp box so all percentages align.
        val isCase = iconRes == R.drawable.ic_case
        val iconBox = FrameLayout(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(50f), dp(48f))
        }
        val icon = ImageView(context).apply {
            val w = dp(if (isCase) 50f else 36f)
            val h = dp(if (isCase) 36f else 48f)
            layoutParams = FrameLayout.LayoutParams(w, h, Gravity.CENTER)
            scaleType = ImageView.ScaleType.FIT_CENTER
            if (iconRes == R.drawable.ic_bud_left) scaleX = -1f
            contentDescription = null
        }
        iconBox.addView(icon)
        val pct = TextView(context).apply {
            textSize = 21f
            typeface = if (nothing) ThemeRes.headline(context) else ThemeRes.medium(context)
            gravity = Gravity.CENTER
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = dp(8f) }
        }
        val label = TextView(context).apply {
            text = labelText
            textSize = 13f
            typeface = ThemeRes.regular(context)
            setTextColor(p.textSecondary)
            gravity = Gravity.CENTER
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = dp(2f) }
        }
        column.addView(iconBox)
        column.addView(pct)
        column.addView(label)
        return BatterySlot(column, icon, iconRes, pct, labelText).also { bindSlot(it, level, p) }
    }

    private fun bindSlot(slot: BatterySlot, rawLevel: Int?, p: Palette) {
        val valid = rawLevel?.takeIf { it in 0..100 }
        val pctStr = if (valid != null) "$valid%" else "—"
        val glass = p.glass && !ThemeRes.nothing(context)
        val iconTint = when {
            valid == null -> p.disabled
            glass -> Palette.withAlpha(p.ink, 0.95f)
            else -> p.accent
        }
        slot.pct.text = pctStr
        slot.pct.setTextColor(if (valid != null) p.text else p.textSecondary)
        val drawRes = if (slot.iconRes == R.drawable.ic_bud_left) R.drawable.ic_bud_right else slot.iconRes
        slot.icon.setImageDrawable(ThemeRes.tint(context, drawRes, iconTint))
        slot.column.contentDescription = "${slot.label} $pctStr"
    }

    private fun openMain() {
        val intent = Intent(context, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        try {
            context.startActivity(intent)
        } catch (_: Exception) {
        }
    }

    private fun scheduleAutoDismiss() {
        handler.removeCallbacks(autoDismiss)
        handler.postDelayed(autoDismiss, AUTO_DISMISS_MS)
    }

    private fun removeImmediately() {
        handler.removeCallbacks(autoDismiss)
        cardView?.animate()?.cancel()
        val root = rootView
        rootView = null
        cardView = null
        titleView = null
        slotViews = null
        dismissing = false
        if (root != null) {
            try {
                windowManager?.removeView(root)
            } catch (_: Exception) {
            }
        }
    }

    private fun animatorScale(): Float = try {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
    } catch (_: Exception) {
        1f
    }

    companion object {
        private const val ENTER_MS = 280L
        private const val EXIT_MS = 200L
        private const val AUTO_DISMISS_MS = 6_000L
    }
}
