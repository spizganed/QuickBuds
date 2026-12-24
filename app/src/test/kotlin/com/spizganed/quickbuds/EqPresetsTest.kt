package com.spizganed.quickbuds

import com.spizganed.quickbuds.widget.EqPresets
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class EqPresetsTest {
    @Test fun aTapGoesToTheNextPresetAndAroundTheEnd() {
        assertEquals(4, EqPresets.next(listOf(0, 4, 7), 0))
        assertEquals(0, EqPresets.next(listOf(0, 4, 7), 7))
        // A preset outside the cycle, or none read yet: the first one.
        assertEquals(0, EqPresets.next(listOf(0, 4, 7), 9))
        assertEquals(0, EqPresets.next(listOf(0, 4, 7), null))
        assertNull(EqPresets.next(emptyList(), 1))
    }
}
