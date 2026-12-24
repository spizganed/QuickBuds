package com.spizganed.quickbuds.ui

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.widget.ScrollView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.widget.AncWidgetProvider
import com.spizganed.quickbuds.widget.BatteryOnlyWidgetProvider
import com.spizganed.quickbuds.widget.BatteryStripWidgetProvider
import com.spizganed.quickbuds.widget.ControlsWidgetProvider
import com.spizganed.quickbuds.widget.NoiseCycleActivity
import com.spizganed.quickbuds.widget.NoiseCycleWidgetProvider

/**
 * Settings › Widgets: add a widget to the home screen (as in Setup), add a Quick Settings tile ([TileRows]), the settings of each placed widget (the same
 * screen as the launcher's long press), and the modes of the tile and the widget button. The style is on the Theme
 * page: it sets the app and the widgets.
 */
class WidgetPageActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
    }

    // Built on each resume: a widget added from here shows in the placed list on return.
    override fun onResume() {
        super.onResume()
        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.setup_widgets_title))
        val manager = getSystemService(AppWidgetManager::class.java)
        // A launcher that cannot pin gets the rows without the Add pill.
        val canPin = manager?.isRequestPinAppWidgetSupported == true
        fun add(name: Int, icon: Int, provider: Class<*>) = SettingRowFactory.build(this, icon, name, 0, null,
            value = if (canPin) SettingRowFactory.pillButton(this, R.string.setup_widgets_add) {
                manager.requestPinAppWidget(ComponentName(this, provider), null, null)
            } else null)
        val card = SettingRowFactory.card(this)
        PROVIDERS.forEach { (name, icon, provider) -> SettingRowFactory.addRow(card, add(name, icon, provider)) }
        SettingRowFactory.addRow(card, SettingRowFactory.build(this, R.drawable.ic_mode_transparency, R.string.settings_tile_title,
            R.string.settings_cycle_sub, SettingRowFactory.buildChevron(this)) { startActivity(Intent(this, NoiseCycleActivity::class.java)) })
        root.addView(card)
        root.addView(android.widget.TextView(this).apply {
            text = getString(R.string.tile_hold_hint, getString(R.string.anc_section))
            setTextColor(ThemeRes.palette(this@WidgetPageActivity).textSecondary)
            textSize = 13f
            val dp = { v: Float -> ThemeRes.dp(this@WidgetPageActivity, v) }
            setPadding(dp(4f), dp(8f), 0, dp(4f))
        })
        root.addView(SettingRowFactory.sectionLabel(this, R.string.setup_tiles_title))
        TileRows.addTo(this, root)
        placed(manager)?.let {
            root.addView(SettingRowFactory.sectionLabel(this, R.string.widget_placed_section))
            root.addView(it)
        }
        setContentView(ScrollView(this).apply {
            setBackgroundColor(ThemeRes.color(this@WidgetPageActivity, R.attr.appColorBg))
            addView(root)
        })
    }

    /** One row for each placed widget that has a settings screen; null when there is none. */
    private fun placed(manager: AppWidgetManager?): android.view.View? {
        manager ?: return null
        val card = SettingRowFactory.card(this)
        for ((_, icon, provider) in PROVIDERS) {
            val ids = manager.getAppWidgetIds(ComponentName(this, provider))
            ids.forEachIndexed { i, id ->
                val info = manager.getAppWidgetInfo(id) ?: return@forEachIndexed
                val configure = info.configure ?: return@forEachIndexed
                val name = info.loadLabel(packageManager) + if (ids.size > 1) " ${i + 1}" else ""
                val row = SettingRowFactory.build(this, icon, 0, R.string.widget_placed_sub, SettingRowFactory.buildChevron(this)) {
                    startActivity(Intent().setComponent(configure).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
                }
                row.findViewWithTag<android.widget.TextView>(SettingRowFactory.TITLE_TAG)?.text = name
                SettingRowFactory.addRow(card, row)
            }
        }
        return card.takeIf { it.childCount > 0 }
    }

    companion object {
        /** Name, icon and provider of each widget, in list order. The setup guide shows the same list. */
        internal val PROVIDERS = listOf(
            Triple(R.string.widget_pages_name, R.drawable.ic_widget_combined, AncWidgetProvider::class.java),
            Triple(R.string.widget_battery_name, R.drawable.ic_widget_battery, BatteryOnlyWidgetProvider::class.java),
            Triple(R.string.widget_strip_name, R.drawable.ic_widget_rings, BatteryStripWidgetProvider::class.java),
            Triple(R.string.widget_controls_name, R.drawable.ic_widget_controls, ControlsWidgetProvider::class.java),
            Triple(R.string.widget_cycle_name, R.drawable.ic_widget_cycle, NoiseCycleWidgetProvider::class.java),
        )
    }
}
