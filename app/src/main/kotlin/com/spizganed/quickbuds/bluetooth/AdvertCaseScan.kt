package com.spizganed.quickbuds.bluetooth

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.os.Handler
import android.os.ParcelUuid
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.FastPairAdvert
import com.spizganed.quickbuds.protocol.FastPairStream

/**
 * One short BLE scan for the case level in the buds' advertisement ([FastPairAdvert]). It runs on [handler].
 * The OPPO packet must carry [productId]. The Fast Pair packet names no model, so it counts when one sender
 * alone sent it in the whole scan, or when one sender alone has the link's left and right levels ([linkLevels]).
 * One sender with both link levels ends the scan early, [EARLY_MS] after its first packet. Not with [last]: the case was just
 * closed, and the packet at the end of the scan has the newest level.
 * [onCase] gets the level once, or never.
 */
class AdvertCaseScan(
    private val adapter: BluetoothAdapter?,
    private val handler: Handler,
    private val productId: String?,
    private val log: (String) -> Unit,
    private val last: Boolean = false,
    private val linkLevels: () -> Pair<Int?, Int?>,
    private val onCase: (FastPairStream.Level) -> Unit,
) {
    private var done = false
    val running get() = !done
    private var early = false
    /** The newest case level of an OPPO packet with [productId]. */
    private var own: FastPairStream.Level? = null
    private val google = mutableMapOf<String, FastPairAdvert.Battery>()
    /** Senders of an OPPO packet already logged: a sender repeats its packet many times a second. */
    private val logged = mutableSetOf<String>()

    private val callback = object : ScanCallback() {
        override fun onScanResult(callbackType: Int, result: ScanResult) { handler.post { take(result) } }
        override fun onScanFailed(errorCode: Int) { handler.post { log("BLE ADV: scan failed $errorCode"); stop() } }
    }

    @SuppressLint("MissingPermission")
    fun start(): Boolean {
        val scanner = adapter?.bluetoothLeScanner ?: return false
        val filters = FastPairAdvert.COMPANY_IDS.map { ScanFilter.Builder().setManufacturerData(it, ByteArray(0)).build() } +
            ScanFilter.Builder().setServiceData(ParcelUuid.fromString(FastPairAdvert.SERVICE_UUID), ByteArray(0)).build()
        val settings = ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
        return try {
            scanner.startScan(filters, settings, callback)
            log("BLE ADV: scan for the case level")
            handler.postDelayed({ finish() }, SCAN_MS)
            true
        } catch (e: Exception) {
            log("BLE ADV: ${e.message ?: e.javaClass.simpleName}")
            false
        }
    }

    private fun take(r: ScanResult) {
        if (done) return
        val rec = r.scanRecord ?: return
        for (id in FastPairAdvert.COMPANY_IDS) {
            val data = rec.getManufacturerSpecificData(id) ?: continue
            val first = logged.add(r.device.address)
            if (first) log("BLE ADV: %04X %s rssi=%d".format(id, FastPairAdvert.oppoText(data), r.rssi))
            val b = FastPairAdvert.oppo(data) ?: continue
            val pid = Capabilities.productId(b.productId ?: continue)
            if (first) log("BLE ADV: product $pid L=${b.left} R=${b.right} C=${b.case}")
            if (pid == productId && b.case != null) {
                own = FastPairStream.Level(b.case, false)
                if (!last) { deliver(own!!); return }
            }
        }
        rec.getServiceData(ParcelUuid.fromString(FastPairAdvert.SERVICE_UUID))?.let { data ->
            val b = FastPairAdvert.google(data) ?: return
            if (google.put(r.device.address, b) == null) log("BLE ADV: Fast Pair ${hex(data)} rssi=${r.rssi} L=${b.left} R=${b.right} C=${b.case}")
            if (!early && !last && match(both = true) != null) { early = true; handler.postDelayed({ if (!done) match(both = true)?.let { deliver(it) } }, EARLY_MS) }
        }
    }

    /** The one Fast Pair sender with the link's levels. [both]: only when the link gave the left and the right one. */
    private fun match(both: Boolean): FastPairStream.Level? {
        val (l, r) = linkLevels()
        if (both && (l == null || r == null)) return null
        return FastPairAdvert.matchLink(google.values, l, r)?.let { FastPairStream.Level(it.case, it.caseCharging) }
    }

    /** At the end of the scan: the Fast Pair level of the one sender, or of the one sender that matches the link. */
    private fun finish() {
        if (done) return
        own?.let { return deliver(it) }
        val senders = google.values.filter { it.case != null }
        if (senders.size == 1) { deliver(FastPairStream.Level(senders[0].case, senders[0].caseCharging)); return }
        if (senders.size > 1) {
            match(both = false)?.let { log("BLE ADV: Fast Pair sender with the link's levels"); deliver(it); return }
            log("BLE ADV: ${senders.size} Fast Pair senders, none used")
        }
        stop()
    }

    private fun deliver(level: FastPairStream.Level) {
        log("BLE ADV: case ${level.level}")
        stop()
        onCase(level)
    }

    @SuppressLint("MissingPermission")
    fun stop() {
        if (done) return
        done = true
        try { adapter?.bluetoothLeScanner?.stopScan(callback) } catch (_: Exception) {}
    }

    private fun hex(b: ByteArray) = b.joinToString(" ") { "%02X".format(it) }

    private companion object {
        const val SCAN_MS = 10_000L
        /** Time for a second sender with the same levels to show up. */
        const val EARLY_MS = 2_000L
    }
}
