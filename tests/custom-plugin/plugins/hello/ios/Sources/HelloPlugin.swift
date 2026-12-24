import SwiftRs
import SwiftUI
import Tauri
import UIKit

class GreetArgs: Decodable {
  let name: String
}

class HelloPlugin: Plugin {
  @objc public func greet(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(GreetArgs.self)
    invoke.resolve(["greeting": "Hello, \(args.name), from Swift!"])
  }

  @objc public func show(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(GreetArgs.self)
    DispatchQueue.main.async {
      guard let app = self.manager.viewController, app.presentedViewController == nil else {
        return invoke.reject("Another screen is open.")
      }
      let screen = GreetingScreen(name: args.name) {
        app.dismiss(animated: true) { invoke.resolve() }
      }
      let controller = UIHostingController(rootView: screen)
      controller.modalPresentationStyle = .fullScreen
      app.present(controller, animated: true)
    }
  }
}

@_cdecl("init_plugin_hello")
func initPlugin() -> Plugin {
  return HelloPlugin()
}
