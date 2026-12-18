import SwiftUI

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Add a screen by adding a case. A component with no case opens as a web
// page, as it does in the browser.

/// What a native screen can do: visit a route, send a form to one, or go back. A route that isn't
/// native opens as a web page, and Back returns here.
@MainActor
protocol NativeNavigator {
    func visit(_ url: String)
    /// Sends the form like an Inertia form, with the method its route takes, such as `"patch"`:
    /// validation errors come back as `props["errors"]`.
    func send(_ method: String, _ url: String, _ data: [String: Any])
    func back()
}

extension NativeNavigator {
    func post(_ url: String, _ data: [String: Any]) {
        send("post", url, data)
    }
}

enum Screens {
    @MainActor
    static func screen(for component: String, props: [String: Any], navigator: NativeNavigator) -> AnyView? {
        switch component {
        case "Dashboard": return AnyView(DashboardScreen(props: props, navigator: navigator))
        case "auth/Login": return AnyView(LoginScreen(props: props, navigator: navigator))
        default: return nil
        }
    }
}

/// A prop as text, such as `props.text("auth", "user", "name")`.
extension Dictionary where Key == String, Value == Any {
    func text(_ path: String...) -> String? {
        var value: Any? = self
        for key in path {
            value = (value as? [String: Any])?[key]
        }
        return value as? String
    }
}
