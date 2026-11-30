package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.Intent
import android.content.res.ColorStateList
import android.os.Bundle
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.widget.AncWidgetProvider
import com.spizganed.quickbuds.widget.WidgetStateStore

/**
 * The model list, opened from the header button before the connect pill: Automatic (what
 * [ModelCatalog] detects), then one row for each brand that expands to its models: every model HeyMelody's list
 * has (realme and its DIZO included), then the Soundcore models. An OPPO pick overrides detection until Automatic is
 * picked again or other buds connect; a Soundcore pick counts only for buds whose state names no model. The brand of the pick starts open. The rows are built once
 * and only recoloured, so the selection outline slides ([SelectionSlider]): on the picked model, or on its brand row
 * while that brand is shut.
 */
class ModelActivity : Activity() {

    /** [id] is null for the Automatic row. */
    private class Item(val id: String?, val row: View, val title: TextView, val plain: ColorStateList)

    /** One brand: its row, the chevron that turns, the column of models, and the model ids in it. */
    private class Section(val header: LinearLayout, val body: LinearLayout, val ids: Set<String>, var open: Boolean)

    private val items = ArrayList<Item>()
    private val sections = ArrayList<Section>()
    private lateinit var selection: SelectionSlider

    override fun onCreate(savedInstanceState: Bundle?) {
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)
        val models = ModelCatalog.all(this)
        // Two ids share a name (colour ranges, regional variants): those rows show their id.
        val nameCount = models.groupingBy { it.name }.eachCount()

        val root = SettingRowFactory.screen(this)
        selection = SelectionSlider(root)
        root.addView(SettingRowFactory.title(this, R.string.model_title))

        fun row(id: String?, title: String, subtitle: String?, onPick: () -> Unit): View {
            val r = SettingRowFactory.build(this, 0, 0, 0, null) {
                if (id == pick()) return@build
                Haptics.commit(root)
                onPick()
                AncWidgetProvider.refreshAll(this)
                // Connected, the service is running: it reads the features again for the new model.
                if (WidgetStateStore.read(this).connected)
                    startService(Intent(this, BudsService::class.java).setAction(BudsService.ACTION_MODEL_PICKED))
                show()
            }
            val t = r.findViewWithTag<TextView>(SettingRowFactory.TITLE_TAG).apply { text = title }
            if (subtitle != null) SettingRowFactory.subtitle(this, r).text = subtitle
            items.add(Item(id, r, t, t.textColors))
            return r
        }

        val auto = SettingRowFactory.splitList(this)
        val detected = ModelCatalog.detected(this)?.name
        SettingRowFactory.addSplit(auto, row(null, getString(R.string.model_auto),
            if (detected != null) getString(R.string.model_detected, detected) else getString(R.string.model_not_detected)
        ) { ModelCatalog.setManual(this, null); Soundcore.setManual(this, null) })
        root.addView(auto)

        val manual = pick()
        val brands = SettingRowFactory.splitList(this)
        /** A brand row that opens and shuts [body] under it. The brand of [manual] starts open. */
        fun section(label: Int, ids: Set<String>, body: LinearLayout) {
            val chevron = SettingRowFactory.buildChevron(this)
            lateinit var sec: Section
            val header = SettingRowFactory.build(this, 0, label, 0, chevron) {
                sec.open = !sec.open
                val open = sec.open
                chevron.animate().rotation(if (open) 90f else 0f).setDuration(if (open) 280 else 220).start()
                // Shut: the outline goes to the brand row first. Open: it moves to the model when the rows are in place.
                if (open) Motion.slide(body, true) { show() } else { show(); Motion.slide(body, false) }
            }
            body.layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
                .apply { topMargin = ThemeRes.dp(this@ModelActivity, 8f) }
            val start = manual != null && manual in ids
            body.visibility = if (start) View.VISIBLE else View.GONE
            chevron.rotation = if (start) 90f else 0f
            SettingRowFactory.addSplit(brands, header)
            brands.addView(body)
            sec = Section(header, body, ids, start)
            sections.add(sec)
        }

        for ((brand, label) in listOf("OnePlus" to R.string.model_brand_oneplus, "OPPO" to R.string.model_brand_oppo,
                "realme" to R.string.model_brand_realme, "DIZO" to R.string.model_brand_dizo)) {
            val list = models.filter { it.name.startsWith("$brand ") }.sortedBy { it.name.lowercase() }
            val body = SettingRowFactory.splitList(this)
            for (m in list) {
                SettingRowFactory.addSplit(body, row(m.id, m.name, m.id.takeIf { nameCount[m.name]!! > 1 }) {
                    ModelCatalog.setManual(this, m.id)
                    Soundcore.setManual(this, null)
                })
            }
            section(label, list.map { it.id }.toSet(), body)
        }

        // Soundcore buds give their model in the state packet. A pick counts only when they do not (a renamed device).
        val scModels = ModelCatalog.soundcore(this).sortedBy { it.second.lowercase() }
        val sc = SettingRowFactory.splitList(this)
        SettingRowFactory.addSplit(sc, SettingRowFactory.build(this, 0, R.string.model_soundcore_auto, 0, null))
        for ((id, name) in scModels)
            SettingRowFactory.addSplit(sc, row(id, name, null) {
                Soundcore.setManual(this, id)
                ModelCatalog.setManual(this, null)
            })
        section(R.string.model_brand_soundcore, scModels.map { it.first }.toSet(), sc)
        root.addView(brands)

        setContentView(ScrollView(this).apply {
            setBackgroundColor(ThemeRes.palette(this@ModelActivity).background)
            addView(root)
        })
        show()
    }

    /** Accent label and the sliding outline on the manual model's row (Automatic when none). */
    /** The picked model: an OPPO, OnePlus or realme id, else a Soundcore id; null for Automatic. */
    private fun pick(): String? = ModelCatalog.manual(this) ?: Soundcore.manual(this)

    private fun show() {
        val accent = ThemeRes.palette(this).accent
        val manual = pick()
        for (i in items) i.title.setTextColor(if (i.id == manual) ColorStateList.valueOf(accent) else i.plain)
        // The picked model's brand: its row names the model, and holds the outline while the brand is shut.
        val pickedName = items.firstOrNull { it.id == manual && it.id != null }?.title?.text
        for (sec in sections) SettingRowFactory.subtitle(this, sec.header).apply {
            val here = manual != null && manual in sec.ids
            text = if (here) pickedName else null
            visibility = if (here) View.VISIBLE else View.GONE
        }
        val shut = sections.firstOrNull { manual != null && manual in it.ids && !it.open }
        selection.moveTo(shut?.header ?: items.firstOrNull { it.id == manual }?.row, accent)
    }
}
