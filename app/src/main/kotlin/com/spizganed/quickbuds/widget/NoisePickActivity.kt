package com.spizganed.quickbuds.widget

import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.ui.BottomSheetDialog
import com.spizganed.quickbuds.ui.MainActivity

/**
 * A long press on the Noise control or Equalizer tile: a sheet with every noise mode (in the Noise cycle order) or
 * every preset the buds have. A pick sends it, as the widget does. With no buds connected or the app closed
 * without the background service, and for the other tiles, the long press
 * opens QuickBuds.
 */
class NoisePickActivity : SheetHostActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android sends the long press of every QuickBuds tile here; only Noise control and Equalizer have one.
        @Suppress("DEPRECATION")
        val tile = intent.getParcelableExtra<ComponentName>(Intent.EXTRA_COMPONENT_NAME)
        val eq = tile?.className == EqTileService::class.java.name
        val noise = tile?.className == NoiseTileService::class.java.name
        if (LiveTileService.appClosed(this) || !WidgetStateStore.read(this).connected ||
            !(eq && EqPresets.available(this) || noise && WidgetSettings.available(this, "cycle"))) {
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            finish()
            return
        }
        val items = if (eq) presets() else modes()
        show(BottomSheetDialog(this).title(getString(if (eq) R.string.row_eq_title else R.string.anc_section)).items(items))
    }

    private fun modes(): List<BottomSheetDialog.Item> {
        val current = WidgetSettings.modeOf(this, WidgetStateStore.read(this).shownAnc)
        return WidgetSettings.cycleOffered(this).map { key ->
            val mode = WidgetSettings.modes(this).first { it.key == key }
            BottomSheetDialog.Item(getString(mode.name), key == current.key) {
                sendBroadcast(Intent(WidgetActions.ACTION_ANC_SELECT)
                    .setClass(this, WidgetActionReceiver::class.java)
                    .putExtra(WidgetActions.EXTRA_ANC_TARGET, key))
            }
        }
    }

    private fun presets(): List<BottomSheetDialog.Item> {
        val current = EqPresets.current(this)
        return EqPresets.all(this).map { (id, name) ->
            BottomSheetDialog.Item(name, id == current) {
                sendBroadcast(Intent(WidgetActions.ACTION_EQ_SELECT)
                    .setClass(this, WidgetActionReceiver::class.java)
                    .putExtra(WidgetActions.EXTRA_EQ, id))
            }
        }
    }
}
