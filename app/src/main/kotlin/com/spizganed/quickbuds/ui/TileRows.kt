package com.spizganed.quickbuds.ui

import android.app.Activity
import android.os.Build
import android.widget.LinearLayout
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.widget.TileList

/**
 * The Quick Settings tiles block of Setup and Settings › Widgets: one card with a row for each tile, then a hint.
 * Android 13+: each row has Add, or "Added" for a tile in the panel. Older versions add tiles only in the
 * panel's edit mode, and the hint says how. The hint also says how to remove a tile: Android has no API for it.
 */
object TileRows {
    fun addTo(activity: Activity, parent: LinearLayout) {
        val canAdd = Build.VERSION.SDK_INT >= 33
        val card = SettingRowFactory.card(activity)
        fun fill() {
            card.removeAllViews()
            for (entry in TileList.ALL) {
                val pill = when {
                    !canAdd -> null
                    TileList.isAdded(activity, entry.service) -> SettingRowFactory.pillButton(activity, R.string.setup_tiles_added, null)
                    else -> SettingRowFactory.pillButton(activity, R.string.setup_widgets_add) { TileList.requestAdd(activity, entry) { fill() } }
                }
                SettingRowFactory.addRow(card, SettingRowFactory.build(activity, entry.icon, entry.name, 0, null, value = pill))
            }
        }
        fill()
        parent.addView(card)
        parent.addView(TextView(activity).apply {
            text = if (canAdd) activity.getString(R.string.setup_tiles_remove)
                else activity.getString(R.string.setup_tiles_old) + "\n" + activity.getString(R.string.setup_tiles_remove)
            textSize = 13f
            setTextColor(ThemeRes.palette(activity).textSecondary)
            val dp = { v: Float -> ThemeRes.dp(activity, v) }
            setPadding(dp(4f), dp(8f), dp(4f), dp(12f))
        })
    }
}
