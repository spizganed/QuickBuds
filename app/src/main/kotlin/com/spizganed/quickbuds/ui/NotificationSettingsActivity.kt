package com.spizganed.quickbuds.ui

import android.app.Activity
import android.os.Bundle
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsService

/**
 * Settings › Notifications: the battery notification, the Android 16 status chip, the lock, the notification's buttons and their short labels. Same layout as Settings: title, then one card.
 */
class NotificationSettingsActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.setup_perm_notif))
        fun toggle(title: Int, sub: Int, key: String, default: Boolean) =
            SettingRowFactory.prefSwitch(this, R.drawable.ic_battery, title, sub, key, default)
        val rows = mutableListOf<android.view.View>(
            toggle(R.string.settings_full_notif_title, R.string.settings_full_notif_sub, BudsService.PREF_FULL_NOTIFICATION, true),
            toggle(R.string.settings_lock_notif_title, R.string.settings_lock_notif_sub, BudsService.PREF_LOCK_NOTIFICATION, false),
            SettingRowFactory.build(this, R.drawable.ic_mode_transparency, R.string.notif_buttons_title, R.string.notif_buttons_sub,
                SettingRowFactory.buildChevron(this)) {
                startActivity(android.content.Intent(this, com.spizganed.quickbuds.widget.WidgetSetupActivity::class.java)
                    .putExtra(com.spizganed.quickbuds.widget.WidgetSetupActivity.EXTRA_NOTIFICATION, true))
            },
            toggle(R.string.settings_short_buttons_title, R.string.settings_short_buttons_sub, BudsService.PREF_SHORT_BUTTONS, false),
        )
        // The chip is an Android 16 live update: older versions do not get the row.
        if (android.os.Build.VERSION.SDK_INT >= 36)
            rows.add(1, toggle(R.string.settings_live_chip_title, R.string.settings_live_chip_sub, BudsService.PREF_LIVE_CHIP, false))
        val card = SettingRowFactory.card(this)
        rows.forEach { SettingRowFactory.addRow(card, it) }
        root.addView(card)
        setContentView(SettingRowFactory.page(root))
    }
}
