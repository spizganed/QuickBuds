package com.spizganed.quickbuds.ui

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager

/**
 * The app that opens when a bud gesture is set to Voice assistant.
 *
 * The buds make Android send `VOICE_COMMAND`. [AssistantGestureActivity] receives it once the user
 * picks QuickBuds with "Always" in the system dialog. The chosen package is in the shared prefs;
 * an empty value means the normal assistant.
 */
object AssistantGesture {
    private const val KEY = "assistant_gesture_package"

    /** A component that handles `VOICE_COMMAND`. */
    data class Target(val packageName: String, val className: String)

    fun chosen(context: Context): String? =
        context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).getString(KEY, null)?.takeIf { it.isNotEmpty() }

    fun choose(context: Context, packageName: String?) {
        context.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE).edit().putString(KEY, packageName.orEmpty()).apply()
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

    /** Opens the chosen app, or passes the command on to the normal assistant. */
    fun run(context: Context) {
        val pm = context.packageManager
        chosen(context)?.let { pkg ->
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
