package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Bundle
import android.os.IBinder
import android.widget.LinearLayout
import android.widget.Switch
import android.widget.TextView
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsConnectionManager
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.GoldenSound
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.OpoProtocol
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.GoldenOps
import com.spizganed.quickbuds.protocol.FilterResponse

/**
 * Golden Sound (OPPO-PROTOCOL.md §20): the on/off switch, the profiles kept on this phone (a tap applies
 * one; the one on the buds is checked) and the hearing test. The buds' own profile is read on open
 * (`0x0115` / `0x011E`) and added to the list, so one made in HeyMelody shows up too.
 */
class GoldenSoundActivity : Activity(), BudsConnectionManager.Listener {

    private var manager: BudsConnectionManager? = null
    private var bound = false
    private lateinit var root: LinearLayout
    private lateinit var toggle: Switch
    private lateinit var toggleRow: LinearLayout
    private lateinit var list: LinearLayout
    private var activeUid = 0
    private var testSheet: GoldenTestSheet? = null
    private lateinit var radar: HearingRadarView
    private lateinit var radarCard: LinearLayout
    private lateinit var details: SoundDetails
    private var ears: Pair<FilterResponse.Ear, FilterResponse.Ear>? = null
    private var showScan = false
    /** The ear the radar shows: 0 left, 1 right (one ear at a time reads better). */
    private var ear = 0
    /** Filters per record uid, read from the buds for the graph: hearing (left, right), ear scan (fs, left, right). */
    private val hearingCurves = HashMap<Int, Pair<FloatArray, FloatArray>>()
    private val scanCurves = HashMap<Int, Triple<Int, FloatArray, FloatArray>>()

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, service: IBinder?) {
            manager = (service as BudsService.LocalBinder).getService().manager
            manager?.addListener(this@GoldenSoundActivity)
            manager?.featureStates?.let { onFeatureStates(it) }
            readProfile()
            lock()
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            manager = null
            clearCurves()
            paintDetails()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before super.onCreate — see ThemeRes.select.
        ThemeRes.select(this)
        super.onCreate(savedInstanceState)

        root = SettingRowFactory.screen(this)
        root.addView(SettingRowFactory.title(this, R.string.row_golden_title))

        toggle = SettingRowFactory.buildSwitch(this, false)
        // A tap asks for the opposite value; the switch moves only when the buds report one.
        (toggle as RequestSwitch).onRequest = { wantOn ->
            manager?.setFeature(Feature.GOLDEN_SOUND, wantOn)
        }
        toggleRow = SettingRowFactory.build(this@GoldenSoundActivity, R.drawable.ic_hearing,
            R.string.row_golden_title, R.string.row_golden_sub, toggle) { toggle.performClick() }
        root.addView(SettingRowFactory.card(this).apply { addView(toggleRow) })

        // The active profile as HeyMelody's radar, drawn from the filters the buds compute for it.
        radar = HearingRadarView(this)
        radarCard = SettingRowFactory.card(this).apply {
            visibility = android.view.View.GONE
            val pad = ThemeRes.dp(this@GoldenSoundActivity, 12f)
            setPadding(pad, pad, pad, pad)
            addView(SettingRowFactory.sides(this@GoldenSoundActivity, R.string.golden_left, R.string.golden_right, ear) { i ->
                ear = i
                paintRadar()
            })
            addView(radar)
        }
        root.addView(radarCard.also {
            (it.layoutParams as? LinearLayout.LayoutParams)?.topMargin = ThemeRes.dp(this, SettingRowFactory.CARD_GAP)
        })

        details = SoundDetails(this, ::paintDetails)
        root.addView(details.card)
        root.addView(SettingRowFactory.sectionLabel(this, R.string.golden_profiles))
        list = SettingRowFactory.splitList(this)
        root.addView(list)
        // The last active record, so its saved radar shows before the buds answer.
        cachedRadar()?.get(0)?.toIntOrNull()?.let { activeUid = it }
        paintList()
        paintRadar()

        if (Capabilities.supports(this, OpoProtocol.CMD_GOLDEN_DETECT)) {
            root.addView(SettingRowFactory.card(this).apply {
                (layoutParams as? LinearLayout.LayoutParams)?.topMargin = ThemeRes.dp(this@GoldenSoundActivity, SettingRowFactory.CARD_GAP)
                addView(SettingRowFactory.build(this@GoldenSoundActivity, R.drawable.ic_hearing,
                    R.string.golden_test_row, R.string.golden_test_sub, SettingRowFactory.buildChevron(this@GoldenSoundActivity)) {
                    startTest()
                })
            })
        }

        setContentView(SettingRowFactory.page(root))
    }

    private fun clearCurves() {
        hearingCurves.clear()
        scanCurves.clear()
        ears = null
    }

    private fun readProfile() {
        clearCurves()
        manager?.takeIf { it.isConnected() }?.let {
            it.golden(GoldenOps.readActive())
            it.requestFullStatus()
        }
        paintDetails()
    }

    /** Asks the buds for the active record's filters (queries only, as HeyMelody's result screen). */
    private fun requestCurves() {
        val r = GoldenSound.records(this).firstOrNull { it.uid == activeUid } ?: return
        val ops = mutableListOf<org.json.JSONObject>()
        if (!hearingCurves.containsKey(r.uid)) {
            ops.add(GoldenOps.filter(r.uid, r.values))
        }
        if (r.scan.isNotEmpty() && !scanCurves.containsKey(r.uid)) {
            ops.add(GoldenOps.scanFilter(r.uid, r.scan))
        }
        if (ops.isEmpty()) { paintRadar(); return }
        manager?.golden(*ops.toTypedArray())
    }

    /** Until the buds' filters arrive, the last radar drawn for this record (saved on the phone). */
    private fun paintRadar() {
        val h = hearingCurves[activeUid]
        val s = scanCurves[activeUid]
        showScan = s != null || GoldenSound.records(this).any { it.uid == activeUid && it.scan.isNotEmpty() }
        ears = h?.let {
            FilterResponse.Ear(it.first, s?.second, s?.first ?: 0, showScan) to
                FilterResponse.Ear(it.second, s?.third, s?.first ?: 0, showScan)
        }
        val left = ears?.first?.let { GoldenSound.bands(it) }
        val right = ears?.second?.let { GoldenSound.bands(it) }
        paintDetails()
        val both = if (left == null || right == null) loadRadar() else {
            val l = GoldenSound.radar(left)
            val r = GoldenSound.radar(right)
            if (l == null || r == null) null else listOf(l, r).also { saveRadar(it) }
        }
        radarCard.visibility = if (both == null) android.view.View.GONE else android.view.View.VISIBLE
        radar.values = both?.get(ear) ?: return
    }

    private fun paintDetails() = details.paint(manager, ear, ears, showScan)

    @Deprecated("Legacy result API for this platform Activity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        details.files.result(requestCode, if (resultCode == RESULT_OK) data?.data else null)
    }

    override fun onEqState() = paintDetails()

    private val prefs get() = getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)

    /** Pref `goldenRadar`: `uid;left radii;right radii`, comma-separated. */
    private fun saveRadar(both: List<FloatArray>) = prefs.edit()
        .putString(KEY_RADAR, "$activeUid;" + both.joinToString(";") { it.joinToString(",") }).apply()

    private fun cachedRadar() = prefs.getString(KEY_RADAR, null)?.split(";")?.takeIf { it.size == 3 }

    private fun loadRadar() = cachedRadar()?.takeIf { it[0] == "$activeUid" }
        ?.drop(1)?.map { e -> e.split(",").map { it.toFloat() }.toFloatArray() }

    private fun startTest() {
        // Ear scan only on models with hearing-scan support (OPPO-PROTOCOL.md §20).
        val scan = ModelCatalog.profile(this).hearingScan &&
            Capabilities.supports(this, OpoProtocol.CMD_GOLDEN_SCAN_DATA)
        testSheet = GoldenTestSheet(this, scan, { manager?.golden(*it) }) { r ->
            apply(r)
        }.also { it.show() }
    }

    /** Applies a record as HeyMelody does: description id, record, ear scan, then the switch on. */
    private fun apply(r: GoldenSound.Record) {
        manager?.golden(GoldenOps.apply(r.uid, r.name, r.values, r.scan, r.descId))
        activeUid = r.uid
        paintList()
        paintRadar()
        requestCurves()
    }

    private fun paintList() {
        list.removeAllViews()
        val records = GoldenSound.records(this)
        if (records.isEmpty()) {
            list.addView(SettingRowFactory.build(this, 0, R.string.golden_none, 0, null))
            lock()
            return
        }
        for (r in records) {
            val row = SettingRowFactory.build(this, 0, 0, 0,
                SettingRowFactory.iconButton(this, R.drawable.ic_delete, R.string.eq_delete) {
                    ConfirmDialog.show(this, getString(R.string.eq_delete_confirm, r.name), null, getString(R.string.eq_delete)) {
                        GoldenSound.delete(this, r.uid)
                        paintList()
                    }
                }) { apply(r) }
            row.findViewWithTag<TextView>(SettingRowFactory.TITLE_TAG).text = r.name
            SettingRowFactory.select(row, r.uid == activeUid, animate = false)
            SettingRowFactory.addSplit(list, row)
        }
        lock()
    }

    /** Before the bind the link state is unknown: nothing is locked. */
    private fun lock() { manager?.let { SettingRowFactory.lockOffline(root, it.isConnected()) } }

    override fun onStart() {
        super.onStart()
        bound = bindService(Intent(this, BudsService::class.java), connection, Context.BIND_AUTO_CREATE)
    }

    override fun onStop() {
        testSheet?.close()
        testSheet = null
        super.onStop()
        manager?.removeListener(this)
        if (bound) unbindService(connection)
        bound = false
        manager = null
        clearCurves()
        paintDetails()
    }

    override fun onFeatureStates(states: Map<Int, Int>) {
        paintDetails()
        val v = states[Feature.GOLDEN_SOUND] ?: return
        toggle.setFromBuds(v == 1)
    }

    /** The engine applies a tap: its switch stays still, and a slow write says "Applying…" ([SettingRowFactory.applying]). */
    override fun onSettingBusy(key: Int, on: Boolean) {
        if (key != Feature.GOLDEN_SOUND) return
        toggle.isEnabled = !on
        val sub = SettingRowFactory.subtitle(this, toggleRow)
        SettingRowFactory.applying(sub, on)
        if (on) return
        manager?.featureStates?.let { onFeatureStates(it) }
        sub.setText(R.string.row_golden_sub)
        lock()
    }

    override fun onGoldenActive(uid: Int, name: String, values: IntArray) {
        activeUid = uid
        val old = GoldenSound.records(this).firstOrNull { it.uid == uid }
        if (old == null || !old.values.contentEquals(values)) {
            hearingCurves.remove(uid)
            scanCurves.remove(uid)
            GoldenSound.put(this, GoldenSound.Record(uid, name, values, ByteArray(0), 0))
        }
        paintList()
        paintRadar()
        // The ear-scan curves follow when the ear-scan read (`0x811E`) fills the record in (onGoldenActiveScan).
        requestCurves()
    }

    override fun onGoldenActiveScan(uid: Int, data: ByteArray) {
        val r = GoldenSound.records(this).firstOrNull { it.uid == uid } ?: return
        if (r.scan.contentEquals(data)) return
        scanCurves.remove(uid)
        GoldenSound.put(this, GoldenSound.Record(r.uid, r.name, r.values, data, r.descId))
        if (uid == activeUid) {
            paintRadar()
            radar.post { requestCurves() }
        }
    }

    override fun onGoldenCurves(uid: Int, scan: Boolean, fs: Int, left: FloatArray, right: FloatArray) {
        if (scan) scanCurves[uid] = Triple(fs, left, right) else hearingCurves[uid] = left to right
        if (uid == activeUid) paintRadar()
    }

    override fun onGoldenStatus(kind: Int, status: Int) { testSheet?.status(kind, status) }
    override fun onGoldenRefused(status: Int) { testSheet?.refused(status) }
    override fun onEarScan(uid: Int, data: ByteArray) { testSheet?.earScan(uid, data) }
    override fun onGoldenFilter(uid: Int, enhanceType: Int) { testSheet?.filter(uid, enhanceType) }

    override fun onConnected(connected: Boolean) {
        if (connected) readProfile() else {
            clearCurves()
            paintDetails()
        }
        lock()
    }
    override fun onBattery(
        left: Int?, case: Int?, right: Int?,
        chargingLeft: Boolean, chargingCase: Boolean, chargingRight: Boolean
    ) {}

    private companion object { const val KEY_RADAR = "goldenRadar" }
}
