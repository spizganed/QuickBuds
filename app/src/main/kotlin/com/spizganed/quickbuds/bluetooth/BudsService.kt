package com.spizganed.quickbuds.bluetooth

import com.spizganed.quickbuds.ui.MainActivity
import com.spizganed.quickbuds.protocol.ModelCatalog
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import android.os.Binder
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.view.KeyEvent
import com.spizganed.quickbuds.QuickBudsApp
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.OpoProtocol
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.ui.ConnectPopup
import com.spizganed.quickbuds.ui.OnCallGesture
import com.spizganed.quickbuds.ui.SettingsActivity
import com.spizganed.quickbuds.ui.ThemeRes
import com.spizganed.quickbuds.widget.AncWidgetProvider
import com.spizganed.quickbuds.widget.WidgetSettings
import com.spizganed.quickbuds.widget.WidgetStateStore

class BudsService : Service(), BudsConnectionManager.Listener {

    private val binder = LocalBinder()
    var manager: BudsConnectionManager? = null
        private set
    private val gameEq = GameEqWatcher(this, { manager }, { asleep || shouldSleep() || screenOff() })

    private val handler = Handler(Looper.getMainLooper())

    /** The delayed ACL connect (KeepAliveReceiver), so a deliberate disconnect cancels it. */
    private var aclConnect: Runnable? = null

    private fun statusLog(msg: String) {
        Log.d("BudsConn", msg)
    }

    /** Sleep, wake, park, connect choices and the shown battery levels also go to the report log: they explain a gap in the battery levels (issue #47). */
    private fun svcLog(msg: String) {
        Log.d("BudsConn", msg)
        PacketLogger.log(msg)
    }

