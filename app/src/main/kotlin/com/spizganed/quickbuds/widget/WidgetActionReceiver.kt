package com.spizganed.quickbuds.widget

import android.appwidget.AppWidgetManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.bluetooth.TouchLock
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.ui.Haptics

class WidgetActionReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == null || intent.action == WidgetActions.ACTION_NOOP) return
        // Every finger tap ticks at once, including a double tap's first one, which then waits.
        if (!intent.getBooleanExtra(WidgetActions.EXTRA_AUTOMATION, false)) Haptics.tick(context)
        handle(context, intent)
    }

    private fun handle(context: Context, intent: Intent) {
        val action = intent.action ?: return
        Log.d("BudsWidget", "[RX] Action: $action")

        val widgetId = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
        val page = intent.getStringExtra(WidgetActions.EXTRA_PAGE)
        if (page != null) return doubleTap(context, intent, widgetId, page)

        val state = WidgetStateStore.read(context)
        var shortAction: String? = null
        // The targets go to the service; the store keeps what the buds last reported until they report the change.
        var sendAncMode: String = state.ancMode
        var sendGameMode: Boolean = state.gameMode
        val feature = intent.getIntExtra(WidgetActions.EXTRA_FEATURE, -1)
        val eq = intent.getIntExtra(WidgetActions.EXTRA_EQ, -1)
        // The tap flips what the buds last reported; their 0x810D answer repaints the button.
        val featureOn = intent.getBooleanExtra(WidgetActions.EXTRA_ON,
            if (action == WidgetActions.ACTION_TOUCH_LOCK) !TouchLock.isOn(context) else !WidgetSettings.featureOn(context, feature))
        val automation = intent.getBooleanExtra(WidgetActions.EXTRA_AUTOMATION, false)

        // A pick from a widget's mode list closes that list; the controls page stays, as after a T or A tap.
        if (widgetId != AppWidgetManager.INVALID_APPWIDGET_ID) WidgetSettings.setListOpenedAt(context, widgetId, 0L)

        when (action) {
            WidgetActions.ACTION_OPEN_APP -> return
            WidgetActions.ACTION_QUICK -> {
                val target = intent.getStringExtra(WidgetActions.EXTRA_ANC_TARGET) ?: return
                if (target == "anc") return openList(context, widgetId)
                val current = WidgetSettings.modeOf(context, state.shownAnc)
                // The lit mode's button turns noise control off; the send is a list pick's.
                val pick = if (target == "cycle") WidgetSettings.cycleNext(context, current, widgetId)
                    else if (current.key == target) "off" else target
                return handle(context, Intent(context, WidgetActionReceiver::class.java)
                    .setAction(WidgetActions.ACTION_ANC_SELECT)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId)
                    .putExtra(WidgetActions.EXTRA_ANC_TARGET, pick)
                    .putExtra(WidgetActions.EXTRA_CYCLE, target == "cycle"))
            }
            WidgetActions.ACTION_ANC_SELECT -> {
                val target = intent.getStringExtra(WidgetActions.EXTRA_ANC_TARGET) ?: return
                // A widget key ("low") names one mode ([WidgetSettings.MODES]); the service gets the mode name.
                sendAncMode = WidgetSettings.MODES.firstOrNull { it.key == target }?.store ?: return
                QuickBudsWidget.pick(context, widgetId, target)
                shortAction = "ANC"
                // After a strength pick the widget goes back to its first screen, in every style.
                // The cycle button stays on the controls page.
                if (target in setOf("low", "med", "high", "smart") && !intent.getBooleanExtra(WidgetActions.EXTRA_CYCLE, false) &&
                    widgetId != AppWidgetManager.INVALID_APPWIDGET_ID) {
                    WidgetSettings.setPage(context, widgetId, null)
                }
            }
            WidgetActions.ACTION_GAME_TOGGLE -> {
                sendGameMode = intent.getBooleanExtra(WidgetActions.EXTRA_ON, !state.gameMode)
                shortAction = "GAME_TOGGLE"
            }
            WidgetActions.ACTION_FEATURE_TOGGLE -> {
                if (feature < 0) return
                shortAction = "FEATURE"
            }
            WidgetActions.ACTION_EQ_SELECT -> {
                if (eq < 0) return
                shortAction = "EQ"
            }
            WidgetActions.ACTION_TOUCH_LOCK -> shortAction = "TOUCH_LOCK"
            WidgetActions.ACTION_SPATIAL -> shortAction = "SPATIAL"
            else -> {
                Log.d("BudsWidget", "[RX] Unknown action, ignoring")
                return
            }
        }

        // The page and list changes above show at once.
        AncWidgetProvider.refreshAll(context)

        val finalShort = shortAction ?: return

        val localIntent = Intent(BudsService.ACTION_WIDGET_COMMAND).setPackage(context.packageName).apply {
            putExtra(BudsService.EXTRA_WIDGET_ACTION, finalShort)
            putExtra(BudsService.EXTRA_WIDGET_ANC_MODE, sendAncMode)
            putExtra(BudsService.EXTRA_WIDGET_GAME_MODE, sendGameMode)
            putExtra(BudsService.EXTRA_WIDGET_FEATURE, feature)
            putExtra(BudsService.EXTRA_WIDGET_FEATURE_ON, featureOn)
            putExtra(BudsService.EXTRA_WIDGET_EQ, eq)
            putExtra(BudsService.EXTRA_WIDGET_AUTOMATION, automation)
        }
        // One path per tap: a running service gets both the broadcast and the start intent, and each sends the command.
        // Background service off: only a running service (the app is open) takes the broadcast.
        if (!BudsService.backgroundAllowed(context)) { context.sendBroadcast(localIntent); return }

        try {
            val serviceIntent = Intent(context, BudsService::class.java).apply {
                this.action = BudsService.ACTION_WIDGET_COMMAND
                putExtra(BudsService.EXTRA_WIDGET_ACTION, finalShort)
                putExtra(BudsService.EXTRA_WIDGET_ANC_MODE, sendAncMode)
                putExtra(BudsService.EXTRA_WIDGET_GAME_MODE, sendGameMode)
                putExtra(BudsService.EXTRA_WIDGET_FEATURE, feature)
                putExtra(BudsService.EXTRA_WIDGET_FEATURE_ON, featureOn)
                putExtra(BudsService.EXTRA_WIDGET_EQ, eq)
                putExtra(BudsService.EXTRA_WIDGET_AUTOMATION, automation)
            }
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.O) {
                context.startForegroundService(serviceIntent)
            } else {
                context.startService(serviceIntent)
            }
        } catch (e: Exception) {
            Log.e("BudsWidget", "[RX] startService failed", e)
            // A service that already runs still takes the command.
            context.sendBroadcast(localIntent)
        }
    }

    /**
     * A second tap within [WidgetSettings.DOUBLE_TAP_MS] switches
     * to [page]; otherwise the tap runs as a plain one when the wait ends. Main thread only, like
     * [openList]. No [goAsync]: Android holds the second tap's broadcast until the first one finishes, so
     * the double tap would never be seen (report 383). A process death during the wait drops the tap.
     */
    private fun doubleTap(context: Context, intent: Intent, id: Int, page: String) {
        pending.remove(id)?.let {
            handler.removeCallbacks(it)
            WidgetSettings.setPage(context, id, QuickBudsWidget.Kind.valueOf(page))
            AncWidgetProvider.refreshAll(context)
            return
        }
        val app = context.applicationContext
        val single = Intent(intent).apply { removeExtra(WidgetActions.EXTRA_PAGE) }
        val run = Runnable { pending.remove(id); handle(app, single) }
        pending[id] = run
        handler.postDelayed(run, WidgetSettings.DOUBLE_TAP_MS)
    }

    private companion object {
        val handler = Handler(Looper.getMainLooper())
        /** The tap waiting for a second one, per widget id. */
        val pending = HashMap<Int, Runnable>()
    }

    /**
     * Shows widget [id]'s level picker. It stays open until a pick (the lit level turns ANC off).
     */
    private fun openList(context: Context, id: Int) {
        WidgetSettings.setListOpenedAt(context, id, System.currentTimeMillis())
        AncWidgetProvider.refreshAll(context)
    }
}
