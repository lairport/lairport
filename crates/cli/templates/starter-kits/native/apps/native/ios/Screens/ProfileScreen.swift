import SwiftUI

/// The profile settings page, drawn natively. The name and email start from the shared
/// `auth.user` prop, the save sends PATCH through `_method`, and the server's "Profile saved."
/// comes back as the `status` prop.
struct ProfileScreen: View {
    let props: [String: Any]
    let navigator: NativeNavigator

    @State private var name: String
    @State private var email: String
    @State private var password = ""
    @State private var confirmingDelete = false

    init(props: [String: Any], navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _name = State(initialValue: props.text("auth", "user", "name") ?? "")
        _email = State(initialValue: props.text("auth", "user", "email") ?? "")
    }

    var body: some View {
        Form {
            if let status = props.text("status") {
                Section {
                    Label(status, systemImage: "checkmark.circle").foregroundStyle(.green)
                }
            }

            Section {
                TextField("Name", text: $name)
                    .textContentType(.name)
                FieldError(props, "name")

                TextField("Email address", text: $email)
                    .textContentType(.username)
                    .keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                FieldError(props, "email")

                Button("Save") {
                    navigator.post("/settings/profile", ["_method": "patch", "name": name, "email": email])
                }
            } header: {
                Text("Profile")
            } footer: {
                if props.text("auth", "user", "email_verified_at") == nil {
                    Text("Your email address is unverified.")
                }
            }

            if props.text("auth", "user", "email_verified_at") == nil {
                Section {
                    Button("Resend the verification email") { navigator.post("/verify-email", [:]) }
                }
            }

            Section("Settings") {
                Button("Password") { navigator.visit("/settings/password") }
                Button("Appearance") { navigator.visit("/settings/appearance") }
            }

            Section {
                SecureField("Password", text: $password)
                    .textContentType(.password)
                FieldError(props, "password")

                Button("Delete account", role: .destructive) { confirmingDelete = true }
                    .disabled(password.isEmpty)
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
