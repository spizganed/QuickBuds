package com.spizganed.quickbuds.bluetooth

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.ui.EarbudSettingsActivity

/**
 * Fall detection (the Lost reminder switch, `16`): the buds set wear bit 3 when an earbud falls out, and the core
 * sends `fallen`. The buds play their own sound; this notification adds "Find my earbuds" (OPPO-PROTOCOL.md section 13).
 */
object FallAlert {
    private const val CHANNEL_ID = "QuickBuds_Fall"
    private const val NOTIFICATION_ID = 0x4641

    fun notify(c: Context) {
        if (!LowBatteryAlert.hasNotificationPermission(c)) return
        val manager = c.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, c.getString(R.string.row_lost_title), NotificationManager.IMPORTANCE_HIGH)
                .apply { setShowBadge(false) }
        )
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val find = PendingIntent.getActivity(
            c, NOTIFICATION_ID,
            Intent(c, EarbudSettingsActivity::class.java)
                .putExtra(EarbudSettingsActivity.EXTRA_OPEN_FIND, true)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            flags
        )
        val close = PendingIntent.getBroadcast(c, NOTIFICATION_ID, Intent(c, Dismiss::class.java), flags)
        manager.notify(
            NOTIFICATION_ID,
            Notification.Builder(c, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_stat_buds)
                .setContentTitle(c.getString(R.string.fall_msg))
                .setStyle(Notification.BigTextStyle().bigText(c.getString(R.string.fall_msg)))
                .setCategory(Notification.CATEGORY_ALARM)
                .setContentIntent(find)
                .setAutoCancel(true)
                .addAction(Notification.Action.Builder(null, c.getString(R.string.row_find_title), find).build())
                .addAction(Notification.Action.Builder(null, c.getString(R.string.dialog_close), close).build())
                .build()
        )
    }

    fun cancel(c: Context) {
        c.getSystemService(NotificationManager::class.java)?.cancel(NOTIFICATION_ID)
    }

    /** The "Close" action. */
    class Dismiss : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = cancel(context)
    }
}
