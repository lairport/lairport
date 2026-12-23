import StoreKit
import SwiftRs
import Tauri
import UIKit
import WebKit

class ReviewPlugin: Plugin {
  /// Asks StoreKit for the review prompt in the app's window. iOS never says whether it showed it,
  /// which it does at most three times a year and never in TestFlight, so this resolves once it
  /// was asked.
  @objc func request(_ invoke: Invoke) {
    DispatchQueue.main.async {
      let scene = UIApplication.shared.connectedScenes
        .compactMap { $0 as? UIWindowScene }
        .first { $0.activationState == .foregroundActive }
      guard let scene else { return invoke.resolve() }
      if #available(iOS 16.0, *) {
        AppStore.requestReview(in: scene)
      } else {
        SKStoreReviewController.requestReview(in: scene)
      }
      invoke.resolve()
    }
  }
}

@_cdecl("init_plugin_lairport_review")
func initPlugin() -> Plugin {
  return ReviewPlugin()
}
