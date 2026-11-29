package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.LowBatteryAlert

/**
 * Settings › Notifications › Low battery warning: the main switch, the two thresholds (earbuds, case),
 * and the two ways to warn (a notification, a sound) with the sound file. Same layout as Settings: title, then one card.
 */
class LowBatteryActivity : Activity() {

    private val prefs by lazy { getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE) }
    private val dependent = mutableListOf<View>()
    private lateinit var toneValue: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.lowbat_title))

        val main = switchRow(R.drawable.ic_battery, R.string.lowbat_title, R.string.lowbat_main_sub, LowBatteryAlert.PREF_ENABLED, false) { applyEnabled() }
        val notify = switchRow(R.drawable.ic_notifications, R.string.lowbat_notif, R.string.lowbat_notif_sub, LowBatteryAlert.PREF_NOTIFY, true) { on ->
            if (on && !LowBatteryAlert.hasNotificationPermission(this) && Build.VERSION.SDK_INT >= 33)
                requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 0)
        }
        val sound = switchRow(R.drawable.ic_volume, R.string.lowbat_sound, R.string.lowbat_sound_sub, LowBatteryAlert.PREF_SOUND, false)
        toneValue = SettingRowFactory.buildValue(this, toneName())
        val tone = SettingRowFactory.build(this, R.drawable.ic_equalizer, R.string.lowbat_tone, 0,
            SettingRowFactory.buildChevron(this), toneValue) { toneSheet() }

        val card = SettingRowFactory.card(this)
        val rows = listOf(
            main,
            levelRow(R.drawable.ic_earbud, R.string.lowbat_buds, R.string.lowbat_buds_sub, LowBatteryAlert.PREF_BUDS_AT),
            levelRow(R.drawable.ic_case, R.string.lowbat_case, R.string.lowbat_case_sub, LowBatteryAlert.PREF_CASE_AT),
            notify, sound, tone
        )
        rows.forEach { SettingRowFactory.addRow(card, it) }
        dependent += rows.drop(1)
        root.addView(card)
        applyEnabled()
        setContentView(ScrollView(this).apply {
            setBackgroundColor(ThemeRes.color(this@LowBatteryActivity, R.attr.appColorBg))
            addView(root)
        })
    }

    /** The rows under the main switch work only while it is on: they dim and ignore taps. */
    private fun applyEnabled() {
        val on = prefs.getBoolean(LowBatteryAlert.PREF_ENABLED, false)
        dependent.forEach { setEnabledDeep(it, on); it.alpha = if (on) 1f else 0.4f }
    }

    private fun setEnabledDeep(v: View, on: Boolean) {
        v.isEnabled = on
        if (v is ViewGroup) for (i in 0 until v.childCount) setEnabledDeep(v.getChildAt(i), on)
    }

    private fun switchRow(icon: Int, title: Int, sub: Int, key: String, default: Boolean, onChange: ((Boolean) -> Unit)? = null): LinearLayout {
        val sw = SettingRowFactory.buildSwitch(this, prefs.getBoolean(key, default))
        sw.setOnCheckedChangeListener { _, on -> prefs.edit().putBoolean(key, on).apply(); onChange?.invoke(on) }
        return SettingRowFactory.build(this, icon, title, sub, sw) { if (sw.isEnabled) sw.performClick() }
    }

    /** A threshold row: the level on the right, a sheet with 5 % steps on tap. */
    private fun levelRow(icon: Int, title: Int, sub: Int, key: String): LinearLayout {
        val value = SettingRowFactory.buildValue(this, "${prefs.getInt(key, LowBatteryAlert.DEFAULT_AT)} %")
        return SettingRowFactory.build(this, icon, title, sub, SettingRowFactory.buildChevron(this), value) {
            val sheet = BottomSheetDialog(this)
            val current = prefs.getInt(key, LowBatteryAlert.DEFAULT_AT)
            sheet.title(getString(title)).items(
                (LowBatteryAlert.MIN_AT..LowBatteryAlert.MAX_AT step LowBatteryAlert.STEP_AT).map { at ->
                    BottomSheetDialog.Item("$at %", selected = at == current, onClick = {
                        prefs.edit().putInt(key, at).apply()
                        value.text = "$at %"
                    })
                }
            ).cancel(getString(R.string.dialog_cancel)) { sheet.close() }
            sheet.show()
        }
    }

    /** The sound: play a preview, pick an audio file, or go back to the default tone. */
    private fun toneSheet() {
        val sheet = BottomSheetDialog(this)
        sheet.title(getString(R.string.lowbat_tone)).dismissOnSelect(false).items(listOf(
            BottomSheetDialog.Item(getString(R.string.lowbat_play), selected = false, onClick = { LowBatteryAlert.play(this) }),
            BottomSheetDialog.Item(getString(R.string.lowbat_choose), selected = false, onClick = { sheet.close(); pickFile() }),
            BottomSheetDialog.Item(getString(R.string.lowbat_reset), selected = false, enabled = LowBatteryAlert.soundUri(this) != null, onClick = {
                releaseUri()
                prefs.edit().remove(LowBatteryAlert.PREF_SOUND_URI).apply()
                toneValue.text = toneName()
                sheet.close()
            })
        )).cancel(getString(R.string.dialog_cancel)) { sheet.close() }
        sheet.show()
    }

    private fun pickFile() {
        startActivityForResult(
            Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("audio/*")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION),
            REQUEST_PICK
        )
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data
        if (requestCode != REQUEST_PICK || resultCode != RESULT_OK || uri == null) return
        // Keep the right to read the file after a restart.
        contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        releaseUri()
        prefs.edit().putString(LowBatteryAlert.PREF_SOUND_URI, uri.toString()).apply()
        toneValue.text = toneName()
        LowBatteryAlert.play(this)
    }

    /** The old file is not used any more: give its permission back. */
    private fun releaseUri() {
        val old = LowBatteryAlert.soundUri(this) ?: return
        runCatching { contentResolver.releasePersistableUriPermission(old, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
    }

    private fun toneName(): String {
        val uri = LowBatteryAlert.soundUri(this) ?: return getString(R.string.lowbat_default_tone)
        return displayName(uri) ?: uri.lastPathSegment ?: getString(R.string.lowbat_default_tone)
    }

    private fun displayName(uri: Uri): String? = runCatching {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        }
    }.getOrNull()

    private companion object {
        const val REQUEST_PICK = 1
    }
}
