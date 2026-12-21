import SwiftUI

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Add a screen by adding a case. A component with no case opens as a web
// page, as it does in the browser.

/// What a native screen can do: visit a route, send a form to one, or go back. A route that isn't
/// native opens as a web page, and Back returns here. A pull on a screen that scrolls loads its
/// props again, unless its rule says `pull_to_refresh = false`.
@MainActor
protocol NativeNavigator {
    func visit(_ url: String)
    /// Sends the form like an Inertia form: validation errors come back as `props["errors"]`, and
    /// a redirect opens its page. For a route that takes PATCH, PUT, or DELETE, add
    /// `"_method": "patch"`, as a Laravel form does.
    func post(_ url: String, _ data: [String: Any])
    func back()
    /// The app's Appearance setting: `light`, `dark`, or `system`.
    func theme() -> String
    /// Changes it for the whole app: the screens, the header and tab bar, and the web pages.
    func setTheme(_ theme: String)
}

enum Screens {
    @MainActor
    static func screen(for component: String, props: [String: Any], navigator: NativeNavigator) -> AnyView? {
        switch component {
        case "Dashboard": return AnyView(DashboardScreen(props: props, navigator: navigator))
        case "auth/Login": return AnyView(LoginScreen(props: props, navigator: navigator))
        case "auth/Register": return AnyView(RegisterScreen(props: props, navigator: navigator))
        case "settings/Profile": return AnyView(ProfileScreen(props: props, navigator: navigator))
        case "settings/Password": return AnyView(PasswordScreen(props: props, navigator: navigator))
        case "settings/Appearance": return AnyView(AppearanceScreen(props: props, navigator: navigator))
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

/// A field's validation error from the last form sent, such as `FieldError(props, "email")`.
struct FieldError: View {
    let message: String?

    init(_ props: [String: Any], _ field: String) {
        message = props.text("errors", field)
    }

    var body: some View {
        if let message = message {
            Text(message).font(.footnote).foregroundStyle(.red)
        }
    }
}
