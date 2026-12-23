package app.lairport.otherapp

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import android.widget.TextView
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import java.util.concurrent.ExecutionException

private const val PLAYER = "app.lairport.mediacheck"

/**
 * Asks the check app's player for control under three names: this app's own, the check app's, and
 * System UI's. A caller chooses the name it gives. First it starts the player's service with a stop
 * button, which has no answer, so check-android looks whether the audio plays on. Logs each step
 * under `OtherApp`, where check-android reads it.
 */
class MainActivity : Activity() {
    private lateinit var answers: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        answers = TextView(this).apply { setPadding(48, 160, 48, 48) }
        setContentView(answers)
        pressStop()
        for (name in listOf(packageName, PLAYER, "com.android.systemui")) ask(name)
    }

    private fun pressStop() {
        val button = Intent(Intent.ACTION_MEDIA_BUTTON)
            .setComponent(ComponentName(PLAYER, "app.lairport.media.MediaPlaybackService"))
            .putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_MEDIA_STOP))
        log(if (startService(button) == null) "stop button not sent" else "stop button sent")
    }

    private fun log(line: String) {
        Log.i("OtherApp", line)
        answers.append("$line\n")
    }

    private fun ask(name: String) {
        val token = SessionToken(this, ComponentName(PLAYER, "app.lairport.media.MediaPlaybackService"))
        val asking = MediaController.Builder(Named(this, name), token).buildAsync()
        asking.addListener({
            val answer = try {
                val player = asking.get()
                player.pause()
                "accepted, and paused ${player.mediaMetadata.title}"
            } catch (error: ExecutionException) {
                // Media3 gives this when the player turns a controller away.
                if (error.cause is SecurityException) "refused" else "failed: ${error.cause}"
            }
            log("$name $answer")
        }, { runOnUiThread(it) })
    }

    private class Named(base: Context, private val name: String) : ContextWrapper(base) {
        override fun getPackageName() = name
    }
}
