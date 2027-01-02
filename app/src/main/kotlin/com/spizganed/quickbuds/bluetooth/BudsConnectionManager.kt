package com.spizganed.quickbuds.bluetooth

import android.annotation.SuppressLint
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothProfile
import android.bluetooth.BluetoothSocket
import android.bluetooth.BluetoothSocketException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import android.os.SystemClock
import android.util.Log
import android.widget.Toast
import androidx.core.content.IntentCompat
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.protocol.Brand
import com.spizganed.quickbuds.protocol.Soundcore
import com.spizganed.quickbuds.protocol.AncModes
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.ModelCatalog
import com.spizganed.quickbuds.protocol.ModelProfile
import com.spizganed.quickbuds.protocol.EqCodec
import com.spizganed.quickbuds.protocol.EqSnapshot
import com.spizganed.quickbuds.protocol.EqState
import com.spizganed.quickbuds.protocol.KeyFunctionParser
import com.spizganed.quickbuds.protocol.FastPairStream
import com.spizganed.quickbuds.protocol.OpoProtocol
import com.spizganed.quickbuds.protocol.Feature
import com.spizganed.quickbuds.protocol.RowRules
import com.spizganed.quickbuds.ui.GestureConfigStore
import com.spizganed.quickbuds.ui.GestureModel
import com.spizganed.quickbuds.ui.OnCallConfigStore
import com.spizganed.quickbuds.ui.ThemeRes
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.*
import java.util.concurrent.CopyOnWriteArrayList

@SuppressLint("MissingPermission")
class BudsConnectionManager(private val context: Context) {

    companion object {
        /** The buds restart after these writes. */
        private val RESTARTS = setOf(Feature.POWER_SAVING, Feature.HIRES_CODEC)
        /** A blocked socket.connect() gets its socket closed after this long, so the try can fail. */
        private const val CONNECT_TIMEOUT_MS = 12_000L
        /** Longer than the touch lock's writes with their read-backs. */
        private const val LOCK_CONFIRM_MS = 6_000L
        /** The shortest gap between two case scans, and between two that a change at the case starts. */
        private const val FP_CASE_READ_GAP_MS = 5 * 60_000L
        private const val CASE_EVENT_GAP_MS = 15_000L
        /** A fresh UUID query gets this long for its answer, then its receiver goes away. */
        private const val UUID_REFRESH_TIMEOUT_MS = 10_000L
    }

    /**
     * The A2DP and HEADSET proxies, kept for the life of the manager, so [audioLinkState] answers at once.
     * Declared before `init`: the proxy callbacks run on a Binder thread and can come before the constructor ends.
     */
    private val audioProxies = java.util.concurrent.ConcurrentHashMap<Int, BluetoothProfile>()

    init {
        openAudioProxies()
        PacketLogger.init(context)
    }

    interface Listener {
        fun onConnected(connected: Boolean)
        fun onBattery(left: Int?, case: Int?, right: Int?, chargingLeft: Boolean, chargingCase: Boolean, chargingRight: Boolean)

        /**
         * Full wear state (raw status codes from 0x0109 / 0x0204):
         * 4 = in case, 1/5 = out idle, 3/7 = wearing, 0 = in case with the lid closed, -1 = side not reported.
         * caseSt is the raw code reported by the case component (comp 3), -1 if absent.
         */
        fun onWearState(left: Int, right: Int, caseSt: Int) {}

        /**
         * Game mode changed on the BUDS themselves (0x0204 subType 0x05).
         *
         * This fires both when we set game mode and when the user toggles it with a
         * buds gesture — the buds push the new state either way, so it is the
         * authoritative source. Implementers should persist it to WidgetStateStore
         * so the widget and app buttons reflect reality rather than our last command.
         *
         * NOTE: ANC has its own event, subType 0x03 — see onAncModeState.
         */
        fun onGameModeState(on: Boolean) {}

        /** Smart noise cancelling picked a level ([BudsConnectionManager.smartLevel]). */
        fun onSmartLevel() {}

        /**
         * Fit test result (`0x0204` subType `0x04`), per bud: 1 good, 0 average, 6 poor, anything
         * else an error (`[VENDOR]`); -1 = that bud not reported.
         */
        fun onFitResult(left: Int, right: Int) {}

        /** Personalized ANC: `0x811A`, whether the buds hold a result from an earlier test. */
        fun onPersonalNoiseStored(stored: Boolean) {}
        /** Personalized ANC: the test's result (`0x0204` subType `0x0B`), 0 done, 1-5 why it failed. */
        fun onPersonalNoiseResult(result: Int) {}
        /** Personalized ANC: the `0x8412` ack status (0 = accepted). */
        fun onPersonalNoiseAck(status: Int) {}
        /** Tap sensitivity from `0x8133`: the level (1..5) and the buds' default. */
        fun onTapLevel(level: Int, default: Int) {}

        /** Golden Sound test status (`0x0204` subType `0x08`): kind 2 hearing test / 4 ear scan. */
        fun onGoldenStatus(kind: Int, status: Int) {}
        /** A Golden Sound start or tone (`0x040D` / `0x040E`) acked with a non-zero status. */
        fun onGoldenRefused(status: Int) {}
        /** Ear scan result (`0x0204` subType `0x0E`). */
        fun onEarScan(uid: Int, data: ByteArray) {}
        /** `0x8116`: the enhance type of a hearing result (0 low, 1 middle, 2 high). */
        fun onGoldenFilter(uid: Int, enhanceType: Int) {}
        /**
         * `0x8116` / `0x811F`: a record's filters per ear, biquads of 6 floats (a0 a1 a2 b0 b1 b2),
         * [scan] = the ear-scan ones. Drawn by [com.spizganed.quickbuds.ui.HearingRadarView].
         */
        fun onGoldenCurves(uid: Int, scan: Boolean, fs: Int, left: FloatArray, right: FloatArray) {}
        /** `0x8115`: the record on the buds. */
        fun onGoldenActive(uid: Int, name: String, values: IntArray) {}
        /** `0x811E`: the ear-scan data on the buds. */
        fun onGoldenActiveScan(uid: Int, data: ByteArray) {}

        /**
         * ANC mode changed on the BUDS themselves (0x0204 subType 0x03).
         *
         * Mirrors onGameModeState: raised for a buds gesture AND for our own command
         * (the buds push real state either way), so implementers should persist it to
         * WidgetStateStore and let the store listener repaint both surfaces. An
         * implementation that ignores an equal value is what keeps an echo a no-op.
         *
         * `mode` is a store ANC name ("Off", "Transparency", "Adaptive",
         * "ANC-Light", "ANC-Medium", "ANC-Deep"). "Adaptive" is included because the
         * buds CAN report it (0x0800) and the app now has a circle for it — before the
         * circle existed it was folded into "ANC-Light". An unnameable raw value is
         * never reported, so an
         * implementer can never be handed a mode the buds did not actually report.
         */
        fun onAncModeState(mode: String) {}

        /**
         * The mode the user picked and the buds have not settled yet, or null once settled, refused or dropped. It is for
         * display only: never save it as the last mode. The settle comes after [onAncModeState] in the same state.
         */
        fun onAncPending(mode: String?) {}

        /** A `0x810D` status reply arrived — feature id -> value, see [featureStates]. */
        fun onFeatureStates(states: Map<Int, Int>) {}

        /** A setting the user touched is being applied on the buds: its row shows "Applying…" while `on`. */
        fun onSettingBusy(key: Int, on: Boolean) {}

        /** The core's failure notice for setting [key]: [kind] `refused_missing`, `refused_now`, `not_changed` or `no_answer`. */
        fun onNotice(key: Int, kind: String) {}

        /** The buds refused a noise mode write with no bud in an ear; the app shows its own message for it. */
        fun onAncRefused() {}

        /** The buds answered a write with a non-zero status (the model test reads it). */
        fun onWriteNak() {}

        /** The init sequence of this link is done: the buds took the first reads. */
        fun onReady() {}

        /** Any EQ reading changed — see [eqCurrent], [eqCustom], [bassWaveLevel]. */
        fun onEqState() {}

        /** The buds reported their alert-sound volume (1..10), see [alertVolume]. */
        fun onAlertVolume(level: Int) {}
        fun onVolumeEnhancer(on: Boolean) {}

        /** The paired-device list changed, see [devices]. */
        fun onDevices(list: List<PairedDevice>) {}
        /** The preferred device from `0x8132`: null = automatic. */
        fun onPreferred(mac: String?) {}

        /** The buds reported which commands they accept (`0x8100`), see [Capabilities]. */
        fun onCapabilities() {}
        /** The firmware version, as HeyMelody shows it (`0x8105`). */
        fun onFirmware(version: String) {}

        /** Soundcore buds: every setting, as the core's Soundcore driver gives it ([Soundcore]). */
        fun onSoundcore(state: org.json.JSONObject) {}
    }

    private val listeners = CopyOnWriteArrayList<Listener>()

    var listener: Listener?
        get() = listeners.firstOrNull()
        set(value) {
            listeners.clear()
            value?.let { listeners.add(it) }
        }

    fun addListener(l: Listener) { if (!listeners.contains(l)) listeners.add(l) }
    fun removeListener(l: Listener) { listeners.remove(l) }

    private val handler = Handler(Looper.getMainLooper())

    private var bluetoothSocket: BluetoothSocket? = null
    private var connectedThread: ConnectedThread? = null
    private var isReady = false
    @Volatile private var isConnecting = false
    private var reconnectAttempts = 0
    /** The receiver of the pending fresh-UUID query, and its timeout. Both live on [handler]. */
    private var uuidReceiver: BroadcastReceiver? = null
    private var uuidTimeout: Runnable? = null

    // Reconnect-after-loss state — see reconnectAfterLoss().
    private var lastDevice: BluetoothDevice? = null
    private var lossRetries = 0
    private var connectedAt = 0L
    /** The service of the open link, null on the raw channel. */
    private var linkUuid: String? = null
    /** Services that opened a link which never answered ([RustDriver.Shell.silent]). The retry skips them. */
    private val silentUuids = mutableSetOf<String>()
    /** The first byte of the buds came: the UI shows the link as connected from then on. */
    @Volatile private var announced = false
    private var pendingReconnect: Runnable? = null

