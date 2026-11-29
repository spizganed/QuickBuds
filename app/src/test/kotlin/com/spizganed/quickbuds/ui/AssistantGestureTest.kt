package com.spizganed.quickbuds.ui

import com.spizganed.quickbuds.ui.AssistantGesture.Target
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The pass-on handler is never QuickBuds, or the command would loop. */
class AssistantGestureTest {
    private val own = "com.spizganed.quickbuds"

    @Test fun skipsOwnPackage() {
        val list = listOf(Target(own, "A"), Target("com.google.android.googlequicksearchbox", "B"), Target("x.y", "C"))
        assertEquals(Target("com.google.android.googlequicksearchbox", "B"), AssistantGesture.passOnTarget(list, own))
    }

    @Test fun nullWhenOnlyOwn() {
        assertNull(AssistantGesture.passOnTarget(listOf(Target(own, "A")), own))
        assertNull(AssistantGesture.passOnTarget(emptyList(), own))
    }
}
