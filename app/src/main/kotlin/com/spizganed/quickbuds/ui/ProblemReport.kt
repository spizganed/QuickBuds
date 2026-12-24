package com.spizganed.quickbuds.ui

import android.bluetooth.BluetoothManager
import android.content.Context
import android.os.Build
import android.provider.Settings
import com.spizganed.quickbuds.bluetooth.BudsService
import com.spizganed.quickbuds.bluetooth.PacketLogger
import com.spizganed.quickbuds.protocol.Capabilities
import com.spizganed.quickbuds.protocol.ModelCatalog
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * The problem report, filled by [ReportActivity]: JSON to the report Worker (report-worker/). The desktop app does
 * the same (desktop-tauri/src/report.rs).
 */
object ProblemReport {

    private const val WORKER = "https://quickbuds-report.spizganed.workers.dev/report"

    /** One report. [categories] are [CATEGORIES] values; [log] is null when the person turned it off. */
    class Report(val model: String, val categories: List<String>, val description: String, val log: String?, val crash: Boolean)

    /** [ThemeRes.style] by index, with the names the desktop app uses. */
    private val STYLES = listOf("quickbuds", "pixel", "material", "glass")

    /** The Category options, in the Worker's own words (it drops any other value, report-worker/src/index.js). */
    val CATEGORIES = listOf("UI", "Lag", "Connection", "Feature not working", "Battery", "Other")

    /**
     * The log's first line: phone, Android, QuickBuds, buds model and firmware. The second: the settings that explain a
     * report (the background service, report 388, and the app style). Exported logs start with them too.
     */
    fun header(c: Context): String {
        val p = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
        val model = ModelCatalog.reportModel(c)?.second ?: p.getString(ModelCatalog.KEY_DEVICE_NAME, null) ?: "unknown buds"
        // A Soundcore link has no OPPO product id or firmware value: the saved ones belong to the last OPPO buds.
        val sc = com.spizganed.quickbuds.protocol.Soundcore.state(c)?.takeIf { com.spizganed.quickbuds.protocol.Soundcore.active(c) }
        val id = sc?.optString("model") ?: Capabilities.productId(c) ?: "?"
        val fw = sc?.optJSONArray("firmware")?.let { a -> (0 until a.length()).joinToString("/") { a.getString(it) } }
            ?: Capabilities.firmware(c) ?: "?"
        return "QuickBuds ${UpdateChecker.installed(c)} | ${Build.MANUFACTURER} ${Build.MODEL} | " +
            "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) | $model ($id) firmware $fw\n" +
            "Settings: background service ${if (BudsService.backgroundAllowed(c)) "on" else "off"} | style ${STYLES[ThemeRes.style(c)]}"
    }

    /**
     * The log as sent: header, the packet log, this app's logcat warnings and errors, then [crash] (a crash report,
     * or ""). Logcat shows misbehaviour the packet log misses, crash or not.
     */
    fun log(c: Context, crash: String = ""): String =
        filtered(c, header(c) + "\n" + PacketLogger.getFileContent()) + scrub(c, appLog() + crash)

    /**
     * The log as Dev tools › Export saves it: the header and the packet log, with the same scrubbing as a sent
     * report. The file in the app's private folder stays raw.
     */
    fun export(c: Context): String = filtered(c, header(c) + "\n" + PacketLogger.getFileContent())

    /**
     * [text] as it may leave the phone: no Bluetooth addresses, no name of this phone, no names of the other paired
     * devices. The Dev tools export and the long-press copy both use it.
     */
    fun filtered(c: Context, text: String): String =
        scrub(c, text.lines().joinToString("\n") { dropDeviceBytes(dropDeviceNames(it)) })

    /** [text] without Bluetooth addresses or this phone's name. */
    fun scrub(c: Context, text: String): String {
        var t = MAC.replace(text, "XX:XX:XX:XX:XX:XX")
        for (name in phoneNames(c)) t = t.replace(name, "[this phone]")
        return t
    }

    /**
     * The last 100 warnings and errors of this process, without the renderer's noise. An app reads its own logcat
     * without a permission. The crash handler calls it too: the next launch is a new process with a new log.
     */
    fun appLog(): String {
        val out = runCatching {
            ProcessBuilder("logcat", "-d", "-t", "100", "--pid=${android.os.Process.myPid()}", "HWUI:S", "*:W")
                .redirectErrorStream(true).start().inputStream.bufferedReader().readLines()
                .filterNot { it.startsWith("---------") }.joinToString("\n").trim()
        }.getOrDefault("")
        return if (out.isEmpty()) "" else "\n\nLOGCAT (warnings and errors):\n$out"
    }

    /**
     * A packet line whose bytes hold device addresses and names (OPPO-PROTOCOL.md §19 device list and device manager:
     * `0x8112`, `0x0429`, `0x8132`, push `0x0204` sub `06` and `F2`) keeps only its header.
     */
    private fun dropDeviceNames(line: String): String {
        val at = line.indexOf("DEVICES:")
        return if (at < 0) line else line.substring(0, at) + "DEVICES: [device names removed]"
    }

