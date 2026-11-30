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

    private val lTriple = AssistantGesture.Slot(GestureSide.LEFT, Gesture.TRIPLE_TAP)
    private val rTriple = AssistantGesture.Slot(GestureSide.RIGHT, Gesture.TRIPLE_TAP)

    /** His Buds 4 push `F1 02 01 03 03 03`: right, triple tap. */
    @Test fun aPushNamesTheGesture() {
        assertEquals(rTriple, AssistantGesture.slotOf(2, 3))
        assertNull(AssistantGesture.slotOf(9, 3))
    }

    @Test fun eachGestureOpensItsOwnApp() {
        val apps = mapOf(lTriple to "spotify", rTriple to "camera")
        assertEquals("camera", AssistantGesture.decide(rTriple, apps, 0))
        assertEquals("spotify", AssistantGesture.decide(lTriple, apps, 0))
        // A gesture with no app is Voice assistant: the normal assistant.
        assertNull(AssistantGesture.decide(rTriple, mapOf(lTriple to "spotify"), 1))
    }

    /** No push (no link): one app for every voice assistant gesture, else the normal assistant. */
    @Test fun withoutAPushOnlyOneSureAppOpens() {
        assertEquals("spotify", AssistantGesture.decide(null, mapOf(lTriple to "spotify", rTriple to "spotify"), 0))
        assertNull(AssistantGesture.decide(null, mapOf(lTriple to "spotify", rTriple to "camera"), 0))
        assertNull(AssistantGesture.decide(null, mapOf(lTriple to "spotify"), 1))
    }
}
