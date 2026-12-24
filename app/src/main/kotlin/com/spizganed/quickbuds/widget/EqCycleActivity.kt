package com.spizganed.quickbuds.widget

import android.app.Activity
import android.os.Bundle
import android.widget.Switch
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.ui.Haptics
import com.spizganed.quickbuds.ui.SettingRowFactory
import com.spizganed.quickbuds.ui.ThemeRes

/** The presets the Equalizer tile steps through ([EqPresets.cycle]), in the Equalizer screen's order. At least 2 stay on. */
class EqCycleActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        val root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.eq_cycle_title))
        root.addView(TextView(this).apply {
            setText(R.string.eq_cycle_intro)
            setTextColor(ThemeRes.palette(context).textSecondary)
            textSize = 13f
            setPadding(ThemeRes.dp(context, 4f), 0, 0, ThemeRes.dp(context, 12f))
        })
        val picked = EqPresets.cycle(this).toMutableSet()
        val switches = mutableListOf<Switch>()
        // At 2 picked presets, the picked switches cannot turn off.
        fun limit() = switches.forEach { it.isEnabled = !it.isChecked || picked.size > 2 }
        val card = SettingRowFactory.card(this)
        for ((id, name) in EqPresets.all(this)) {
            val sw = SettingRowFactory.buildSwitch(this, id in picked)
            switches += sw
            sw.setOnCheckedChangeListener { v, on ->
                if (on) picked.add(id) else picked.remove(id)
                EqPresets.setCycle(this, picked)
                Haptics.commit(v)
                limit()
            }
            val row = SettingRowFactory.build(this, 0, 0, 0, sw) { if (sw.isEnabled) sw.performClick() }
            row.findViewWithTag<TextView>(SettingRowFactory.TITLE_TAG)?.text = name
            SettingRowFactory.addRow(card, row)
        }
        root.addView(card)
        limit()
        setContentView(SettingRowFactory.page(root))
    }
}
