package app.lairport.microphone

import android.Manifest
import android.os.Looper
import androidx.appcompat.app.AppCompatActivity
import app.tauri.plugin.Invoke
import app.tauri.plugin.PluginManager
import com.fasterxml.jackson.databind.ObjectMapper
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Run in an app's `gen/android` with `./gradlew :tauri-plugin-lairport-microphone:testDebugUnitTest`. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], manifest = Config.NONE)
class MicrophonePluginTest {
    private val controller = Robolectric.buildActivity(AppCompatActivity::class.java)
    private val activity = controller.get()
    private val answers = mutableListOf<String>()
    private lateinit var plugin: MicrophonePlugin

    @Before
    fun openTheApp() {
        shadowOf(activity.packageManager).getInternalMutablePackageInfo(activity.packageName).requestedPermissions =
            arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA)
        activity.setTheme(androidx.appcompat.R.style.Theme_AppCompat)
        controller.create()
        PluginManager.onCreate(activity)
        plugin = MicrophonePlugin(activity)
        PluginManager.load(null, "microphone", plugin, "{}")
        controller.start().resume()
    }

    @After
    fun closeTheApp() = PluginManager.onDestroy(activity)

    private fun ask() {
        val invoke = Invoke(1, "start", 0, 1, { _, data -> answers += data }, "{}", ObjectMapper())
        plugin.start(invoke)
        shadowOf(Looper.getMainLooper()).idle()
    }

    /** Another plugin asks while this one's prompt is open, so Tauri gives it the answer. */
    private fun loseTheAnswer() = PluginManager.requestPermissions(arrayOf(Manifest.permission.CAMERA)) {}

    private fun after(milliseconds: Long) = shadowOf(Looper.getMainLooper()).idleFor(milliseconds, TimeUnit.MILLISECONDS)

    @Test
    fun `answers a call whose prompt closed without telling it`() {
        ask()
        loseTheAnswer()
        PluginManager.onPause(activity)
        PluginManager.onResume(activity)

        after(400)
        assertEquals(emptyList<String>(), answers)
        after(200)
        assertEquals(1, answers.size)
        assertTrue(answers[0], "permissionDenied" in answers[0])

        PluginManager.onResume(activity)
        after(600)
        assertEquals(1, answers.size)
    }

    @Test
    fun `answers both of two calls at once`() {
        ask()
        assertEquals(0, answers.size)
        // Android refuses the second at once, as it shows one prompt at a time.
        ask()
        assertEquals(1, answers.size)

        PluginManager.onPause(activity)
        PluginManager.onResume(activity)
        after(600)
        assertEquals(2, answers.size)
    }

    @Test
    fun `leaves a call alone while its prompt is open`() {
        ask()
        // Android makes the screen again behind the prompt.
        PluginManager.onResume(activity)
        PluginManager.onPause(activity)
        after(1000)

        assertEquals(emptyList<String>(), answers)
    }
}
