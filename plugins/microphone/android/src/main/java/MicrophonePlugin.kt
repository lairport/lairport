package app.lairport.microphone

import android.Manifest
import android.app.Activity
import android.content.Context
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.math.log10

@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone")])
class MicrophonePlugin(private val activity: Activity) : Plugin(activity) {
    private val folder: File get() = File(activity.cacheDir, "lairport-microphone").apply { mkdirs() }
    private val main = Handler(Looper.getMainLooper())
    private val audio = activity.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private var recorder: MediaRecorder? = null
    private var file: File? = null
    private var paused = false

    /** When the recording last started or resumed, and how much it had recorded before that, in ms. */
    private var since = 0L
    private var recorded = 0L

    /** A phone call, or another app that records or plays, takes the audio focus: pause, and tell the page. */
    private val focusListener = AudioManager.OnAudioFocusChangeListener { change ->
        if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
            main.post { interrupt() }
        }
    }
    private var focus: AudioFocusRequest? = null

    private val levels = object : Runnable {
        override fun run() {
            val recorder = recorder ?: return
            if (!paused) trigger("level", JSObject().put("level", level(recorder.maxAmplitude)))
            main.postDelayed(this, 100)
        }
    }

    @Command
    fun start(invoke: Invoke) {
        main.post {
            when {
                recorder != null -> invoke.reject("A recording is already running. Stop it before you start another.", "busy")
                // Without the key, iOS has no prompt text, so both phones refuse alike.
                !isPermissionDeclared("microphone") -> invoke.reject(
                    "The microphone needs a reason to show your users. Add microphone = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
                    "noReason"
                )
                getPermissionState("microphone") == PermissionState.GRANTED -> begin(invoke)
                else -> requestPermissionForAlias("microphone", invoke, "allowed")
            }
        }
    }

    @PermissionCallback
    fun allowed(invoke: Invoke) {
        if (getPermissionState("microphone") == PermissionState.GRANTED) {
            main.post { begin(invoke) }
        } else {
            invoke.reject(
                "The microphone isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
                "permissionDenied"
            )
        }
    }

    @Command
    fun pause(invoke: Invoke) {
        main.post {
            val recorder = recorder ?: return@post notRecording(invoke)
            if (!paused) {
                recorder.pause()
                stopClock()
            }
            invoke.resolve()
        }
    }

    @Command
    fun resume(invoke: Invoke) {
        main.post {
            val recorder = recorder ?: return@post notRecording(invoke)
            if (paused) {
                if (!takeFocus()) {
                    return@post invoke.reject("The microphone is still in use, such as by a phone call. Try again once it ends.", "unavailable")
                }
                recorder.resume()
                paused = false
                since = SystemClock.elapsedRealtime()
            }
            invoke.resolve()
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        main.post {
            val recorder = recorder ?: return@post notRecording(invoke)
            val file = file!!
            stopClock()
            val saved = try {
                recorder.stop()
                true
            } catch (error: RuntimeException) {
                // MediaRecorder refuses to stop a recording that has no sound yet.
                false
            }
            release()
            if (!saved) {
                file.delete()
                return@post invoke.reject("The recording was too short to save.", "tooShort")
            }
            invoke.resolve(
                JSObject()
                    .put("path", file.absolutePath)
                    .put("name", "recording-" + SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date()) + ".m4a")
                    .put("type", "audio/mp4")
                    .put("duration", recorded / 1000.0)
                    .put("size", file.length())
            )
        }
    }

    /** Android silences the microphone of an app that isn't on screen, so the recording pauses there too. */
    override fun onStop() {
        main.post { interrupt() }
    }

    override fun onDestroy() {
        recorder?.let {
            try { it.stop() } catch (_: RuntimeException) {}
            release()
        }
    }

    private fun begin(invoke: Invoke) {
        if (recorder != null) return invoke.reject("A recording is already running. Stop it before you start another.", "busy")
        val file = File(folder, UUID.randomUUID().toString() + ".m4a")
        @Suppress("DEPRECATION")
        val recorder = if (Build.VERSION.SDK_INT >= 31) MediaRecorder(activity) else MediaRecorder()
        try {
            recorder.setAudioSource(MediaRecorder.AudioSource.MIC)
            recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            recorder.setAudioChannels(1)
            recorder.setAudioSamplingRate(44100)
            recorder.setAudioEncodingBitRate(96000)
            recorder.setOutputFile(file.absolutePath)
            recorder.prepare()
            if (!takeFocus()) throw IllegalStateException("another app, or a phone call, is using it")
            recorder.start()
        } catch (error: Exception) {
            recorder.release()
            file.delete()
            giveBackFocus()
            return invoke.reject("The microphone could not start: ${error.message}", "unavailable")
        }
        this.recorder = recorder
        this.file = file
        paused = false
        recorded = 0
        since = SystemClock.elapsedRealtime()
        main.post(levels)
        invoke.resolve()
    }

    private fun interrupt() {
        val recorder = recorder ?: return
        if (paused) return
        try { recorder.pause() } catch (_: IllegalStateException) {}
        stopClock()
        trigger("interrupted", JSObject())
    }

    private fun stopClock() {
        if (!paused) recorded += SystemClock.elapsedRealtime() - since
        paused = true
    }

    private fun release() {
        main.removeCallbacks(levels)
        recorder?.release()
        recorder = null
        file = null
        giveBackFocus()
    }

    private fun takeFocus(): Boolean {
        val granted = if (Build.VERSION.SDK_INT >= 26) {
            val request = focus ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                .setOnAudioFocusChangeListener(focusListener)
                .build()
            focus = request
            audio.requestAudioFocus(request)
        } else {
            @Suppress("DEPRECATION")
            audio.requestAudioFocus(focusListener, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
        }
        return granted == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
    }

    private fun giveBackFocus() {
        if (Build.VERSION.SDK_INT >= 26) {
            focus?.let { audio.abandonAudioFocusRequest(it) }
        } else {
            @Suppress("DEPRECATION")
            audio.abandonAudioFocus(focusListener)
        }
    }

    private fun notRecording(invoke: Invoke) {
        invoke.reject("There is no recording. Start one with native.microphone.start() first.", "notRecording")
    }

    /** The loudest sound since the last reading, from silence at 0 to full scale at 1, on the 60 dB a meter shows. */
    private fun level(amplitude: Int): Double {
        if (amplitude <= 0) return 0.0
        val decibels = 20 * log10(amplitude / 32767.0)
        return ((decibels + 60) / 60).coerceIn(0.0, 1.0)
    }
}
