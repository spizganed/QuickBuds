package com.spizganed.quickbuds.widget

import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import java.util.concurrent.CopyOnWriteArrayList

object WidgetStateStore {

    private const val PREFS = "BudsWidgetState"
    private const val KEY_ANC = "ancMode"
    private const val KEY_ANC_PENDING = "ancPending"
    private const val KEY_GAME = "gameMode"
    private const val KEY_LEFT = "leftBattery"
    private const val KEY_CASE = "caseBattery"
    private const val KEY_RIGHT = "rightBattery"
    private const val KEY_CHARGING_LEFT = "chargingLeft"
    private const val KEY_CHARGING_CASE = "chargingCase"
    private const val KEY_CHARGING_RIGHT = "chargingRight"
    private const val KEY_LEFT_IN_BOX = "leftInBox"
    private const val KEY_RIGHT_IN_BOX = "rightInBox"
    private const val KEY_LEFT_STATUS = "leftStatus"
    private const val KEY_RIGHT_STATUS = "rightStatus"
    private const val KEY_LID_CLOSED = "caseLidClosed"
    private const val KEY_LEFT_DOCKED = "leftDocked"
    private const val KEY_RIGHT_DOCKED = "rightDocked"
    private const val KEY_CONNECTED = "connected"

    private val mainHandler = Handler(Looper.getMainLooper())
    private val listeners = CopyOnWriteArrayList<(State) -> Unit>()

    data class State(
        /** The mode the buds last reported. Only this one feeds the last-mode save and "ANC mode on connect". */
        var ancMode: String = "Off",
        /** The mode the user picked while its write is not settled (the core's `ancPending`); null otherwise. */
        var ancPending: String? = null,
        var gameMode: Boolean = false,
        var leftBattery: Int = -1,
        var caseBattery: Int = -1,
        var rightBattery: Int = -1,
        var chargingLeft: Boolean = false,
        var chargingCase: Boolean = false,
        var chargingRight: Boolean = false,
        var leftInBox: Boolean = false,
        var rightInBox: Boolean = false,

        // Raw wear status codes from getEarBudsStatus (0x0109):
        //   4 = in case, 1/5 = out of case idle, 3/7 = wearing, 0 = disconnected, -1 = unknown
        var leftStatus: Int = -1,
        var rightStatus: Int = -1,

        // true when the case lid is believed closed
        var caseLidClosed: Boolean = false,

        // buds that were docked when the lid closed — they stay hidden while the
        // lid is closed even though the firmware re-reports them as "off" (1/5)
        var leftDocked: Boolean = false,
        var rightDocked: Boolean = false,

        // true while the RFCOMM link to the buds is up
        var connected: Boolean = false
    ) {
        /** What every control shows and acts on: the pick while it is pending, else the buds' mode. */
        val shownAnc: String get() = ancPending ?: ancMode
    }

    fun addListener(l: (State) -> Unit) { listeners.add(l) }
    fun removeListener(l: (State) -> Unit) { listeners.remove(l) }

    private fun notifyListeners(state: State) {
        mainHandler.post {
            for (l in listeners) {
                try { l(state) } catch (e: Exception) { com.spizganed.quickbuds.bluetooth.PacketLogger.error("widget state listener", e) }
            }
        }
    }

    fun prefs(context: Context): SharedPreferences =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun read(context: Context): State {
        val p = prefs(context)
        val s = State()
        s.ancMode = p.getString(KEY_ANC, "Off") ?: "Off"
        s.ancPending = p.getString(KEY_ANC_PENDING, null)
        s.gameMode = p.getBoolean(KEY_GAME, false)
        s.leftBattery = p.getInt(KEY_LEFT, -1)
        s.caseBattery = p.getInt(KEY_CASE, -1)
        s.rightBattery = p.getInt(KEY_RIGHT, -1)
        s.chargingLeft = p.getBoolean(KEY_CHARGING_LEFT, false)
        s.chargingCase = p.getBoolean(KEY_CHARGING_CASE, false)
        s.chargingRight = p.getBoolean(KEY_CHARGING_RIGHT, false)
        s.leftInBox = p.getBoolean(KEY_LEFT_IN_BOX, false)
        s.rightInBox = p.getBoolean(KEY_RIGHT_IN_BOX, false)
        s.leftStatus = p.getInt(KEY_LEFT_STATUS, -1)
        s.rightStatus = p.getInt(KEY_RIGHT_STATUS, -1)
        s.caseLidClosed = p.getBoolean(KEY_LID_CLOSED, false)
        s.leftDocked = p.getBoolean(KEY_LEFT_DOCKED, false)
        s.rightDocked = p.getBoolean(KEY_RIGHT_DOCKED, false)
        s.connected = p.getBoolean(KEY_CONNECTED, false)
        return s
    }

    /**
     * The one way the app, the service and the widget change the state: [change] edits it, then the store saves it
     * and repaints every widget. A write alone leaves the widgets stale until another event repaints them.
     */
    fun update(context: Context, change: (State) -> Unit): State {
        val st = read(context)
        change(st)
        write(context, st)
        AncWidgetProvider.refreshAll(context)
        return st
    }

    fun write(context: Context, state: State) {
        prefs(context).edit()
            .putString(KEY_ANC, state.ancMode)
            .putString(KEY_ANC_PENDING, state.ancPending)
            .putBoolean(KEY_GAME, state.gameMode)
            .putInt(KEY_LEFT, state.leftBattery)
            .putInt(KEY_CASE, state.caseBattery)
            .putInt(KEY_RIGHT, state.rightBattery)
            .putBoolean(KEY_CHARGING_LEFT, state.chargingLeft)
            .putBoolean(KEY_CHARGING_CASE, state.chargingCase)
            .putBoolean(KEY_CHARGING_RIGHT, state.chargingRight)
            .putBoolean(KEY_LEFT_IN_BOX, state.leftInBox)
            .putBoolean(KEY_RIGHT_IN_BOX, state.rightInBox)
            .putInt(KEY_LEFT_STATUS, state.leftStatus)
            .putInt(KEY_RIGHT_STATUS, state.rightStatus)
            .putBoolean(KEY_LID_CLOSED, state.caseLidClosed)
            .putBoolean(KEY_LEFT_DOCKED, state.leftDocked)
            .putBoolean(KEY_RIGHT_DOCKED, state.rightDocked)
            .putBoolean(KEY_CONNECTED, state.connected)
            .apply()
        notifyListeners(state)
    }
}
