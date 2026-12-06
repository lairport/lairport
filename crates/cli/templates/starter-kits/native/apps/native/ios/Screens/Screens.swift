import SwiftUI

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Add a screen by adding a case.
//
// Alpha: the runtime that calls this lands with Lairport's native screens.

/// What a native screen can do: visit a route, send a form to one, or go back. A route that isn't
/// native opens as a web page, and Back returns here.
@MainActor
protocol NativeNavigator {
    func visit(_ url: String)
    /// Sends the form like an Inertia form: validation errors come back as `props["errors"]`.
    func post(_ url: String, _ data: [String: Any])
    func back()
}

enum Screens {
    @MainActor @ViewBuilder
    static func screen(for component: String, props: [String: Any], navigator: NativeNavigator) -> some View {
        switch component {
        case "Dashboard": DashboardScreen(props: props, navigator: navigator)
        case "auth/Login": LoginScreen(props: props, navigator: navigator)
        default: EmptyView()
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
