package com.spizganed.quickbuds.bluetooth

/**
 * Decides when to warn about a low battery. Pure Kotlin, no Android types.
 *
 * Two parts: the earbuds (the lower of left and right) and the case. A part warns once per discharge.
 * After a warning, the part warns again only when its level has risen to the threshold plus [REARM_STEP] or more
 * (a charge). A part that charges does not warn. A level that is not known (`null` or below 0) changes nothing.
 * Soundcore levels come in coarse steps: the same rule holds.
 */
class LowBatteryWarner {

    enum class Part { BUDS, CASE }

    data class Warning(val part: Part, val level: Int)

    private val level = intArrayOf(-1, -1, -1)
    private val charging = booleanArrayOf(false, false, false)
    private val armed = booleanArrayOf(true, true)

    /**
     * One battery event. A `null` level keeps the last known level and charge flag of that slot.
     * [budsAt] and [caseAt] are the thresholds in percent. It returns the warnings to show now.
     */
    fun update(
        left: Int?, case: Int?, right: Int?,
        chargingLeft: Boolean, chargingCase: Boolean, chargingRight: Boolean,
        budsAt: Int, caseAt: Int
    ): List<Warning> {
        set(LEFT, left, chargingLeft)
        set(CASE, case, chargingCase)
        set(RIGHT, right, chargingRight)
        val lowest = listOf(LEFT, RIGHT).filter { level[it] >= 0 }.minByOrNull { level[it] }
        return listOfNotNull(
            lowest?.let { check(Part.BUDS, level[it], charging[it], budsAt) },
            check(Part.CASE, level[CASE], charging[CASE], caseAt)
        )
    }

    /** Forget all levels and arm both parts (the warning was off, or the buds changed). */
    fun reset() {
        level.fill(-1)
        charging.fill(false)
        armed.fill(true)
    }

    private fun set(slot: Int, value: Int?, isCharging: Boolean) {
        if (value == null || value < 0) return
        level[slot] = value
        charging[slot] = isCharging
    }

    private fun check(part: Part, value: Int, isCharging: Boolean, at: Int): Warning? {
        if (value < 0) return null
        val i = part.ordinal
        if (value >= at + REARM_STEP) armed[i] = true
        if (!armed[i] || isCharging || value > at) return null
        armed[i] = false
        return Warning(part, value)
    }

    companion object {
        /** A part warns again only after its level rose this many percent above the threshold. */
        const val REARM_STEP = 5
        private const val LEFT = 0
        private const val CASE = 1
        private const val RIGHT = 2
    }
}
