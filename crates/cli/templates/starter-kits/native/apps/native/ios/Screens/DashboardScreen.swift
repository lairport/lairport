import SwiftUI

/// The Dashboard page, drawn natively. Its props come from `dashboard::show`, like the web page's.
struct DashboardScreen: View {
    let props: DashboardProps
    @ObservedObject var navigator: NativeNavigator

    var body: some View {
        List {
            Section {
                StatusMessage(status: props.status)
            } header: {
                Heading("Welcome back, \(props.auth.user.name).")
            }

            Section {
                if props.notes.isEmpty {
                    Text("You have no notes yet.").foregroundColor(.secondary)
                }
                ForEach(props.notes) { note in
                    NoteRow(title: note.title) { navigator.visit("/notes/\(note.id)") }
                }
                Button("All notes") { navigator.visit("/notes") }
            } header: {
                Heading("Latest notes", font: .headline)
            }

            Section {
                Button("Settings") { navigator.visit("/settings/profile") }
                Button("Log out", role: .destructive) {
                    // The phone keeps this page for offline, and the next user must not see it.
                    navigator.forgetPages()
                    navigator.post("/logout")
                }
                .disabled(navigator.processing)
            }
        }
    }
}
