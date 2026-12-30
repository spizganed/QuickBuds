package com.spizganed.quickbuds.widget

import android.app.ActivityManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.bluetooth.PhoneSpatial
import com.spizganed.quickbuds.bluetooth.TouchLock
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.RowRules
import com.spizganed.quickbuds.ui.GestureModel
import com.spizganed.quickbuds.ui.MainActivity
import com.spizganed.quickbuds.ui.Rows
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * A QuickBuds Quick Settings tile. While the shade shows it, it repaints on every change of the widget state
 * or the buds' switches, so a change from a gesture, the app or the widget shows at once.
 */
abstract class LiveTileService : TrackedTileService() {
    abstract fun paint(tile: Tile)

    private val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> repaint() }

    override fun onStartListening() {
        super.onStartListening()
        WidgetStateStore.prefs(this).registerOnSharedPreferenceChangeListener(listener)
        settings(this).registerOnSharedPreferenceChangeListener(listener)
        repaint()
    }

    override fun onStopListening() {
        WidgetStateStore.prefs(this).unregisterOnSharedPreferenceChangeListener(listener)
        settings(this).unregisterOnSharedPreferenceChangeListener(listener)
    }

    protected fun repaint() {
        val tile = qsTile ?: return
        paint(tile)
        tile.updateTile()
    }

    protected fun connected() = WidgetStateStore.read(this).connected

    /** The tile while [appClosed]: it can be tapped, says "Open QuickBuds", and the tap opens the app. */
    protected fun paintClosed(tile: Tile) {
        tile.state = Tile.STATE_INACTIVE
        if (Build.VERSION.SDK_INT >= 29) tile.subtitle = getString(R.string.widget_open_app)
    }

    protected fun send(intent: Intent) = sendBroadcast(intent.setClass(this, WidgetActionReceiver::class.java))

    companion object {
        private fun settings(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)

        /** Background service off and the app closed: no service takes a tile's command. The system lists the app's own services here. */
        fun appClosed(c: Context): Boolean {
            if (BudsService.backgroundAllowed(c)) return false
            @Suppress("DEPRECATION")
            val running = c.getSystemService(ActivityManager::class.java).getRunningServices(Int.MAX_VALUE)
            return running.none { it.service.className == BudsService::class.java.name }
        }

        /** Asks the system to repaint the tiles that are not listening now. */
        fun refresh(c: Context) {
            for (cls in listOf(NoiseTileService::class.java, LowLatencyTileService::class.java, WindTileService::class.java, DualTileService::class.java, SpatialTileService::class.java, EqTileService::class.java, TouchLockTileService::class.java)) {
                runCatching { TileService.requestListeningState(c, ComponentName(c, cls)) }
            }
        }
    }
}

/**
 * Noise control: a tap moves to the next mode of the Noise cycle setting ([WidgetSettings.cycleModes]).
 * Lit in every mode except Off. The second line names the mode.
 */
class NoiseTileService : LiveTileService() {

    override fun paint(tile: Tile) {
        val current = WidgetSettings.modeOf(this, WidgetStateStore.read(this).shownAnc)
        val usable = connected() && WidgetSettings.available(this, "cycle")
        tile.label = getString(R.string.anc_section)
        tile.icon = Icon.createWithResource(this, if (usable) current.icon else R.drawable.ic_mode_anc_medium)
        tile.state = when {
            !usable -> Tile.STATE_UNAVAILABLE
            current.key != "off" -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        if (Build.VERSION.SDK_INT >= 29) tile.subtitle = if (usable) getString(current.name) else null
        if (appClosed(this) && WidgetSettings.available(this, "cycle")) paintClosed(tile)
    }

    override fun onClick() {
        if (!WidgetSettings.available(this, "cycle")) return
        if (appClosed(this)) return openApp()
        if (!connected()) return
        val current = WidgetSettings.modeOf(this, WidgetStateStore.read(this).shownAnc)
        send(Intent(WidgetActions.ACTION_ANC_SELECT)
            .putExtra(WidgetActions.EXTRA_ANC_TARGET, WidgetSettings.cycleNext(this, current))
            .putExtra(WidgetActions.EXTRA_CYCLE, true))
    }
}

/** Equalizer: a tap moves to the next picked preset ([EqPresets.cycle]), a hold opens the list. The first line names the preset: some phones show no second line (report 400). */
class EqTileService : LiveTileService() {

    override fun paint(tile: Tile) {
        val available = EqPresets.available(this)
        val title = getString(R.string.row_eq_title)
        val closed = appClosed(this) && available
        val preset = if (connected() && available && !closed) EqPresets.name(this, EqPresets.current(this)) else null
        tile.label = preset ?: title
        tile.icon = Icon.createWithResource(this, R.drawable.ic_equalizer)
        tile.state = if (connected() && available) Tile.STATE_ACTIVE else Tile.STATE_UNAVAILABLE
        if (Build.VERSION.SDK_INT >= 29) tile.subtitle = if (preset != null) title else null
        if (closed) paintClosed(tile)
    }

