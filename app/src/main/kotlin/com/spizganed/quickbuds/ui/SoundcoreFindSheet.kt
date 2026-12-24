package com.spizganed.quickbuds.ui

import android.app.Activity
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import com.spizganed.quickbuds.R
import kotlin.math.PI
import kotlin.math.min
import kotlin.math.sin

/**
 * Find my earbuds for Soundcore buds. The buds have no locator command: the Soundcore app plays the sound
 * from the phone over A2DP (capture 2026-11-24, Space A40). This sheet does the same: beeps on the left, the
 * right or both stereo channels. The beeps get louder each second, and the media volume is at its maximum
 * while they play. Closing the sheet stops the beeps and sets the media volume back.
 */
class SoundcoreFindSheet(private val activity: Activity) {

    private val sheet = BottomSheetDialog(activity)
    private val audio = activity.getSystemService(AudioManager::class.java)
    private var track: AudioTrack? = null
    /** The choice that plays: [LEFT], [RIGHT], [BOTH], or -1 for none. */
    private var side = -1
    /** The media volume before the beeps started, or -1. */
    private var volumeBefore = -1

    fun show() {
        sheet.title(activity.getString(R.string.find_title))
            .message(activity.getString(R.string.sc_find_hint))
            .dismissOnSelect(false)
            .cancel(activity.getString(R.string.dialog_close)) { sheet.close() }
            .onDismiss { stop() }
        render()
        sheet.show()
    }

    /** The screen is gone for good: stop the beeps now. A screen lock keeps them playing. */
    fun close() { stop(); sheet.close() }

    private fun render() {
        sheet.items(listOf(R.string.gesture_bud_left, R.string.gesture_bud_right, R.string.sc_find_both).mapIndexed { i, label ->
            BottomSheetDialog.Item(activity.getString(label), side == i) { play(i) }
        })
        sheet.confirm(activity.getString(R.string.find_stop)) { stop(); render() }
    }

    private fun play(s: Int) {
        stopTrack()
        if (volumeBefore < 0) {
            volumeBefore = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC), 0)
        }
        val pcm = beeps(s)
        val frames = pcm.size / 2
        track = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
            .setAudioFormat(AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(RATE)
                .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build())
            .setTransferMode(AudioTrack.MODE_STATIC)
            .setBufferSizeInBytes(pcm.size * 2)
            .build().apply {
                write(pcm, 0, pcm.size)
                // The steps play once; then the last second, at full level, repeats.
                setLoopPoints(frames - RATE, frames, -1)
                play()
            }
        side = s
        render()
    }

    private fun stopTrack() {
        track?.run { runCatching { stop() }; release() }
        track = null
        side = -1
    }

    private fun stop() {
        stopTrack()
        if (volumeBefore >= 0) audio.setStreamVolume(AudioManager.STREAM_MUSIC, volumeBefore, 0)
        volumeBefore = -1
    }

    internal companion object {
        const val LEFT = 0
        const val RIGHT = 1
        const val BOTH = 2
        const val RATE = 48_000
        const val HZ = 2_400.0
        /** The level of each second, then the last level stays. */
        val STEPS = doubleArrayOf(0.15, 0.25, 0.4, 0.6, 0.8, 1.0)

        /** One second for each step: 3 beeps of 120 ms with 80 ms gaps, then silence. Interleaved stereo. */
        fun beeps(side: Int): ShortArray {
            val out = ShortArray(STEPS.size * RATE * 2)
            val channels = if (side == BOTH) listOf(0, 1) else listOf(side)
            val beep = RATE * 120 / 1000
            val period = RATE * 200 / 1000
            val fade = RATE * 5 / 1000
            for ((s, level) in STEPS.withIndex()) for (b in 0 until 3) for (i in 0 until beep) {
                val env = min(1.0, min(i, beep - 1 - i) / fade.toDouble())
                val v = (sin(2 * PI * HZ * i / RATE) * env * 0.9 * level * Short.MAX_VALUE).toInt().toShort()
                for (c in channels) out[(s * RATE + b * period + i) * 2 + c] = v
            }
            return out
        }
    }
}
