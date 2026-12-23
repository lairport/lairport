package app.lairport.media

import android.app.PendingIntent
import android.content.Intent
import android.os.Process
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.util.UUID

/**
 * The player, in a foreground service so it keeps playing with the app in the background. Media3
 * shows its notification and lock-screen controls from the session, and the plugin controls it
 * through a MediaController, as the notification does.
 */
class MediaPlaybackService : MediaSessionService() {
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val player = ExoPlayer.Builder(this)
            // `true` makes the player take the audio focus: it pauses for a phone call and
            // another app's audio, and carries on after a short one.
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),
                true
            )
            // Pauses when headphones are unplugged or Bluetooth disconnects.
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setSeekBackIncrementMs(SKIP_MS)
            .setSeekForwardIncrementMs(SKIP_MS)
            .build()
        val builder = MediaSession.Builder(this, player)
            .setCallback(Callback)
            // Part of the address in the notification's intents, so no other app can guess it.
            .setId(UUID.randomUUID().toString())
        // Tapping the notification opens the app.
        packageManager.getLaunchIntentForPackage(packageName)?.let { launch ->
            builder.setSessionActivity(
                PendingIntent.getActivity(this, 0, launch, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            )
        }
        session = builder.build()
    }

    /**
     * Any app can bind to the service, which is exported for the system's controls. Media3 knows
     * System UI only by the package name a caller gives, and lets it in without asking `Callback`,
     * so other apps are refused here too.
     */
    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? =
        session.takeIf { mayControl(controllerInfo) }

    /**
     * Any app can start the service too, and Media3 runs a media button from it without knowing who
     * sent it. The notification's buttons carry the session's ID, so one without it is ignored.
     * Headphones and the lock screen reach the session through the system, not through here.
     */
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val id = session?.id
        val ours = intent?.action != Intent.ACTION_MEDIA_BUTTON || intent.data?.pathSegments?.contains(id) == true
        return super.onStartCommand(intent.takeIf { ours }, flags, startId)
    }

    /** Swiping the app away keeps the audio playing, as podcast apps do, and ends a paused player. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = session?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }

    private object Callback : MediaSession.Callback {
        override fun onConnect(
            session: MediaSession,
            controller: MediaSession.ControllerInfo
        ): MediaSession.ConnectionResult =
            if (mayControl(controller)) super.onConnect(session, controller) else MediaSession.ConnectionResult.reject()

        /**
         * A controller's items arrive without their address, which travels in the request instead.
         * The session publishes the request to the system, so it is cleared here: a signed URL is
         * for this app only.
         */
        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>
        ): ListenableFuture<MutableList<MediaItem>> {
            if (!isOwn(controller)) {
                return Futures.immediateFailedFuture(UnsupportedOperationException("Only the app itself chooses what plays."))
            }
            return Futures.immediateFuture(
                mediaItems.map { item ->
                    item.buildUpon()
                        .setUri(item.requestMetadata.mediaUri)
                        .setRequestMetadata(MediaItem.RequestMetadata.EMPTY)
                        .build()
                }.toMutableList()
            )
        }
    }

    companion object {
        /** How far the lock screen's and notification's skip buttons move. */
        const val SKIP_MS = 15_000L

        /**
         * The media ID and address of the last item played. The session shows other apps only the ID,
         * and this outlives the activity, so `state` still knows the address after it is made again.
         */
        var current: Pair<String, String>? = null

        /** By user ID, which the system vouches for. A caller chooses the package name it gives. */
        private fun isOwn(controller: MediaSession.ControllerInfo) = controller.uid == Process.myUid()

        /** This app, or one the system trusts with media, such as System UI, Bluetooth, and a watch's app. */
        @OptIn(UnstableApi::class)
        private fun mayControl(controller: MediaSession.ControllerInfo) = isOwn(controller) || controller.isTrusted
    }
}
