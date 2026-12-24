import SwiftUI

/// The profile settings page, drawn natively. The name and email start from the shared
/// `auth.user` prop, the save sends PATCH through `_method`, and the server's "Profile saved."
/// comes back as the `status` prop.
struct ProfileScreen: View {
    let props: AccountProps
    @ObservedObject var navigator: NativeNavigator

    @State private var name: String
    @State private var email: String
    @State private var password = ""
    @State private var confirmingDelete = false

    init(props: AccountProps, navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _name = State(initialValue: props.auth.user.name)
        _email = State(initialValue: props.auth.user.email)
    }

    var body: some View {
        Form {
            StatusMessage(status: props.status)

            Section {
                FormField(navigator, "name", "Name", $name, .name)
                FormField(navigator, "email", "Email address", $email, .username)
                SubmitButton(navigator, "Save") {
                    navigator.post("/settings/profile", ["_method": "patch", "name": name, "email": email])
                }
                FormErrors(navigator, shown: ["name", "email", "password"])
            } header: {
                Text("Profile")
            }

            if props.auth.user.email_verified_at == nil {
                Section {
                    Button("Resend the verification email") { navigator.post("/verify-email") }
                        .disabled(navigator.processing)
                } footer: {
                    Text("Your email address is unverified.")
                }
            }

            Section("Settings") {
                Button("Password") { navigator.visit("/settings/password") }
                Button("Appearance") { navigator.visit("/settings/appearance") }
            }

            Section {
                FormField(navigator, "password", "Password", $password, .password)
                Button("Delete account", role: .destructive) { confirmingDelete = true }
                    .disabled(password.isEmpty || navigator.processing)
            } header: {
                Text("Delete account")
            } footer: {
                Text("Enter your password to delete your account and all of its data.")
            }
        }
        // A destructive form asks first, as the web page's dialog does.
        .confirmationDialog("Delete your account?", isPresented: $confirmingDelete, titleVisibility: .visible) {
            Button("Delete account", role: .destructive) {
                navigator.post("/settings/profile", ["_method": "delete", "password": password])
            }
        } message: {
            Text("This can't be undone.")
        }
    }
}