    override fun onClick() {
        if (!EqPresets.available(this)) return
        if (appClosed(this)) return openApp()
        if (!connected()) return
        val next = EqPresets.next(EqPresets.cycle(this), EqPresets.current(this)) ?: return
        send(Intent(WidgetActions.ACTION_EQ_SELECT).putExtra(WidgetActions.EXTRA_EQ, next))
    }
}

/** An on/off switch of the buds. Unavailable while the buds are not connected or lack the switch. */
abstract class SwitchTileService(private val label: Int, private val icon: Int) : LiveTileService() {
    open fun label(): Int = label
    abstract fun available(): Boolean
    abstract fun isOn(): Boolean
    abstract fun tap(): Intent

    override fun paint(tile: Tile) {
        tile.label = getString(label())
        tile.icon = Icon.createWithResource(this, icon)
        tile.state = when {
            !connected() || !available() -> Tile.STATE_UNAVAILABLE
            isOn() -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        if (Build.VERSION.SDK_INT >= 29) {
            tile.subtitle = if (tile.state == Tile.STATE_UNAVAILABLE) null
                else getString(if (tile.state == Tile.STATE_ACTIVE) R.string.tile_on else R.string.tile_off)
        }
        if (appClosed(this) && available()) paintClosed(tile)
    }

    override fun onClick() {
        if (!available()) return
        if (appClosed(this)) return openApp()
        if (connected()) toggle()
    }

    open fun toggle() = send(tap())
}

/** Low latency (game mode), as the widget's "ll" button. */
class LowLatencyTileService : SwitchTileService(R.string.row_game_title, R.drawable.ic_tile_low_latency) {
    override fun available() = WidgetSettings.available(this, "ll")
    override fun isOn() = WidgetStateStore.read(this).gameMode
    override fun tap() = Intent(WidgetActions.ACTION_GAME_TOGGLE)
}

/** Wind noise reduction (`0x1A`), as the widget's "wind" button. */
class WindTileService : SwitchTileService(R.string.row_wind_noise_title, R.drawable.ic_anc) {
    override fun available() = WidgetSettings.available(this, "wind")
    override fun isOn() = WidgetSettings.featureOn(this, Feature.WIND_NOISE)
    override fun tap() = Intent(WidgetActions.ACTION_FEATURE_TOGGLE).putExtra(WidgetActions.EXTRA_FEATURE, Feature.WIND_NOISE)
}

/** Dual connection (`0x11`), as the widget's "dual" button. "Triple connection" on `tripleDevice` models. */
class DualTileService : SwitchTileService(R.string.row_dual_title, R.drawable.ic_devices) {
    override fun label() = WidgetSettings.featureName(this, "dual")
    override fun available() = WidgetSettings.available(this, "dual")
    override fun isOn() = WidgetSettings.featureOn(this, Feature.DUAL_DEVICE)
    override fun tap() = Intent(WidgetActions.ACTION_FEATURE_TOGGLE).putExtra(WidgetActions.EXTRA_FEATURE, Feature.DUAL_DEVICE)
}

/**
 * 3D audio on every model with the row: the buds' switch, their spatial type, or the phone's spatializer. Turning
 * it on while Hi-Res would drop asks first ([SpatialConfirmActivity]).
 */
class SpatialTileService : SwitchTileService(R.string.row_spatial_title, R.drawable.ic_spatial) {
    override fun available() = RowRules.SPATIAL in Rows.of(this)

    override fun isOn() = when {
        MainActivity.spatialByType(this) -> Capabilities.spatialType(this) != 0
        MainActivity.phoneSpatial(this) -> PhoneSpatial.isOn(this)
        else -> WidgetSettings.featureOn(this, Feature.SPATIAL_SOUND)
    }

    override fun tap() = Intent(WidgetActions.ACTION_SPATIAL).putExtra(WidgetActions.EXTRA_ON, !isOn())

    override fun toggle() {
        val on = !isOn()
        if (on && WidgetSettings.featureOn(this, Feature.HIRES_CODEC) && !MainActivity.spatialSwitchOnly(this))
            return launch(Intent(this, SpatialConfirmActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        if (MainActivity.spatialByType(this) || !MainActivity.phoneSpatial(this)) return send(tap())
        // Phone-made: no buds write. A phone that ignores the switch opens its settings, as in the app.
        if (!PhoneSpatial.writable()) return launch(PhoneSpatial.settingsIntent())
        PhoneSpatial.set(this, on)
        Handler(Looper.getMainLooper()).postDelayed({
            if (PhoneSpatial.isOn(this) != on) runCatching { launch(PhoneSpatial.settingsIntent()) }
            repaint()
        }, 600)
    }
}

/** Touch lock: the gestures do nothing ([TouchLock]). */
class TouchLockTileService : SwitchTileService(R.string.sc_touch_lock_title, R.drawable.ic_gesture) {
    override fun available() = offered(this)
    override fun isOn() = TouchLock.isOn(this)
    override fun tap() = Intent(WidgetActions.ACTION_TOUCH_LOCK)

    companion object {
        fun offered(c: Context) = RowRules.CONTROLS in Rows.of(c) && TouchLock.available(GestureModel.of(c))
    }
}

/** Opens QuickBuds. */
class OpenAppTileService : TrackedTileService() {

    override fun onStartListening() {
        super.onStartListening()
        val tile = qsTile ?: return
        tile.label = getString(R.string.widget_open_app)
        tile.icon = Icon.createWithResource(this, R.drawable.ic_stat_buds)
        tile.state = Tile.STATE_INACTIVE
        tile.updateTile()
    }

    override fun onClick() = openApp()
}
