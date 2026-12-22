package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.widget.WidgetSettings

/**
 * Settings, a full screen reached from the header cog. Same layout pattern as Earbud settings: title, then sectioned
 * cards. The sections go from the most used to the least: appearance, behavior, notifications and widgets, help, the
 * app itself. Toggles save on change.
 */
class SettingsActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)

        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.settings_title))

        fun section(labelRes: Int, vararg rows: android.view.View) {
            root.addView(SettingRowFactory.sectionLabel(this, labelRes))
            val card = SettingRowFactory.card(this)
            rows.forEach { SettingRowFactory.addRow(card, it) }
            root.addView(card)
        }

        fun link(icon: Int, title: Int, sub: Int, onClick: () -> Unit) =
            SettingRowFactory.build(this, icon, title, sub, SettingRowFactory.buildChevron(this), onClick = onClick)

        fun toggle(icon: Int, title: Int, sub: Int, key: String, default: Boolean) =
            SettingRowFactory.prefSwitch(this, icon, title, sub, key, default)

        val themeRow = link(R.drawable.ic_palette, R.string.theme_title, 0) {
            startActivity(Intent(this, ThemeActivity::class.java))
        }
        themeSubtitle = SettingRowFactory.subtitle(this, themeRow)
        val languageRow = link(R.drawable.ic_language, R.string.settings_language_title, 0) {
            startActivity(Intent(this, LanguageActivity::class.java))
        }
        languageSubtitle = SettingRowFactory.subtitle(this, languageRow)
        section(R.string.settings_appearance,
            themeRow,
            link(R.drawable.ic_layout, R.string.settings_layout_title, R.string.settings_layout_sub) {
                startActivity(Intent(this, HomeLayoutActivity::class.java))
            },
            languageRow,
            toggle(R.drawable.ic_haptics, R.string.settings_haptics_title, R.string.settings_haptics_sub, KEY_HAPTICS, true))

        val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
        val ancConnectRow = link(R.drawable.ic_connect_mode, R.string.settings_anc_connect_title, 0) {
            showAncOnConnectSheet()
        }
        ancConnectSubtitle = SettingRowFactory.subtitle(this, ancConnectRow)
        val connectPopupSw = SettingRowFactory.buildSwitch(
            this,
            prefs.getBoolean(KEY_CONNECT_POPUP, false) && canPopup()
        )
        connectPopupSw.setOnCheckedChangeListener { _, on ->
            if (revertingConnectPopup) return@setOnCheckedChangeListener
            if (!on) {
                prefs.edit().putBoolean(KEY_CONNECT_POPUP, false).apply()
            } else if (Settings.canDrawOverlays(this)) {
                prefs.edit().putBoolean(KEY_CONNECT_POPUP, true).apply()
            } else {
                pendingConnectPopup = true
                startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:$packageName")))
            }
        }
        connectPopupSwitch = connectPopupSw
        val connectPopupRow = SettingRowFactory.build(
            this, R.drawable.ic_popup, R.string.settings_connect_popup_title,
            R.string.settings_connect_popup_sub, connectPopupSw
        ) { connectPopupSw.performClick() }
        section(R.string.settings_behavior,
            toggle(R.drawable.ic_anc, R.string.settings_anc_pick_title, R.string.settings_anc_pick_sub, KEY_ANC_PICK_FIRST, false),
            ancConnectRow,
            toggle(R.drawable.ic_battery, R.string.settings_clear_battery_title, R.string.settings_clear_battery_sub,
                BudsService.PREF_CLEAR_BATTERY, false),
            connectPopupRow)

        // Notifications and widgets have their own pages (the service, battery and chip rows; the widgets and the tile).
        section(R.string.settings_notif_widgets,
            link(R.drawable.ic_notifications, R.string.setup_perm_notif, R.string.settings_notif_sub) {
                startActivity(Intent(this, NotificationSettingsActivity::class.java))
            },
            link(R.drawable.ic_widgets, R.string.setup_widgets_title, R.string.settings_widgets_sub) {
                startActivity(Intent(this, WidgetPageActivity::class.java))
            })

        section(R.string.settings_help,
            link(R.drawable.ic_check, R.string.settings_setup_title, R.string.settings_setup_sub) {
                startActivity(Intent(this, SetupActivity::class.java).putExtra(SetupActivity.EXTRA_AGAIN, true))
            },
            link(R.drawable.ic_warning, R.string.settings_issues_title, R.string.settings_issues_sub) {
                startActivity(Intent(this, KnownIssuesActivity::class.java))
            },
            link(R.drawable.ic_test, R.string.test_title, R.string.test_sub) {
                startActivity(Intent(this, ModelTestActivity::class.java))
            },
            link(R.drawable.ic_chat, R.string.problem_title, R.string.problem_sub) {
                startActivity(Intent(this, ReportActivity::class.java))
            })

        val version = UpdateChecker.installed(this)
        val updateRow = link(R.drawable.ic_update, R.string.row_update_title, 0) {
            startActivity(Intent(this, UpdateActivity::class.java))
        }
        SettingRowFactory.subtitle(this, updateRow).text =
            SettingRowFactory.described(getString(R.string.update_row_desc), getString(R.string.settings_update_sub, version))
        section(R.string.settings_app,
            updateRow,
            link(R.drawable.ic_info, R.string.settings_about_title, R.string.settings_about_sub) {
                startActivity(Intent(this, AboutActivity::class.java))
            },
            link(R.drawable.ic_shield, R.string.about_privacy_title, R.string.settings_privacy_sub) {
                startActivity(Intent(this, PrivacyActivity::class.java))
            },
            toggle(R.drawable.ic_dev_tools, R.string.settings_devtools_title, R.string.settings_devtools_sub, KEY_DEV_TOOLS_BUTTON, false))

        setContentView(ScrollView(this).apply {
            setBackgroundColor(ThemeRes.color(this@SettingsActivity, R.attr.appColorBg))
            addView(root)
        })
    }

    private var themeSubtitle: android.widget.TextView? = null
    private var languageSubtitle: android.widget.TextView? = null
    private var ancConnectSubtitle: android.widget.TextView? = null
    private var connectPopupSwitch: Switch? = null
    private var pendingConnectPopup = false
    private var revertingConnectPopup = false

    override fun onResume() {
        super.onResume()
        val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
        themeSubtitle?.text = SettingRowFactory.described(getString(R.string.theme_row_desc), ThemeRes.palette(this).name)
        // The current language by its own name, as the language list shows it.
        val tag = ThemeRes.language(this)
        val language = ThemeRes.LANGUAGES.firstOrNull { it.first == tag }?.second
            ?: ThemeRes.LANGUAGES.firstOrNull { tag.isNotEmpty() && it.first == tag.substringBefore('-') }?.second
            ?: getString(R.string.language_system)
        languageSubtitle?.text = SettingRowFactory.described(getString(R.string.language_row_desc), language)
        paintAncOnConnect()
        val canDraw = canPopup()
        if (pendingConnectPopup) {
            pendingConnectPopup = false
            prefs.edit().putBoolean(KEY_CONNECT_POPUP, canDraw).apply()
        } else if (!canDraw && prefs.getBoolean(KEY_CONNECT_POPUP, false)) {
            prefs.edit().putBoolean(KEY_CONNECT_POPUP, false).apply()
        }
        val connectOn = prefs.getBoolean(KEY_CONNECT_POPUP, false) && canDraw
        if (connectPopupSwitch?.isChecked != connectOn) {
            revertingConnectPopup = true
            connectPopupSwitch?.isChecked = connectOn
            revertingConnectPopup = false
        }
    }

    /** The connect popup needs to draw over other apps. Without that, Android 16 shows it as a live update. */
    private fun canPopup() = Settings.canDrawOverlays(this) || BudsService.liveUpdates(this)

    private fun ancOnConnectLabel(value: String): String = when (value) {
        "" -> getString(R.string.anc_connect_keep)
        "last" -> getString(R.string.anc_connect_last)
        else -> WidgetSettings.modes(this).firstOrNull { it.store == value }?.let { getString(it.name) }
            ?: getString(R.string.anc_connect_keep)
    }

    private fun paintAncOnConnect() {
        val current = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getString(KEY_ANC_ON_CONNECT, "") ?: ""
        ancConnectSubtitle?.text = SettingRowFactory.described(
            getString(R.string.settings_anc_connect_sub),
            ancOnConnectLabel(current)
        )
    }

    private fun showAncOnConnectSheet() {
        val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
        val current = prefs.getString(KEY_ANC_ON_CONNECT, "") ?: ""
        val anc = AncModes.of(this)
        val modes = WidgetSettings.CYCLE_ORDER.mapNotNull { key ->
            WidgetSettings.modes(this).firstOrNull { it.key == key }?.takeIf { anc.supports(it.store) }
        }
        val options = buildList {
            add("" to getString(R.string.anc_connect_keep))
            add("last" to getString(R.string.anc_connect_last))
            modes.forEach { add(it.store to getString(it.name)) }
        }
        val sheet = BottomSheetDialog(this)
        sheet.title(getString(R.string.settings_anc_connect_title))
            .message(getString(R.string.settings_anc_connect_sub))
            .items(options.map { (value, label) ->
                BottomSheetDialog.Item(label, selected = value == current) {
                    prefs.edit().putString(KEY_ANC_ON_CONNECT, value).apply()
                    paintAncOnConnect()
                }
            })
            .cancel(getString(R.string.dialog_cancel)) { sheet.close() }
            .show()
    }

    companion object {
        const val KEY_HAPTICS = "haptics"
        /** On: the ANC segment waits for a strength pick. Off (default): it applies the last strength. */
        const val KEY_ANC_PICK_FIRST = "ancPickFirst"
        /** Noise mode on connect: "" = keep earbuds' mode, "last" = restore last mode, or a store mode name. */
        const val KEY_ANC_ON_CONNECT = "ancOnConnect"
        /** Last active ANC mode reported by the earbuds, restored when [KEY_ANC_ON_CONNECT] is "last". */
        const val KEY_LAST_ANC_MODE = "lastAncMode"
        const val KEY_CONNECT_POPUP = "connectPopup"
        const val KEY_DEV_TOOLS_BUTTON = "devToolsButton"
    }
}
