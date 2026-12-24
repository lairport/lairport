// SPDX-License-Identifier: MIT OR Apache-2.0

package app.lairport.keyboard

import android.app.Activity
import android.os.Looper
import android.webkit.WebView
import android.widget.FrameLayout
import androidx.appcompat.app.AppCompatActivity
import app.tauri.plugin.Invoke
import app.tauri.plugin.PluginManager
import com.fasterxml.jackson.databind.ObjectMapper
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Run in an app's `gen/android` with `./gradlew :tauri-plugin-lairport-keyboard:testDebugUnitTest`. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE)
class KeyboardPluginTest {
    @Test
    fun `a page in a sheet that slides up is measured where it ends`() {
        val controller = Robolectric.buildActivity(Activity::class.java).create()
        val activity = controller.get()
        val page = WebView(activity)
        val sheet = FrameLayout(activity).apply {
            addView(page, FrameLayout.LayoutParams(200, 200).apply { topMargin = 40 })
        }
        activity.setContentView(FrameLayout(activity).apply { addView(sheet) })
        controller.start().resume().visible()
        val plugin = KeyboardPlugin(activity)
        val place = IntArray(2).also { page.getLocationInWindow(it) }

        sheet.translationY = 300f

        assertEquals(place[1], plugin.topInWindow(page))
        assertEquals(place[1] + 300, IntArray(2).also { page.getLocationInWindow(it) }[1])
    }

    @Test
    fun `follows the app to the page of a new screen`() {
        val old = Robolectric.buildActivity(AppCompatActivity::class.java).get()
        val oldPage = WebView(old)
        val plugin = KeyboardPlugin(old)
        // Tauri registers a plugin before the app has a WebView.
        PluginManager.load(null, "lairport-keyboard", plugin, "{}")
        PluginManager.onWebViewCreated(oldPage)

        // Android ends the screen and makes it again while the app runs, and Tauri gives it a new WebView.
        PluginManager.onDestroy(old)
        val page = WebView(Robolectric.buildActivity(AppCompatActivity::class.java).get())
        PluginManager.onWebViewCreated(page)
        plugin.pageLoaded(Invoke(1, "pageLoaded", 0, 1, { _, _ -> }, "{}", ObjectMapper()))
        shadowOf(Looper.getMainLooper()).idle()

        assertEquals(
            "document.documentElement.style.setProperty('--keyboard-inset', '0px')",
            shadowOf(page).lastEvaluatedJavascript
        )
        assertNull(shadowOf(oldPage).lastEvaluatedJavascript)
    }
}
