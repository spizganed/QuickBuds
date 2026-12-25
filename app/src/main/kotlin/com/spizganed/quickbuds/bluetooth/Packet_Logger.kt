package com.spizganed.quickbuds.bluetooth

import android.content.Context
import android.util.Log
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Packet logging foundation.
 *
 * Every TX frame, RX frame and status line in BudsConnectionManager flows
 * through its private log(), which now also calls PacketLogger.log().
 * So this single object captures the ENTIRE protocol conversation:
 *
 *   - Logcat tag "QuickBuds-Packets" for live watching:
 *         logcat | grep QuickBuds-Packets
 *   - Appends to packets.log in app-specific external storage, so the log
 *     survives app restarts and can be opened in a hex editor / text viewer.
 *   - In-memory ring buffer (getLines()) so the Dev Tools screen can
 *     display live log content without file I/O on the UI thread.
 *
 * Toggle ENABLED to false for release builds. Will later be exposed as the
 * dev-mode switch.
 */
object PacketLogger {

    var ENABLED = true

    private const val TAG = "QuickBuds-Packets"
    private const val MAX_BYTES = 512 * 1024L
    private const val MAX_BUFFER_LINES = 2000

    // Time only — the date is noise for an on-device diagnostic log.
    // Milliseconds are kept because the raw hex view needs the extra
    // precision to see event ordering; the human-readable view drops
    // them at display time (see LogDecoder).
    private val ts = SimpleDateFormat("HH:mm:ss.SSS", Locale.US)

    /** The date of the last line; a new one gets its own `DAY` line. */
    private val dayFormat = SimpleDateFormat("yyyy-MM-dd", Locale.US)
    private var day = ""

    private var logFile: File? = null

    /** In-memory ring buffer for the Dev Tools screen. */
    private val buffer = CopyOnWriteArrayList<String>()

    /** Changes on every log and clear. The buffer size stops changing at the cap, so readers compare this. */
    @Volatile
    var version = 0L
        private set

    fun init(context: Context) {
        if (logFile == null) {
            logFile = File(context.getExternalFilesDir(null), "packets.log")
            // The file goes on over app starts and days, and the lines have only the time.
            log("APP START: QuickBuds ${com.spizganed.quickbuds.ui.UpdateChecker.installed(context)}, Android ${android.os.Build.VERSION.RELEASE}")
        }
    }

    @Synchronized
    fun log(msg: String) {
        if (!ENABLED) return
        val now = Date()
        val today = dayFormat.format(now)
        if (today != day) { day = today; log("DAY $today") }
        val line = "${ts.format(now)}  $msg"
        Log.d(TAG, line)
        buffer.add(line)
        while (buffer.size > MAX_BUFFER_LINES) {
            buffer.removeAt(0)
        }
        version++
        val f = logFile ?: return
        try {
            if (f.length() > MAX_BYTES) {
                val old = oldFile(f)
                if (old.exists()) old.delete()
                f.renameTo(old)
            }
            f.appendText(line + "\n")
        } catch (e: Exception) {
            Log.w(TAG, "file write failed: ${e.message}")
        }
    }

    /** One line for an error a `catch` handles: where, the exception class and its message. */
    fun error(where: String, t: Throwable) = log("ERROR $where: ${t.javaClass.simpleName}: ${t.message}")

    /** Returns a snapshot of the in-memory log buffer (oldest-first). */
    @Synchronized
    fun getLines(): List<String> = buffer.toList()

    /** Empties the Dev tools view. The file stays, so a report sent after a clear has no gap. */
    @Synchronized
    fun clear() {
        log("LOG VIEW CLEARED")
        buffer.clear()
        // The next line writes the date again.
        day = ""
        version++
    }

    private fun oldFile(f: File) = File(f.parentFile, "packets.old.log")

    /** The last [MAX_BYTES] of the log for a report or an export, from the older half too: right after a rotation the file is almost empty. */
    @Synchronized
    fun getFileContent(): String {
        val f = logFile ?: return ""
        return try {
            val now = f.readText()
            val room = MAX_BYTES.toInt() - now.length
            val old = oldFile(f)
            if (room <= 0 || !old.exists()) now
            else old.readText().let { if (it.length <= room) it else it.takeLast(room).substringAfter('\n') } + now
        } catch (e: Exception) {
            Log.w(TAG, "file read failed: ${e.message}")
            ""
        }
    }
}
