package app.lairport.review

import android.app.Activity
import android.util.Log
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import com.google.android.play.core.review.ReviewManagerFactory

@TauriPlugin
class ReviewPlugin(private val activity: Activity) : Plugin(activity) {
    /**
     * Asks Google Play for its review card. Play never says whether it showed the card, which it
     * skips once its quota is used up, or always for an app not installed from Play, so this
     * resolves once the flow ends either way. A phone without the Play Store resolves too: the
     * page can't fix that, and Google's guide says to carry on as normal.
     */
    @Command
    fun request(invoke: Invoke) {
        val manager = ReviewManagerFactory.create(activity)
        manager.requestReviewFlow().addOnCompleteListener { request ->
            if (!request.isSuccessful) {
                Log.i("LairportReview", "Google Play can't ask for a review here: ${request.exception?.message}")
                invoke.resolve()
                return@addOnCompleteListener
            }
            manager.launchReviewFlow(activity, request.result).addOnCompleteListener {
                invoke.resolve()
            }
        }
    }
}
