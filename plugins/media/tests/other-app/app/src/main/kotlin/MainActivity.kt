package app.lairport.otherapp

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.ContextWrapper
import android.os.Bundle
import android.util.Log
import android.widget.TextView
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import java.util.concurrent.ExecutionException

private const val PLAYER = "app.lairport.mediacheck"

/**
 * Asks the check app's player for control under three names: this app's own, the check app's, and
 * System UI's. A caller chooses the name it gives. Logs each answer under `OtherApp`, where
 * check-android reads it.
 */
class MainActivity : Activity() {
    private lateinit var answers: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        answers = TextView(this).apply { setPadding(48, 160, 48, 48) }
        setContentView(answers)
        for (name in listOf(packageName, PLAYER, "com.android.systemui")) ask(name)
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
            Log.i("OtherApp", "$name $answer")
            answers.append("$name $answer\n")
        }, { runOnUiThread(it) })
    }

    private class Named(base: Context, private val name: String) : ContextWrapper(base) {
        override fun getPackageName() = name
    }
}
