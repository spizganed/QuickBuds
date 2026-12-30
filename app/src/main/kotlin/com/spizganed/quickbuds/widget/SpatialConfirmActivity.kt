package com.spizganed.quickbuds.widget

import android.content.Intent
import android.os.Bundle
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.bluetooth.PhoneSpatial
import com.spizganed.quickbuds.bluetooth.WidgetActions
import com.spizganed.quickbuds.ui.BottomSheetDialog
import com.spizganed.quickbuds.ui.MainActivity

/** The 3D audio tile with Hi-Res on: the app's "earbuds will reconnect" question. */
class SpatialConfirmActivity : SheetHostActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        show(BottomSheetDialog(this)
            .title(getString(R.string.codec_dialog_title))
            .message(getString(R.string.codec_msg_spatial_drops_hires))
            .confirm(getString(R.string.codec_dialog_accept), ::accept)
            .cancel(getString(R.string.codec_dialog_deny), ::close))
    }

    private var accepted = false

    private fun accept() {
        if (accepted) return
        accepted = true
        // Phone-made: the phone first, then the service drops Hi-Res.
        val phone = !MainActivity.spatialByType(this) && MainActivity.phoneSpatial(this)
        if (phone) if (PhoneSpatial.writable()) PhoneSpatial.set(this, true) else PhoneSpatial.openSettings(this)
        sendBroadcast(Intent(WidgetActions.ACTION_SPATIAL)
            .setClass(this, WidgetActionReceiver::class.java)
            .putExtra(WidgetActions.EXTRA_ON, true))
        if (!phone || !PhoneSpatial.writable()) return close()
        window.decorView.postDelayed({
            if (!PhoneSpatial.isOn(this)) PhoneSpatial.openSettings(this)
            close()
        }, 600)
    }
}
