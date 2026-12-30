package com.spizganed.quickbuds.widget

import android.app.Activity
import android.app.PendingIntent
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.service.quicksettings.TileService
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.ui.MainActivity

/**
 * The QuickBuds Quick Settings tiles, for Setup and Settings › Widgets. Android 13+ adds a tile with a system
 * prompt. No API removes a tile: the user drags it out in the panel's edit mode.
 * The system calls `onTileAdded` and `onTileRemoved` on the tile; [TrackedTileService] keeps that state here.
 */
object TileList {
    class Entry(val name: Int, val icon: Int, val service: Class<out TileService>)

    val ALL = listOf(
        Entry(R.string.anc_section, R.drawable.ic_mode_anc_medium, NoiseTileService::class.java),
        Entry(R.string.row_game_title, R.drawable.ic_tile_low_latency, LowLatencyTileService::class.java),
        Entry(R.string.row_wind_noise_title, R.drawable.ic_anc, WindTileService::class.java),
        Entry(R.string.row_dual_title, R.drawable.ic_devices, DualTileService::class.java),
        Entry(R.string.row_spatial_title, R.drawable.ic_spatial, SpatialTileService::class.java),
        Entry(R.string.row_eq_title, R.drawable.ic_equalizer, EqTileService::class.java),
        Entry(R.string.sc_touch_lock_title, R.drawable.ic_gesture, TouchLockTileService::class.java),
        Entry(R.string.widget_open_app, R.drawable.ic_stat_buds, OpenAppTileService::class.java),
    )

    private fun prefs(c: Context) = c.getSharedPreferences("quick_tiles", Context.MODE_PRIVATE)

    fun isAdded(c: Context, service: Class<*>) = prefs(c).getBoolean(service.name, false)

    fun setAdded(c: Context, service: Class<*>, added: Boolean) = prefs(c).edit().putBoolean(service.name, added).apply()

    /** Shows the system prompt. [done] runs on the main thread after the user answers. */
    @android.annotation.TargetApi(33)
    fun requestAdd(activity: Activity, entry: Entry, done: () -> Unit) {
        activity.getSystemService(StatusBarManager::class.java).requestAddTileService(
            ComponentName(activity, entry.service), activity.getString(entry.name),
            Icon.createWithResource(activity, entry.icon), activity.mainExecutor
        ) { result ->
            if (result == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED ||
                result == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED) setAdded(activity, entry.service, true)
            done()
        }
    }
}

/** A tile that records in [TileList] whether it is in the panel. A tile that listens is in the panel. */
abstract class TrackedTileService : TileService() {
    override fun onTileAdded() = TileList.setAdded(this, javaClass, true)
    override fun onTileRemoved() = TileList.setAdded(this, javaClass, false)
    override fun onStartListening() = TileList.setAdded(this, javaClass, true)

    protected fun openApp() = launch(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

    /** Starts the activity of [intent] and closes the panel. */
    protected fun launch(intent: Intent) {
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE))
        } else {
            @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated")
            startActivityAndCollapse(intent)
        }
    }
}
