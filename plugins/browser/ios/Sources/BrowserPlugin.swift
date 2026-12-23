import SafariServices
import SwiftRs
import Tauri
import UIKit
import WebKit

struct OpenArgs: Decodable {
  let url: String
}

class BrowserPlugin: Plugin, SFSafariViewControllerDelegate {
  /// The open page's call, resolved when the user closes it. Only touched on the main thread.
  private var pending: Invoke?

  @objc func open(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(OpenArgs.self)
    guard let url = URL(string: args.url), ["http", "https"].contains(url.scheme?.lowercased()) else {
      invoke.reject("The in-app browser opens http and https pages, not \"\(args.url)\".", code: "notAllowed")
      return
    }

    DispatchQueue.main.async {
      guard self.pending == nil else {
        invoke.reject("The in-app browser is already open.", code: "busy")
        return
      }
      var presenter = self.manager.viewController
      while let presented = presenter?.presentedViewController, !presented.isBeingDismissed {
        presenter = presented
      }
      guard let presenter = presenter else {
        invoke.reject("The app has no screen to open the in-app browser on.", code: "unavailable")
        return
      }

      let page = SFSafariViewController(url: url)
      page.delegate = self
      page.dismissButtonStyle = .done
      self.pending = invoke
      presenter.present(page, animated: true)
    }
  }

  func safariViewControllerDidFinish(_ controller: SFSafariViewController) {
    pending?.resolve()
    pending = nil
  }
}

@_cdecl("init_plugin_browser")
func initPlugin() -> Plugin {
  return BrowserPlugin()
}
