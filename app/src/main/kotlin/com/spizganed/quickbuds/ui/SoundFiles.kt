package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.widget.Toast
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.protocol.MeasuredResponse
import java.io.Writer

/** Only the files picked by the owner. No persistent grants and no names, addresses or profile IDs in CSV. */
internal class SoundFiles(private val activity: Activity, private val refresh: () -> Unit) {
    class Loaded(val trace: MeasuredResponse, val name: String?)
    class Pairing {
        var a: Loaded? = null
        var b: Loaded? = null
    }

    private val pairs = mutableMapOf<Int, Pairing>()
    fun pair(effect: Int) = pairs.getOrPut(effect) { Pairing() }
    fun reset(effect: Int) {
        if (working) return
        pairs.remove(effect)
        refresh()
    }

    // The picker can stop the Activity and clear its live curves. Capture the selected data first.
    private var pending: ((Uri) -> (() -> Unit))? = null
    private var working = false

    fun load(effect: Int, first: Boolean) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_LOCAL_ONLY, true)
        }
        pick(intent) { uri ->
            require(uri.scheme == "content")
            val trace = requireNotNull(activity.contentResolver.openInputStream(uri)).use {
                MeasuredResponse.read(it)
            }
            val name = runCatching {
                activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                    if (it.moveToFirst()) it.getString(0)?.take(80)?.replace('\n', ' ') else null
                }
            }.getOrNull()
            val loaded = Loaded(trace, name)
            val apply: () -> Unit = {
                val slots = pair(effect)
                if (first) slots.a = loaded else slots.b = loaded
            }
            apply
        }
    }

    fun save(name: String, write: (Writer) -> Unit) {
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "text/csv"
            putExtra(Intent.EXTRA_TITLE, name)
            putExtra(Intent.EXTRA_LOCAL_ONLY, true)
        }
        pick(intent) { uri ->
            require(uri.scheme == "content")
            requireNotNull(activity.contentResolver.openOutputStream(uri, "wt")).bufferedWriter().use { write(it) }
            val done: () -> Unit = {
                Toast.makeText(activity, name, Toast.LENGTH_SHORT).show()
            }
            done
        }
    }

    @Suppress("DEPRECATION")
    private fun pick(intent: Intent, job: (Uri) -> (() -> Unit)) {
        if (working || pending != null) return
        pending = job
        try {
            activity.startActivityForResult(intent, REQUEST)
        } catch (_: android.content.ActivityNotFoundException) {
            pending = null
            error()
        }
    }

    private fun error() = Toast.makeText(activity, R.string.sound_file_error, Toast.LENGTH_LONG).show()

    fun result(code: Int, uri: Uri?) {
        if (code != REQUEST) return
        val job = pending
        pending = null
        if (uri == null) return
        if (job == null) return error()
        working = true
        Thread {
            val update = runCatching { job(uri) }.getOrNull()
            activity.runOnUiThread {
                working = false
                if (!activity.isFinishing && !activity.isDestroyed) {
                    if (update == null) error() else update()
                    refresh()
                }
            }
        }.start()
    }

    private companion object { const val REQUEST = 7190 }
}
