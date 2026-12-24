package com.spizganed.quickbuds.ui

import android.app.Activity
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import com.spizganed.quickbuds.R
import com.spizganed.quickbuds.protocol.SoundcoreHearId
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.PI
import kotlin.math.min
import kotlin.math.sin

/**
 * The Soundcore HearID test, a bottom sheet. The buds go into the test mode (`hearIdTest`), the phone plays each
 * tone on one ear at the full media volume, and the person answers heard or not ([SoundcoreHearId]). Left ear, then
 * right ear; then the result goes to the buds (`hearId`) and the media volume goes back. Closing the sheet stops it.
 */
class SoundcoreHearIdSheet(
    private val activity: Activity,
    /** The link is up: a test starts only then. */
    private val connected: () -> Boolean,
    private val set: (String, Any) -> Unit,
) {

    private val sheet = BottomSheetDialog(activity)
    private val audio = activity.getSystemService(AudioManager::class.java)
    private var track: AudioTrack? = null
    private var volumeBefore = -1
    private var test = SoundcoreHearId()
    /** 0 left, 1 right; -1 while no test runs. */
    private var ear = -1
    private var left = IntArray(0)
    private var warnedLoud = false

    private fun s(res: Int) = activity.getString(res)

    fun show() {
        sheet.title(s(R.string.golden_test_title))
            .message(s(R.string.sc_hearid_prepare))
            .dismissOnSelect(false)
            .confirm(s(R.string.golden_start)) { start() }
            .cancel(s(R.string.dialog_close)) { sheet.close() }
            .onDismiss { abort() }
            .show()
    }

    private fun start() {
        if (!connected()) return stop(R.string.dual_not_connected)
        if (volumeBefore < 0) {
            volumeBefore = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC), 0)
        }
        set("hearIdTest", true)
        warnedLoud = false
        ear = 0
        test = SoundcoreHearId()
        step()
    }

    private fun step() {
        sheet.title(s(if (ear == 0) R.string.golden_left else R.string.golden_right))
            .message(if (test.level >= LOUD && !warnedLoud) s(R.string.golden_loud).also { warnedLoud = true }
                else activity.getString(R.string.sc_hearid_step, test.index + 1, SoundcoreHearId.ORDER.size))
            .confirm(s(R.string.sc_hearid_yes)) { answer(true) }
            .items(listOf(BottomSheetDialog.Item(s(R.string.sc_hearid_no), false) { answer(false) }))
        play(test.frequency, test.level)
    }

    private fun answer(heard: Boolean) {
        if (ear < 0) return
        if (heard) test.heard() else test.notHeard()
        if (!test.done) return step()
        if (test.varies) return stop(R.string.sc_hearid_vary)
        if (ear == 0) {
            left = test.bandThresholds()
            ear = 1
            warnedLoud = false
            test = SoundcoreHearId()
            return step()
        }
        finish(test.bandThresholds())
    }

    private fun finish(right: IntArray) {
        end()
        val (l, r) = SoundcoreHearId.gains(left, right)
        set("hearId", JSONObject().put("left", JSONArray(l.toList())).put("right", JSONArray(r.toList()))
            .put("time", System.currentTimeMillis() / 1000))
        sheet.title(s(R.string.golden_saved)).message(s(R.string.golden_saved_msg)).items(emptyList())
            .confirm(s(R.string.gesture_done)) { sheet.close() }
    }

    private fun stop(reason: Int) {
        end()
        sheet.title(s(R.string.golden_stopped)).message(s(reason)).items(emptyList())
            .confirm(s(R.string.golden_again)) { start() }
    }

    /** Ends a running test: the tone, the test mode and the media volume. */
    private fun end() {
        stopTone()
        if (ear >= 0) set("hearIdTest", false)
        ear = -1
        if (volumeBefore >= 0) audio.setStreamVolume(AudioManager.STREAM_MUSIC, volumeBefore, 0)
        volumeBefore = -1
    }

    private fun abort() = end()

    /** The screen stops: the test ends and the sheet closes. */
    fun close() { end(); sheet.close() }

    /** The link dropped: a running test stops, as its writes cannot reach the buds. */
    fun linkLost() { if (ear >= 0) stop(R.string.dual_not_connected) }

    /** Two beeps of 300 ms in each 1 s loop, on the ear under test. */
    private fun play(hz: Int, level: Int) {
        stopTone()
        val pcm = beeps(hz, SoundcoreHearId.amplitude(level), ear)
        track = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
            .setAudioFormat(AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_FLOAT).setSampleRate(RATE)
                .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build())
            .setTransferMode(AudioTrack.MODE_STATIC)
            .setBufferSizeInBytes(pcm.size * 4)
            .build().apply {
                write(pcm, 0, pcm.size, AudioTrack.WRITE_BLOCKING)
                setLoopPoints(0, pcm.size / 2, -1)
                play()
            }
    }

    private fun stopTone() {
        track?.run { runCatching { stop() }; release() }
        track = null
    }

    internal companion object {
        const val RATE = 48_000
        /** From this level the sheet warns once that the tone is loud. */
        const val LOUD = 70

        /** One 1 s loop, interleaved stereo: beeps at 0 and 500 ms, 300 ms long, 10 ms fades; the other ear silent. */
        fun beeps(hz: Int, amplitude: Float, ear: Int): FloatArray {
            val out = FloatArray(RATE * 2)
            val len = RATE * 300 / 1000
            val fade = RATE * 10 / 1000
            for (start in intArrayOf(0, RATE / 2)) for (i in 0 until len) {
                val env = min(1.0, min(i, len - 1 - i) / fade.toDouble())
                out[(start + i) * 2 + ear] = (sin(2 * PI * hz * i / RATE) * env * amplitude).toFloat()
            }
            return out
        }
    }
}
