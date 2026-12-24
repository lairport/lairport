// SPDX-License-Identifier: MIT OR Apache-2.0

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
  /// Where the keyboard is, or is going, on screen. Nil while it covers nothing.
  private var keyboardFrame: CGRect?
  private var layout: [NSKeyValueObservation] = []
  /// The WebView's text view class before the accessory bar was hidden, to put it back.
  private var withAccessoryBar: AnyClass?

  public override func load(webview: WKWebView) {
    webView = webview
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(frameChanged(_:)), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
    center.addObserver(
      self, selector: #selector(frameChanged(_:)), name: UIResponder.keyboardDidChangeFrameNotification, object: nil)
    center.addObserver(
      self, selector: #selector(willHide(_:)), name: UIResponder.keyboardWillHideNotification, object: nil)
    // The app may resize the WebView after the keyboard's notification, as when its tab bar makes
    // room. Auto Layout sets the center and bounds rather than the frame.
    layout = [
      webview.observe(\.frame) { [weak self] _, _ in self?.measureAfterLayout() },
      webview.observe(\.bounds) { [weak self] _, _ in self?.measureAfterLayout() },
      webview.observe(\.center) { [weak self] _, _ in self?.measureAfterLayout() },
    ]
  }

  @objc func frameChanged(_ notification: Notification) {
    guard
      let frame = (notification.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue
    else { return }
    keyboardFrame = frame
    measure()
  }

  /// Waits for the layout under way, since its center and bounds change one after the other.
  private func measureAfterLayout() {
    guard keyboardFrame != nil else { return }
    DispatchQueue.main.async { self.measure() }
  }

  private func measure() {
    guard let frame = keyboardFrame, let webView = webView, let window = webView.window else { return }
    let keyboard = window.convert(frame, from: nil)
    // A floating or undocked iPad keyboard, or one sliding off screen, covers nothing.
    guard keyboard.minY < window.bounds.maxY, keyboard.maxY >= window.bounds.maxY else {
      keyboardFrame = nil
      return report(open: false, height: 0, covers: 0)
    }
    let page = webView.convert(webView.bounds, to: window)
    report(open: true, height: Int(keyboard.height), covers: Int(max(0, page.maxY - keyboard.minY)))
  }

  @objc func willHide(_ notification: Notification) {
    keyboardFrame = nil
    report(open: false, height: 0, covers: 0)
  }

  /// Sets --keyboard-inset, since the keyboard lies over the page on iOS, and tells listeners.
  private func report(open: Bool, height: Int, covers: Int) {
    if covers != self.covers {
      self.covers = covers
      setInset()
    }
    guard open != self.open || height != self.height else { return }
    self.open = open
    self.height = height
    trigger("change", data: ["open": open, "height": height])
  }

  /// `covers` counts from the WebView's bottom, and a page without viewport-fit=cover ends above the
  /// home indicator and starts below the status bar, so the page works out how much of it that is.
  private func setInset() {
    guard let webView = webView else { return }
    let height = Int(webView.bounds.height)
    let top = Int(webView.safeAreaInsets.top)
    let script = """
      (() => {
        const root = document.documentElement;
        const top = root.clientHeight >= \(height) - 1 ? 0 : \(top);
        const covers = Math.max(0, top + root.clientHeight - (\(height) - \(covers)));
        root.style.setProperty('--keyboard-inset', covers + 'px');
      })()
      """
    webView.evaluateJavaScript(script, completionHandler: nil)
  }

  /// A new document starts without --keyboard-inset. Only the plugin's Rust calls this.
  @objc func pageLoaded(_ invoke: Invoke) {
    DispatchQueue.main.async {
      self.setInset()
      invoke.resolve()
    }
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
    // By its class or one made from it, since a hidden bar leaves the text view in the subclass.
    guard
      let contentView = NSClassFromString("WKContentView"),
      let content = webView?.scrollView.subviews.first(where: { $0.isKind(of: contentView) }),
      let current = object_getClass(content)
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

@_cdecl("init_plugin_lairport_keyboard")
func initPlugin() -> Plugin {
  return KeyboardPlugin()
}
