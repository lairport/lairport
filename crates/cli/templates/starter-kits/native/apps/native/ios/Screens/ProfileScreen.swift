import SwiftUI

/// The profile settings page, drawn natively. The name and email start from the shared
/// `auth.user` prop, the save sends PATCH through `_method`, and the server's "Profile saved."
/// comes back as the `status` prop.
struct ProfileScreen: View {
    let props: AccountProps
    @ObservedObject var navigator: NativeNavigator

    @State private var name: String
    @State private var email: String
    @State private var deleting = false
    @FocusState private var focus: String?

    init(props: AccountProps, navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _name = State(initialValue: props.auth.user.name)
        _email = State(initialValue: props.auth.user.email)
    }

    var body: some View {
        Form {
            Section {
                StatusMessage(status: props.status)
                FormField(navigator, "name", "Name", $name, .name, $focus, next: "email")
                FormField(navigator, "email", "Email address", $email, .username, $focus) { save() }
                SubmitButton(navigator, "Save") { save() }
                FormErrors(navigator, shown: ["name", "email", "password"])
            } header: {
                Heading("Profile")
            }

            if props.auth.user.email_verified_at == nil {
                Section {
                    Button("Resend the verification email") { navigator.post("/verify-email") }
                        .disabled(navigator.processing)
                } footer: {
                    Text("Your email address is unverified.")
                }
            }

            Section {
                Button("Password") { navigator.visit("/settings/password") }
                Button("Appearance") { navigator.visit("/settings/appearance") }
                Button("Log out", role: .destructive) {
                    // The phone keeps the dashboard for offline, and the next user must not see it.
                    navigator.forgetPages()
                    navigator.post("/logout")
                }
                .disabled(navigator.processing)
            }

            Section {
                Button("Delete account", role: .destructive) { deleting = true }
                    .disabled(navigator.processing)
            } footer: {
                Text("Delete your account and all of its data.")
            }
        }
        .sheet(isPresented: $deleting) { DeleteAccountSheet(navigator: navigator) }
    }

    private func save() {
        navigator.post("/settings/profile", ["_method": "patch", "name": name, "email": email])
    }
}

/// Asks for the password first, as the web page's dialog does, and shows here when it is wrong.
private struct DeleteAccountSheet: View {
    @ObservedObject var navigator: NativeNavigator

    @State private var password = ""
    // The navigator keeps the last form's errors and failure, which can be from before this sheet opened.
    @State private var sent = false
    @FocusState private var focus: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Form {
            Section {
                FormField(navigator, "password", "Password", $password, .password, $focus, showError: sent) { send() }
                SubmitButton(navigator, "Delete account", enabled: !password.isEmpty, role: .destructive) { send() }
                if sent {
                    FormErrors(navigator, shown: ["name", "email", "password"])
                    FormFailure(navigator)
                }
            } header: {
                Heading(
                    "Delete your account?",
                    "Enter your password to delete your account and all of its data. This can't be undone."
                )
            }

            Section {
                Button("Cancel", role: .cancel) { dismiss() }
                    .disabled(navigator.processing)
            }
        }
        // Closing the sheet would not stop a form on its way.
        .interactiveDismissDisabled(navigator.processing)
    }

    private func send() {
        guard !password.isEmpty else { return }
        sent = true
        // Without this, a form that gets no answer would show the error of the one before it.
        navigator.clearErrors()
        navigator.post("/settings/profile", ["_method": "delete", "password": password])
    }
}
