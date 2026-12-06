package com.spizganed.quickbuds.ui

import android.app.Activity
import android.os.Bundle
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import com.spizganed.quickbuds.R

/**
 * Settings › Privacy: explains the daily install count and report ID, toggles all online features
 * (install count, background update checks, beta channel), disables them all at once, and resets
 * the install ID.
 */
class PrivacyActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        val p = ThemeRes.palette(this)
        val dp = { v: Float -> ThemeRes.dp(this, v) }
        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.about_privacy_title))

        root.addView(SettingRowFactory.card(this).apply {
            setPadding(dp(16f), dp(14f), dp(16f), dp(14f))
            (layoutParams as? LinearLayout.LayoutParams)?.topMargin = dp(12f)
            addView(TextView(this@PrivacyActivity).apply {
                text = getString(R.string.about_privacy_body) + " " + getString(R.string.about_privacy_reply)
                textSize = 14f
                setTextColor(p.textSecondary)
                setLineSpacing(0f, 1.15f)
            })
        })

        val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
        val pingSwitch = SettingRowFactory.buildSwitch(this, prefs.getBoolean(UsagePing.KEY_ENABLED, true))
        pingSwitch.setOnCheckedChangeListener { _, on ->
            prefs.edit().putBoolean(UsagePing.KEY_ENABLED, on).apply()
        }
        val autoSwitch = SettingRowFactory.buildSwitch(this, prefs.getBoolean(UpdateChecker.KEY_AUTO, true))
        autoSwitch.setOnCheckedChangeListener { _, on ->
            prefs.edit().putBoolean(UpdateChecker.KEY_AUTO, on).apply()
            UpdateChecker.syncBackground(this)
        }
        val betaSwitch = SettingRowFactory.buildSwitch(this, UpdateChecker.beta(this))
        betaSwitch.setOnCheckedChangeListener { _, on ->
            UpdateChecker.setBeta(this, on)
        }

        root.addView(SettingRowFactory.card(this).apply {
            (layoutParams as? LinearLayout.LayoutParams)?.topMargin = dp(12f)
            SettingRowFactory.addRow(this, SettingRowFactory.build(
                this@PrivacyActivity, R.drawable.ic_eye, R.string.settings_ping_title, R.string.settings_ping_sub, pingSwitch
            ) { pingSwitch.performClick() })
            SettingRowFactory.addRow(this, SettingRowFactory.build(
                this@PrivacyActivity, R.drawable.ic_update, R.string.update_auto_title, R.string.update_auto_sub, autoSwitch
            ) { autoSwitch.performClick() })
            SettingRowFactory.addRow(this, SettingRowFactory.build(
                this@PrivacyActivity, R.drawable.ic_beta, R.string.update_beta_title, R.string.update_beta_sub, betaSwitch
            ) { betaSwitch.performClick() })
        })

        val disableAllRow = SettingRowFactory.build(
            this, R.drawable.ic_eye_off, R.string.privacy_disable_all, R.string.privacy_disable_all_sub, null
        ) {
            prefs.edit().putBoolean(UsagePing.KEY_ENABLED, false).putBoolean(UpdateChecker.KEY_AUTO, false).apply()
            UpdateChecker.setBeta(this, false)
            UpdateChecker.cancelBackground(this)
            pingSwitch.isChecked = false
            autoSwitch.isChecked = false
            betaSwitch.isChecked = false
            Toast.makeText(this, R.string.privacy_all_disabled, Toast.LENGTH_SHORT).show()
        }
        lateinit var resetRow: LinearLayout
        resetRow = SettingRowFactory.build(
            this, R.drawable.ic_reset, R.string.about_privacy_reset, R.string.about_privacy_reset_sub, null
        ) {
            UsagePing.resetId(this@PrivacyActivity)
            SettingRowFactory.subtitle(this@PrivacyActivity, resetRow).setText(R.string.about_privacy_reset_done)
            resetRow.isEnabled = false
        }
        root.addView(SettingRowFactory.card(this).apply {
            (layoutParams as? LinearLayout.LayoutParams)?.topMargin = dp(12f)
            SettingRowFactory.addRow(this, disableAllRow)
            SettingRowFactory.addRow(this, resetRow)
        })

        setContentView(ScrollView(this).apply {
            setBackgroundColor(p.background)
            addView(root)
        })
    }
}
