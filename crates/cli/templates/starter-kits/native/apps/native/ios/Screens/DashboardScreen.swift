import SwiftUI

/// The Dashboard page, drawn natively. Its props come from `dashboard::show`, like the web page's.
struct DashboardScreen: View {
    let props: [String: Any]
    let navigator: NativeNavigator

    var body: some View {
        List {
            Section {
                Text("Welcome back, \(props.text("auth", "user", "name") ?? "there").")
                    .font(.headline)
            }

            if let status = props.text("status") {
                Section {
                    Label(status, systemImage: "checkmark.circle")
                        .foregroundStyle(.green)
                }
            }

            Section("Account") {
                Button("Settings") { navigator.visit("/settings/profile") }
                Button("Log out", role: .destructive) { navigator.post("/logout", [:]) }
            }
        }
        .navigationTitle("Dashboard")
    }
}
