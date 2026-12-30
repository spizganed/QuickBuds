package com.spizganed.quickbuds.widget

/** The values of [AutomationReceiver], as text from another app. Null: not a valid value. */
object Automation {

    /** "on", "off" or "toggle"; [On.target] is null for a toggle. */
    class On(val target: Boolean?)

    fun onOff(value: String?): On? = when (value?.trim()?.lowercase()) {
        "on" -> On(true)
        "off" -> On(false)
        "toggle" -> On(null)
        else -> null
    }

    /** The id of the preset in [presets] (id to name) that [value] names, by id first, else by name. */
    fun preset(presets: List<Pair<Int, String>>, value: String?): Int? {
        val v = value?.trim() ?: return null
        val id = v.toIntOrNull()
        return (presets.firstOrNull { it.first == id } ?: presets.firstOrNull { it.second.equals(v, ignoreCase = true) })?.first
    }
}
