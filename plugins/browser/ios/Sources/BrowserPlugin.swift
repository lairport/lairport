import SafariServices
import SwiftRs
import Tauri
import UIKit
import WebKit

struct OpenArgs: Decodable {
  let url: String
  /// `#rrggbb`.
  let toolbarColor: String?
  let colorScheme: String?
}

class BrowserPlugin: Plugin, SFSafariViewControllerDelegate, UIAdaptivePresentationControllerDelegate {
  /// The open page's call, resolved when the page closes. Only touched on the main thread.
  private var pending: Invoke?
  private weak var page: SFSafariViewController?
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
      self.color(page, args)
      page.presentationController?.delegate = self
      self.pending = invoke
      self.page = page
      presenter.present(page, animated: true)
    }
  }

  /// Closes the open page, answering whether it did.
  @objc func close(_ invoke: Invoke) {
    DispatchQueue.main.async {
      // UIKit ignores a dismissal while the page still slides in, so wait until it is there.
      if let page = self.page, page.isBeingPresented, let opening = page.transitionCoordinator {
        opening.animate(alongsideTransition: nil) { _ in self.dismiss(for: invoke) }
      } else {
        self.dismiss(for: invoke)
      }
    }
  }

  private func dismiss(for invoke: Invoke) {
    guard pending != nil, let page = page, !page.isBeingDismissed, let presenter = page.presentingViewController else {
      invoke.resolve(["closed": false])
      return
    }
    // From the presenter, as the page itself would only close a sheet that is open over it.
    presenter.dismiss(animated: true) {
      self.settle(page)
      invoke.resolve(["closed": true])
    }
  }

  private func color(_ page: SFSafariViewController, _ args: OpenArgs) {
    if let color = args.toolbarColor, let rgb = Int(color.dropFirst(), radix: 16) {
      let red = CGFloat(rgb >> 16 & 0xff) / 255
      let green = CGFloat(rgb >> 8 & 0xff) / 255
      let blue = CGFloat(rgb & 0xff) / 255
      page.preferredBarTintColor = UIColor(red: red, green: green, blue: blue, alpha: 1)
      // Buttons that show on the color, as Android picks them by itself.
      let brightness = 0.299 * red + 0.587 * green + 0.114 * blue
      page.preferredControlTintColor = brightness > 0.5 ? .black : .white
    }
    switch args.colorScheme {
    case "light": page.overrideUserInterfaceStyle = .light
    case "dark": page.overrideUserInterfaceStyle = .dark
    // The phone's own, as the app's window may have a theme that the page would take.
    case "system": page.overrideUserInterfaceStyle = UIScreen.main.traitCollection.userInterfaceStyle
    default: break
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
    settle(controller)
  }

  /// The user swiped the page away.
  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    settle(presentationController.presentedViewController)
  }

  /// Resolves the call that opened `controller`, once: iOS may report one closing twice, and by
  /// then another page may be open.
  private func settle(_ controller: UIViewController) {
    guard controller === page else { return }
    pending?.resolve()
    pending = nil
    page = nil
  }
}

@_cdecl("init_plugin_lairport_browser")
func initPlugin() -> Plugin {
  return BrowserPlugin()
}
