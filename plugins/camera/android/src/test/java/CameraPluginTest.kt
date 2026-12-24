package app.lairport.camera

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

/** Run in an app's `gen/android` with `./gradlew :tauri-plugin-lairport-camera:testDebugUnitTest`. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], manifest = Config.NONE)
class CameraPluginTest {
    private val controller = Robolectric.buildActivity(AppCompatActivity::class.java)
    private val activity = controller.get()
    private val answers = mutableListOf<String>()
    private lateinit var plugin: CameraPlugin

    @Before
    fun openTheApp() {
        shadowOf(activity.packageManager).getInternalMutablePackageInfo(activity.packageName).requestedPermissions =
            arrayOf(Manifest.permission.CAMERA, Manifest.permission.RECORD_AUDIO)
        activity.setTheme(androidx.appcompat.R.style.Theme_AppCompat)
        controller.create()
        PluginManager.onCreate(activity)
        plugin = CameraPlugin(activity)
        PluginManager.load(null, "camera", plugin, "{}")
        controller.start().resume()
    }

    @After
    fun closeTheApp() = PluginManager.onDestroy(activity)

    private fun ask(): Invoke {
        val invoke = Invoke(1, "requestPermissions", 0, 1, { _, data -> answers += data }, "{}", ObjectMapper())
        plugin.requestPermissions(invoke)
        return invoke
    }

    /** Another plugin asks. While this one's prompt is open, Tauri gives that plugin its answer. */
    private fun anotherPluginAsks() = PluginManager.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO)) {}

    private fun after(milliseconds: Long) = shadowOf(Looper.getMainLooper()).idleFor(milliseconds, TimeUnit.MILLISECONDS)

    @Test
    fun `answers a call whose prompt closed without telling it`() {
        ask()
        anotherPluginAsks()
        PluginManager.onPause(activity)
        shadowOf(activity.application).grantPermissions(Manifest.permission.CAMERA)
        PluginManager.onResume(activity)

        after(400)
        assertEquals(emptyList<String>(), answers)
        after(200)
        assertEquals(listOf("""{"camera":"granted"}"""), answers)

        PluginManager.onResume(activity)
        after(600)
        assertEquals(1, answers.size)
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

    @Test
    fun `answers a call once when Tauri gives it two answers`() {
        val invoke = ask()
        plugin.cameraAnswered(invoke)
        plugin.cameraAnswered(invoke)

        assertEquals(1, answers.size)
    }

    // Android shows one prompt at a time, and refuses the second at once. The README says what each call does.
    @Test
    fun `resolves the state unchanged while another plugin's prompt is open`() {
        anotherPluginAsks()
        ask()

        assertEquals(listOf("""{"camera":"prompt"}"""), answers)
    }

    @Test
    fun `refuses a photo and a video while another plugin's prompt is open`() {
        anotherPluginAsks()
        plugin.takePhoto(Invoke(1, "takePhoto", 0, 1, { _, data -> answers += data }, "{}", ObjectMapper()))
        plugin.recordVideo(Invoke(2, "recordVideo", 0, 1, { _, data -> answers += data }, "{}", ObjectMapper()))

        assertEquals(2, answers.size)
        answers.forEach { assertTrue(it, "permissionDenied" in it) }
    }
}
