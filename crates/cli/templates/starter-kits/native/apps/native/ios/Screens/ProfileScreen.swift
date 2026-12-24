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
    @FocusState private var focus: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Form {
            Section {
                FormField(navigator, "password", "Password", $password, .password, $focus) { send() }
                SubmitButton(navigator, "Delete account", enabled: !password.isEmpty, role: .destructive) { send() }
                FormErrors(navigator, shown: ["name", "email", "password"])
            } header: {
                Heading(
                    "Delete your account?",
                    "Enter your password to delete your account and all of its data. This can't be undone."
                )
            }

            Section {
                Button("Cancel", role: .cancel) { dismiss() }
            }
        }
    }

    private func send() {
        if !password.isEmpty { navigator.post("/settings/profile", ["_method": "delete", "password": password]) }
    }
}
