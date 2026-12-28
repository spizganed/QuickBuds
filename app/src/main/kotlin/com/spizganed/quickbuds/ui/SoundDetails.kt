package com.spizganed.quickbuds.ui

import android.content.Context
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.GoldenSound
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.RowRules
import java.util.Locale

/** Read-only companion to the radar. No writes, test tones or estimates from saved radii. */
internal class SoundDetails(private val context: Context, refresh: () -> Unit) {
    private fun dp(v: Float) = ThemeRes.dp(context, v)
    private fun label(id: Int) = context.getString(id)
    private val body = LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        visibility = View.GONE
        setPadding(dp(16f), 0, dp(16f), dp(14f))
    }
    val card = SettingRowFactory.card(context).apply {
        (layoutParams as LinearLayout.LayoutParams).topMargin = dp(SettingRowFactory.CARD_GAP)
        val arrow = SettingRowFactory.buildChevron(context)
        addView(SettingRowFactory.build(context, R.drawable.ic_equalizer, R.string.sound_details, 0, arrow) {
            val open = body.visibility != View.VISIBLE
            body.visibility = if (open) View.VISIBLE else View.GONE
            arrow.rotation = if (open) 90f else 0f
            if (open) refresh()
        })
        addView(body)
    }

    private fun line(value: String, heading: Boolean = false) {
        body.addView(TextView(context).apply {
            text = value
            typeface = if (heading) ThemeRes.medium(context) else ThemeRes.regular(context)
            textSize = if (heading) 15f else 13f
            setTextColor(ThemeRes.color(context, if (heading) R.attr.appColorTextPrimary else R.attr.appColorTextSecondary))
            setPadding(0, dp(if (heading) 8f else 3f), 0, dp(4f))
        })
    }

    private fun row(vararg cells: String) {
        val row = LinearLayout(context)
        cells.forEachIndexed { i, value ->
            row.addView(TextView(context).apply {
                text = value
                textSize = 14f
                typeface = ThemeRes.regular(context)
                fontFeatureSettings = "tnum"
                gravity = if (i == 0) Gravity.START else Gravity.END
                setTextColor(ThemeRes.color(context, if (i == cells.lastIndex) R.attr.appColorAccent else R.attr.appColorTextPrimary))
                setPadding(0, dp(3f), 0, dp(3f))
            }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT,
                if (cells.size == 2 && i == 0) 2f else 1f))
        }
        body.addView(row)
    }

    private val locale: Locale get() = context.resources.configuration.locales[0]
    private fun db(value: Double?): String = when {
        value == null -> "—"
        kotlin.math.abs(value) < 0.005 -> String.format(locale, "%.2f", 0.0)
        else -> String.format(locale, "%+.2f", value)
    }

    fun paint(manager: BudsConnectionManager?, ear: Int, bands: List<GoldenSound.Band>?, scan: Boolean) {
        if (body.visibility != View.VISIBLE) return
        body.removeAllViews()
        val link = manager?.takeIf { it.isConnected() }
        val states = link?.featureStates.orEmpty()
        fun state(id: Int) = when (states[id]) {
            1 -> label(R.string.tile_on)
            0 -> label(R.string.tile_off)
            else -> "—"
        }
        line(label(R.string.row_golden_title) + " · " + state(Feature.GOLDEN_SOUND), true)
        if (link == null || bands == null) {
            line(label(R.string.sound_no_filters))
        } else {
            line(label(if (ear == 0) R.string.golden_left else R.string.golden_right) + " · dB", true)
            if (scan) row("Hz", label(R.string.sound_test), label(R.string.sound_scan), label(R.string.sound_total))
            else row("Hz", "dB")
            for (band in bands.sortedBy { it.hz }) {
                if (scan) row(band.hz.toString(), db(band.hearing), db(band.scan), db(band.total))
                else row(band.hz.toString(), db(band.total))
            }
            line(label(R.string.sound_gain_note))
        }
        val model = ModelCatalog.profile(context)
        val rows = Rows.of(context)
        if (model.spatialToggle && RowRules.SPATIAL in rows) {
            line(label(R.string.row_spatial_title) + " · " + state(Feature.SPATIAL_SOUND), true)
            if (RowRules.HIRES in rows) row(label(R.string.row_hires_title), state(Feature.HIRES_CODEC))
            line(label(R.string.sound_spatial_note))
        }
        if (RowRules.BASS_BANDS in rows) {
            line(label(R.string.sound_dynamic) + " · " + state(Feature.BASSWAVE), true)
            val levels = link?.eq?.bassBands
            listOf(R.string.eq_bass_low, R.string.eq_bass_mid, R.string.eq_bass_high).forEachIndexed { i, id ->
                val level = levels?.getOrNull(i)
                row(label(id), when {
                    level == null -> "—"
                    level > 0 -> "+$level"
                    else -> level.toString()
                })
            }
            line(label(R.string.sound_dynamic_note))
        }
    }
}
