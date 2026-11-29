package com.spizganed.quickbuds.bluetooth

/**
 * Decides when to warn about a low earbud battery. Pure Kotlin, no Android types.
 *
 * The lower of left and right counts. It warns once per discharge. After a warning, it warns again only when the
 * level has risen to the threshold plus [REARM_STEP] or more (a charge). A charging earbud does not warn. A level
 * that is not known (`null` or below 0) changes nothing. Soundcore levels come in coarse steps: the same rule holds.
 */
class LowBatteryWarner {

    private val level = intArrayOf(-1, -1)
    private val charging = booleanArrayOf(false, false)
    private var armed = true

    /**
     * One battery event. A `null` level keeps the last known level and charge flag of that earbud.
     * [at] is the threshold in percent. Returns the level to warn about now, or null.
     */
    fun update(left: Int?, right: Int?, chargingLeft: Boolean, chargingRight: Boolean, at: Int): Int? {
        set(0, left, chargingLeft)
        set(1, right, chargingRight)
        val i = listOf(0, 1).filter { level[it] >= 0 }.minByOrNull { level[it] } ?: return null
        val value = level[i]
        if (value >= at + REARM_STEP) armed = true
        if (!armed || charging[i] || value > at) return null
        armed = false
        return value
    }

    /** Forget the levels and arm again (the warning was off, or the buds changed). */
    fun reset() {
        level.fill(-1)
        charging.fill(false)
        armed = true
    }

    private fun set(slot: Int, value: Int?, isCharging: Boolean) {
        if (value == null || value < 0) return
        level[slot] = value
        charging[slot] = isCharging
    }

    companion object {
        /** It warns again only after the level rose this many percent above the threshold. */
        const val REARM_STEP = 5
    }
}
