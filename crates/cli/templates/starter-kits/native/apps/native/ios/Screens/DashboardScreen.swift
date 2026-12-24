import SwiftUI

/// The Dashboard page, drawn natively. Its props come from `dashboard::show`, like the web page's.
struct DashboardScreen: View {
    let props: AccountProps
    @ObservedObject var navigator: NativeNavigator

    var body: some View {
        List {
            Section {
                Text("Welcome back, \(props.auth.user.name).")
                    .font(.headline)
            }

            StatusMessage(status: props.status)

            Section("Account") {
                Button("Settings") { navigator.visit("/settings/profile") }
                Button("Log out", role: .destructive) { navigator.post("/logout") }
                    .disabled(navigator.processing)
            }
        }
    }
}
