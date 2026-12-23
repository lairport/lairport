import SwiftRs
import Tauri
import UIKit
import WebKit

struct SharedFile: Decodable {
  let path: String
  let mimeType: String
}

struct ShareArgs: Decodable {
  var title: String?
  var text: String?
  var url: String?
  var files: [SharedFile]?
}

class SharePlugin: Plugin {
  /// Whether the sheet is open. Only touched on the main thread.
  private var open = false
  private weak var webview: WKWebView?

  public override func load(webview: WKWebView) {
    self.webview = webview
  }

  @objc func share(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ShareArgs.self)
    var items: [Any] = []
    if let text = args.text { items.append(text) }
    if let link = args.url {
      // Text that isn't a whole address, such as one with a space on iOS 16, is shared as it is.
      if let url = URL(string: link), url.scheme != nil {
        items.append(url)
      } else {
        items.append(link)
      }
    }
    items += (args.files ?? []).map { URL(fileURLWithPath: $0.path) }

    DispatchQueue.main.async {
      guard !self.open else {
        invoke.reject("The share sheet is already open.", code: "busy")
        return
      }
      guard let presenter = self.presenter(for: invoke) else {
        invoke.reject("The app has no screen to open the share sheet on.", code: "unavailable")
        return
      }

      let sheet = UIActivityViewController(activityItems: items, applicationActivities: nil)
      if let title = args.title {
        // Fills an email's subject.
        sheet.setValue(title, forKey: "subject")
      }
      sheet.completionWithItemsHandler = { _, completed, _, _ in
        self.open = false
        invoke.resolve(["shared": completed])
      }
      // On iPad the sheet is a popover, which needs somewhere to point: the middle of the screen.
      if let popover = sheet.popoverPresentationController {
        popover.sourceView = presenter.view
        popover.sourceRect = CGRect(x: presenter.view.bounds.midX, y: presenter.view.bounds.midY, width: 0, height: 0)
        popover.permittedArrowDirections = []
      }
      self.open = true
      presenter.present(sheet, animated: true)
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
}

@_cdecl("init_plugin_lairport_share")
func initPlugin() -> Plugin {
  return SharePlugin()
}