    /** The 5 s auto-retry of a failed connect, so a deliberate disconnect cancels it. */
    private var pendingRetry: Runnable? = null

    /** Bumped on every connect and on every disconnect: a late connect thread must not install a socket. */
    @Volatile private var connectGeneration = 0
    /**
     * Makes a connect thread's generation check and what it does on the link (install, teardown, latch clear)
     * one step against [disconnect] and a new [connect]. Never held across a blocking socket connect().
     */
    private val linkLock = Any()
    /** Set by the all-zero wear push the buds send just before a lid close drops the link (OPPO-PROTOCOL.md §13). */
    @Volatile private var caseClosing = false
    /**
     * Set by a write that restarts the buds (power saving, OPPO-PROTOCOL.md §16). They come back with
     * our link only, not the phone's audio, so the next successful connect asks for it: the
     * restart was the user's own action, unlike a system auto-connect (see [connect]).
     */
    @Volatile private var audioAfterRestart = false

    fun isConnected(): Boolean = isReady && linkUp()

    /** No link, no connect in progress and no retry queued: the service can stop (see BudsService.park). */
    fun isIdle(): Boolean = !isConnected() && !isConnecting && pendingRetry == null && pendingReconnect == null

    /** The open link. A null adapter never reaches this. */
    private fun linkUp(): Boolean = bluetoothSocket?.isConnected == true

    /**
     * Drops or restores the phone's own audio link, the way HeyMelody's Connect/Disconnect does:
     * the hidden `connect()`/`disconnect()` on the A2DP and Headset proxies, by reflection. Headset `connect()`
     * is refused for ordinary apps, so connecting asks A2DP only and the system brings HFP up by
     * itself (~10 s). Connecting an already-connected profile is a no-op.
     */
    fun setPhoneAudio(device: BluetoothDevice, on: Boolean) {
        val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter ?: return
        val method = if (on) "connect" else "disconnect"
        val profiles = if (on) listOf(BluetoothProfile.A2DP)
            else listOf(BluetoothProfile.HEADSET, BluetoothProfile.A2DP)
        for (p in profiles) {
            adapter.getProfileProxy(context, object : BluetoothProfile.ServiceListener {
                override fun onServiceConnected(profile: Int, proxy: BluetoothProfile) {
                    try {
                        val ok = proxy.javaClass.getMethod(method, BluetoothDevice::class.java)
                            .invoke(proxy, device)
                        log("Audio $method profile=$profile -> $ok")
                    } catch (e: Exception) {
                        log("Audio $method profile=$profile failed: ${e.cause ?: e}")
                    } finally {
                        adapter.closeProfileProxy(profile, proxy)
                    }
                }
                override fun onServiceDisconnected(profile: Int) {}
            }, p)
        }
    }

    private fun openAudioProxies() {
        try {
            val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter ?: return
            for (p in listOf(BluetoothProfile.A2DP, BluetoothProfile.HEADSET)) {
                adapter.getProfileProxy(context, object : BluetoothProfile.ServiceListener {
                    override fun onServiceConnected(profile: Int, proxy: BluetoothProfile) { audioProxies[profile] = proxy }
                    override fun onServiceDisconnected(profile: Int) { audioProxies.remove(profile) }
                }, p)
            }
        } catch (e: Exception) {
            log("Audio proxies: ${e.message}")
        }
    }

    /**
     * Whether Android reports [device] connected on A2DP or HEADSET: the live audio link of buds that are
     * out of the case. `BluetoothManager.getConnectedDevices` takes GATT only, so this asks the profile
     * proxies for this device. [LinkState.UNKNOWN] means no answer (no proxy yet, Bluetooth off, no
     * permission): the caller connects as before.
     */
    @SuppressLint("MissingPermission")
    fun audioLinkState(device: BluetoothDevice): LinkState = try {
        val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter
        val proxies = audioProxies.values.toList()
        when {
            adapter == null || !adapter.isEnabled -> LinkState.UNKNOWN
            proxies.any { it.getConnectionState(device) == BluetoothProfile.STATE_CONNECTED } -> LinkState.CONNECTED
            // "Disconnected" needs both answers: a missing proxy can hide a live HFP or A2DP link.
            proxies.size < 2 -> LinkState.UNKNOWN
            else -> LinkState.DISCONNECTED
        }
    } catch (e: Exception) {
        LinkState.UNKNOWN
    }

    /**
     * An automatic connect: it starts only with the live audio link. With the buds in the closed case Android reports
     * the audio profiles disconnected, and the socket tries would only fail. An unknown state connects. False: skipped.
     */
    fun autoConnect(device: BluetoothDevice, withAudio: Boolean): Boolean {
        if (!mayAutoConnect(device)) return false
        connect(device, withAudio)
        return true
    }

    /** The rule of [autoConnect]. No device found counts as an unknown state: it connects. */
    fun mayAutoConnect(device: BluetoothDevice?): Boolean =
        ConnectPolicy.autoConnectAllowed(device?.let { audioLinkState(it) } ?: LinkState.UNKNOWN)

    /**
     * Starts the socket tries. [withAudio] brings the phone audio up (a user connect only).
     * [user] is true for the Connect button, the widget tap and Dev tools: only then the tries
     * show toasts. An automatic connect stays silent.
     * [retry] is true for the connects this class starts itself after a lost or a silent link: they keep the
     * loss count and the silent services. Every other connect starts both over.
     */
    fun connect(device: BluetoothDevice, withAudio: Boolean = false, user: Boolean = false, retry: Boolean = false) {
        if (isConnecting || isConnected()) {
            log("Already connecting/connected, ignoring.")
            return
        }
        if (!retry) {
            lossRetries = 0
            silentUuids.clear()
        }
        lastDevice = device
        // The table of the last link can be another pair's.
        lastKeyFnTable = null
        lastHoldAncMasks.clear()
        lockTried.clear()
        handler.removeCallbacks(touchLockDone)
        stopFastPair()
        val generation = synchronized(linkLock) { isConnecting = true; ++connectGeneration }
        // Starts the attempt, or clears the latch if the setup before it throws.
        val started = try {
            // Only a connect the user asked for (the pill) brings phone audio up. An automatic one —
            // ACL receiver, retries, reconnect after loss — leaves audio to Android: asking for A2DP
            // while the system is auto-connecting raced it and left audio stuck.
            if (withAudio) setPhoneAudio(device, on = true)
            log("Initiating RFCOMM connection...")
            rememberDeviceName(device)
            context.getSystemService(BluetoothManager::class.java)?.adapter?.cancelDiscovery()
            true
        } catch (e: Exception) {
            log("Connect error: ${e.javaClass.simpleName}: ${e.message}")
            isConnecting = false
            false
        }
        if (!started) return

        Thread {
            try {
                log("Bond state: ${ConnectDiagnostics.bondStateWord(device.bondState)}")
                val offered = device.uuids?.map { it.uuid.toString() }.orEmpty()
                log("Cached service UUIDs: ${ConnectDiagnostics.formatUuids(offered)}")
                linkBrand = Brand.detect(offered, deviceName(device)) ?: Brand.OPPO
                log("BRAND: $linkBrand")
                // The core speaks every protocol: without its library, the app cannot talk to the buds.
                if (rust == null) {
                    log("The native library of the core is missing. No connect.")
                    return@Thread
                }
                val uuids = linkBrand.services(offered)
                // Secure first, then insecure: a stale bond or a firmware that refuses an
                // authenticated link fails both secure tries, and the desktop app never asks for one.
                val tries = listOf(false, true).flatMap { insecure -> uuids.filter { it !in silentUuids }.map { it to insecure } }
                var socket: BluetoothSocket? = null
                var socketUuid: String? = null
                var lastError: String? = null
                // Every socket try counts: the UUID tries (secure and insecure) and channel 15, then the app stops.
                // Channel 15 is an OPPO fallback: on Soundcore buds it opens a service without their protocol.
                val rawChannel = linkBrand == Brand.OPPO
                val totalTries = tries.size + if (rawChannel) 1 else 0
                var failedTries = 0
                val failures = mutableListOf<Pair<String?, Long>>()
                fun tryFailed() {
                    failedTries++
                    if (generation == connectGeneration && ConnectPolicy.showTryToast(user))
                        toast(context.getString(R.string.connect_try_failed, failedTries, totalTries))
                }

                // socket.connect() has no timeout. A close after 12 s makes a stuck call throw.
                val watchdog = Runnable { try { socket?.close() } catch (_: Exception) {} }

                for ((uuidStr, insecure) in tries) {
                    // A disconnect or a newer connect ended this attempt: no more tries next to the new one.
                    if (generation != connectGeneration) break
                    val kind = if (insecure) "insecure" else "secure"
                    val tryStart = SystemClock.elapsedRealtime()
                    try {
                        log("Trying UUID: $uuidStr ($kind)")
                        val uuid = UUID.fromString(uuidStr)
                        socket = if (insecure) device.createInsecureRfcommSocketToServiceRecord(uuid)
                            else device.createRfcommSocketToServiceRecord(uuid)
                        handler.postDelayed(watchdog, CONNECT_TIMEOUT_MS)
                        socket?.connect()
                        socketUuid = uuidStr
                        log("Connected via UUID: $uuidStr ($kind) (${SystemClock.elapsedRealtime() - tryStart} ms)")
                        break
                    } catch (e: Exception) {
                        lastError = e.message ?: e.javaClass.simpleName
                        failures += lastError to (SystemClock.elapsedRealtime() - tryStart)
                        log("Failed UUID $uuidStr ($kind): ${e.javaClass.simpleName}: ${e.message} (${SystemClock.elapsedRealtime() - tryStart} ms)")
                        logSocketError(e)
                        tryFailed()
                        try { socket?.close() } catch (_: Exception) {}
                        socket = null
                    } finally {
                        handler.removeCallbacks(watchdog)
                    }
                }

                if (socket == null && rawChannel && generation == connectGeneration) {
                    val tryStart = SystemClock.elapsedRealtime()
                    try {
                        log("Trying RFCOMM channel 15...")
                        val m = device.javaClass.getMethod("createRfcommSocket", Int::class.javaPrimitiveType)
                        socket = m.invoke(device, 15) as BluetoothSocket
                        handler.postDelayed(watchdog, CONNECT_TIMEOUT_MS)
                        socket.connect()
                        log("Connected via raw channel 15 (${SystemClock.elapsedRealtime() - tryStart} ms)")
                    } catch (e: Exception) {
                        lastError = e.message ?: e.javaClass.simpleName
                        failures += lastError to (SystemClock.elapsedRealtime() - tryStart)
                        log("Channel 15 failed: $lastError (${SystemClock.elapsedRealtime() - tryStart} ms)")
                        logSocketError(e)
                        tryFailed()
                        socket = null
                    } finally {
                        handler.removeCallbacks(watchdog)
                    }
                }

                // The check and the install (or the teardown) are one step: a disconnect cannot land between them.
                synchronized(linkLock) {
                    if (generation != connectGeneration) {
                        // The link state belongs to the disconnect or to the newer connect: a teardown here would close it.
                        log("Connect attempt cancelled: the link was dropped meanwhile.")
                        try { socket?.close() } catch (_: Exception) {}
                        return@Thread
                    }
                    val open = socket
                    if (open != null) {
                        bluetoothSocket = open
                        linkUuid = socketUuid
                        announced = false
                        connectedThread = ConnectedThread(open.inputStream, open.outputStream) { open.close() }
                        connectedThread?.start()
                        onLinkUp(device)
                        return@Thread
                    }
                    log("All connection methods failed: $lastError")
                    startUuidRefresh(device, attempts = reconnectAttempts)
                    teardownLink()
                }
                // One round of socket tries, then stop: no automatic second round. A user
                // Disconnect or a new connect raised the generation, so that attempt ends quietly.
                if (generation == connectGeneration) {
                    log("Giving up after $totalTries connect tries. Tap CONNECT to retry manually.")
                    val held = ConnectDiagnostics.heldByOther(failures)
                    if (held) log("Every try failed fast with read ret -1: another device or app probably holds the earbuds.")
                    if (held) startFastPair(device)
                    if (ConnectPolicy.showTryToast(user))
                        toast(if (held) context.getString(R.string.connect_held_by_other) else context.getString(R.string.connect_gave_up, totalTries))
                }
                reconnectAttempts = 0
            } finally {
                // Every exit clears the latch. An exception outside the socket tries used to keep it set.
                // A stale attempt leaves it: a newer connect may hold it.
                synchronized(linkLock) { if (generation == connectGeneration) isConnecting = false }
            }
        }.start()
    }

