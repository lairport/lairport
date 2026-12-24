package app.lairport.media

import android.app.Activity
import android.content.ComponentName
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.appcompat.app.AppCompatActivity
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.datasource.HttpDataSource
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.common.util.concurrent.ListenableFuture
import java.util.UUID
import java.util.concurrent.Executor
import org.json.JSONObject

@InvokeArg
class PlayArgs {
    lateinit var url: String
    lateinit var title: String
    var artist: String? = null
    var album: String? = null
    var artwork: String? = null
}

@InvokeArg
class SeekArgs {
    var seconds: Double = 0.0
}

@TauriPlugin
class MediaPlugin(private val activity: Activity) : Plugin(activity) {
    private val main = Handler(Looper.getMainLooper())
    private val onMain = Executor { main.post(it) }

    /** The connection to the player's service, made on the first command, or for a page that listens to audio already playing. */
    private var connecting: ListenableFuture<MediaController>? = null

    /** Tells the page where playback is, about once a second while it plays. */
    private val ticks = object : Runnable {
        override fun run() {
            val player = connecting?.takeIf { it.isDone }?.get() ?: return
            if (player.isPlaying) {
                report(player, "position")
                main.postDelayed(this, 1000)
            }
        }
    }

    private val listener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            val player = connecting?.get() ?: return
            main.removeCallbacks(ticks)
            if (isPlaying) {
                report(player, "playing")
                main.postDelayed(ticks, 1000)
            } else if (player.playbackState != Player.STATE_ENDED && player.mediaItemCount > 0) {
                report(player, "paused")
            }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            val player = connecting?.get() ?: return
            if (playbackState == Player.STATE_ENDED) report(player, "ended")
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            val player = connecting?.get() ?: return
            // A phone call or another app took the audio, or the headphones were unplugged.
            if (!playWhenReady &&
                (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS ||
                    reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY)
            ) {
                report(player, "interrupted")
            }
        }

        override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) {
            val player = connecting?.get() ?: return
            // A short interruption, such as a notification sound: the player carries on after it.
            if (playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_TRANSIENT_AUDIO_FOCUS_LOSS) {
                report(player, "interrupted")
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            val player = connecting?.get() ?: return
            val status = generateSequence<Throwable>(error) { it.cause }
                .filterIsInstance<HttpDataSource.InvalidResponseCodeException>()
                .firstOrNull()?.responseCode
            val message = if (status == 401 || status == 403) {
                "The server refused the audio with $status. The player sends no session cookie, so play a signed URL."
            } else {
                "The audio could not play: ${error.message ?: error.errorCodeName}"
            }
            report(player, "error", message)
        }
    }

    @Command
    fun play(invoke: Invoke) {
        val args = invoke.parseArgs(PlayArgs::class.java)
        withPlayer(invoke) { player ->
            val metadata = MediaMetadata.Builder()
                .setTitle(args.title)
                .setArtist(args.artist)
                .setAlbumTitle(args.album)
                .setArtworkUri(args.artwork?.let { Uri.parse(it) })
                .build()
            val uri = Uri.parse(args.url)
            // The system and other media apps can read the ID, so it is not the address.
            val id = UUID.randomUUID().toString()
            val item = MediaItem.Builder()
                .setMediaId(id)
                .setUri(uri)
                // A controller's items reach the session without their address, so it travels here too.
                .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).build())
                .setMediaMetadata(metadata)
                .build()
            MediaPlaybackService.current = id to args.url
            player.setMediaItem(item)
            player.prepare()
            player.play()
            invoke.resolve()
        }
    }

    @Command
    fun pause(invoke: Invoke) {
        withItem(invoke) { player ->
            player.pause()
            invoke.resolve()
        }
    }

    @Command
    fun resume(invoke: Invoke) {
        withItem(invoke) { player ->
            // After the end, resuming plays it again from the start.
            if (player.playbackState == Player.STATE_ENDED) player.seekTo(0)
            if (player.playbackState == Player.STATE_IDLE) player.prepare()
            player.play()
            invoke.resolve()
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        withPlayer(invoke) { player ->
            val had = player.mediaItemCount > 0
            player.stop()
            player.clearMediaItems()
            main.removeCallbacks(ticks)
            if (had) report(player, "stopped")
            invoke.resolve()
        }
    }

    @Command
    fun seek(invoke: Invoke) {
        val args = invoke.parseArgs(SeekArgs::class.java)
        withItem(invoke) { player ->
            player.seekTo((args.seconds.coerceAtLeast(0.0) * 1000).toLong())
            report(player, "position")
            invoke.resolve()
        }
    }

    @Command
    fun state(invoke: Invoke) {
        withPlayer(invoke) { player -> invoke.resolve(snapshot(player)) }
    }

    /** A page that only listens hears the audio that a closed page left playing, so connect to it here. */
    @Command
    override fun registerListener(invoke: Invoke) {
        super.registerListener(invoke)
        if (MediaPlaybackService.current != null) main.post { connect() }
    }

    /** The page went away with the app, but the audio plays on in the service. */
    override fun onDestroy(activity: AppCompatActivity) {
        main.removeCallbacks(ticks)
        connecting?.let { MediaController.releaseFuture(it) }
        connecting = null
    }

    /** The connection to the player's service, made the first time. Call it on the main thread. */
    private fun connect(): ListenableFuture<MediaController> =
        connecting ?: MediaController.Builder(
            activity,
            SessionToken(activity, ComponentName(activity, MediaPlaybackService::class.java))
        ).buildAsync().also { future ->
            connecting = future
            future.addListener({
                try {
                    val player = future.get()
                    player.addListener(listener)
                    // An app that opens again finds its audio already playing.
                    if (player.isPlaying) main.postDelayed(ticks, 1000)
                } catch (_: Exception) {
                    connecting = null
                }
            }, onMain)
        }

    /** Runs `run` on the main thread with the player. */
    private fun withPlayer(invoke: Invoke, run: (MediaController) -> Unit) {
        main.post {
            val future = connect()
            future.addListener({
                val player = try {
                    future.get()
                } catch (error: Exception) {
                    return@addListener invoke.reject(
                        "The player could not start: ${error.cause?.message ?: error.message}",
                        "unavailable"
                    )
                }
                run(player)
            }, onMain)
        }
    }

    /** As `withPlayer`, refusing when nothing is playing or paused. */
    private fun withItem(invoke: Invoke, run: (MediaController) -> Unit) {
        withPlayer(invoke) { player ->
            if (player.mediaItemCount == 0) {
                invoke.reject("Nothing is playing. Start something with native.media.play() first.", "notPlaying")
            } else {
                run(player)
            }
        }
    }

    private fun report(player: Player, event: String, message: String? = null) {
        val change = snapshot(player).put("event", event)
        if (message != null) change.put("message", message)
        trigger("change", change)
    }

    private fun snapshot(player: Player): JSObject {
        val item = player.currentMediaItem
        val duration = player.duration
        return JSObject()
            .put("playing", player.isPlaying)
            .put("position", if (item == null) 0.0 else player.currentPosition / 1000.0)
            // JSONObject.NULL, because putting null removes the key, and the page expects `null`.
            .put("duration", if (item == null || duration == C.TIME_UNSET) JSONObject.NULL else duration / 1000.0)
            .put("url", MediaPlaybackService.current?.takeIf { (id, _) -> id == item?.mediaId }?.second ?: JSONObject.NULL)
    }
}
