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
import androidx.appcompat.app.AppCompatActivity
import app.tauri.Logger
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.Executors
import kotlin.math.log10

private const val BUSY = "A recording is already running. Stop it before you start another."

@InvokeArg
class FolderArgs {
    /** Where the recordings are kept. */
    lateinit var folder: String
}

@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone")])
class MicrophonePlugin(private val activity: Activity) : Plugin(activity) {
    /** Shared by every activity, since Android may make a new one while the last still finishes a file. */
    companion object {
        /** Finishes recordings one at a time, so `stop` and `recordings` never work on the same file. */
        private val worker = Executors.newSingleThreadExecutor()

        /** The file being recorded to, which `recordings` leaves alone. */
        @Volatile
        private var file: File? = null
    }

    private val main = Handler(Looper.getMainLooper())
    private val audio = activity.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private var recorder: MediaRecorder? = null
    private var paused = false

    /** The calls that wait for the answer to the permission prompt. */
    private val asking = mutableSetOf<Invoke>()
    private val answerLost = Runnable { asking.toList().forEach { allowed(it) } }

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
                recorder != null -> invoke.reject(BUSY, code = "busy")
                // Without the key, iOS has no prompt text, so both phones refuse alike.
                !isPermissionDeclared("microphone") -> invoke.reject(
                    "The microphone needs a reason to show your users. Add microphone = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
                    code = "noReason"
                )
                getPermissionState("microphone") == PermissionState.GRANTED -> begin(invoke)
                else -> {
                    // This prompt closes with a resume of its own, which answers any lost call too.
                    main.removeCallbacks(answerLost)
                    asking += invoke
                    requestPermissionForAlias("microphone", invoke, "allowed")
                }
            }
        }
    }

    @PermissionCallback
    fun allowed(invoke: Invoke) {
        // Tauri gives a call that took another's callback two answers, and the first counts.
        if (!asking.remove(invoke)) return
        if (getPermissionState("microphone") == PermissionState.GRANTED) {
            main.post { begin(invoke) }
        } else {
            invoke.reject(
                "The microphone isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
                code = "permissionDenied"
            )
        }
    }

    @Command
    fun pause(invoke: Invoke) {
        main.post {
            val recorder = recorder ?: return@post notRecording(invoke)
            if (!paused) {
                recorder.pause()
                paused = true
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
                    return@post invoke.reject("The microphone is still in use, such as by a phone call. Try again once it ends.", code = "unavailable")
                }
                recorder.resume()
                paused = false
            }
            invoke.resolve()
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        main.post {
            val recorder = recorder ?: return@post notRecording(invoke)
            val file = file!!
            end(recorder)
            worker.execute {
                try {
                    if (Recordings.hasSound(file)) {
                        invoke.resolve(Recordings.details(Recordings.finish(file)))
                    } else {
                        file.delete()
                        invoke.reject("The recording was too short to save.", code = "tooShort")
                    }
                } catch (error: Throwable) {
                    invoke.reject(
                        "The recording could not be saved as an .m4a file: ${error.message}. The sound is still on the phone, and native.microphone.recordings() tries again.",
                        code = "notSaved"
                    )
                }
            }
        }
    }

    /** The finished recordings, with those that a closed app left unfinished. One that can't be finished stays, for the next call. */
    @Command
    fun recordings(invoke: Invoke) {
        val folder = File(invoke.parseArgs(FolderArgs::class.java).folder)
        worker.execute {
            for (raw in Recordings.unfinished(folder)) {
                // Read after the folder was listed, so a recording that starts meanwhile is safe.
                if (raw == file) continue
                kept(raw) { if (Recordings.hasSound(raw)) Recordings.finish(raw) else raw.delete() }
            }
            val recordings = JSArray()
            for (finished in Recordings.finished(folder)) kept(finished) { recordings.put(Recordings.details(finished)) }
            invoke.resolve(JSObject().put("recordings", recordings))
        }
    }

    /** Runs `work` on a file, so that one bad file doesn't hide the other recordings. */
    private fun kept(file: File, work: () -> Unit) {
        try {
            work()
        } catch (error: Throwable) {
            Logger.error(Logger.tags("Microphone"), "The recording ${file.name} could not be read.", error)
        }
    }

    /**
     * Answers a call whose prompt closed without telling it. Tauri keeps one permission callback for
     * the app, so another plugin that asks meanwhile, such as the camera, takes this one's. Android
     * gives the answer before the app's screen resumes. A screen that Android makes again resumes
     * for a moment behind an open prompt, so this waits, and `onPause` stops it.
     */
    override fun onResume(activity: AppCompatActivity) {
        if (asking.isNotEmpty()) main.postDelayed(answerLost, 500)
    }

    override fun onPause(activity: AppCompatActivity) = main.removeCallbacks(answerLost)

    /** Android silences the microphone of an app that isn't on screen, so the recording pauses there too. */
    override fun onStop(activity: AppCompatActivity) {
        main.post { interrupt() }
    }

    override fun onDestroy(activity: AppCompatActivity) {
        // The page that asked is gone with the screen.
        if (activity.isFinishing) asking.clear()
        recorder?.let { end(it) }
    }

    private fun begin(invoke: Invoke) {
        if (recorder != null) return invoke.reject(BUSY, code = "busy")
        val file = Recordings.next(File(invoke.parseArgs(FolderArgs::class.java).folder))
        MicrophonePlugin.file = file
        @Suppress("DEPRECATION")
        val recorder = if (Build.VERSION.SDK_INT >= 31) MediaRecorder(activity) else MediaRecorder()
        try {
            recorder.setAudioSource(MediaRecorder.AudioSource.MIC)
            recorder.setOutputFormat(MediaRecorder.OutputFormat.AAC_ADTS)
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
            MicrophonePlugin.file = null
            file.delete()
            giveBackFocus()
            return invoke.reject("The microphone could not start: ${error.message}", code = "unavailable")
        }
        this.recorder = recorder
        paused = false
        main.post(levels)
        invoke.resolve()
    }

    private fun interrupt() {
        val recorder = recorder ?: return
        if (paused) return
        try { recorder.pause() } catch (_: IllegalStateException) {}
        paused = true
        trigger("interrupted", JSObject())
    }

    private fun end(recorder: MediaRecorder) {
        main.removeCallbacks(levels)
        // MediaRecorder refuses to stop a recording that has no sound yet. The file tells.
        try { recorder.stop() } catch (_: RuntimeException) {}
        recorder.release()
        this.recorder = null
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
        invoke.reject("There is no recording. Start one with native.microphone.start() first.", code = "notRecording")
    }

    /** The loudest sound since the last reading, from silence at 0 to full scale at 1, on the 60 dB a meter shows. */
    private fun level(amplitude: Int): Double {
        if (amplitude <= 0) return 0.0
        val decibels = 20 * log10(amplitude / 32767.0)
        return ((decibels + 60) / 60).coerceIn(0.0, 1.0)
    }
}
