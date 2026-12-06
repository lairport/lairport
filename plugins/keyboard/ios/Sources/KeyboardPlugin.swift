import SwiftRs
import Tauri
import UIKit
import WebKit

struct AccessoryBarArgs: Decodable {
  let visible: Bool
}

class KeyboardPlugin: Plugin {
  private weak var webView: WKWebView?
  private var open = false
  private var height = 0
  private var covers = 0
  /// The WebView's text view class before the accessory bar was hidden, to put it back.
  private var withAccessoryBar: AnyClass?

  public override func load(webview: WKWebView) {
    webView = webview
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(frameChanged(_:)), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
    center.addObserver(
      self, selector: #selector(willHide(_:)), name: UIResponder.keyboardWillHideNotification, object: nil)
  }

  @objc func frameChanged(_ notification: Notification) {
    guard let webView = webView, let window = webView.window,
      let frame = (notification.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue
    else { return }
    let keyboard = window.convert(frame, from: nil)
    // A floating or undocked iPad keyboard, or one sliding off screen, covers nothing.
    guard keyboard.minY < window.bounds.maxY, keyboard.maxY >= window.bounds.maxY else {
      return report(open: false, height: 0, covers: 0)
    }
    let page = webView.convert(webView.bounds, to: window)
    report(open: true, height: Int(keyboard.height), covers: Int(max(0, page.maxY - keyboard.minY)))
  }

  @objc func willHide(_ notification: Notification) {
    report(open: false, height: 0, covers: 0)
  }

  /// Sets --keyboard-inset, since the keyboard lies over the page on iOS, and tells listeners.
  private func report(open: Bool, height: Int, covers: Int) {
    guard open != self.open || height != self.height || covers != self.covers else { return }
    self.open = open
    self.height = height
    self.covers = covers
    webView?.evaluateJavaScript(
      "document.documentElement.style.setProperty('--keyboard-inset', '\(covers)px')", completionHandler: nil)
    trigger("change", data: ["open": open, "height": height])
  }

  @objc func hide(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.webView?.endEditing(true)
      invoke.resolve()
    }
  }

  @objc func accessoryBar(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(AccessoryBarArgs.self)
    DispatchQueue.main.async {
      self.showAccessoryBar(args.visible)
      invoke.resolve()
    }
  }

  // WKWebView asks its text view for the bar of arrows and Done above the keyboard. To hide it,
  // the text view becomes a subclass whose inputAccessoryView is nil; to show it, its class again.
  private func showAccessoryBar(_ visible: Bool) {
    guard
      let content = webView?.scrollView.subviews.first(where: {
        String(describing: type(of: $0)).hasPrefix("WKContent")
      }), let current = object_getClass(content)
    else { return }
    let name = "LairportNoAccessoryBar"

    if visible {
      if let original = withAccessoryBar, NSStringFromClass(current) == name {
        object_setClass(content, original)
      }
    } else if NSStringFromClass(current) != name {
      withAccessoryBar = current
      var subclass: AnyClass? = NSClassFromString(name)
      if subclass == nil, let made = objc_allocateClassPair(current, name, 0) {
        let selector = #selector(getter: UIResponder.inputAccessoryView)
        let none: @convention(block) (AnyObject) -> AnyObject? = { _ in nil }
        if let method = class_getInstanceMethod(UIResponder.self, selector) {
          class_addMethod(made, selector, imp_implementationWithBlock(none), method_getTypeEncoding(method))
        }
        objc_registerClassPair(made)
        subclass = made
      }
      if let subclass = subclass {
        object_setClass(content, subclass)
      }
    }
    content.reloadInputViews()
  }
}

@_cdecl("init_plugin_keyboard")
func initPlugin() -> Plugin {
  return KeyboardPlugin()
}
