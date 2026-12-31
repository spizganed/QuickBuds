package com.spizganed.quickbuds.ui

import android.app.Activity
import android.app.AlertDialog
import android.text.InputType
import android.widget.EditText
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.FilterResponse
import com.spizganed.quickbuds.protocol.GoldenSound
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.RowRules
import java.util.Locale

/** Read-only companion to the radar. No writes, test tones or estimates from saved radii. */
internal class SoundDetails(private val context: Activity, private val refresh: () -> Unit) {
    val files = SoundFiles(context, refresh)
    private var hz = 1000
    private var estimates = false
    private var allSteps = false
    private val expanded = mutableSetOf<Int>()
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

    private fun action(title: String, onTap: () -> Unit) {
        body.addView(TextView(context).apply {
            text = title
            typeface = ThemeRes.medium(context)
            textSize = 14f
            minimumHeight = dp(48f)
            gravity = Gravity.CENTER_VERTICAL
            setTextColor(ThemeRes.color(context, R.attr.appColorAccent))
            background = ThemeRes.ripple(context)
            setOnClickListener { onTap() }
        })
    }

    private fun chooseHz() {
        val field = EditText(context).apply {
            inputType = InputType.TYPE_CLASS_NUMBER
            setText(hz.toString())
            selectAll()
        }
        val dialog = AlertDialog.Builder(context).setTitle("20 – 20000 Hz").setView(field)
            .setPositiveButton(R.string.eq_done, null).setNegativeButton(R.string.dialog_cancel, null).show()
        dialog.getButton(android.content.DialogInterface.BUTTON_POSITIVE).setOnClickListener {
            val value = field.text.toString().toIntOrNull()
            if (value == null || value !in 20..20000) field.error = "20 – 20000 Hz"
            else {
                hz = value
                dialog.dismiss()
                refresh()
            }
        }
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

    private fun profile(pair: Pair<FilterResponse.Ear, FilterResponse.Ear>) {
        val left = pair.first.total(hz)
        val right = pair.second.total(hz)
        fun delay(ms: Double?) = if (ms == null) "—" else String.format(locale, "%+.3f", ms)
        action("↔  $hz Hz   ·   20 – 20000 Hz", ::chooseHz)
        line(label(R.string.sound_phase))
        row("L / R", "dB", "°", "ms")
        row("L", db(left?.db), db(left?.degrees), delay(left?.ms))
        row("R", db(right?.db), db(right?.degrees), delay(right?.ms))
        if (left != null && right != null) {
            row("R−L", db(right.db - left.db), db(FilterResponse.wrap(right.degrees - left.degrees)),
                delay(right.ms - left.ms))
        }
        action(label(R.string.eq_save) + " · CSV · 20 – 20000 Hz") {
            files.save("QuickBuds-profile.csv") { FilterResponse.writeCsv(it, pair.first, pair.second) }
        }
    }

    /** Measured differences belong to the two files only. They never replace live settings. */
    private fun comparison(effect: Int) {
        val open = effect in expanded
        val title = label(R.string.sound_ab) + " · " + label(effect)
        action((if (open) "−  " else "+  ") + title) {
            if (!expanded.add(effect)) expanded.remove(effect)
            refresh()
        }
        if (!open) return
        line(label(R.string.sound_ab_note))
        val pair = files.pair(effect)
        val a = pair.a?.trace
        val b = pair.b?.trace
        fun slot(name: String, data: SoundFiles.Loaded?) =
            if (data == null) "$name  ·  REW .txt / .csv"
            else "$name  ✓  ×${data.trace.size()}  " + data.name.orEmpty()
        action(slot("A", pair.a)) { files.load(effect, true) }
        action(slot("B", pair.b)) { files.load(effect, false) }
        if (a != null || b != null) action(label(R.string.sc_reset) + " A/B") { files.reset(effect) }
        if (a == null || b == null) return
        if (!a.matches(b)) {
            line(label(R.string.sound_file_error))
            return
        }
        val i = a.nearest(hz.toDouble())
        val d = a.delta(b, i)
        action("↔  $hz Hz   ·   20 – 20000 Hz", ::chooseHz)
        line(String.format(locale, "%.3f Hz", d.hz), true)
        row("A dB", "B dB", "Δ dB", "Δ °")
        row(db(a.point(i).db), db(b.point(i).db), db(d.db), db(d.degrees))
        row("Hz", "Δ dB", "Δ °")
        val targets = listOf(20, 31, 62, 80, 100, 125, 250, 500, 1000, 1200, 2000, 2400, 3000,
            4000, 4800, 5400, 8000, 10000, 16000, 20000)
        for (index in targets.map { a.nearest(it.toDouble()) }.distinct()) {
            val point = a.delta(b, index)
            row(String.format(locale, "%.2f", point.hz), db(point.db), db(point.degrees))
        }
        val suffix = when (effect) {
            R.string.row_spatial_title -> "spatial"
            R.string.sound_dynamic -> "dynamic"
            else -> "profile"
        }
        action(label(R.string.eq_save) + " · CSV · B−A") {
            files.save("QuickBuds-$suffix-AB.csv") { a.writeCsv(it, b) }
        }
    }

    fun paint(manager: BudsConnectionManager?, ear: Int, ears: Pair<FilterResponse.Ear, FilterResponse.Ear>?, scan: Boolean) {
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
        if (link == null || ears == null) {
            line(label(R.string.sound_no_filters))
        } else {
            line(label(if (ear == 0) R.string.golden_left else R.string.golden_right) + " · dB", true)
            val bands = GoldenSound.bands(if (ear == 0) ears.first else ears.second)
            if (scan) row("Hz", label(R.string.sound_test), label(R.string.sound_scan), label(R.string.sound_total))
            else row("Hz", "dB")
            for (band in bands.sortedBy { it.hz }) {
                if (scan) row(band.hz.toString(), db(band.hearing), db(band.scan), db(band.total))
                else row(band.hz.toString(), db(band.total))
            }
            line(label(R.string.sound_gain_note))
            profile(ears)
        }
        comparison(R.string.row_golden_title)
        val eq = link?.eq
        eq?.let { current -> current.custom.firstOrNull { it.id == current.current } }?.let { preset ->
            line(label(R.string.row_eq_title) + " · " + preset.name, true)
            for ((freq, gain) in preset.freqs.zip(preset.gains)) row("$freq Hz", db(gain.toDouble()) + " dB")
        }
        val model = ModelCatalog.profile(context)
        val rows = Rows.of(context)
        if (model.spatialToggle && RowRules.SPATIAL in rows) {
            line(label(R.string.row_spatial_title) + " · " + state(Feature.SPATIAL_SOUND), true)
            if (RowRules.HIRES in rows) row(label(R.string.row_hires_title), state(Feature.HIRES_CODEC))
            line(label(R.string.sound_spatial_note))
            comparison(R.string.row_spatial_title)
        }
        if (RowRules.BASS_BANDS in rows) {
            line(label(R.string.sound_dynamic) + " · " + state(Feature.BASSWAVE), true)
            val levels = eq?.bassBands
            listOf(R.string.eq_bass_low, R.string.eq_bass_mid, R.string.eq_bass_high).forEachIndexed { i, id ->
                val level = levels?.getOrNull(i)
                row(label(id), when {
                    level == null -> "—"
                    level > 0 -> "+$level"
                    else -> level.toString()
                })
            }
            line(label(R.string.sound_dynamic_note))
            if (model.id == "064C12" && states[Feature.BASSWAVE] == 1 && levels != null && levels.any { it != null }) {
                action((if (estimates) "−  " else "+  ") + label(R.string.sound_estimate)) {
                    estimates = !estimates
                    refresh()
                }
                if (estimates) {
                    line(label(R.string.sound_estimate_note))
                    fun range(n: Int?): String {
                        if (n == null || n !in -5..5) return "—"
                        if (n == 0) return db(0.0)
                        return db(minOf(1.2 * n, 1.7 * n)) + " … " + db(maxOf(1.2 * n, 1.7 * n))
                    }
                    for ((i, center) in listOf(100, 3000, 5400).withIndex()) {
                        line("≈ $center Hz   ·   " + range(levels.getOrNull(i)) + " dB")
                    }
                    action((if (allSteps) "−  " else "+  ") + "−5 … +5   ·   ≈ Δ dB") {
                        allSteps = !allSteps
                        refresh()
                    }
                    if (allSteps) for (n in -5..5) {
                        line((if (n > 0) "+$n" else n.toString()) + "   →   ≈ " + range(n) + " dB")
                    }
                }
            }
            comparison(R.string.sound_dynamic)
        }
    }
}
