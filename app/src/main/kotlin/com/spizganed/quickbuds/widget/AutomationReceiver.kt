package com.spizganed.quickbuds.widget

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.RowRules
import com.spizganed.quickbuds.ui.Rows
import com.spizganed.quickbuds.ui.SettingsActivity
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * The broadcast API for Tasker and similar apps (docs/AUTOMATION.md). Exported, so every value is checked against
 * what the connected buds have; only the fixed actions below go on to [WidgetActionReceiver].
 */
class AutomationReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != ACTION_SET) return
        val on = context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
            .getBoolean(SettingsActivity.KEY_AUTOMATION, false)
        if (!on) return log("ignored: automation is off")
        if (LiveTileService.appClosed(context)) return log("ignored: background service off and the app closed")
        if (!WidgetStateStore.read(context).connected) return log("ignored: no earbuds connected")
        // Another app's extras can fail to unpack.
        fun extra(key: String) = runCatching { intent.getStringExtra(key) }.getOrNull()
        fun send(command: Intent) = context.sendBroadcast(command
            .setClass(context, WidgetActionReceiver::class.java)
            .putExtra(WidgetActions.EXTRA_AUTOMATION, true))
        /** A switch: an explicit state, or a toggle, which [WidgetActionReceiver] works out. */
        fun switch(key: String, action: String, offered: () -> Boolean) {
            val value = extra(key) ?: return
            val parsed = Automation.onOff(value)
            if (parsed == null || !offered()) return log("ignored $key: bad value, or the earbuds do not have it")
            val command = Intent(action)
            parsed.target?.let { command.putExtra(WidgetActions.EXTRA_ON, it) }
            send(command)
        }

        switch(EXTRA_LOW_LATENCY, WidgetActions.ACTION_GAME_TOGGLE) { WidgetSettings.available(context, "ll") }
        switch(EXTRA_TOUCH_LOCK, WidgetActions.ACTION_TOUCH_LOCK) { TouchLockTileService.offered(context) }

        extra(EXTRA_NOISE)?.let { value ->
            val mode = WidgetSettings.MODES.firstOrNull { it.key == value.trim().lowercase() }
            val anc = AncModes.of(context)
            val has = mode != null && RowRules.ANC in Rows.of(context) &&
                if (mode.key == "off") !anc.isEmpty else anc.supports(mode.store)
            if (has) send(Intent(WidgetActions.ACTION_ANC_SELECT).putExtra(WidgetActions.EXTRA_ANC_TARGET, mode.key))
            else log("ignored $EXTRA_NOISE: bad value, or the earbuds do not have it")
        }

        extra(EXTRA_EQ)?.let { value ->
            val id = if (EqPresets.available(context)) Automation.preset(EqPresets.all(context), value) else null
            if (id != null) send(Intent(WidgetActions.ACTION_EQ_SELECT).putExtra(WidgetActions.EXTRA_EQ, id))
            else log("ignored $EXTRA_EQ: no such preset")
        }
    }

    private fun log(text: String) {
        Log.d("BudsAutomation", text)
    }

    private companion object {
        const val ACTION_SET = "com.spizganed.quickbuds.action.SET"
        const val EXTRA_NOISE = "noise"
        const val EXTRA_LOW_LATENCY = "low_latency"
        const val EXTRA_TOUCH_LOCK = "touch_lock"
        const val EXTRA_EQ = "eq"
    }
}
