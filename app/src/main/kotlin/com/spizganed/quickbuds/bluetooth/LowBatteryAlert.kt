package com.spizganed.quickbuds.bluetooth

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.ToneGenerator
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.ui.MainActivity
import com.spizganed.quickbuds.ui.ThemeRes

/**
 * Settings for the low battery warning, and the two ways to warn: a notification and a sound.
 * The sound plays on the media stream, so it comes out of the earbuds that the user wears.
 * The decision (when to warn) is in [LowBatteryWarner].
 */
object LowBatteryAlert {
    const val PREF_ENABLED = "lowBattery"
    const val PREF_BUDS_AT = "lowBatteryBuds"
    const val PREF_CASE_AT = "lowBatteryCase"
    const val PREF_NOTIFY = "lowBatteryNotify"
    const val PREF_SOUND = "lowBatterySound"
    /** The picked audio file (a persisted document URI). Empty: the default tone. */
    const val PREF_SOUND_URI = "lowBatterySoundUri"
    const val DEFAULT_AT = 20
    const val MIN_AT = 5
    const val MAX_AT = 50
    const val STEP_AT = 5

    private const val CHANNEL_ID = "QuickBuds_LowBattery"
    private const val NOTIFICATION_ID = 0x4C42
    /** A long audio file stops after this time. */
    private const val MAX_PLAY_MS = 10_000L

    private val main = Handler(Looper.getMainLooper())
    private var player: MediaPlayer? = null

    private fun prefs(c: Context) = c.getSharedPreferences(ThemeRes.PREFS_NAME, Context.MODE_PRIVATE)

    fun enabled(c: Context) = prefs(c).getBoolean(PREF_ENABLED, false)
    fun budsAt(c: Context) = prefs(c).getInt(PREF_BUDS_AT, DEFAULT_AT)
    fun caseAt(c: Context) = prefs(c).getInt(PREF_CASE_AT, DEFAULT_AT)
    fun soundUri(c: Context): Uri? = prefs(c).getString(PREF_SOUND_URI, null)?.takeIf { it.isNotEmpty() }?.let(Uri::parse)

    fun hasNotificationPermission(c: Context) =
        Build.VERSION.SDK_INT < 33 || c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    /** Shows the warning the user asked for: the notification, the sound, or both. */
    fun warn(c: Context, w: LowBatteryWarner.Warning) {
        val p = prefs(c)
        if (p.getBoolean(PREF_NOTIFY, true)) notify(c, w)
        if (p.getBoolean(PREF_SOUND, false)) play(c)
    }

    private fun notify(c: Context, w: LowBatteryWarner.Warning) {
        if (!hasNotificationPermission(c)) return
        val manager = c.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, c.getString(R.string.lowbat_title), NotificationManager.IMPORTANCE_DEFAULT)
                .apply { setShowBadge(false) }
        )
        val text = c.getString(if (w.part == LowBatteryWarner.Part.BUDS) R.string.lowbat_msg_buds else R.string.lowbat_msg_case, w.level)
        val tap = PendingIntent.getActivity(
            c, 0, Intent(c, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        manager.notify(
            NOTIFICATION_ID + w.part.ordinal,
            Notification.Builder(c, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_stat_buds)
                .setContentTitle(text)
                .setContentIntent(tap)
                .setAutoCancel(true)
                .build()
        )
    }

    /** Plays the picked file, or the default tone when there is none or the file does not play. Also the preview. */
    fun play(c: Context) {
        val app = c.applicationContext
        main.post {
            stop()
            val uri = soundUri(app)
            if (uri == null) { tone(); return@post }
            try {
                val mp = MediaPlayer()
                player = mp
                mp.setAudioAttributes(
                    AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
                )
                mp.setDataSource(app, uri)
                mp.setOnPreparedListener { it.start(); main.postDelayed({ if (player === it) stop() }, MAX_PLAY_MS) }
                mp.setOnCompletionListener { if (player === it) stop() }
                mp.setOnErrorListener { it2, _, _ -> if (player === it2) stop(); tone(); true }
                mp.prepareAsync()
            } catch (e: Exception) {
                stop()
                tone()
            }
        }
    }

    private fun stop() {
        player?.let { runCatching { it.release() } }
        player = null
    }

    /** Two short beeps on the media stream. */
    private fun tone() {
        val gen = ToneGenerator(AudioManager.STREAM_MUSIC, 80)
        gen.startTone(ToneGenerator.TONE_PROP_BEEP2, 400)
        main.postDelayed({ gen.release() }, 700)
    }
}
