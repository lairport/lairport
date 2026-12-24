package app.lairport.media

import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import android.os.Bundle
import android.os.Looper
import android.os.Process
import androidx.appcompat.app.AppCompatActivity
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import com.fasterxml.jackson.core.JsonParser
import com.fasterxml.jackson.databind.DeserializationContext
import com.fasterxml.jackson.databind.JsonDeserializer
import com.fasterxml.jackson.databind.ObjectMapper
import com.fasterxml.jackson.databind.module.SimpleModule
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Run in an app's `gen/android` with `./gradlew :tauri-plugin-lairport-media:testDebugUnitTest`. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class MediaPluginTest {
    private val app = RuntimeEnvironment.getApplication()
    private val service = Robolectric.buildService(MediaPlaybackService::class.java).create()
    private val controller = Robolectric.buildActivity(AppCompatActivity::class.java)
    private val activity = controller.get()
    private val plugin = MediaPlugin(activity)
    private lateinit var session: MediaSession

    @Before
    fun offerTheService() {
        activity.setTheme(androidx.appcompat.R.style.Theme_AppCompat)
        controller.create()
        val name = ComponentName(app, MediaPlaybackService::class.java)
        val intent = Intent(MediaSessionService.SERVICE_INTERFACE)
        shadowOf(app.packageManager).addServiceIfNotPresent(name)
        shadowOf(app.packageManager).addIntentFilterForService(name, IntentFilter(MediaSessionService.SERVICE_INTERFACE))
        shadowOf(app).setComponentNameAndServiceForBindService(name, service.get().onBind(intent))
        val own = MediaSession.ControllerInfo.createTestOnlyControllerInfo(
            app.packageName, 1, Process.myUid(), 1, 1, false, Bundle.EMPTY
        )
        session = service.get().onGetSession(own)!!
    }

    @After
    fun stop() {
        plugin.onDestroy(activity)
        MediaPlaybackService.current = null
        service.destroy()
    }

    @Test
    fun `a page that only listens hears the audio a closed page left playing`() {
        MediaPlaybackService.current = "1" to "https://acme.com/1.mp3"

        listen()

        assertEquals(1, connected())
    }

    @Test
    fun `listening starts no player when nothing has played`() {
        listen()

        assertEquals(0, connected())
    }

    @Test
    fun `lets go of the player when the screen closes`() {
        MediaPlaybackService.current = "1" to "https://acme.com/1.mp3"
        listen()

        plugin.onDestroy(activity)
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(0, connected())
    }

    /** The plugin's own connections, without the one that Media3 makes for its notification. */
    private fun connected() = session.connectedControllers.count { !session.isMediaNotificationController(it) }

    private fun listen() {
        val json = ObjectMapper().registerModule(
            SimpleModule().addDeserializer(Channel::class.java, object : JsonDeserializer<Channel>() {
                override fun deserialize(parser: JsonParser, context: DeserializationContext) =
                    Channel(1, {}, ObjectMapper()).also { parser.text }
            })
        )
        plugin.registerListener(
            Invoke(1, "registerListener", 1, 2, { _, _ -> }, """{ "event": "change", "handler": "__CHANNEL__:1" }""", json)
        )
        shadowOf(Looper.getMainLooper()).idle()
    }
}
