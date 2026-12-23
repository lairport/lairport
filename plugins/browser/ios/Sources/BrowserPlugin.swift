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
  private weak var webview: WKWebView?

  public override func load(webview: WKWebView) {
    self.webview = webview
  }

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
      guard let presenter = self.presenter(for: invoke) else {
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

  /// The controller to present from, over whatever is on screen, such as a dialog. A call that names
  /// its webview gets that webview's screen or none, never another one.
  private func presenter(for invoke: Invoke) -> UIViewController? {
    if invoke.isContextual { return invoke.presentingViewController() }
    var presenter = manager.viewController ?? webview?.window?.rootViewController
    while let presented = presenter?.presentedViewController, !presented.isBeingDismissed {
      presenter = presented
    }
    return presenter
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
