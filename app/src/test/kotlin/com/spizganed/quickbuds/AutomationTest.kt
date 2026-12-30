package com.spizganed.quickbuds

import com.spizganed.quickbuds.widget.Automation
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AutomationTest {

    @Test fun onOffTakesOnlyTheThreeWords() {
        assertEquals(true, Automation.onOff(" On ")?.target)
        assertEquals(false, Automation.onOff("off")?.target)
        assertNull(Automation.onOff("toggle")!!.target)
        assertNull(Automation.onOff("1"))
        assertNull(Automation.onOff(""))
        assertNull(Automation.onOff(null))
    }

    @Test fun presetByIdThenByName() {
        val presets = listOf(0 to "Balanced", 3 to "Bass boost", 7 to "3")
        assertEquals(3, Automation.preset(presets, "3"))
        assertEquals(3, Automation.preset(presets, "bass boost"))
        assertEquals(0, Automation.preset(presets, "0"))
        assertNull(Automation.preset(presets, "99"))
        assertNull(Automation.preset(presets, "Vocal"))
        assertNull(Automation.preset(presets, null))
    }
}
