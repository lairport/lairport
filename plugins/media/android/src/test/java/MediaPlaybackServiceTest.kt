package app.lairport.media

import android.app.Service
import android.content.ComponentName
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Looper
import android.os.Process
import android.view.KeyEvent
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.MediaNotification
import androidx.media3.session.MediaSession
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * Who can control the player. Run it in the Android project of an app with the media plugin:
 * `./gradlew :tauri-plugin-lairport-media:testDebugUnitTest`.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28, 35])
class MediaPlaybackServiceTest {
    private val service = Robolectric.buildService(MediaPlaybackService::class.java).create()
    private lateinit var session: MediaSession
    private lateinit var controller: MediaController

    @Before
    fun play() {
        session = service.get().onGetSession(caller(Process.myUid()))!!
        // Media3 runs a button as its notification's controller, which this stands in for.
        val hints = Bundle().apply { putBoolean("androidx.media3.session.MediaNotificationManager", true) }
        val connecting = MediaController.Builder(RuntimeEnvironment.getApplication(), session.token)
            .setConnectionHints(hints)
            .buildAsync()
        shadowOf(Looper.getMainLooper()).idle()
        controller = connecting.get()
        session.player.setMediaItem(MediaItem.fromUri("https://acme.com/1.mp3"))
        session.player.playWhenReady = true
    }

    @After
    fun stop() {
        controller.release()
        service.destroy()
    }

    @Test
    fun `a media button from another app does nothing`() {
        press(button())
        press(button().setData(Uri.parse("androidx.media3.session.MediaSessionImpl:/")))

        assertTrue(session.player.playWhenReady)
    }

    @Test
    fun `the notification's buttons control the player`() {
        press(notificationButton())
        assertFalse(session.player.playWhenReady)
        press(notificationButton())
        assertTrue(session.player.playWhenReady)
    }

    @Test
    fun `another app gets no session`() {
        assertNull(service.get().onGetSession(caller(Process.myUid() + 1)))
        assertNull(service.get().onGetSession(caller(-1)))
    }

    private fun press(button: Intent) {
        assertEquals(Service.START_STICKY, service.get().onStartCommand(button, 0, 1))
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun button() = Intent(Intent.ACTION_MEDIA_BUTTON)
        .setComponent(ComponentName(service.get(), MediaPlaybackService::class.java))
        .putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_MEDIA_PAUSE))

    /** The play and pause button of the notification, as Media3's own class makes it. */
    private fun notificationButton(): Intent {
        val factory = Class.forName("androidx.media3.session.DefaultActionFactory")
            .getDeclaredConstructor(Service::class.java)
            .apply { isAccessible = true }
            .newInstance(service.get()) as MediaNotification.ActionFactory
        val pressed = factory.createMediaActionPendingIntent(session, Player.COMMAND_PLAY_PAUSE.toLong())
        return shadowOf(pressed).savedIntent
    }

    private fun caller(uid: Int) =
        MediaSession.ControllerInfo.createTestOnlyControllerInfo("com.android.systemui", 1, uid, 1, 1, false, Bundle.EMPTY)
}
