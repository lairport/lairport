// SPDX-License-Identifier: MIT OR Apache-2.0

package app.lairport.keyboard

import android.app.Activity
import android.webkit.WebView
import android.widget.FrameLayout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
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
}