    private val widgetCommandReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == ACTION_NOTIF_DISMISSED) {
                // Android 14+ lets the user swipe away an ongoing service notification. With the lock on, post it again (issue 36).
                if (lockNotification()) { shownLevels = null; updateNotification() }
                return
            }
            if (intent.action != ACTION_WIDGET_COMMAND) return
            statusLog("<< WIDGET broadcast")
            handleWidgetCommand(intent)
        }
    }

    /**
     * The service sleeps while the phone is locked: the RFCOMM link closes and nothing connects until
     * the user unlocks. An option that needs the buds' events on a locked phone keeps it awake ([needsLink]).
     */
    @Volatile private var asleep = false

    /** Set right before [sleep] disconnects the link so an async [onConnected](false) after [wake] still keeps widget state. */
    private var sleepDisconnect = false

    /** Last non-zero startId from [onStartCommand], so [park] does not stop a concurrently arriving start. */
    private var lastStartId = 0

    /**
     * Activities bound to this service. While one is open the service stays. All screens bind the same intent, so
     * Android calls [onBind] or [onRebind] for the first one and [onUnbind] after the last: 0 or 1.
     */
    @Volatile private var bindCount = 0

    private fun bluetoothOff() =
        getSystemService(android.bluetooth.BluetoothManager::class.java)?.adapter?.isEnabled != true

    /**
     * The notification belongs to a connection. With nothing connected, nothing connecting and no screen open, the
     * service stops and its notification goes: when Bluetooth is off at once, else after [IDLE_MS]. The buds' audio
     * link and the widgets start it again (KeepAliveReceiver, WidgetActionReceiver).
     */
    private val idleCheck = Runnable {
        val m = manager
        when {
            bindCount > 0 || m == null -> Unit
            m.isConnected() -> Unit
            !m.isIdle() -> scheduleIdleCheck(IDLE_MS)
            // A locked phone sleeps the link on purpose; the unlock wakes it. Only a Bluetooth that is off ends that.
            asleep && !bluetoothOff() -> Unit
            else -> park()
        }
    }

    private fun scheduleIdleCheck(delayMs: Long) {
        handler.removeCallbacks(idleCheck)
        handler.postDelayed(idleCheck, delayMs)
    }

    private fun park() {
        svcLog("[SVC] Park: nothing connected (bluetooth off=${bluetoothOff()})")
        val stopped = if (lastStartId > 0) stopSelfResult(lastStartId) else { stopSelf(); true }
        if (stopped) stopForeground(STOP_FOREGROUND_REMOVE)
    }

    private val bluetoothStateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val state = intent.getIntExtra(android.bluetooth.BluetoothAdapter.EXTRA_STATE, -1)
            if (state == android.bluetooth.BluetoothAdapter.STATE_OFF || state == android.bluetooth.BluetoothAdapter.STATE_TURNING_OFF) scheduleIdleCheck(BT_OFF_MS)
        }
    }

    private fun screenOff() = !getSystemService(android.os.PowerManager::class.java).isInteractive

    private fun locked() = getSystemService(android.app.KeyguardManager::class.java).isKeyguardLocked || screenOff()

    private fun shouldSleep() = locked() && !needsLink()

    /**
     * An option that works on a locked phone is on. Its event comes only over the link: wear (Smart auto-pause, the lost
     * earbud alert), battery (the low battery warning), the ring request (Find my phone). The two buds switches read as last reported.
     */
    private fun needsLink() =
        getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getBoolean(PREF_SMART_PAUSE, false) ||
            LowBatteryAlert.enabled(this) ||
            Capabilities.featureOn(this, Feature.FIND_PHONE) || Capabilities.featureOn(this, Feature.LOST_REMIND)

    /**
     * Tile, widget and automation commands waiting for the link to come up (e.g. a tap on the lock screen while asleep),
     * the last one per setting: one automation broadcast can set several.
     */
    private val pendingWidgetCommands = LinkedHashMap<String, Intent>()
    private val clearPendingWidgetCommand = Runnable { pendingWidgetCommands.clear() }
    /** Puts the service back to sleep after a brief lock-screen wake if the phone is still locked. */
    private val lockSleep = Runnable { if (shouldSleep()) sleep() }

    private fun scheduleLockSleep() {
        handler.removeCallbacks(lockSleep)
        handler.postDelayed(lockSleep, LOCK_WAKE_MS)
    }

    private fun sleep() {
        if (asleep) return
        asleep = true
        pendingWidgetCommands.clear()
        svcLog("[SVC] Sleep (screen locked)")
        handler.removeCallbacks(lockSleep)
        handler.removeCallbacks(clearPendingWidgetCommand)
        aclConnect?.let { handler.removeCallbacks(it) }
        aclConnect = null
        // The game-EQ poll must not wake the phone every 2 s.
        gameEq.stop()
        val m = manager
        if (m != null) {
            sleepDisconnect = true
            m.disconnect()
        }
    }

    private fun wake(why: String = "unlocked") {
        handler.removeCallbacks(lockSleep)
        // The link stayed up: buds that connected during the lock show their popup now.
        if (!asleep) { gameEq.update(); maybeShowConnectPopup(); return }
        asleep = false
        svcLog("[SVC] Wake ($why)")
        // Start the poll again only when game EQ is on; the link comes up after this call.
        gameEq.update()
        if (backgroundAllowed(this) || bindCount > 0) forceConnect(false)
        scheduleIdleCheck(IDLE_MS)
    }

    private val screenReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.action) {
                Intent.ACTION_SCREEN_OFF -> if (!needsLink()) sleep() else gameEq.stop()
                Intent.ACTION_USER_PRESENT -> wake()
                Intent.ACTION_SCREEN_ON -> if (!getSystemService(android.app.KeyguardManager::class.java).isKeyguardLocked) wake()
            }
        }
    }

    inner class LocalBinder : Binder() {
        fun getService(): BudsService = this@BudsService
    }

    override fun onCreate() {
        super.onCreate()
        statusLog("[SVC] onCreate")
        // First: Android kills the app when startForeground() comes later than 5 s after startForegroundService() (report 115).
        startForegroundService()

        manager = BudsConnectionManager(this).also { it.addListener(this) }
        // Android ended the last service with the link open: the same Bluetooth connect had its popup.
        connectPopupShown = WidgetStateStore.read(this).connected && BudsDevice.systemConnected(this)

        val filter = IntentFilter(ACTION_WIDGET_COMMAND).apply { addAction(ACTION_NOTIF_DISMISSED) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(widgetCommandReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("UnspecifiedRegisterReceiverFlag")
            registerReceiver(widgetCommandReceiver, filter)
        }

        val screen = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF); addAction(Intent.ACTION_SCREEN_ON); addAction(Intent.ACTION_USER_PRESENT)
        }
        registerReceiver(screenReceiver, screen)
        registerReceiver(bluetoothStateReceiver, IntentFilter(android.bluetooth.BluetoothAdapter.ACTION_STATE_CHANGED))
        scheduleIdleCheck(if (bluetoothOff()) BT_OFF_MS else IDLE_MS)
        getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).registerOnSharedPreferenceChangeListener(prefListener)
        WidgetStateStore.addListener(stateListener)
        // Started by a Bluetooth event while locked: stay asleep until the unlock.
        if (backgroundAllowed(this) && shouldSleep()) asleep = true
        // A new service has no link. A connected state from an earlier process is stale (report 158); the sleep keeps it on purpose.
        else if (WidgetStateStore.read(this).connected) onConnected(false)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (startId > 0) lastStartId = startId
        statusLog("[SVC] onStartCommand action=${intent?.action}")
        // Android 12+ kills the app when a startForegroundService() call gets no startForeground() within 5 s. onCreate does
        // it once; a start of a running service needs it again (report 165). A repeat only reposts the notification.
        if (intent != null && !startForegroundService()) return START_NOT_STICKY

        when (intent?.action) {
            ACTION_FORCE_CONNECT -> {
                val withAudio = intent.getBooleanExtra(EXTRA_WITH_AUDIO, false)
                val user = intent.getBooleanExtra(EXTRA_USER_CONNECT, false)
                // KeepAliveReceiver: Android just reported the buds' link, so the link check is not needed.
                val fromLink = intent.getBooleanExtra(EXTRA_FROM_LINK, false)
                val delayMs = intent.getLongExtra(EXTRA_DELAY_MS, 0L)
                // A delayed connect is the ACL fallback (KeepAliveReceiver): the audio-profile
                // broadcast normally connects first, and then this finds us connected and does nothing.
                if (intent.getBooleanExtra(EXTRA_RESTART, false)) {
                    // Posted, so the listeners get the disconnect before the new connect starts.
                    manager?.disconnect()
                    handler.post { forceConnect(withAudio, user, fromLink) }
                } else if (delayMs > 0) {
                    aclConnect?.let { handler.removeCallbacks(it) }
                    val run = Runnable { aclConnect = null; forceConnect(withAudio, user, fromLink) }
                    aclConnect = run
                    handler.postDelayed(run, delayMs)
                } else {
                    forceConnect(withAudio, user, fromLink)
                }
            }
            ACTION_FORCE_DISCONNECT -> {
                statusLog("[SVC] FORCE_DISCONNECT")
                // A queued ACL connect must not undo the tap.
                aclConnect?.let { handler.removeCallbacks(it) }
                aclConnect = null
                manager?.disconnect()
                // Only the deliberate disconnect drops phone audio — the manager's own
                // disconnect() also runs after a failed connect attempt.
                BudsDevice.find(this)?.let { manager?.setPhoneAudio(it, on = false) }
            }
            ACTION_WIDGET_COMMAND -> {
                statusLog("<< startService WIDGET_COMMAND")
                handleWidgetCommand(intent)
            }
            ACTION_SET_GESTURE -> {
                val device = intent.getIntExtra(EXTRA_GESTURE_DEVICE, -1)
                val gestureAction = intent.getIntExtra(EXTRA_GESTURE_ACTION, -1)
                val function = intent.getIntExtra(EXTRA_GESTURE_FUNCTION, -1)
                statusLog("<< SET_GESTURE: dev=0x${
                    "%02X".format(device)} act=0x${
                    "%02X".format(gestureAction)} fn=0x${"%02X".format(function)}")
                if (device < 0 || gestureAction < 0 || function < 0) {
                    statusLog("<< SET_GESTURE: malformed extras, ignored")
                } else if (manager?.isConnected() != true) {
                    statusLog("<< SET_GESTURE: not connected, not sent")
                } else {
                    // WHICH SLOTS GET THE VALUE is the manager's business, not this caller's:
                    // it reads them from the buds' own table (see writeGestureBinding), because
                    // a gesture's button group is not fixed — slide has appeared in btn 0x01
                    // AND split across 0x02/0x03, on different buds and in different sessions.
                    // The manager returns false when no slot exists for the gesture or when it
                    // has no 0x8108 reading to rebuild the full table from. Both refusals are
                    // the SAFE outcome, so they are logged and NOT retried: a write aimed at a
                    // slot the device does not have does nothing, and a made-up table could
                    // wipe bindings we don't model.
                    val sent = manager?.writeGestureBinding(device, gestureAction, function) ?: false
                    if (!sent) statusLog("<< SET_GESTURE: refused (see KEYFN WRITE line above)")
                }
            }
            ACTION_SET_HOLD_MODES -> {
                val mask = intent.getIntExtra(EXTRA_HOLD_MASK, -1)
                statusLog("<< SET_HOLD_MODES: mask=0x${"%04X".format(mask)}")
                if (mask < 0) {
                    statusLog("<< SET_HOLD_MODES: malformed extras, ignored")
                } else if (manager?.isConnected() != true) {
                    statusLog("<< SET_HOLD_MODES: not connected, not sent")
                } else {
                    manager?.sendHoldAncModes(mask, intent.getIntExtra(EXTRA_HOLD_TYPE, OpoProtocol.HOLD_TYPE_SHARED))
                }
            }
            ACTION_GAME_EQ_UPDATE -> gameEq.update()
            ACTION_MODEL_PICKED -> manager?.modelPicked()
            ACTION_FIND_BUDS -> {
                val on = intent.getBooleanExtra(EXTRA_FIND_ON, false)
                statusLog("<< FIND_BUDS: $on")
                manager?.setFindTone(on)
            }
            ACTION_SET_ON_CALL -> {
                val row = intent.getStringExtra(EXTRA_ON_CALL_ROW)
                val enabled = intent.getBooleanExtra(EXTRA_ON_CALL_ENABLED, false)
                statusLog("<< SET_ON_CALL: row=$row enabled=$enabled")
                if (manager?.isConnected() != true) {
                    statusLog("<< SET_ON_CALL: not connected, not sent")
                } else {
                    val g = OnCallGesture.values().firstOrNull { it.serviceRow == row }
                    if (g == null) statusLog("<< SET_ON_CALL: unknown row '$row', ignored")
                    else manager?.sendOnCall(g.act, if (enabled) g.enabledFn else 0x00, g.button)
                }
            }
            else -> statusLog("[SVC] onStartCommand (no action)")
        }
        // Whatever started us (a connect, a widget), the link gets [IDLE_MS] to come up.
        scheduleIdleCheck(IDLE_MS)
        return START_STICKY
    }

    private fun forceConnect(withAudio: Boolean, user: Boolean = false, fromLink: Boolean = false) {
        // A missed unlock broadcast must never leave the service asleep: check the real state.
        if (asleep && !shouldSleep()) { asleep = false; svcLog("[SVC] Wake (state check)") }
        if (asleep) {
            svcLog("[SVC] FORCE_CONNECT ignored (asleep, screen locked)")
            return
        }
        if (manager?.isConnected() == true) {
            statusLog("[SVC] FORCE_CONNECT ignored (already connected)")
            return
        }
        // An automatic connect needs the live audio link. With the buds in the closed case the
        // A2DP / HEADSET state is disconnected, and 5 socket tries would only fail. An unknown state connects as before.
        if (!user && !fromLink) {
            val device = try { BudsDevice.find(this) } catch (_: Exception) { null }
            if (manager?.mayAutoConnect(device) == false) {
                svcLog("[SVC] FORCE_CONNECT skipped (the buds have no audio link)")
                // The sleep kept the connected state and the last levels. The buds left during the lock: clear them (reports 134, 135).
                if (WidgetStateStore.read(this).connected) onConnected(false)
                return
            }
        }
        svcLog("[SVC] FORCE_CONNECT: connecting...")
        AncWidgetProvider.setConnecting(this, true)
        try {
            val device = BudsDevice.find(this)
            if (device != null) manager?.connect(device, withAudio, user)
            else { svcLog("[SVC] No paired OPPO / OnePlus / realme buds found"); AncWidgetProvider.setConnecting(this, false) }
        } catch (e: Exception) {
            statusLog("[SVC] Force connect failed: ${e.message}")
            AncWidgetProvider.setConnecting(this, false)
        }
    }

    private fun handleWidgetCommand(intent: Intent) {
        if (manager?.isConnected() == true) {
            executeWidgetCommand(intent)
            if (shouldSleep()) scheduleLockSleep()
            return
        }
        pendingWidgetCommands["${intent.getStringExtra(EXTRA_WIDGET_ACTION)}/${intent.getIntExtra(EXTRA_WIDGET_FEATURE, -1)}"] = intent
        handler.removeCallbacks(clearPendingWidgetCommand)
        handler.postDelayed(clearPendingWidgetCommand, PENDING_CMD_MS)
        if (asleep) {
            asleep = false
            svcLog("[SVC] Wake (tile/widget command while locked)")
        }
        if (shouldSleep()) scheduleLockSleep()
        if (backgroundAllowed(this) && manager?.isIdle() == true) forceConnect(false)
    }

    private fun executeWidgetCommand(intent: Intent) {
        val widgetAction = intent.getStringExtra(EXTRA_WIDGET_ACTION)
        val ancMode = intent.getStringExtra(EXTRA_WIDGET_ANC_MODE)
        val gameMode = intent.getBooleanExtra(EXTRA_WIDGET_GAME_MODE, false)
        val feature = intent.getIntExtra(EXTRA_WIDGET_FEATURE, -1)
        val featureOn = intent.getBooleanExtra(EXTRA_WIDGET_FEATURE_ON, false)
        val connected = manager?.isConnected() == true
        statusLog("<< executeWidgetCommand: action=$widgetAction (anc=$ancMode, game=$gameMode, feature=$feature $featureOn, connected=$connected)")

        if (!connected) {
            statusLog("<< SKIPPED — not connected")
            return
        }
        // Checked here, with the link up: the reads of a link that slept are old.
        if (intent.getBooleanExtra(EXTRA_WIDGET_AUTOMATION, false) && alreadySet(intent)) {
            statusLog("<< SKIPPED — already set")
            return
        }

        when (widgetAction) {
            // ANC carries the mode name ([AncModes]); the manager picks the model's bit.
            "ANC" -> ancMode?.let { statusLog("<< sending ANC $it"); manager?.sendAnc(it) }
            "GAME_TOGGLE" -> {
                statusLog("<< sending Game $gameMode")
                manager?.setFeature(Capabilities.gameModeId(this), gameMode)
            }
            // Dual connection needs its 0x0413 follow-up, so it takes the app's own path.
            "FEATURE" -> if (feature == Feature.DUAL_DEVICE) manager?.setDualDevice(featureOn)
                else if (feature >= 0) manager?.setFeature(feature, featureOn)
            "EQ" -> manager?.let { com.spizganed.quickbuds.widget.EqPresets.select(this, it, intent.getIntExtra(EXTRA_WIDGET_EQ, -1)) }
            "TOUCH_LOCK" -> manager?.setTouchLock(featureOn)
            "SPATIAL" -> setSpatial(featureOn)
            else -> statusLog("<< UNKNOWN widget action: '$widgetAction'")
        }
    }

    private fun alreadySet(intent: Intent): Boolean = when (intent.getStringExtra(EXTRA_WIDGET_ACTION)) {
        "ANC" -> intent.getStringExtra(EXTRA_WIDGET_ANC_MODE)?.let {
            WidgetSettings.modeOf(this, it).key == WidgetSettings.modeOf(this, WidgetStateStore.read(this).shownAnc).key
        } == true
        "GAME_TOGGLE" -> intent.getBooleanExtra(EXTRA_WIDGET_GAME_MODE, false) == WidgetStateStore.read(this).gameMode
        "TOUCH_LOCK" -> intent.getBooleanExtra(EXTRA_WIDGET_FEATURE_ON, false) == TouchLock.isOn(this)
        "EQ" -> intent.getIntExtra(EXTRA_WIDGET_EQ, -1) == com.spizganed.quickbuds.widget.EqPresets.current(this)
        else -> false
    }

    /**
     * 3D audio from the tile, written as the app's row writes it. Turning it on with Hi-Res on drops Hi-Res:
     * the caller asked first. Phone-made 3D audio: the caller has set the phone already.
     */
    private fun setSpatial(on: Boolean) {
        val m = manager ?: return
        val dropHires = on && m.featureStates[Feature.HIRES_CODEC] == 1 && !MainActivity.spatialSwitchOnly(this)
        if (MainActivity.spatialByType(this)) {
            m.setSpatialType(if (on) 1 else 0)
            // Spatial first, then the codec, as HeyMelody sends them.
            if (dropHires) handler.postDelayed({ manager?.setFeature(Feature.HIRES_CODEC, false) }, 300)
        } else if (MainActivity.phoneSpatial(this)) {
            if (dropHires) m.setFeature(Feature.HIRES_CODEC, false)
        } else m.setFeature(Feature.SPATIAL_SOUND, on) // The manager adds the Hi-Res write.
    }

    /** True for [LIVE_UPDATE_MS] after a connect: the chip shows the levels also while the buds are still in the case (PR #82). */
    private var welcome = false
    private val endWelcome = Runnable { welcome = false; updateNotification() }
    /** True for 1 s after a disconnect: the chip shows "– –" before it goes. */
    private var goodbye = false

    /** True when the last posted notification has the levels chip. */
    private var chipShown = false

    /** The RFCOMM link is open. The sleep keeps the connected state with no link: the chip must not show those old levels. */
    private fun linkUp() = manager?.isConnected() == true

    /** The last levels the notification shows, so an unchanged battery event does not repost it. */
    private var shownLevels: String? = null

    /**
     * The service notification. A tap opens the app (issue 26). Connected with a level: the battery rings,
     * drawn like the widget's. Else the plain text.
     */
    private fun buildNotification(): Notification {
        val open = android.app.PendingIntent.getActivity(this, 0,
            Intent(this, com.spizganed.quickbuds.ui.MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE)
        val full = fullNotification()
        val b = Notification.Builder(this, if (full) CHANNEL_FULL_ID else CHANNEL_ID)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(getString(R.string.settings_background_title))
            .setSmallIcon(R.drawable.ic_stat_buds)
            .setContentIntent(open)
            .setOngoing(lockNotification())
            .setDeleteIntent(android.app.PendingIntent.getBroadcast(this, 1,
                Intent(ACTION_NOTIF_DISMISSED).setPackage(packageName), android.app.PendingIntent.FLAG_IMMUTABLE))
            .setShowWhen(false)
        val st = WidgetStateStore.read(this)
        val levels = intArrayOf(st.leftBattery, st.caseBattery, st.rightBattery)
        val known = levels.any { it >= 0 }
        chipShown = false
        if (android.os.Build.VERSION.SDK_INT >= 36 && liveChip() && (goodbye || (st.connected && linkUp()))) {
            // Live update (Android 16+): a promoted notification needs a standard style, so no rings. The chip shows chipText.
            // "– –" while the levels are not read yet (connect) and for 1 s after a disconnect.
            if (known && !goodbye) {
                val neck = com.spizganed.quickbuds.protocol.ModelCatalog.profile(this).oneButton
                val names = intArrayOf(if (neck) R.string.problem_cat_battery else R.string.status_left, R.string.status_case, R.string.status_right)
                val text = (if (neck) listOf(0) else (0..2).toList()).filter { levels[it] >= 0 }.joinToString("  ") { "${getString(names[it])} ${levels[it]}%" }
                b.setStyle(Notification.BigTextStyle().bigText(text)).setContentText(text)
            }
            b.setOngoing(true)
            val chip = if (known && !goodbye) chipText(st) else "– –"
            if (chip != null) {
                chipShown = !goodbye
                b.setShortCriticalText(chip)
                // Notification.Builder.setRequestPromotedOngoing is missing on Android 16.0; the extra is the same flag.
                b.extras.putBoolean("android.requestPromotedOngoing", true)
            }
        } else if (full && st.connected && linkUp() && levels.any { it >= 0 }) {
            val v = android.widget.RemoteViews(packageName, R.layout.notification_battery)
            val rings = intArrayOf(R.id.n_ring_l, R.id.n_ring_c, R.id.n_ring_r)
            val pcts = intArrayOf(R.id.n_pct_l, R.id.n_pct_c, R.id.n_pct_r)
            // A neckband: one ring with its own glyph and the left level, no wear state (report 223).
            val neck = com.spizganed.quickbuds.protocol.ModelCatalog.profile(this).oneButton
            val names = intArrayOf(if (neck) R.string.problem_cat_battery else R.string.status_left, R.string.status_case, R.string.status_right)
            val statuses = if (neck) intArrayOf(-1, -1, -1) else intArrayOf(st.leftStatus, -1, st.rightStatus)
            v.setViewVisibility(R.id.n_col_c, if (neck) android.view.View.GONE else android.view.View.VISIBLE)
            v.setViewVisibility(R.id.n_col_r, if (neck) android.view.View.GONE else android.view.View.VISIBLE)
            for (slot in if (neck) listOf(0) else (0..2).toList()) {
                val glyph = if (neck) com.spizganed.quickbuds.widget.QuickBudsWidget.SLOT_NECK else slot
                v.setImageViewBitmap(rings[slot], com.spizganed.quickbuds.widget.QuickBudsWidget.notificationRing(this, levels[slot], glyph, statuses[slot]))
                v.setTextViewText(pcts[slot], if (levels[slot] >= 0) "${levels[slot]}%" else "–")
                v.setContentDescription(rings[slot], getString(names[slot]))
            }
            b.setCustomContentView(v).setStyle(Notification.DecoratedCustomViewStyle())
        }
        if (st.connected && linkUp()) actions(st).forEach { b.addAction(it) }
        return b.build()
    }

    /**
     * Settings › Notifications › Notification buttons: up to 3 actions, the widget's buttons ([WidgetSettings.NOTIFICATION_BUTTONS])
     * the buds have. A tap goes to [WidgetActionReceiver] as a widget tap with [WidgetSettings.NOTIFICATION_ID], so the
     * Noise cycle uses the notification's own list. A lit button ends with "· On".
     * Settings › Short button labels (report #226): the cycle shows only the current mode, and a lit button starts with "●".
     */
    private fun actions(st: WidgetStateStore.State): List<Notification.Action> {
        val rows = com.spizganed.quickbuds.ui.Rows.of(this)
        val current = WidgetSettings.modeOf(this, st.shownAnc)
        val on = getString(R.string.tile_on)
        val short = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getBoolean(PREF_SHORT_BUTTONS, false)
        return WidgetSettings.notificationButtons(this).filter { WidgetSettings.available(this, it, rows) }.map { key ->
            val feature = WidgetSettings.FEATURE_BUTTONS[key] ?: -1
            val (action, label, lit) = when (key) {
                "cycle" -> Triple(WidgetActions.ACTION_QUICK,
                    if (short) getString(current.name) else getString(R.string.widget_cycle) + ": " + getString(current.name), false)
                "ll" -> Triple(WidgetActions.ACTION_GAME_TOGGLE, getString(R.string.row_game_title), st.gameMode)
                "trans", "adapt", "off" -> WidgetSettings.MODES.first { it.key == key }.let {
                    Triple(WidgetActions.ACTION_QUICK, getString(it.name), current.key == key) }
                else -> Triple(WidgetActions.ACTION_FEATURE_TOGGLE, getString(WidgetSettings.featureName(this, key)),
                    WidgetSettings.featureOn(this, feature))
            }
            val intent = Intent(this, com.spizganed.quickbuds.widget.WidgetActionReceiver::class.java).apply {
                this.action = action
                data = android.net.Uri.parse("quickbuds-notification://$key")
                putExtra(android.appwidget.AppWidgetManager.EXTRA_APPWIDGET_ID, WidgetSettings.NOTIFICATION_ID)
                putExtra(WidgetActions.EXTRA_ANC_TARGET, key)
                if (feature >= 0) putExtra(WidgetActions.EXTRA_FEATURE, feature)
            }
            val pi = android.app.PendingIntent.getBroadcast(this, 0, intent,
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE)
            Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, R.drawable.ic_stat_buds),
                if (!lit) label else if (short) "● $label" else "$label · $on", pi).build()
        }
    }

    /**
     * The status bar chip text, 7 characters at most: the levels of the buds outside the case, left then right
     * ("82 80", "100 100" at most, one number with one bud out). Null when no bud is out: no chip.
     */
    private fun chipText(st: WidgetStateStore.State): String? {
        // Status 4 = in the case, 0 = in the case and asleep (a closed lid).
        fun shown(level: Int, status: Int) = level.takeIf { it >= 0 && (welcome || status != 4 && status != 0) }
        return listOfNotNull(shown(st.leftBattery, st.leftStatus), shown(st.rightBattery, st.rightStatus))
            .takeIf { it.isNotEmpty() }?.joinToString(" ")
    }

    /** Reposts the notification when the shown levels or the connection changed. */
    private fun updateNotification() {
        val st = WidgetStateStore.read(this)
        // The buttons' state too: a mode or switch change relabels them.
        val buttons = WidgetSettings.notificationButtons(this).let { keys ->
            if (keys.isEmpty()) "" else "$keys ${st.shownAnc} ${st.gameMode} " + WidgetSettings.FEATURE_BUTTONS.values.map { WidgetSettings.featureOn(this, it) }
        }
        val key = "$goodbye $welcome ${linkUp()} ${st.connected} ${st.leftBattery} ${st.caseBattery} ${st.rightBattery} ${st.leftStatus} ${st.rightStatus} $buttons"
        if (key == shownLevels) return
        shownLevels = key
        try {
            getSystemService(NotificationManager::class.java).notify(1, buildNotification())
        } catch (e: Exception) {
            statusLog("[SVC] notification update failed: ${e.javaClass.simpleName}")
        }
    }

    /**
     * The service notification's two channels: the small one (minimum importance, folded, no status bar icon) and the
     * full one (low importance, open, with the battery rings). [PREF_FULL_NOTIFICATION] picks one. The third is
     * the connect popup's live update ([showLiveConnectionUpdate]).
     */
    private fun createChannels() {
        fun channel(id: String, name: String, importance: Int) = NotificationChannel(id, name, importance).apply {
            setShowBadge(false)
            enableLights(false)
            enableVibration(false)
            setSound(null, null)
            description = getString(R.string.settings_background_sub)
        }
        getSystemService(NotificationManager::class.java).createNotificationChannels(listOf(
            channel(CHANNEL_ID, getString(R.string.settings_background_title), NotificationManager.IMPORTANCE_MIN),
            channel(CHANNEL_FULL_ID, getString(R.string.problem_cat_battery), NotificationManager.IMPORTANCE_LOW)) +
            // Only Android 16 has the live update. It pops up, so it has high importance, with no sound.
            if (android.os.Build.VERSION.SDK_INT < 36) emptyList() else listOf(
                channel(CHANNEL_LIVE_ID, getString(R.string.settings_connect_popup_title), NotificationManager.IMPORTANCE_HIGH)
                    .apply { description = getString(R.string.settings_connect_popup_sub) }))
    }

    /** The status bar chip (Android 16+ live update): the setting is on and the system lets the app post promoted notifications. */
    private fun liveChip(): Boolean {
        if (android.os.Build.VERSION.SDK_INT < 36 || !fullNotification()) return false
        if (!getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getBoolean(PREF_LIVE_CHIP, false)) return false
        return liveUpdates(this)
    }

    private fun fullNotification() =
        getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getBoolean(PREF_FULL_NOTIFICATION, true)

    /** A noise mode or low latency change (a widget tap, the buds, the app) relabels the notification's buttons. */
    private val stateListener: (WidgetStateStore.State) -> Unit = { handler.post { updateNotification() } }

    /** Settings › Full notification: repost on the other channel at once. An option of [needsLink] changes the sleep at once. */
    private val prefListener = android.content.SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
        if (key == PREF_FULL_NOTIFICATION || key == PREF_LIVE_CHIP || key == PREF_LOCK_NOTIFICATION) { shownLevels = null; updateNotification() }
        // The notification's buttons changed (Settings › Notifications › Notification buttons).
        else if (key == "notificationButtons" || key == PREF_SHORT_BUTTONS) updateNotification()
        else if (key == PREF_SMART_PAUSE || key == LowBatteryAlert.PREF_ENABLED) {
            if (shouldSleep()) scheduleLockSleep() else if (asleep) wake("option on")
        }
    }

    /** Settings › Lock the notification: the user cannot swipe the service notification away (issue 36). */
    private fun lockNotification() =
        getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getBoolean(PREF_LOCK_NOTIFICATION, false)

    private fun startForegroundService(): Boolean {
        createChannels()
        val notification = buildNotification()
        // Android 12+ refuses this when the app is in the background (report: realme RMX3890, Android 15). Stop instead of crashing.
        return try {
            startForeground(1, notification)
            true
        } catch (e: IllegalStateException) {
            statusLog("[SVC] startForeground refused: ${e.javaClass.simpleName}")
            stopSelf()
            false
        } catch (e: SecurityException) {
            // A phone without the permission stops here.
            statusLog("[SVC] startForeground refused: ${e.javaClass.simpleName}")
            stopSelf()
            false
        }
    }

    override fun onBind(intent: Intent?): IBinder {
        statusLog("[SVC] onBind")
        bindCount++
        // Every screen can be the first one of a new service: with the background service off, the app stops the
        // service when it leaves the screen, and the person comes back to the same screen (report 388).
        forceConnect(withAudio = true)
        return binder
    }

    override fun onUnbind(intent: Intent?): Boolean {
        bindCount = (bindCount - 1).coerceAtLeast(0)
        if (bindCount == 0) scheduleIdleCheck(IDLE_MS)
        // True: a screen that binds again while the service runs gets onRebind. With false, Android hands out the
        // cached binder with no call, and bindCount stays 0 while a screen is open.
        return true
    }

    override fun onRebind(intent: Intent?) {
        statusLog("[SVC] onRebind")
        bindCount++
    }

    override fun onDestroy() {
        statusLog("[SVC] onDestroy")
        handler.removeCallbacksAndMessages(null)
        dismissConnectPopup()
        dismissLiveConnectionUpdate()
        gameEq.stop()
        // Close the RFCOMM link with the service: with the background service switched off,
        // leaving the app stops the service, and a live socket must not outlive it.
        try { manager?.close() } catch (e: Exception) { PacketLogger.error("service stop disconnect", e) }
        try { manager?.removeListener(this) } catch (_: Exception) {}
        try { unregisterReceiver(widgetCommandReceiver) } catch (_: Exception) {}
        try { unregisterReceiver(screenReceiver) } catch (_: Exception) {}
        try { unregisterReceiver(bluetoothStateReceiver) } catch (_: Exception) {}
        getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).unregisterOnSharedPreferenceChangeListener(prefListener)
        WidgetStateStore.removeListener(stateListener)
        // The listener is gone, so the disconnect above never reports here: the widgets would keep the old levels as live.
        if (WidgetStateStore.read(this).connected) WidgetStateStore.update(this) { it.connected = false }
        super.onDestroy()
    }

    private var connectPopup: ConnectPopup? = null
    private var connectPopupShown = false
    /** Every wear value is 0: the buds are in the closed case (OPPO-PROTOCOL.md section 13). They can link like that. */
    private var lidClosed = false
    private var liveUpdateShown = false
    private var liveUpdateKey: String? = null
    private val dismissLiveUpdate = Runnable {
        getSystemService(NotificationManager::class.java).cancel(LIVE_UPDATE_NOTIFICATION_ID)
        liveUpdateShown = false
        liveUpdateKey = null
    }

    private fun maybeShowConnectPopup() {
        if (connectPopupShown || lidClosed) return
        if (locked()) return
        if (!linkUp()) return
        connectPopupShown = true
        val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
        if (!prefs.getBoolean(SettingsActivity.KEY_CONNECT_POPUP, false)) return
        // On any page: a tap on the popup opens the main screen, which ended a running earbuds test.
        if (QuickBudsApp.foreground) return
        val st = WidgetStateStore.read(this)
        if (listOf(st.leftBattery, st.caseBattery, st.rightBattery).none { it in 0..100 }) {
            connectPopupShown = false
            return
        }
        val name = ModelCatalog.current(this)?.name
            ?: Soundcore.name(this)
            ?: prefs.getString(ModelCatalog.KEY_DEVICE_NAME, null)
            ?: getString(R.string.app_name)
        if (!Settings.canDrawOverlays(this)) {
            // The status bar chip already shows the levels as a live update.
            if (android.os.Build.VERSION.SDK_INT >= 36 && liveUpdates(this) && !liveChip()) showLiveConnectionUpdate(name, st)
            return
        }
        val popup = connectPopup ?: ConnectPopup(this).also { connectPopup = it }
        popup.show(
            name,
            st.leftBattery.takeIf { it >= 0 },
            st.caseBattery.takeIf { it >= 0 },
            st.rightBattery.takeIf { it >= 0 }
        )
    }

    private fun dismissConnectPopup() {
        connectPopup?.dismiss()
        connectPopup = null
    }

    private fun dismissLiveConnectionUpdate() {
        handler.removeCallbacks(dismissLiveUpdate)
        getSystemService(NotificationManager::class.java).cancel(LIVE_UPDATE_NOTIFICATION_ID)
        liveUpdateShown = false
        liveUpdateKey = null
    }

    /** Android 16+: the connect popup as a live update, for a phone where QuickBuds may not draw over other apps. */
    @androidx.annotation.RequiresApi(36)
    private fun showLiveConnectionUpdate(name: String, st: WidgetStateStore.State) {
        val key = "${st.leftBattery}/${st.caseBattery}/${st.rightBattery}"
        if (liveUpdateShown && liveUpdateKey == key) return
        liveUpdateKey = key

        val levels = intArrayOf(st.leftBattery, st.caseBattery, st.rightBattery)
        val known = levels.filter { it >= 0 }
        val neck = ModelCatalog.profile(this).oneButton
        val names = intArrayOf(
            if (neck) R.string.problem_cat_battery else R.string.status_left,
            R.string.status_case,
            R.string.status_right
        )
        val text = (if (neck) listOf(0) else listOf(0, 1, 2))
            .filter { levels[it] >= 0 }
            .joinToString("  ") { "${getString(names[it])} ${levels[it]}%" }
            .ifEmpty { getString(R.string.status_in_ear) }

        val open = android.app.PendingIntent.getActivity(
            this,
            0,
            Intent(this, com.spizganed.quickbuds.ui.MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE
        )
        val chip = chipText(st) ?: known.firstOrNull()?.toString() ?: "– –"
        val notification = Notification.Builder(this, CHANNEL_LIVE_ID)
            .setContentTitle(name)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setSmallIcon(R.drawable.ic_stat_buds)
            .setContentIntent(open)
            .setCategory(Notification.CATEGORY_STATUS)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setTimeoutAfter(LIVE_UPDATE_MS)
            .setShortCriticalText(chip)
            .apply {
                extras.putBoolean("android.requestPromotedOngoing", true)
            }
            .build()

        try {
            getSystemService(NotificationManager::class.java).notify(LIVE_UPDATE_NOTIFICATION_ID, notification)
        } catch (e: Exception) {
            statusLog("[SVC] live connection update failed: ${e.javaClass.simpleName}")
            return
        }

        if (!liveUpdateShown) {
            liveUpdateShown = true
            handler.postDelayed(dismissLiveUpdate, LIVE_UPDATE_MS)
        }
    }

    /** A Test my earbuds run cut off earlier left settings changed: this link sets them back. */
    override fun onReady() {
        manager?.let { com.spizganed.quickbuds.ui.ModelTestRestore.start(this, it) }
        if (pendingWidgetCommands.isEmpty()) return
        val commands = pendingWidgetCommands.values.toList()
        pendingWidgetCommands.clear()
        handler.removeCallbacks(clearPendingWidgetCommand)
        commands.forEach(::executeWidgetCommand)
        if (shouldSleep()) scheduleLockSleep()
    }

    override fun onConnected(connected: Boolean) {
        if (connected) sleepDisconnect = false else lidClosed = false
        // A restore in progress ends; the next ready link starts it again.
        if (!connected) com.spizganed.quickbuds.ui.ModelTestRestore.linkLost(this)
        // Our own sleep, not a lost link: the widget keeps showing the connected state and the last levels until the unlock reconnects.
        val fromSleep = !connected && (asleep || sleepDisconnect)
        if (!connected) sleepDisconnect = false
        if (fromSleep) { svcLog("[SVC] Sleep: widget state kept"); dismissConnectPopup(); dismissLiveConnectionUpdate(); updateNotification(); return }
        val st = WidgetStateStore.read(this)
        val before = st.copy()
        st.connected = connected
        if (connected) AncWidgetProvider.setConnecting(this, false)
        if (connected) {
            statusLog("[SVC] Connected")
            st.caseLidClosed = false
            st.leftDocked = false
            st.rightDocked = false
            // The wear state of the last link is old. The wear query or the next wear event sets it again (reports 211, 212).
            st.leftStatus = -1; st.leftInBox = false
            st.rightStatus = -1; st.rightInBox = false
        } else {
            connectPopupShown = false
            dismissLiveConnectionUpdate()
            dismissConnectPopup()
            statusLog("[SVC] Disconnected")
            st.ancPending = null
            st.leftBattery = -1
            st.caseBattery = -1
            st.rightBattery = -1
            // Socket died with a bud in the case (4 = docked, 0 = docked & asleep)
            // => lid closed. Freeze the docked set so those icons stay hidden.
            if (st.leftStatus == 4 || st.rightStatus == 4 ||
                st.leftStatus == 0 || st.rightStatus == 0) {
                st.caseLidClosed = true
                st.leftDocked = (st.leftStatus == 4 || st.leftStatus == 0)
                st.rightDocked = (st.rightStatus == 4 || st.rightStatus == 0)
            }
        }
        WidgetStateStore.write(this, st)
        goodbye = false
        if (connected != before.connected) {
            handler.removeCallbacks(endWelcome)
            welcome = connected
            if (connected) handler.postDelayed(endWelcome, LIVE_UPDATE_MS)
        }
        if (!connected && before.connected && chipShown && liveChip()) {
            goodbye = true
            handler.postDelayed({ goodbye = false; updateNotification() }, 1000)
        }
        if (before.connected != connected) AncWidgetProvider.animate(this, connected, before.takeIf { it.connected })
        else AncWidgetProvider.refreshAll(this)
        gameEq.update()
        updateNotification()
        if (connected) {
            handler.removeCallbacks(idleCheck)
            maybeShowConnectPopup()
        } else {
            scheduleIdleCheck(IDLE_MS)
        }
    }

    override fun onBattery(
        left: Int?, case: Int?, right: Int?,
        chargingLeft: Boolean, chargingCase: Boolean, chargingRight: Boolean
    ) {
        svcLog("[SVC] Battery: L=$left C=$case R=$right " +
                "(chg: $chargingLeft/$chargingCase/$chargingRight)")
        val clear = clearMissingBattery(this)
        WidgetStateStore.update(this) { st ->
            // No level for a bud in a closed case (status 0) while the other reports: its old level is stale.
            if (left != null || clear || (right != null && st.leftStatus == 0)) st.leftBattery = left ?: -1
            if (case != null || clear) st.caseBattery = case ?: -1
            if (right != null || clear || (left != null && st.rightStatus == 0)) st.rightBattery = right ?: -1
            st.chargingLeft = chargingLeft
            st.chargingCase = chargingCase
            st.chargingRight = chargingRight
        }
        if (!connectPopupShown) {
            maybeShowConnectPopup()
        } else if (connectPopup?.isShowing == true) {
            val st = WidgetStateStore.read(this)
            connectPopup?.updateBattery(
                st.leftBattery.takeIf { it >= 0 },
                st.caseBattery.takeIf { it >= 0 },
                st.rightBattery.takeIf { it >= 0 }
            )
        } else if (android.os.Build.VERSION.SDK_INT >= 36 && liveUpdateShown) {
            val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
            val name = ModelCatalog.current(this)?.name
                ?: Soundcore.name(this)
                ?: prefs.getString(ModelCatalog.KEY_DEVICE_NAME, null)
                ?: getString(R.string.app_name)
            showLiveConnectionUpdate(name, WidgetStateStore.read(this))
        }
        updateNotification()
        checkLowBattery(left, right, chargingLeft, chargingRight)
    }

    private val lowBattery = LowBatteryWarner()

    /** Settings › Notifications › Low battery warning. Every brand reports its levels through [onBattery], so this one place covers them all. */
    private fun checkLowBattery(left: Int?, right: Int?, chargingLeft: Boolean, chargingRight: Boolean) {
        if (!LowBatteryAlert.enabled(this)) { lowBattery.reset(); return }
        lowBattery.update(left, right, chargingLeft, chargingRight, LowBatteryAlert.budsAt(this))?.let {
            svcLog("[SVC] Low battery warning: $it %")
            LowBatteryAlert.warn(this, it)
        }
    }

    override fun onWearState(leftRaw: Int, rightRaw: Int, caseSt: Int) {
        val firstWorn = (isWorn(leftRaw) || isWorn(rightRaw)) && !ModelCatalog.wearSensorSeen(this)
        if (firstWorn) ModelCatalog.markWearSensorSeen(this)
        // No "in ear" seen yet: "out" may only mean the model has no sensor, so it counts as in the ear (the fit test and the like need that).
        val blind = !ModelCatalog.wearSensorSeen(this)
        val left = if (blind && (leftRaw == 1 || leftRaw == 5)) 3 else leftRaw
        val right = if (blind && (rightRaw == 1 || rightRaw == 5)) 3 else rightRaw
        val st = WidgetStateStore.read(this)
        val wasWorn = isWorn(st.leftStatus) || isWorn(st.rightStatus)
        var changed = false
        if (left >= 0 && st.leftStatus != left) {
            st.leftStatus = left
            st.leftInBox = (left == 4)
            changed = true
        }
        if (right >= 0 && st.rightStatus != right) {
            st.rightStatus = right
            st.rightInBox = (right == 4)
            changed = true
        }
        if (changed || firstWorn) {
            statusLog("[SVC] Wear state: L=$left R=$right case=$caseSt")
            WidgetStateStore.update(this) { it.leftStatus = st.leftStatus; it.leftInBox = st.leftInBox; it.rightStatus = st.rightStatus; it.rightInBox = st.rightInBox }
            updateNotification()
        }
        if (wasWorn && !isWorn(st.leftStatus) && !isWorn(st.rightStatus)) smartPause()
        // The popup comes each time the lid opens.
        lidClosed = leftRaw == 0 && rightRaw == 0 && caseSt == 0
        if (lidClosed) connectPopupShown = false else maybeShowConnectPopup()
    }

    private fun isWorn(st: Int) = com.spizganed.quickbuds.ui.ModelTestAuto.inEar(st)

    /**
     * Smart auto-pause (our own, not the firmware's): pause when the LAST bud leaves an ear.
     * One bud out keeps playing, and nothing ever auto-plays. Off unless enabled on the wear screen.
     */
    private fun smartPause() {
        if (!getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE).getBoolean(PREF_SMART_PAUSE, false)) return
        val audio = getSystemService(AUDIO_SERVICE) as AudioManager
        if (!audio.isMusicActive) return
        statusLog("[SVC] Smart pause: both buds out")
        audio.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_MEDIA_PAUSE))
        audio.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_MEDIA_PAUSE))
    }

    /**
     * Game mode changed ON THE BUDS (0x0204 subType 0x05).
     *
     * This fires for our own game-mode write AND for the user's buds gesture, so it is
     * the authoritative state. Persisting it here is all that is needed to refresh
     * BOTH UIs: the widget renders from this store, and MainActivity re-renders via
     * its WidgetStateStore listener — no view code has to know about this event.
     */
    override fun onGameModeState(on: Boolean) {
        if (WidgetStateStore.read(this).gameMode == on) return
        statusLog("[SVC] Game mode (from buds): ${if (on) "ON" else "OFF"}")
        WidgetStateStore.update(this) { it.gameMode = on }
    }

    /**
     * ANC mode changed ON THE BUDS (0x0204 subType 0x03).
     *
     * Same contract as onGameModeState above: persist, then let the store listener
     * repaint both surfaces. Nothing here touches views directly.
     *
     * The equality check is what makes OUR OWN command's echo a no-op, so a gesture
     * and a tap cannot fight each other over the last write.
     */
    /** The widget buttons' feature values last drawn; a `0x810D` reply repaints only when one changed. */
    private var widgetFeatures: List<Int?>? = null

    override fun onFeatureStates(states: Map<Int, Int>) {
        gameEq.update()
        // Find my phone or the lost earbud alert went off during the lock ([needsLink]).
        if (shouldSleep()) scheduleLockSleep()
        // The Quick Settings tiles show more switches than the widget, so they repaint on every answer.
        com.spizganed.quickbuds.widget.LiveTileService.refresh(this)
        val now = WidgetSettings.FEATURE_BUTTONS.values.map { states[it] }
        if (now == widgetFeatures) return
        widgetFeatures = now
        AncWidgetProvider.refreshAll(this)
        updateNotification()
    }

    override fun onAncModeState(mode: String) {
        val prefs = getSharedPreferences(ThemeRes.PREFS_NAME, MODE_PRIVATE)
        val anc = AncModes.of(this)
        val normalized = if (mode == "ANC" && !anc.supports("ANC") && anc.supports("ANC-Medium")) "ANC-Medium" else mode
        var overriding = false
        if (prefs.getBoolean(PREF_ANC_CONNECT_PENDING, false)) {
            setAncConnectPending(this, false)
            val setting = prefs.getString(com.spizganed.quickbuds.ui.SettingsActivity.KEY_ANC_ON_CONNECT, "") ?: ""
            val target = when (setting) {
                "" -> null
                "last" -> prefs.getString(com.spizganed.quickbuds.ui.SettingsActivity.KEY_LAST_ANC_MODE, null)
                else -> setting
            }
            if (target != null && target != normalized && anc.supports(target)) {
                overriding = true
                statusLog("[SVC] ANC on connect: $normalized -> $target")
                manager?.sendAnc(target)
            }
        }
        if (!overriding) {
            prefs.edit().putString(com.spizganed.quickbuds.ui.SettingsActivity.KEY_LAST_ANC_MODE, normalized).apply()
        }
        if (WidgetStateStore.read(this).ancMode == normalized) return
        statusLog("[SVC] ANC mode (from buds): $normalized")
        WidgetStateStore.update(this) { it.ancMode = normalized }
    }

    /** The pick the buds have not settled. Display only: the last-mode save and "on connect" read [onAncModeState]. */
    override fun onAncPending(mode: String?) {
        val anc = AncModes.of(this)
        val normalized = mode?.let { if (it == "ANC" && !anc.supports("ANC") && anc.supports("ANC-Medium")) "ANC-Medium" else it }
        if (WidgetStateStore.read(this).ancPending == normalized) return
        WidgetStateStore.update(this) { it.ancPending = normalized }
    }

    companion object {
        /** True from the buds' Bluetooth connect (ACL) until the first noise mode report: "ANC mode on connect" is due. */
        private const val PREF_ANC_CONNECT_PENDING = "ancConnectPending"

        fun setAncConnectPending(context: Context, on: Boolean) {
            context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).edit().putBoolean(PREF_ANC_CONNECT_PENDING, on).apply()
        }

        /** The service notification's channel. */
        private const val CHANNEL_ID = "QuickBuds_Service"
        /** The full notification's channel: open in the shade, with the battery rings. */
        private const val CHANNEL_FULL_ID = "QuickBuds_Battery"
        /** Temporary promoted live update shown for a few seconds after a connection. */
        private const val CHANNEL_LIVE_ID = "QuickBuds_BatteryConnectionHeadsUp"
        private const val LIVE_UPDATE_NOTIFICATION_ID = 2
        private const val LIVE_UPDATE_MS = 7_000L
        /** Android 16+ live updates: the system lets the app post promoted notifications. */
        fun liveUpdates(c: Context) = android.os.Build.VERSION.SDK_INT >= 36 &&
            c.getSystemService(NotificationManager::class.java).canPostPromotedNotifications()
        /** Settings › Full notification. On by default. */
        const val PREF_FULL_NOTIFICATION = "fullNotification"
        const val PREF_LIVE_CHIP = "liveChip"
        const val PREF_LOCK_NOTIFICATION = "lockNotification"
        /** Settings › Short button labels. Off by default. */
        const val PREF_SHORT_BUTTONS = "shortButtons"
        const val ACTION_FORCE_CONNECT = "com.spizganed.quickbuds.FORCE_CONNECT"
        /** On FORCE_CONNECT: true when the user asked (pill), so phone audio is brought up too. */
        const val EXTRA_WITH_AUDIO = "with_audio"
        /**
         * On FORCE_CONNECT: true when the user asked (Connect button, widget tap, Dev tools). Only
         * that connect shows the try toasts; an automatic connect is silent.
         */
        const val EXTRA_USER_CONNECT = "user_connect"
        /** On FORCE_CONNECT from [KeepAliveReceiver]: Android reported the buds' ACL or audio link. */
        const val EXTRA_FROM_LINK = "from_link"
        /** On FORCE_CONNECT from Dev tools: drop a link that is up first, so the log gets a whole new connect. */
        const val EXTRA_RESTART = "restart"
        const val ACTION_FORCE_DISCONNECT = "com.spizganed.quickbuds.FORCE_DISCONNECT"
        const val ACTION_WIDGET_COMMAND = "com.spizganed.quickbuds.WIDGET_COMMAND"
        const val ACTION_NOTIF_DISMISSED = "com.spizganed.quickbuds.NOTIF_DISMISSED"
        const val EXTRA_WIDGET_ACTION = "widget_action"
        const val EXTRA_WIDGET_ANC_MODE = "widget_anc_mode"
        const val EXTRA_WIDGET_GAME_MODE = "widget_game_mode"
        const val EXTRA_WIDGET_AUTOMATION = "widget_automation"
        /** FEATURE: the `0x0403` switch id and the value to write. */
        const val EXTRA_WIDGET_FEATURE = "widget_feature"
        const val EXTRA_WIDGET_FEATURE_ON = "widget_feature_on"
        /** The preset id of an "EQ" action. */
        const val EXTRA_WIDGET_EQ = "widget_eq"

        /** Earbud controls: change one gesture binding. See GestureActivity.writeToBuds(). */
        const val ACTION_SET_GESTURE = "com.spizganed.quickbuds.SET_GESTURE"
        const val EXTRA_GESTURE_DEVICE = "gesture_device"
        const val EXTRA_GESTURE_ACTION = "gesture_action"
        const val EXTRA_GESTURE_FUNCTION = "gesture_function"

        /** The hold's ANC-cycle membership. See BudsConnectionManager.sendHoldAncModes(). */
        const val ACTION_SET_HOLD_MODES = "com.spizganed.quickbuds.SET_HOLD_MODES"
        const val EXTRA_HOLD_MASK = "hold_mask"
        const val EXTRA_HOLD_TYPE = "hold_type"

        /** On-call gestures (`btn 0x06`). See BudsConnectionManager.sendOnCall(). */
        const val ACTION_SET_ON_CALL = "com.spizganed.quickbuds.SET_ON_CALL"
        const val ACTION_FIND_BUDS = "com.spizganed.quickbuds.FIND_BUDS"
        /** The model list changed the model ([BudsConnectionManager.modelPicked]). */
        const val ACTION_MODEL_PICKED = "com.spizganed.quickbuds.MODEL_PICKED"
        const val ACTION_GAME_EQ_UPDATE = "com.spizganed.quickbuds.GAME_EQ_UPDATE"
        const val PREF_SMART_PAUSE = "smart_auto_pause"

        /** Delay for a FORCE_CONNECT, in ms (the ACL fallback in KeepAliveReceiver). */
        const val EXTRA_DELAY_MS = "delay_ms"

        /**
         * Settings › Background service (default on). Off: the service runs only while the app is
         * open, nothing starts it from Bluetooth events, and the widget only works with the app open.
         */
        const val PREF_BACKGROUND = "backgroundService"

        /** The link gets this long to come up before an idle service stops. */
        private const val IDLE_MS = 60_000L
        /** Bluetooth off: nothing can connect, so the service stops soon. */
        private const val BT_OFF_MS = 3_000L
        /** A tile/widget tap while disconnected expires if the link does not come up in time. */
        private const val PENDING_CMD_MS = 12_000L
        /** How long the link stays up after a lock-screen tile/widget tap before sleeping again. */
        private const val LOCK_WAKE_MS = 15_000L

        fun backgroundAllowed(c: Context) =
            c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).getBoolean(PREF_BACKGROUND, true)

        /**
         * Settings › Hide old battery levels (default off). On: each battery report replaces all three
         * levels, so a part it leaves out (the case after the lid closes) shows blank instead of its last level.
         */
        const val PREF_CLEAR_BATTERY = "clearMissingBattery"

        fun clearMissingBattery(c: Context) =
            c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).getBoolean(PREF_CLEAR_BATTERY, false)
        const val EXTRA_FIND_ON = "find_on"
        const val EXTRA_ON_CALL_ROW = "on_call_row"   // OnCallGesture.serviceRow
        const val EXTRA_ON_CALL_ENABLED = "on_call_enabled"
    }
}
