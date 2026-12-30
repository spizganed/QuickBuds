package com.spizganed.quickbuds.bluetooth

/** Action strings broadcast between the widget receiver, provider, and service. */
object WidgetActions {
    const val ACTION_NOOP       = "com.spizganed.quickbuds.action.NOOP"
    const val ACTION_ANC_SELECT = "com.spizganed.quickbuds.action.ANC_SELECT"
    const val ACTION_GAME_TOGGLE = "com.spizganed.quickbuds.action.GAME_TOGGLE"
    /** Controls page: a feature button (WidgetSettings.FEATURE_BUTTONS), the `0x0403` id in [EXTRA_FEATURE]. */
    const val ACTION_FEATURE_TOGGLE = "com.spizganed.quickbuds.action.FEATURE_TOGGLE"
    const val EXTRA_FEATURE = "feature"
    /** The equalizer preset [EXTRA_EQ]. */
    const val ACTION_EQ_SELECT = "com.spizganed.quickbuds.action.EQ_SELECT"
    const val EXTRA_EQ = "eq"
    /** Touch lock on or off ([TouchLock]). */
    const val ACTION_TOUCH_LOCK = "com.spizganed.quickbuds.action.TOUCH_LOCK"
    /**
     * Controls page: a quick button, target in [EXTRA_ANC_TARGET]. "anc" opens the
     * level picker; "trans" / "adapt" / "off" select that mode, or Off when it is the current one.
     */
    const val ACTION_QUICK      = "com.spizganed.quickbuds.action.QUICK"

    /** Widget background tap: carries the page a double tap switches to; a single tap does nothing. */
    const val ACTION_OPEN_APP   = "com.spizganed.quickbuds.action.OPEN_APP"

    const val EXTRA_ANC_TARGET = "anc_target"
    /** True on a pick from the "cycle" button: the widget keeps the controls page. */
    const val EXTRA_CYCLE = "cycle"
    /**
     * The 2x2 page to switch to. It marks a double-tap
     * wrapped tap: the receiver waits for a second tap before running the action.
     */
    const val EXTRA_PAGE = "page"

    /** 3D audio to [EXTRA_ON] (the 3D audio tile). */
    const val ACTION_SPATIAL = "com.spizganed.quickbuds.action.SPATIAL"
    /** The explicit target of a game mode, touch lock, feature or 3D audio action; without it the tap flips the state. */
    const val EXTRA_ON = "on"
    /** Sent by [com.spizganed.quickbuds.widget.AutomationReceiver]: no haptic tick, and a state that already holds sends nothing. */
    const val EXTRA_AUTOMATION = "automation"
}