    /** The size of a frame's length field: 7 bits in each byte, the high bit set while more follow (OPPO-PROTOCOL.md §2). */
    private fun lengthBytes(frame: List<Int>): Int? {
        for (i in 1 until minOf(frame.size, 4)) if (frame[i] and 0x80 == 0) return i
        return null
    }

    internal fun dropDeviceBytes(line: String): String {
        val sc = maxOf(line.indexOf(": 08 EE 00 00 00 "), line.indexOf(": 09 FF 00 00 01 "))
        if (sc >= 0) return dropSoundcoreDeviceBytes(line, sc)
        val at = line.indexOf(": AA ")
        if (at < 0) return line
        val b = line.substring(at + 2).split(' ').mapNotNull { it.toIntOrNull(16) }
        val lenBytes = lengthBytes(b) ?: return line
        val head = 8 + lenBytes
        if (b.size <= head) return line
        val cmd = b[head - 5] or (b[head - 4] shl 8)
        val push = cmd == 0x0204 && (b[head] == 0x06 || b[head] == 0xF2)
        if (cmd !in DEVICE_CMDS && !push) return line
        return line.substring(0, at + 2) + b.take(head).joinToString(" ") { "%02X".format(it) } + " [device data removed]"
    }

    /** `0x812F`, a batch reply, can hold the device list; each answer is also a line of its own. `0x040B` is realme Link's device action: `01 <MAC> <action>`. */
    private val DEVICE_CMDS = setOf(0x8112, 0x0429, 0x8132, 0x040B, 0x812F)

    /**
     * A Soundcore frame (SOUNDCORE-PROTOCOL.md section 2: direction 5 bytes, command 2, length 2) with device data keeps
     * its 9-byte header: the device list `0b 01` and connect, disconnect, forget `0b 82`, `0b 81`, `0b 83` (an address).
     */
    private fun dropSoundcoreDeviceBytes(line: String, at: Int): String {
        val b = line.substring(at + 2).split(' ').mapNotNull { it.toIntOrNull(16) }
        if (b.size <= 9 || b[5] != 0x0B || b[6] !in setOf(0x01, 0x81, 0x82, 0x83)) return line
        return line.substring(0, at + 2) + b.take(9).joinToString(" ") { "%02X".format(it) } + " [device data removed]"
    }

    private val MAC = Regex("(?i)\\b([0-9a-f]{2}[:-]){5}[0-9a-f]{2}\\b")

    /** This phone's own names: the device name and the Bluetooth name (null without the permission). */
    @android.annotation.SuppressLint("MissingPermission") // runCatching below handles the SecurityException
    private fun phoneNames(c: Context): List<String> = listOfNotNull(
        runCatching { Settings.Global.getString(c.contentResolver, Settings.Global.DEVICE_NAME) }.getOrNull(),
        runCatching { c.getSystemService(BluetoothManager::class.java)?.adapter?.name }.getOrNull()
    ).filter { it.length >= 3 }.distinct()

    /** [r] as the person reads it before Send: one block per field, the log last. */
    fun preview(r: Report): String = listOfNotNull(
        "Model:\n${r.model}",
        r.categories.takeIf { it.isNotEmpty() }?.let { "Category:\n" + it.joinToString(", ") },
        "Description:\n${r.description}",
        r.log?.let { "Log:\n$it" }
    ).joinToString("\n\n")

    /**
     * Posts [r] to the Worker. Network thread only. Returns (sent, the Worker's answer text when it refused the report).
     */
    fun send(c: Context, r: Report): Pair<Boolean, String?> {
        val json = JSONObject()
            .put("app", "QuickBuds ${UpdateChecker.installed(c)} Android")
            .put("model", r.model)
            .put("categories", JSONArray(r.categories))
            .put("description", r.description)
            .put("log", r.log ?: JSONObject.NULL)
            .put("crash", r.crash)
            .put("id", UsagePing.appId(c))
        return try {
            val (code, text) = post(WORKER, json.toString())
            if (code != 200) PacketLogger.log("REPORT: worker answered $code")
            val message = runCatching { JSONObject(text).getString("message") }.getOrNull()
            (code == 200) to message.takeIf { code != 200 }
        } catch (e: IOException) {
            PacketLogger.error("report send", e)
            false to null
        }
    }

    /** The answer code and body. Throws [IOException] without a connection. */
    private fun post(url: String, body: String): Pair<Int, String> {
        val conn = URL(url).openConnection() as HttpURLConnection
        try {
            conn.requestMethod = "POST"
            conn.doOutput = true
            conn.connectTimeout = 15_000
            conn.readTimeout = 15_000
            conn.setRequestProperty("Content-Type", "application/json; charset=UTF-8")
            conn.outputStream.use { it.write(body.toByteArray()) }
            val code = conn.responseCode
            val text = (if (code < 400) conn.inputStream else conn.errorStream)?.bufferedReader()?.use { it.readText() }.orEmpty()
            return code to text
        } finally {
            conn.disconnect()
        }
    }
}