    /**
     * Asks for a fresh UUID list after the failed tries. The receiver waits for the answer or
     * [UUID_REFRESH_TIMEOUT_MS]. An auto-retry does not ask again, and a waiting answer blocks a
     * second receiver.
     */
    private fun startUuidRefresh(device: BluetoothDevice, attempts: Int) {
        handler.post {
            if (!ConnectDiagnostics.shouldFetchFreshUuids(attempts, refreshPending = uuidReceiver != null)) return@post
            val receiver = registerUuidReceiver(device) ?: return@post
            val timeout = Runnable { finishUuidRefresh(receiver) }
            uuidReceiver = receiver
            uuidTimeout = timeout
            handler.postDelayed(timeout, UUID_REFRESH_TIMEOUT_MS)
            val started = runCatching { device.fetchUuidsWithSdp() }.getOrDefault(false)
            if (!started) {
                log("Fresh UUID query did not start.")
                finishUuidRefresh(receiver)
            }
        }
    }

    /** Stops the wait for [receiver] once. The answer and the timeout both come here. */
    private fun finishUuidRefresh(receiver: BroadcastReceiver) {
        if (uuidReceiver !== receiver) return
        uuidReceiver = null
        uuidTimeout?.let { handler.removeCallbacks(it) }
        uuidTimeout = null
        unregisterUuidReceiver(receiver)
    }

