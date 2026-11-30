package com.spizganed.quickbuds.ui

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock

/**
 * "Open app": a bud gesture opens an app that the user picks, one app for each gesture.
 *
 * On the buds the gesture is set to the voice assistant function (`0x03`). The buds then make Android send
 * `VOICE_COMMAND`, which [AssistantGestureActivity] receives once the user picks QuickBuds with "Always". The
 * intent does not say which gesture sent it, but the buds also push the gesture on the link (`0x0204 F1`,
 * [noteGesture]). The gesture of that push picks the app. A gesture set to "Voice assistant" has no app: the
 * command goes on to the normal assistant.
 */
object AssistantGesture {
    private const val PREFIX = "open_app_"
    /** The app of the earlier version: one app for every voice assistant gesture. [GestureConfigStore] moves it. */
    private const val LEGACY_KEY = "assistant_gesture_package"
    /** A gesture push this old or older does not belong to the command. */
    private const val RECENT_MS = 3000L
    /** How long the command waits for the push: the intent and the push can come in either order. */
    private const val WAIT_MS = 700L

    /** A component that handles `VOICE_COMMAND`. */
    data class Target(val packageName: String, val className: String)

    /** One gesture on one bud. */
    data class Slot(val side: GestureSide, val gesture: Gesture)

    @Volatile private var last: Slot? = null
    @Volatile private var lastAt = 0L

    private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)
    private fun key(s: Slot) = "$PREFIX${s.side.name}_${s.gesture.name}"

    /** The app of a gesture, or null: the gesture is not "Open app". */
    fun app(c: Context, side: GestureSide, gesture: Gesture): String? =
        prefs(c).getString(key(Slot(side, gesture)), null)?.takeIf { it.isNotEmpty() }

    fun setApp(c: Context, side: GestureSide, gesture: Gesture, pkg: String?) {
        prefs(c).edit().apply { if (pkg == null) remove(key(Slot(side, gesture))) else putString(key(Slot(side, gesture)), pkg) }.apply()
    }

    /** The app of the earlier version, once; it is removed after the read. */
    fun takeLegacy(c: Context): String? {
        val p = prefs(c)
        val v = p.getString(LEGACY_KEY, null)?.takeIf { it.isNotEmpty() }
        if (p.contains(LEGACY_KEY)) p.edit().remove(LEGACY_KEY).apply()
        return v
    }

    /** The gesture of a push: [side] 1 left, 2 right; [act] the reported gesture ([Gesture.reportBytes]). */
    fun slotOf(side: Int, act: Int): Slot? {
        val s = GestureSide.values().firstOrNull { it.deviceType == side } ?: return null
        val g = Gesture.values().firstOrNull { act in it.reportBytes } ?: return null
        return Slot(s, g)
    }

    /** A gesture push from the link (`RustDriver.Shell.gesture`). Only the voice assistant function counts. */
    fun noteGesture(side: Int, act: Int, func: Int) {
        if (func != GestureAction.VOICE_ASSISTANT.functionByte) return
        last = slotOf(side, act) ?: return
        lastAt = SystemClock.elapsedRealtime()
    }

    /**
     * The app for a voice command. [recent]: the gesture of the push, or null when none came (no link). With a
     * push, that gesture's app (null: the normal assistant). With none: the one app when every voice assistant
     * gesture opens that same app, else the normal assistant.
     */
    fun decide(recent: Slot?, apps: Map<Slot, String>, assistantOnly: Int): String? = when {
        recent != null -> apps[recent]
        assistantOnly == 0 && apps.values.toSet().size == 1 -> apps.values.first()
        else -> null
    }

    /** The first handler that is not [own]. Starting QuickBuds again would loop. */
    fun passOnTarget(candidates: List<Target>, own: String): Target? = candidates.firstOrNull { it.packageName != own }

    /** The app name of [packageName], or null when it is gone. */
    fun label(context: Context, packageName: String): String? = try {
        context.packageManager.getApplicationInfo(packageName, 0).loadLabel(context.packageManager).toString()
    } catch (_: PackageManager.NameNotFoundException) { null }

    /** The launchable apps, sorted by name, without QuickBuds. */
    fun launchableApps(context: Context): List<Pair<String, String>> {
        val pm = context.packageManager
        val main = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return pm.queryIntentActivities(main, 0)
            .map { it.activityInfo.packageName to it.loadLabel(pm).toString() }
            .filter { it.first != context.packageName }
            .distinctBy { it.first }
            .sortedBy { it.second.lowercase() }
    }

    /** Waits for the gesture push (at most [WAIT_MS]), opens the app or the normal assistant, then [done]. */
    fun run(activity: Activity, done: () -> Unit) {
        val start = SystemClock.elapsedRealtime()
        val handler = Handler(Looper.getMainLooper())
        fun recent(): Slot? = last.takeIf { SystemClock.elapsedRealtime() - lastAt < RECENT_MS }
        fun finish(slot: Slot?) {
            // One push answers one command: a second command needs a new push.
            last = null
            open(activity, slot)
            done()
        }
        fun poll() {
            val r = recent()
            if (r != null || SystemClock.elapsedRealtime() - start >= WAIT_MS) finish(r) else handler.postDelayed(::poll, 50)
        }
        poll()
    }

    private fun open(context: Context, slot: Slot?) {
        val pm = context.packageManager
        val apps = HashMap<Slot, String>()
        var assistantOnly = 0
        val model = GestureModel.of(context)
        for (side in GestureSide.values()) for (gesture in model.rows.keys) {
            val actions = GestureConfigStore.load(context, side, gesture)
            if (GestureAction.OPEN_APP in actions) app(context, side, gesture)?.let { apps[Slot(side, gesture)] = it }
            else if (GestureAction.VOICE_ASSISTANT in actions) assistantOnly++
        }
        decide(slot, apps, assistantOnly)?.let { pkg ->
            pm.getLaunchIntentForPackage(pkg)?.let { context.startActivity(it); return }
        }
        val handlers = pm.queryIntentActivities(Intent(Intent.ACTION_VOICE_COMMAND), 0)
            .map { Target(it.activityInfo.packageName, it.activityInfo.name) }
        val target = passOnTarget(handlers, context.packageName)
        val intent = if (target != null) {
            Intent(Intent.ACTION_VOICE_COMMAND).setComponent(ComponentName(target.packageName, target.className))
        } else Intent(Intent.ACTION_ASSIST)
        try { context.startActivity(intent) } catch (_: Exception) { }
    }
}
