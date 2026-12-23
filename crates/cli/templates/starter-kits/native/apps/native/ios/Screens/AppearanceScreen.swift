import SwiftUI

/// The appearance settings page, drawn natively. The setting lives in the app rather than on the
/// server, so the screen reads and changes it through the navigator, and the web pages follow it.
struct AppearanceScreen: View {
    let props: [String: Any]
    let navigator: NativeNavigator

    @State private var theme: String

    init(props: [String: Any], navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _theme = State(initialValue: navigator.theme())
    }

    var body: some View {
        Form {
            Section {
                Picker("Appearance", selection: $theme) {
                    Text("Light").tag("light")
                    Text("Dark").tag("dark")
                    Text("System").tag("system")
                }
                .pickerStyle(.inline)
                .labelsHidden()
            } header: {
                Text("Appearance")
            } footer: {
                Text("System follows your phone's setting.")
            }
        }
        .onChange(of: theme) { navigator.setTheme($0) }
    }
}