    /** Listens for the fresh UUID list of [device] during one connect. Returns the receiver, or null on failure. */
    private fun registerUuidReceiver(device: BluetoothDevice): BroadcastReceiver? {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val extra = IntentCompat.getParcelableExtra(
                    intent, BluetoothDevice.EXTRA_DEVICE, BluetoothDevice::class.java
                )
                if (extra?.address != device.address) return
                val uuids = IntentCompat.getParcelableArrayExtra(
                    intent, BluetoothDevice.EXTRA_UUID, ParcelUuid::class.java
                )
                    ?.mapNotNull { (it as? ParcelUuid)?.uuid?.toString() }
                    .orEmpty()
                log("Fresh service UUIDs: ${ConnectDiagnostics.formatUuids(uuids)}")
                finishUuidRefresh(this)
            }
        }
        return try {
            val filter = IntentFilter(BluetoothDevice.ACTION_UUID)
            // The Bluetooth stack sends ACTION_UUID from its own process, so a not-exported receiver never gets it. The action is protected.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED)
            } else {
                context.registerReceiver(receiver, filter)
            }
            receiver
        } catch (e: Exception) {
            log("UUID refresh unavailable: ${e.javaClass.simpleName}")
            null
        }
    }

    private fun unregisterUuidReceiver(receiver: BroadcastReceiver) {
        try { context.unregisterReceiver(receiver) } catch (_: Exception) {}
    }

    /**
     * Everything after a link is open: the core starts its init sequence, and the UI callbacks run.
     */
    private fun onLinkUp(audioDevice: BluetoothDevice?) {
        reconnectAttempts = 0
        connectedAt = System.currentTimeMillis()
        caseClosing = false
        caseMissing = false
        handler.post { if (closingScan) stopAdvertScan() }
        // An OPPO link counts at once; a link of another brand when its driver knows the model (ready()).
        if (linkBrand == Brand.OPPO) Brand.setLast(context, Brand.OPPO)
        rustEq = null
        if (audioDevice != null && audioAfterRestart) { audioAfterRestart = false; setPhoneAudio(audioDevice, on = true) }
        (audioDevice ?: lastDevice)?.let { audioCheck(it, connectGeneration) }
        val r = rust ?: run { isReady = true; return }
        val device = audioDevice ?: lastDevice
        eqMac = device?.address
        rustLast = null
        r.settings(context, eqJson(EqState.forLink(EqSnapshot.decode(featurePrefs().getString(EqSnapshot.KEY, null)), eqMac)),
            savedCaseLevel(device?.address))
        log("Ready for commands. The core runs the init sequence.")
        r.connected(deviceName(device) ?: "", linkBrand)
        // Only now: the core drops a command that comes before the link (the earbuds test lost high-quality audio like that).
        isReady = true
        // The user's Soundcore pick: the driver uses it only for buds whose state names no model.
        if (linkBrand == Brand.SOUNDCORE) r.command("model", "id" to Soundcore.manual(context))
    }

    @SuppressLint("MissingPermission")
    private fun deviceName(d: BluetoothDevice?): String? = try { d?.name } catch (_: SecurityException) { null }

    /**
     * Android sometimes leaves the phone audio down after the buds connect (no media, no calls). An automatic
     * connect does not ask for audio at once: that raced Android's own audio connect. 1 s after the link is up,
     * audio that is still fully down (not connecting) is brought up, as the Connect button does.
     */
    @SuppressLint("MissingPermission")
    private fun audioCheck(device: BluetoothDevice, generation: Int) {
        handler.postDelayed({
            if (generation != connectGeneration || !isConnected()) return@postDelayed
            val proxies = audioProxies.values.toList()
            val down = try {
                proxies.size == 2 && proxies.all { it.getConnectionState(device) == BluetoothProfile.STATE_DISCONNECTED }
            } catch (_: Exception) { false }
            if (down) { log("Audio check: phone audio down, connecting"); setPhoneAudio(device, on = true) }
        }, 1000)
    }

    /**
     * A link we did not close ourselves dropped — typically the buds restarting after a codec
     * change, which drops us 2-3 times in a row while they settle. Nothing else
     * would reconnect: KeepAliveReceiver connects when an audio profile reports connected; the
     * buds can drop just our RFCOMM channel while the Bluetooth link stays up. Growing delays
     * give them time to settle; a connection that lived 30 s, or a connect that is not one of these retries, starts the count over.
     */
    private fun reconnectAfterLoss() {
        val device = lastDevice ?: return
        if (System.currentTimeMillis() - connectedAt > 30_000) lossRetries = 0
        if (lossRetries >= 8) {
            log("Reconnect after loss: giving up after 8 tries.")
            return
        }
        lossRetries++
        val wait = 3000L * lossRetries
        log("Reconnect after loss $lossRetries/8 in ${wait / 1000}s...")
        val r = Runnable { if (!isConnected() && !isConnecting) connect(device, retry = true) }
        pendingReconnect = r
        handler.postDelayed(r, wait)
    }

    fun disconnect() {
        // A deliberate disconnect must not be undone by a queued reconnect.
        synchronized(linkLock) {
            connectGeneration++
            teardownLink()
        }
        stopFastPair()
    }

    /**
     * The service ends: [disconnect], then free what this manager holds for its life: the audio proxies, a waiting
     * fresh-UUID receiver and the core's thread. Main thread. A new service makes a new manager.
     */
    fun close() {
        disconnect()
        uuidReceiver?.let(::finishUuidRefresh)
        context.getSystemService(BluetoothManager::class.java)?.adapter?.let { adapter ->
            for ((profile, proxy) in audioProxies) runCatching { adapter.closeProfileProxy(profile, proxy) }
        }
        audioProxies.clear()
        if (rustLazy.isInitialized()) rustEngine?.close()
    }

    /**
     * Closes the link and clears its state. It does not raise [connectGeneration], so a failed
     * connect attempt can clean up and still schedule its auto-retry. A user Disconnect uses
     * [disconnect], which raises the generation first.
     */
    private fun teardownLink() {
        if (isReady) com.spizganed.quickbuds.ui.SupportAsk.countConnection(context, System.currentTimeMillis() - connectedAt)
        pendingReconnect?.let { handler.removeCallbacks(it) }
        pendingReconnect = null
        pendingRetry?.let { handler.removeCallbacks(it) }
        pendingRetry = null
        isReady = false
        isConnecting = false
        rust?.disconnected()
        connectedThread?.cancel()
        connectedThread = null
        bluetoothSocket = null
        stopFastPair()
        fpCaseReadAt = -FP_CASE_READ_GAP_MS
        handler.post { listeners.forEach { it.onConnected(false) } }
        log("Disconnected")
    }

    /** Sets a noise mode by its app name ([AncModes]). The core sends the model's bit, or nothing for a mode it lacks. */
    fun sendAnc(mode: String) { rust?.command("anc", "mode" to mode) }

    /** Dual connection. The core sends HeyMelody's order: the switch, a status re-read, then `0x0413 08 00 xx`. */
    fun setDualDevice(on: Boolean) { rust?.command("dual", "on" to on) }

    /** One entry of the buds' paired-device list (`0x8112`, `0x0204` subType `06`). */
    data class PairedDevice(val mac: String, val name: String, val connected: Boolean,
        val thisPhone: Boolean = false)

    /** Latest device list, empty until read. See [refreshDevices]. */
    @Volatile var devices: List<PairedDevice> = emptyList()
        private set

    fun refreshDevices() { rust?.command("dualReads", "preferred" to false) }

    /** `connect`, `disconnect` or `forget` another device on the list; the core reads the list back. */
    fun deviceAct(mac: String, act: String) {
        rust?.command("deviceAct", "mac" to mac, "act" to act)
    }

    fun setPreferred(mac: String?) { rust?.command("preferred", "mac" to mac) }

    fun refreshPreferred() { rust?.command("preferredRead") }

    // --- Equalizer (OPPO-PROTOCOL.md §17). The core reads it in its init and after every write. ---
    /** The whole state, so one render paints one version of it. Before the core's first EQ reply: the saved one. */
    val eq: EqState get() = rustEq ?: EqState.beforeLink(EqSnapshot.decode(featurePrefs().getString(EqSnapshot.KEY, null)))
    val eqCurrent: Int? get() = eq.current
    val eqCustom: List<EqCodec.Preset> get() = eq.custom
    val bassWaveLevel: Int? get() = eq.bassWave

    fun selectBuiltInEq(id: Int) { rust?.command("eqBuiltIn", "id" to id) }
    fun selectCustomEq(p: EqCodec.Preset) { rust?.command("eqSave", "preset" to presetJson(p)) }
    fun saveCustomEq(p: EqCodec.Preset) { rust?.command("eqSave", "preset" to presetJson(p)) }
    fun createCustomEq(name: String, freqs: List<Int>) {
        rust?.command("eqCreate", "preset" to org.json.JSONObject().put("id", 0).put("name", name)
            .put("freqs", org.json.JSONArray(freqs)).put("gains", org.json.JSONArray(freqs.map { 0 })))
    }
    fun deleteCustomEq(p: EqCodec.Preset) { rust?.command("eqDelete", "preset" to presetJson(p)) }
    fun setBassWaveLevel(level: Int) { rust?.command("bassLevel", "level" to level, "band" to 0) }
    /** [band] 1 low, 2 medium, 3 high. */
    fun setBassBand(band: Int, level: Int) { rust?.command("bassLevel", "level" to level, "band" to band) }

    /** Find my earbuds: both buds' own locator tone. `[CAPTURE]` 2026-09-23, OPPO-PROTOCOL.md §18. */
    fun setFindTone(on: Boolean) { rust?.command("find", "on" to on) }

    /** The buds' last answer to [setFindTone] on this link: the status (0 is yes), and a count of the answers. */
    val findAnswer: Pair<Int, Int> get() = rustLast?.optJSONArray("findAck")?.let { it.getInt(0) to it.getInt(1) } ?: (0 to 0)

    /**
     * Latest `0x810D` reply as feature id -> value (OPPO-PROTOCOL.md §16). Persisted, so the switches
     * open at the last known state instead of jumping when the connect-time read lands.
     */
    @Volatile var featureStates: Map<Int, Int> = Capabilities.reply(context).orEmpty()
        private set(value) {
            field = value
            Capabilities.saveReply(context, value)
        }

    /**
     * The Bluetooth name HeyMelody matches the model list by ([ModelCatalog]). Other buds than last
     * time: the old product id, manual pick, bitmap and feature reply go, so neither names the new
     * buds until `0x8103`, and no saved row of the old buds shows on the new ones ([RowRules]).
     */
    private fun rememberDeviceName(device: BluetoothDevice) {
        rememberDeviceName(runCatching { device.name }.getOrNull())
    }

    /** [name] is the Bluetooth name. */
    private fun rememberDeviceName(name: String?) {
        if (name == null) return
        val prefs = featurePrefs()
        if (prefs.getString(ModelCatalog.KEY_DEVICE_NAME, null) == name) return
        prefs.edit().putString(ModelCatalog.KEY_DEVICE_NAME, name).remove(ModelCatalog.KEY_MANUAL).apply()
        Capabilities.forget(context)
        // The in-memory copy is the saved reply of the old buds: drop it too, until the first fresh reply.
        featureStates = emptyMap()
    }

    private fun featurePrefs() = context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)

    /** `0x0407`, then the `0x0110` read-back if the buds list it ([Listener.onVolumeEnhancer]). */
    fun setVolumeEnhancer(on: Boolean) { rust?.command("volumeEnhancer", "on" to on) }

    /**
     * One `0x0403` switch as the user wants it: the one way a screen, widget or tile writes a switch. This picks the
     * confirmation (game mode by the model's `gameConfirm`, else a status read), the restart (power saving and
     * high-quality audio restart the buds) and the coupled switch: 3D audio and high-quality audio exclude each other
     * unless the model has `spatialToggle`, so turning one on turns the other off in the same operation, in
     * HeyMelody's order (spatial first). The core runs the operation (docs/FEATURE-SYNC.md).
     */
    fun setFeature(id: Int, on: Boolean) { rust?.let { rustFeature(it, id, on) } }

    /** A short toast from any thread. */
    private fun toast(text: String) = handler.post { Toast.makeText(context, text, Toast.LENGTH_SHORT).show() }

    /** The text of a core notice: [kind] `refused_missing`, `refused_now`, `not_changed` or `no_answer`. */
    private fun toastText(key: Int, kind: String): String {
        val name = settingName(key)
        return when (kind) {
            "refused_missing" -> context.getString(R.string.feature_refused_missing, name)
            "refused_now" -> {
                // Hi-Res refused now: the phone plays no LDAC or LHDC (reports #33 #42 #44) and the
                // model names a better codec. Without that name the generic text is used.
                val best = if (key == Feature.HIRES_CODEC) ModelCatalog.hiresBestCodec(context, codecs) else null
                // The `0x0114` codec counts only with a codec list (report #205: SBC reported while LDAC played).
                val played = codec?.takeIf { it != 3 && it != 7 && it != 8 && codecs.isNotEmpty() }
                if (best != null && played != null)
                    context.getString(R.string.hires_needs_codec, codecName(played), best)
                else context.getString(R.string.feature_refused_now, name)
            }
            "not_changed" -> context.getString(R.string.feature_not_changed, name)
            else -> context.getString(R.string.feature_no_answer, name)
        }
    }

    private fun settingName(key: Int): String = when (key) {
        Feature.HIRES_CODEC -> context.getString(R.string.row_hires_title)
        Capabilities.gameModeId(context) -> context.getString(R.string.row_game_title)
        Feature.SPATIAL_SOUND -> context.getString(R.string.row_spatial_title)
        Feature.GOLDEN_SOUND -> context.getString(R.string.row_golden_title)
        Feature.WIND_NOISE -> context.getString(R.string.row_wind_noise_title)
        Feature.BASSWAVE -> context.getString(R.string.eq_basswave)
        Feature.AUTO_PLAY_PAUSE -> context.getString(R.string.wear_firmware_title)
        Feature.VOCAL_ENHANCE -> context.getString(R.string.row_vocal_title)
        Feature.GAME_SOUND -> context.getString(R.string.row_game_sound_title)
        Feature.GAME_EQ -> context.getString(R.string.row_game_eq_title)
        Feature.SMART_VOLUME -> context.getString(R.string.row_smart_volume_title)
        Feature.ADAPTIVE_VOLUME -> context.getString(R.string.row_adaptive_volume_title)
        Feature.ADAPTIVE_EAR -> context.getString(R.string.row_adaptive_ear_title)
        Feature.SLEEP_PAUSE -> context.getString(R.string.row_sleep_title)
        Feature.LOST_REMIND -> context.getString(R.string.row_lost_title)
        Feature.SPEECH_PERCEPTION -> context.getString(R.string.row_speech_title)
        Feature.HEARING_OPTIMIZE -> context.getString(R.string.row_hearing_optimize_title)
        Feature.LONG_PRESS_VOLUME -> context.getString(R.string.row_long_press_volume_title)
        Feature.HEAD_MOTION -> context.getString(R.string.row_head_motion_title)
        Feature.SWIFT_PAIR -> context.getString(R.string.row_swift_pair_title)
        Feature.FIND_PHONE -> context.getString(R.string.row_find_phone_title)
        Feature.VIRTUAL_BASS -> context.getString(R.string.row_virtual_bass_title)
        else -> "0x%02X".format(key)
    }

    /** Same names as the UI uses for a codec ([MainActivity] keeps its own copy). */
    private fun codecName(codec: Int) =
        listOf("SBC", "AAC", "LDAC", "aptX", "aptX HD", "aptX Adaptive", "LHDC", "LHDC")
            .getOrNull(codec - 1) ?: "#$codec"

    /**
     * Golden Sound steps, sent in order (OPPO-PROTOCOL.md §20): the core's `golden` command builds the frames.
     * Each step is a JSON object with an `op` ([GoldenOps]). The core re-reads the status after the switch of `apply`.
     */
    fun golden(vararg ops: org.json.JSONObject) {
        if (linkBrand != Brand.OPPO) return
        rust?.command("golden", "ops" to org.json.JSONArray(ops.toList()))
    }

    /**
     * Spatial type on buds with `0x0422` (0 off, 1 fixed, 2 head tracking), null until read. Changes
     * repaint through [Listener.onFeatureStates]. `[VENDOR]`, unverified on buds (OPPO-PROTOCOL.md §18).
     */
    @Volatile var spatialType: Int? = null
        private set

    /** Game sound type on buds with `0x0423`: the selected one (0 = off), null until read. */
    @Volatile var gameSoundType: Int? = null
        private set
    /** The types these buds offer, from the same `0x812B` reply. */
    @Volatile var gameSoundTypes: List<Int> = emptyList()
        private set

    /** The level Smart chose (`ANC-Light` ...), from `0x810C 04 01` or the push `03 04 01`. */
    @Volatile var smartLevel: String? = null
        private set

    /** Head gestures' mapping (0 nod answers, 1 shake answers), null until the `0x8134` reply or the `F5` push. */
    @Volatile var headMotionType: Int? = null
        private set

    fun setHeadMotionType(type: Int) { rust?.command("headMotion", "type" to type) }

    /** Codec picker (`hiRes` models): the current codec and the offered ones, from `0x8114` / `0x8123`. */
    @Volatile var codec: Int? = null
        private set
    @Volatile var codecs: List<Int> = emptyList()
        private set

    /** Reads the phone link's codec again: the phone can switch codec after the connect. The reply sets [codec]. */
    fun refreshCodec() { if (linkBrand == Brand.OPPO) rust?.command("codecRead") }

    /** The buds restart after it and come back without phone audio, as after power saving. */
    fun setCodec(codec: Int, hiRes: Boolean) {
        audioAfterRestart = true
        rust?.command("codec", "codec" to codec, "hires" to hiRes)
    }

    fun setSpatialType(type: Int) { rust?.command("spatialType", "type" to type) }

    fun setGameSoundType(type: Int) { rust?.command("gameSoundType", "type" to type) }

    /** Personalized ANC action ([OpoProtocol.PERSONAL_NOISE_TEST] ...); see [Listener.onPersonalNoiseResult]. */
    fun personalNoise(action: Int) { rust?.command("pnc", "action" to action) }
    fun queryPersonalNoise() { rust?.command("pncQuery") }

    /** `0x0420 01 <1|0>`: a game app is in the foreground (OPPO-PROTOCOL.md §18). */
    fun setGameEqState(inGame: Boolean) { if (linkBrand == Brand.OPPO) rust?.command("gameEqState", "inGame" to inGame) }

    fun refreshTapLevel() { rust?.command("earbudReads") }

    /** The core writes the level, then reads it back. */
    fun setTapLevel(level: Int) { rust?.command("tapLevel", "level" to level) }

    /** Starts (`true`) or stops the earbud fit test; the result comes as [Listener.onFitResult]. */
    fun fitTest(on: Boolean) { rust?.command("fitTest", "on" to on) }

    /** Alert-sound volume 1..10 from `0x8130` / `0x8427`, null until read. `[CAPTURE]` 2026-09-25. */
    @Volatile var alertVolume: Int? = null
        private set

    /** The noise mode the buds last reported, a store ANC name; null until they report one on this link. */
    @Volatile var ancMode: String? = null
        private set

    /** The tap sensitivity (1..5) the buds last reported; null until read. */
    @Volatile var tapLevel: Int? = null
        private set

    fun refreshAlertVolume() { rust?.command("earbudReads") }

    /** The core writes the level, then reads it back, as HeyMelody does after every change. */
    fun setAlertVolume(level: Int) { rust?.command("alertVolume", "level" to level) }

    /**
     * The hold's ANC-cycle membership — `0x0404` action `02`, `[CAPTURE]` 2026-09-22
     * (OPPO-PROTOCOL.md §14). `mask` bits come from each mode's `slot` in `assets/models.json`
     * (Off 0, On 1, Transparency 2, Adaptive 11 on Buds 4). Verified by the Rust core the same way
     * every gesture write is: re-read after a delay and log the diff, because a wrong command
     * number here would be ignored exactly as silently as everywhere else in this protocol.
     */
    fun sendHoldAncModes(mask: Int, type: Int) {
        if (!editLocked { it.editMask(type, mask) }) writeHoldModes(mask, type)
    }

    private fun writeHoldModes(mask: Int, type: Int) { rust?.command("holdModes", "mask" to mask, "type" to type) }

    /**
     * On-call gesture writes — `btn 0x06`, `[CAPTURE]` 2026-09-22 (see
     * [com.spizganed.quickbuds.protocol.KeyFunctionParser.BUTTON_ON_CALL]). Unlike
     * [writeGestureBinding], these do NOT need [lastKeyFnTable]: HeyMelody's own capture shows
     * a single-entry write here, not a whole-table rewrite, and the buds fan it out to both
     * sides themselves. Verified the same way — re-read and let the `KEYFN DIFF:` line show
     * what actually changed.
     */
    fun sendOnCall(act: Int, fn: Int, button: Int = KeyFunctionParser.BUTTON_ON_CALL) {
        rust?.command("onCall", "button" to button, "act" to act, "fn" to fn)
    }

    fun requestFullStatus() { rust?.command("statusRead") }

    /**
     * A model picked by hand ([ModelCatalog.setManual]): the connect reads again, because some depend on the model
     * (the `0x010D` id list, smart level, noise switch types). Every screen relays out. Without it the features stayed
     * the old model's until the next connect.
     */
    fun modelPicked() {
        if (linkBrand == Brand.SOUNDCORE) { rust?.command("model", "id" to Soundcore.manual(context)); return }
        rust?.let { r ->
            // The driver takes the whole settings set: without the saved case level, a closed case showed 0 or none.
            r.settings(context, null, savedCaseLevel(lastDevice?.address))
            r.command("modelPicked")
        }
        handler.post { listeners.forEach { it.onCapabilities() } }
    }

    /**
     * The most recent `0x8108` table, i.e. the buds' own view of their bindings.
     *
     * Kept because a `0x0401` key-function write takes the COMPLETE list: to change one slot
     * we must send every entry back, and the untouched ones have to come from somewhere
     * truthful. Inventing them from our own UI would wipe the bindings we do not model
     * (the `btn 0x06` group, `act 0x06`, and anything else the firmware carries), so the
     * last reading is the only safe source. Read-only until then: null means no write
     * may happen at all.
     *
     * @Volatile because it is written on the socket reader thread and read from the
     * service/main thread that issues a write.
     */
    @Volatile
    private var lastKeyFnTable: KeyFunctionParser.Table? = null

    /** The gestures as last read or written, and how many reads this link had: a write shows at once, the read after it proves it. */
    val gestures: List<KeyFunctionParser.Entry> get() = lastKeyFnTable?.entries.orEmpty()
    val gestureReads: Int get() = rustLast?.optInt("keyfnReads") ?: 0

    /** The id of the hearing profile the buds last reported (0: none yet), and how many times they did. */
    var goldenActive = 0 to 0
        private set

    /**
     * The hold's ANC-cycle masks, as last read from `0x010C` `02 <type>` (`[CAPTURE]`,
     * OPPO-PROTOCOL.md §14), by noise type ([OpoProtocol.HOLD_TYPE_SHARED], or `_LEFT` / `_RIGHT`).
     * Empty until the first reply arrives — same "do not invent it" rule as [lastKeyFnTable], though there is
     * nothing here that writes FROM this field; it exists purely so a UI can show the
     * current cycle without threading its own query/response plumbing.
     */
    val lastHoldAncMasks: MutableMap<Int, Int> = java.util.concurrent.ConcurrentHashMap()

    /**
     * Changes one binding on one bud. The core writes each slot this bud has for the action (not the on-call
     * slots), one entry in each frame, then reads the table back (OPPO-PROTOCOL.md §15). [side] is the table's
     * `deviceType` (0x01 left, 0x02 right); [keyFnAction] is the table's action, not the `F1` action byte.
     * Returns false, and sends nothing, before the first table read: the table names the slots. A model with a
     * sparse table lists no gesture that is off, so an empty table read is enough there.
     */
    fun writeGestureBinding(side: Int, keyFnAction: Int, functionByte: Int): Boolean =
        editLocked { it.edit(side, keyFnAction, functionByte) } || writeGesture(side, keyFnAction, functionByte)

    /** A change to a gesture that [TouchLock] holds goes into its saved values. True: it is locked, so nothing is sent now. */
    private fun editLocked(edit: (TouchLock) -> TouchLock?): Boolean {
        val address = lastDevice?.address ?: return false
        val lock = edit(TouchLock.load(context, address) ?: return false) ?: return false
        lock.save(context, address)
        return lock.on
    }

    /** The lock's writes sent on this link: a write the buds refuse is not sent again and again. */
    private val lockTried = mutableSetOf<TouchLock.Write>()

    /** Touch lock on or off ([TouchLock]). The writes follow in [stepTouchLock]. */
    fun setTouchLock(on: Boolean) {
        val address = lastDevice?.address ?: return
        val table = lastKeyFnTable ?: return log("TOUCH LOCK: refused, no gesture table yet")
        val saved = TouchLock.load(context, address)
        val lock = if (saved != null) saved.with(on) else if (!on) return
            else TouchLock.of(GestureModel.of(context), table.entries, lastHoldAncMasks, ancMode ?: AncModes.OFF)
                ?: return log("TOUCH LOCK: nothing to lock")
        log("TOUCH LOCK: ${if (on) "on" else "off"}, ${lock.entries.size} gestures, hold ${lock.masks}")
        lock.save(context, address)
        lockTried.clear()
        stepTouchLock()
    }

    /**
     * Sends the lock's writes that the buds do not report yet. Runs after each gesture table read too, so a link lost
     * halfway goes on at the next connect. The core shows a write before the buds confirm it, and writes one gesture
     * at a time. So the saved gestures go only after the table read that follows the writes (`keyfnPending` false),
     * and only when they still match [LOCK_CONFIRM_MS] later, when the hold reads are in too.
     */
    private fun stepTouchLock() {
        val address = lastDevice?.address ?: return
        val lock = TouchLock.load(context, address)
        TouchLock.setOn(context, lock?.on == true)
        val table = lastKeyFnTable ?: return
        val todo = lock?.todo(table.entries, lastHoldAncMasks).orEmpty().filter { lockTried.add(it) }
        val gestures = todo.filterIsInstance<TouchLock.Write.Gesture>()
        if (gestures.isNotEmpty()) rust?.command("gestures", "list" to
            org.json.JSONArray(gestures.map { org.json.JSONArray(listOf(it.dev, it.act, it.fn)) }))
        todo.filterIsInstance<TouchLock.Write.Hold>().forEach { writeHoldModes(it.mask, it.type) }
        handler.removeCallbacks(touchLockDone)
        if (lock != null && rustLast?.optBoolean("keyfnPending") != true) handler.postDelayed(touchLockDone, LOCK_CONFIRM_MS)
    }

    private val touchLockDone = Runnable {
        val address = lastDevice?.address ?: return@Runnable
        val lock = TouchLock.load(context, address) ?: return@Runnable
        val left = lock.todo(lastKeyFnTable?.entries ?: return@Runnable, lastHoldAncMasks)
        log("TOUCH LOCK: ${if (lock.on) "on" else "off"}, not confirmed: ${left.size}")
        if (!lock.on && left.isEmpty() && isConnected()) TouchLock.clear(context, address)
    }

    fun touchLocked() = lastDevice?.address?.let { TouchLock.load(context, it) } != null

    private fun writeGesture(side: Int, keyFnAction: Int, functionByte: Int): Boolean {
        val table = lastKeyFnTable
        val sparse = ModelProfile(ModelCatalog.current(context)?.json).sparseGestures
        if (table == null || (table.entries.isEmpty() && !sparse)) {
            log("KEYFN WRITE: refused - no 0x8108 reading yet, will not invent a table")
            return false
        }
        rust?.command("gesture", "dev" to side, "act" to keyFnAction, "fn" to functionByte) ?: return false
        return true
    }

    /**
     * Baseline for the gesture-binding diff, in the app's own prefs file.
     *
     * PERSISTED, NOT A FIELD, and that is the whole point: the enum hunt requires
     * disconnecting our app (the vendor app needs the RFCOMM socket) and reconnecting
     * it, which may restart the process. An in-memory baseline would be lost in exactly
     * the gap it exists to span, and a lost baseline reads as "nothing changed", which
     * is the one wrong answer that would end the hunt early.
     *
     * Deliberately NOT WidgetStateStore: that store is state the widget and home screen
     * render, and this is a diagnostic no UI reads. Putting it there would push a
     * question about `0x8108` into the widget's data model.
     *
     * The baseline is updated on every reading, so each reconnect is compared against
     * the immediately previous one. A reply with no entries does NOT overwrite a good
     * baseline — a garbled read must not cost us the reading we already had.
     */
    private fun keyFnDiff(table: KeyFunctionParser.Table): String {
        if (table.entries.isEmpty()) return "no entries in reply - baseline left untouched"

        val prefs = context.getSharedPreferences(KEYFN_PREFS, Context.MODE_PRIVATE)
        val signature = KeyFunctionParser.signature(table)
        val previous = prefs.getString(KEYFN_BASELINE, null)
        prefs.edit().putString(KEYFN_BASELINE, signature).apply()

        if (previous == null) {
            return "baseline stored (${table.entries.size} slots) - change ONE gesture in " +
                "the vendor app, then reconnect for a real diff"
        }
        return KeyFunctionParser.diff(previous, signature)
    }

    private val KEYFN_PREFS = "QuickBudsKeyFnDiff"
    private val KEYFN_BASELINE = "keyFnBaseline"

    private inner class ConnectedThread(
        private val inputStream: InputStream,
        private val outputStream: OutputStream,
        private val closeLink: () -> Unit,
    ) : Thread() {
        private val buffer = ByteArray(1024)

        override fun run() {
            while (true) {
                try {
                    val bytes = inputStream.read(buffer)
                    // Target 37+: a dropped RFCOMM link returns -1 instead of throwing.
                    if (bytes < 0) throw IOException("stream closed")
                    if (bytes > 0) {
                        // A link counts as connected when the buds first answer, not when the socket opens.
                        if (!announced) { announced = true; handler.post { listeners.forEach { it.onConnected(true) } } }
                        rust?.bytes(buffer, bytes)
                    }
                } catch (e: IOException) {
                    // Our own disconnect() closed this socket, or a newer connection has already
                    // replaced it — either way this thread must not tear anything down.
                    if (cancelled || connectedThread !== this) break
                    if (caseClosing) {
                        // The buds are off in a closed case; opening it brings ACL_CONNECTED back.
                        log("Case closed")
                        disconnect()
                        break
                    }
                    log("Connection lost: ${e.message}")
                    disconnect()
                    reconnectAfterLoss()
                    break
                }
            }
        }

        fun write(bytes: ByteArray) {
            try {
                outputStream.write(bytes)
                outputStream.flush()
            } catch (e: IOException) {
                log("Write failed: ${e.message}")
            }
        }

        @Volatile var cancelled = false

        fun cancel() {
            cancelled = true
            try { closeLink() } catch (_: IOException) {}
        }
    }

    private fun onProductId(id: String) {
        // Other buds than last time: a model picked by hand was for those.
        if (Capabilities.saveProductId(context, id)) featurePrefs().edit().remove(ModelCatalog.KEY_MANUAL).apply()
        val anc = AncModes.of(context)
        log("PRODUCT ID: $id, model: ${ModelCatalog.current(context)?.name ?: "unknown"} (${if (ModelCatalog.manual(context) != null) "picked by hand" else ModelCatalog.rule(context)}), ANC: " + (listOf(AncModes.OFF, AncModes.TRANSPARENCY, AncModes.ADAPTIVE) +
            AncModes.LEVELS).filter { anc.supports(it) }.joinToString { "$it=${anc.bit(it)}" }.ifEmpty { "none" })
        ModelCatalog.current(context)?.json?.let { log("MODEL DATA: ${modelFlags(it)}") }
        handler.post { listeners.forEach { it.onCapabilities() } }
    }

    /** The model entry in one line: scalar values in full, lists and objects by size. It shows which data rules apply. */
    private fun modelFlags(json: org.json.JSONObject): String = json.keys().asSequence().joinToString(" ") { k ->
        when (val v = json.get(k)) {
            is org.json.JSONArray -> "$k[${v.length()}]"
            is org.json.JSONObject -> "$k{${v.length()}}"
            else -> "$k=$v"
        }
    }

    /** A gesture table read: only a reply with entries replaces the stored table (a write is built from it). */
    private fun onKeyFunctions(table: KeyFunctionParser.Table) {
        if (table.entries.isEmpty()) return
        lastKeyFnTable = table
        log("KEYFN DIFF: ${keyFnDiff(table)}")
        stepTouchLock()
        // Locked, or not all back yet: the screen keeps the gestures as they were.
        if (touchLocked()) return
        // Repaint the local record from the buds' own truth (GestureConfigStore / OnCallConfigStore).
        GestureConfigStore.syncFromDevice(context, table)
        OnCallConfigStore.syncFromDevice(context, table)
        GestureConfigStore.syncHoldFromDevice(context, table, lastHoldAncMasks)
    }

    /**
     * The Fast Pair stream (OPPO-PROTOCOL.md section 1), only while another app holds `079A`: then the stream is the only
     * link and gives the whole battery (issue #18). When the link gives no case level or `0` (report #184), a 10 s
     * BLE scan reads it from the advertisement ([AdvertCaseScan]): at most once in 5 min, at once when a bud goes in or out of
     * the case or its lid moves, and one last time when the case closes. The closed case still advertises after the link ends.
     * Was: a short stream read beside the link. Is: no stream beside the link; Google Play Services holds it.
     */
    private var fastPair: FastPairBattery? = null
    private var fpCaseReadAt = -FP_CASE_READ_GAP_MS
    private var advertScan: AdvertCaseScan? = null

    /** This link gave no case level at least once ([rustShell] caseUnknown). */
    private var caseMissing = false
    /** The scan of a closing case: the end of the link does not stop it. */
    private var closingScan = false

    private fun readCaseFromAdvert(gap: Long = FP_CASE_READ_GAP_MS) {
        val now = SystemClock.elapsedRealtime()
        if (fastPair != null || advertScan?.running == true || now - fpCaseReadAt < gap) return
        fpCaseReadAt = now
        startAdvertScan()
    }

    private fun linkLevels(): Pair<Int?, Int?> =
        rustLast?.optJSONArray("battery").let { b -> b?.optInt(0, -1)?.takeIf { it >= 0 } to b?.optInt(1, -1)?.takeIf { it >= 0 } }

    /** The case closed: [levels] are the link's last ones, because the link ends a second later. */
    private fun readClosedCase(levels: Pair<Int?, Int?>) {
        if (closingScan || fastPair != null || BudsService.clearMissingBattery(context)) return
        closingScan = true
        startAdvertScan(last = true) { levels }
    }

    private fun startAdvertScan(last: Boolean = false, levels: () -> Pair<Int?, Int?> = ::linkLevels) {
        advertScan?.stop()
        lateinit var me: AdvertCaseScan
        me = AdvertCaseScan(
            context.getSystemService(BluetoothManager::class.java)?.adapter, handler, Capabilities.productId(context), ::log, last, levels
        ) { level ->
            if (advertScan !== me) return@AdvertCaseScan
            advertScan = null
            level.level?.let { rust?.caseStandIn(it, level.charging) }
        }
        advertScan = me
        if (!me.start()) advertScan = null
    }

    private fun startFastPair(device: BluetoothDevice) {
        if (fastPair != null) return
        if (device.uuids?.any { it.uuid.toString().equals(FastPairStream.UUID, true) } != true) return
        log("Fast Pair stream listed: battery only while the earbuds are held")
        lateinit var me: FastPairBattery
        me = FastPairBattery(::log, { b ->
            handler.post {
                if (fastPair !== me) return@post
                listeners.forEach { it.onBattery(b.left.level, b.case.level, b.right.level, b.left.charging, b.case.charging, b.right.charging) }
            }
        }, {
            // Only the current stream acts on its end: a stopped one can end after a new link is up.
            handler.post {
                if (fastPair !== me) return@post
                fastPair = null
                listeners.forEach { it.onConnected(false) }
            }
        })
        fastPair = me
        me.start(device)
    }

    private fun stopFastPair() {
        fastPair?.stop()
        fastPair = null
        if (!closingScan) stopAdvertScan()
    }

    private fun stopAdvertScan() {
        advertScan?.stop()
        advertScan = null
        closingScan = false
    }

    /** The last real case level of the buds at [address], or null. */
    private fun savedCaseLevel(address: String?) = caseKey(address)?.let { featurePrefs().getInt(it, -1) }?.takeIf { it > 0 }
    private fun caseKey(address: String?) = address?.let { "lastCaseLevel_$it" }
    private fun caseKey() = caseKey(lastDevice?.address)

    // --- The core (protocol/RustDriver.kt) drives the link; this class is the shell. ---

    /** The Rust engine, when the native library loaded. */
    private val rustLazy = lazy {
        if (!com.spizganed.quickbuds.protocol.RustDriver.libraryLoaded) null
        else com.spizganed.quickbuds.protocol.RustDriver(rustShell).takeIf { it.available }
    }
    private val rustEngine: com.spizganed.quickbuds.protocol.RustDriver? by rustLazy

    /** The brand of the current or last link ([Brand.detect]). */
    @Volatile private var linkBrand = Brand.OPPO

    /** The core drives every link: OPPO and Soundcore. Null only when its native library is missing. */
    private val rust: com.spizganed.quickbuds.protocol.RustDriver? get() = rustEngine

    /** The seq of the last core notice shown: a reconnect does not show it again. */
    @Volatile private var lastNoticeSeq = 0

    /** The last state the core gave on this link, to call only the listeners whose part changed. */
    @Volatile private var rustLast: org.json.JSONObject? = null
    @Volatile private var rustEq: EqState? = null
    /** The buds of this link: the saved EQ snapshot belongs to them ([EqSnapshot]). */
    @Volatile private var eqMac: String? = null

    /** One EQ preset as the bridge reads it (`core-jni` `preset`). */
    private fun presetJson(p: EqCodec.Preset): org.json.JSONObject =
        org.json.JSONObject().put("id", p.id).put("name", p.name).put("freqs", org.json.JSONArray(p.freqs))
            .put("gains", org.json.JSONArray(p.gains)).put("selected", p.selected)
            .put("tag", org.json.JSONArray(p.tag.map { it.toInt() and 0xFF }))

    /** The EQ a link starts from, as the bridge reads it (`core-jni` `EqSaved`). */
    private fun eqJson(eq: EqState): String = org.json.JSONObject()
        .put("current", eq.current ?: org.json.JSONObject.NULL)
        .put("bass", eq.bassWave ?: org.json.JSONObject.NULL)
        .put("custom", org.json.JSONArray(eq.custom.map(::presetJson))).toString()

    /** One switch, as [setFeature] writes it: game mode, Hi-Res and 3D audio have their own operations in the core. */
    private fun rustFeature(r: com.spizganed.quickbuds.protocol.RustDriver, id: Int, on: Boolean) {
        val exclusive = !ModelProfile(ModelCatalog.current(context)?.json).spatialToggle
        when {
            id == Capabilities.gameModeId(context) -> r.command("lowLatency", "on" to on)
            id == Feature.HIRES_CODEC -> {
                audioAfterRestart = true
                r.command("hires", "on" to on, "dropSpatial" to (exclusive && on && featureStates[Feature.SPATIAL_SOUND] == 1))
            }
            id == Feature.DUAL_DEVICE -> r.command("dual", "on" to on)
            else -> {
                val list = org.json.JSONArray().put(org.json.JSONArray().put(id).put(on))
                if (exclusive && on && id == Feature.SPATIAL_SOUND && featureStates[Feature.HIRES_CODEC] == 1)
                    list.put(org.json.JSONArray().put(Feature.HIRES_CODEC).put(false))
                if (id in RESTARTS) audioAfterRestart = true
                r.command("features", "list" to list)
            }
        }
    }

    private val rustShell = object : com.spizganed.quickbuds.protocol.RustDriver.Shell {
        override fun write(frame: ByteArray) {
            val t = connectedThread ?: return log("RUST: no link, frame dropped")
            t.write(frame)
        }
        override fun log(line: String) = this@BudsConnectionManager.log(line)
        override fun state(state: org.json.JSONObject) = applyRust(state)
        override fun save(key: String, value: Any?) {
            when (key) {
                "product_id" -> (value as? String)?.let { onProductId(it) }
                "model_manual" -> if (value == null) featurePrefs().edit().remove(ModelCatalog.KEY_MANUAL).apply()
                "case_level" -> (value as? Int)?.let { l -> caseKey()?.let { featurePrefs().edit().putInt(it, l).apply() } }
                else -> log("RUST: unknown setting $key")
            }
        }
        override fun ready() {
            log("RUST: init done")
            if (linkBrand != Brand.OPPO) Brand.setLast(context, linkBrand)
            handler.post { listeners.forEach { it.onReady() } }
        }
        override fun findPhone(ring: Boolean) {
            if (ring) PhoneRinger.ring(context) else PhoneRinger.stop(context)
        }
        override fun gesture(side: Int, act: Int, func: Int) {
            com.spizganed.quickbuds.ui.AssistantGesture.noteGesture(side, act, func)
        }
        override fun lidClose() {
            caseClosing = true
            val levels = linkLevels()
            handler.post { readClosedCase(levels) }
        }
        override fun silent() {
            handler.post {
                val device = lastDevice
                if (device == null || connectedThread?.cancelled != false) return@post
                val uuid = linkUuid
                log("No answer on ${uuid ?: "raw channel 15"}: trying next")
                // A link that never spoke is no connection: no count, no retry loop on the same service.
                isReady = false
                teardownLink()
                if (uuid == null) return@post
                silentUuids += uuid
                startUuidRefresh(device, attempts = 0)
                connect(device, retry = true)
            }
        }
        override fun caseUnknown() { handler.post { caseMissing = true; readCaseFromAdvert() } }
        override fun fallen() { FallAlert.notify(context) }
        override fun hearing(event: org.json.JSONObject) {
            val uid = event.optLong("uid").toInt()
            fun floats(k: String) = event.optJSONArray(k)?.let { a -> FloatArray(a.length()) { a.getDouble(it).toFloat() } } ?: FloatArray(0)
            fun bytes() = com.spizganed.quickbuds.protocol.RustDriver.unhex(event.optString("hex"))
            handler.post {
                if (event.optString("t") == "active") goldenActive = uid to goldenActive.second + 1
                listeners.forEach { l ->
                    when (event.optString("t")) {
                        "status" -> l.onGoldenStatus(event.optInt("kind"), event.optInt("status"))
                        "refused" -> l.onGoldenRefused(event.optInt("status"))
                        "earScan" -> l.onEarScan(uid, bytes())
                        "filter" -> {
                            l.onGoldenFilter(uid, event.optInt("enhance"))
                            event.optJSONObject("curves")?.let { c ->
                                val left = c.getJSONArray("left").let { a -> FloatArray(a.length()) { a.getDouble(it).toFloat() } }
                                val right = c.getJSONArray("right").let { a -> FloatArray(a.length()) { a.getDouble(it).toFloat() } }
                                l.onGoldenCurves(uid, false, c.getInt("fs"), left, right)
                            }
                        }
                        "scanCurves" -> l.onGoldenCurves(uid, true, event.optInt("fs"), floats("left"), floats("right"))
                        "active" -> l.onGoldenActive(uid, event.optString("name"),
                            event.optJSONArray("values")?.let { a -> IntArray(a.length()) { a.getInt(it) } } ?: IntArray(0))
                        "activeScan" -> l.onGoldenActiveScan(uid, bytes())
                    }
                }
            }
        }
    }

    /** The core's state into this class's fields, the saved settings and the listeners. Runs on the driver thread. */
    private fun applyRust(st: org.json.JSONObject) {
        val prev = rustLast
        rustLast = st
        fun changed(k: String) = prev == null || prev.opt(k)?.toString() != st.opt(k)?.toString()
        fun ints(k: String): List<Int?> = st.optJSONArray(k)?.let { a -> (0 until a.length()).map { if (a.isNull(it)) null else a.getInt(it) } }.orEmpty()
        fun intOrNull(k: String): Int? = if (st.isNull(k) || !st.has(k)) null else st.optInt(k)
        val calls = mutableListOf<(Listener) -> Unit>()

        if (changed("caps")) st.optJSONArray("caps")?.let { a ->
            Capabilities.save(context, (0 until a.length()).map { a.getInt(it) }.toSet())
            calls += { it.onCapabilities() }
        }

        if (changed("wearRaw")) {
            val w = ints("wearRaw").map { it ?: -1 }
            // A bud went in or out of the case, or the lid moved: the case level can change now.
            val inCase = { s: org.json.JSONObject? -> s?.optJSONArray("wearRaw")?.let { a -> (0 until a.length()).map { i -> if (i < 2) a.optInt(i, -1) in setOf(0, 4) else a.optInt(i, -1) } } }
            if (prev != null && inCase(prev) != inCase(st)) handler.post { if (caseMissing && isReady) readCaseFromAdvert(CASE_EVENT_GAP_MS) }
            calls += { it.onWearState(w.getOrElse(0) { -1 }, w.getOrElse(1) { -1 }, w.getOrElse(2) { -1 }) }
        }
        // After the wear call: a missing level means "stale" only for a bud in a closed case. So a wear change sends it again
        // while one bud has no level.
        val b = ints("battery").map { it?.takeIf { v -> v >= 0 } }
        if (changed("battery") || changed("charging") || changed("wearRaw") && (b.getOrNull(0) == null) != (b.getOrNull(1) == null)) {
            val c = st.optJSONArray("charging")
            fun ch(i: Int) = c?.optBoolean(i) ?: false
            // Core order: left, right, case. The listener's: left, case, right.
            calls += { it.onBattery(b.getOrNull(0), b.getOrNull(2), b.getOrNull(1), ch(0), ch(2), ch(1)) }
        }
        ancMode = st.optString("anc").takeIf { !st.isNull("anc") && st.has("anc") }
        tapLevel = st.optJSONArray("tap")?.optInt(0)
        if (changed("anc")) st.optString("anc").takeIf { !st.isNull("anc") }?.let { m -> calls += { it.onAncModeState(m) } }
        if (changed("ancPending")) {
            val pending = st.optString("ancPending").takeIf { !st.isNull("ancPending") && st.has("ancPending") }
            calls += { it.onAncPending(pending) }
        }
        if (changed("ancRefused") && prev != null && st.optInt("ancRefused") > prev.optInt("ancRefused")) {
            handler.post { Toast.makeText(context, R.string.anc_need_ear, Toast.LENGTH_SHORT).show() }
            calls += { it.onAncRefused() }
        }
        if (changed("writeNaks") && prev != null && st.optInt("writeNaks") > prev.optInt("writeNaks")) calls += { it.onWriteNak() }
        // Null until the buds answer the status read: the saved reply of the last link stays, so the rows stay.
        if (changed("switches")) st.optJSONObject("switches")?.let { o ->
            val map = o.keys().asSequence().associate { it.toInt() to o.getInt(it) }
            featureStates = map
            val game = Capabilities.gameModeId(context)
            calls += { l -> l.onFeatureStates(map); map[game]?.let { l.onGameModeState(it == 1) } }
        }
        if (changed("busy")) {
            val now = ints("busy").filterNotNull().toSet()
            val before = prev?.let { p -> p.optJSONArray("busy")?.let { a -> (0 until a.length()).map { a.getInt(it) }.toSet() } }.orEmpty()
            for (k in now - before) calls += { it.onSettingBusy(k, true) }
            for (k in before - now) calls += { it.onSettingBusy(k, false) }
        }
        // The core keeps its last notice across a reconnect, and [rustLast] starts over on each link: the seq tells a new one.
        if (changed("notice")) st.optJSONObject("notice")?.takeIf { it.optInt("seq") != lastNoticeSeq }?.let { n ->
            lastNoticeSeq = n.optInt("seq")
            val key = n.optInt("key")
            val kind = n.optString("kind")
            val text = toastText(key, kind)
            handler.post { Toast.makeText(context, text, Toast.LENGTH_LONG).show() }
            calls += { it.onNotice(key, kind) }
        }
        if (st.optBoolean("eqCustomRead") && changed("eqCustomRead")) Capabilities.saveEqCustomRead(context)
        if (changed("eqPresets") || changed("eq") || changed("bass") || changed("bassBands")) {
            val presets = st.optJSONArray("eqPresets")?.let { a ->
                (0 until a.length()).map { i ->
                    val p = a.getJSONObject(i)
                    fun list(k: String) = p.getJSONArray(k).let { x -> (0 until x.length()).map { x.getInt(it) } }
                    EqCodec.Preset(p.getInt("id"), p.getString("name"), list("freqs"), list("gains"), p.getBoolean("selected"),
                        list("tag").map { it.toByte() }.toByteArray())
                }
            }.orEmpty()
            val bands = ints("bassBands")
            val eq = EqState(intOrNull("eq"), intOrNull("bass"), presets, if (bands.size == 3) bands else com.spizganed.quickbuds.protocol.NO_BANDS)
            rustEq = eq
            // The EQ screen paints this snapshot before the service binds, and the next link starts from it.
            eqMac?.let { mac -> featurePrefs().edit().putString(EqSnapshot.KEY,
                EqSnapshot(mac, eq.current, eq.bassWave, eq.custom, eq.bassBands).encode()).apply() }
            calls += { it.onEqState() }
        }
        if (changed("tap")) st.optJSONArray("tap")?.let { t -> calls += { it.onTapLevel(t.getInt(0), t.getInt(1)) } }
        if (changed("volumeEnhancer") && !st.isNull("volumeEnhancer")) st.getBoolean("volumeEnhancer").let { on ->
            // The row shows it before the next read.
            featurePrefs().edit().putBoolean("volumeEnhancer", on).apply()
            calls += { it.onVolumeEnhancer(on) }
        }
        if (changed("alert")) intOrNull("alert")?.let { v -> alertVolume = v; calls += { it.onAlertVolume(v) } }
        if (changed("devices")) {
            val list = st.optJSONArray("devices")?.let { a -> (0 until a.length()).map { i ->
                // "mac|name|connected|this": a name may hold '|' itself, so the flags count from the end.
                val f = a.getString(i).split('|')
                PairedDevice(f[0], f.subList(1, maxOf(1, f.size - 2)).joinToString("|"),
                    f.getOrNull(f.size - 2) == "true", f.size >= 4 && f.last() == "true")
            } }.orEmpty()
            devices = list
            calls += { it.onDevices(list) }
        }
        if (changed("preferred")) { val m = st.optString("preferred").takeIf { !st.isNull("preferred") }; calls += { it.onPreferred(m) } }
        if (changed("firmware") && linkBrand == Brand.OPPO) st.optString("firmware").takeIf { !st.isNull("firmware") }?.let { v ->
            Capabilities.saveFirmware(context, v)
            calls += { it.onFirmware(v) }
        }
        spatialType = intOrNull("spatialType")?.also { Capabilities.saveSpatialType(context, it) }
        gameSoundType = intOrNull("gameSound")
        gameSoundTypes = ints("gameSounds").filterNotNull()
        headMotionType = intOrNull("head")
        codec = intOrNull("codec")
        codecs = ints("codecs").filterNotNull()
        if (changed("smart")) { smartLevel = st.optString("smart").takeIf { !st.isNull("smart") }; calls += { it.onSmartLevel() } }
        st.optJSONObject("holdMasks")?.let { o -> o.keys().forEach { lastHoldAncMasks[it.toInt()] = o.getInt(it) } }
        if (changed("keyfn")) st.optJSONArray("keyfn")?.let { a ->
            val entries = (0 until a.length()).map { i ->
                val f = a.getString(i).split(':').map { it.toInt() }
                KeyFunctionParser.Entry(f[0], f[1], f[2], f[3])
            }
            onKeyFunctions(KeyFunctionParser.Table(0, entries.size, entries, ByteArray(0), false))
        } else if (changed("holdMasks")) {
            // The core reads the hold cycles after the gesture table: the hold sync needs both.
            stepTouchLock()
            if (!touchLocked()) lastKeyFnTable?.let { GestureConfigStore.syncHoldFromDevice(context, it, lastHoldAncMasks) }
        }
        // Gesture writes started: no confirm yet. The read after them is in: the confirm wait starts.
        if (changed("keyfnPending")) {
            if (st.optBoolean("keyfnPending")) handler.removeCallbacks(touchLockDone) else stepTouchLock()
        }
        if (changed("fit")) st.optJSONArray("fit")?.let { f -> calls += { it.onFitResult(f.getInt(0), f.getInt(1)) } }
        if (changed("pnc")) st.optJSONArray("pnc")?.let { p ->
            val v = p.getInt(1)
            when (p.getInt(0)) {
                1 -> calls += { it.onPersonalNoiseStored(v == 1) }
                2 -> calls += { it.onPersonalNoiseAck(v) }
                3 -> calls += { it.onPersonalNoiseResult(v) }
            }
        }
        if (changed("sc")) st.optJSONObject("sc")?.takeIf { it.length() > 0 }?.let { sc ->
            Soundcore.save(context, sc)
            // The home rows, the widget buttons and the tiles read the shared switch map: game mode, LDAC (the
            // Hi-Res row) and dual connection come from Soundcore.
            val map = mapOf(Capabilities.gameModeId(context) to if (sc.optBoolean("gaming")) 1 else 0,
                Feature.HIRES_CODEC to if (sc.optBoolean("ldac")) 1 else 0,
                Feature.DUAL_DEVICE to if (sc.optBoolean("dual")) 1 else 0)
            featureStates = map
            calls += { l -> l.onSoundcore(sc); l.onFeatureStates(map); l.onGameModeState(sc.optBoolean("gaming")) }
        }
        if (calls.isNotEmpty()) handler.post { listeners.forEach { l -> calls.forEach { it(l) } } }
    }

    /** The sync engine still writes a setting. */
    val settingBusy: Boolean get() = (rustLast?.optJSONArray("busy")?.length() ?: 0) > 0

    /** The last Soundcore state on this link, or null on an OPPO link. */
    val soundcore: org.json.JSONObject? get() = rustLast?.optJSONObject("sc")
        ?.takeIf { it.length() > 0 && linkBrand == Brand.SOUNDCORE }

    /** One Soundcore setting by its state key (docs/SOUNDCORE-PROTOCOL.md). [value]: a Boolean, a number or a JSON object. */
    fun soundcoreSet(key: String, value: Any) { rust?.command("sc", "k" to key, "v" to value) }

    /** Soundcore: asks for the whole state. A write changes the core's copy at once; this shows what the buds kept ([soundcoreReads]). */
    fun soundcoreRead() { rust?.command("scRead") }
    /** How many whole states these buds sent on this link. */
    val soundcoreReads: Int get() = rustLast?.optInt("scReads") ?: 0

    /** Soundcore: the buttons go back to the factory actions. */
    fun soundcoreResetButtons() { rust?.command("scResetButtons") }

    /** Soundcore dual connection: [action] `connect`, `disconnect` or `forget` for the device [mac]. */
    fun soundcoreDevice(action: String, mac: String) { rust?.command("scDevice", "a" to action, "mac" to mac) }

    private fun log(msg: String) {
        Log.d("BudsConn", msg)
        PacketLogger.log(msg)
    }

    /** API 34 and later: the error code of a [BluetoothSocketException] that ended the try. */
    private fun logSocketError(e: Exception) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return
        val code = (e as? BluetoothSocketException)?.errorCode ?: return
        log(ConnectDiagnostics.socketErrorLine(code))
    }
}
