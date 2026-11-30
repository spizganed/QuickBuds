package com.spizganed.quickbuds.ui

import android.app.Activity
import android.os.Bundle

/** Receives `VOICE_COMMAND` from the buds, opens the gesture's app or the normal assistant and closes. No screen. */
class AssistantGestureActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        AssistantGesture.run(this) { finish() }
    }
}
