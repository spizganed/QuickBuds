package com.spizganed.quickbuds.bluetooth

import com.spizganed.quickbuds.protocol.KeyFunctionParser.Entry
import com.spizganed.quickbuds.ui.GestureModel
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TouchLockTest {
    /** Buds 4's gestures (models.json) and its table (OPPO-PROTOCOL.md section 15). */
    private val buds4 = GestureModel.parse(JSONObject("""{"gestures":[{"gesture":1,"options":516},{"gesture":2,"options":8807},
        {"gesture":3,"options":3154531},{"gesture":27,"minSelected":1},{"gesture":5,"options":3584}],
        "ancModes":[{"mode":5,"slot":1},{"mode":10,"slot":11},{"mode":2,"slot":2},{"mode":1,"slot":0}]}"""))
    private val table = listOf(Entry(1, 1, 1, 0), Entry(1, 1, 2, 0x11), Entry(1, 1, 4, 8), Entry(1, 1, 5, 7),
        Entry(1, 6, 2, 0x1D), Entry(2, 1, 2, 6), Entry(2, 1, 4, 8), Entry(2, 1, 5, 7))
    private val masks = mapOf(1 to 0b111)

    private fun apply(table: List<Entry>, todo: List<TouchLock.Write>) = table.map { e ->
        todo.filterIsInstance<TouchLock.Write.Gesture>().firstOrNull { it.dev == e.deviceType && it.act == e.action && e.button != 6 }
            ?.let { e.copy(function = it.fn) } ?: e
    }

    @Test fun locksAndRestores() {
        val lock = TouchLock.of(buds4, table, masks, "Transparency")!!
        val writes = lock.todo(table, masks)
        assertEquals(setOf(1 to 2, 1 to 5, 2 to 2, 2 to 5),
            writes.filterIsInstance<TouchLock.Write.Gesture>().map { it.dev to it.act }.toSet())
        // The hold has no None: only Transparency (bit 2) stays in the cycle.
        assertEquals(TouchLock.Write.Hold(1, 0b100), writes.last())
        val locked = apply(table, writes)
        assertEquals(Entry(1, 6, 2, 0x1D), locked[4])
        assertEquals(emptyList<TouchLock.Write>(), lock.todo(locked, mapOf(1 to 0b100)))
        val off = lock.with(false)
        val back = off.todo(locked, mapOf(1 to 0b100))
        assertEquals(table, apply(locked, back))
        assertEquals(TouchLock.Write.Hold(1, 0b111), back.last())
    }

    @Test fun anEditWhileLockedWaitsForTheEnd() {
        val lock = TouchLock.of(buds4, table, masks, "Off")!!.edit(1, 2, 5)!!
        assertEquals(5, lock.with(false).todo(apply(table, lock.todo(table, masks)), masks)
            .filterIsInstance<TouchLock.Write.Gesture>().first { it.dev == 1 && it.act == 2 }.fn)
        assertNull(lock.edit(1, 3, 5))
    }

    /** `[TESTED]` Buds 4, 2026-12-22: a slide set to None comes back on buttons 2 and 3, not 1. */
    @Test fun aSlideThatMovedButtonsGoesBack() {
        val moved = table.filter { it.action != 5 } + listOf(Entry(1, 2, 5, 0), Entry(1, 3, 5, 0), Entry(2, 2, 5, 0), Entry(2, 3, 5, 0))
        val back = TouchLock.of(buds4, table, masks, "Off")!!.with(false).todo(moved, masks)
        assertEquals(listOf(TouchLock.Write.Gesture(1, 5, 7), TouchLock.Write.Gesture(2, 5, 7)), back)
    }

    @Test fun slotsWithDifferentValuesStay() {
        val split = listOf(Entry(1, 2, 5, 7), Entry(1, 3, 5, 10))
        assertNull(TouchLock.of(buds4, split, emptyMap(), "Off"))
    }
}
