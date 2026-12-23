import SwiftUI

/// The register page, drawn natively. It posts to `/register` like the web form, so a taken email
/// comes back as `props["errors"]`, and the redirect opens the dashboard.
struct RegisterScreen: View {
    let props: [String: Any]
    let navigator: NativeNavigator

    @State private var name = ""
    @State private var email = ""
    @State private var password = ""
    @State private var confirmation = ""

    var body: some View {
        Form {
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

                SecureField("Password", text: $password)
                    .textContentType(.newPassword)
                FieldError(props, "password")

                SecureField("Confirm password", text: $confirmation)
                    .textContentType(.newPassword)
            } header: {
                Text("Create an account")
            }

            Section {
                Button("Create account") {
                    navigator.post("/register", [
                        "name": name, "email": email, "password": password, "password_confirmation": confirmation,
                    ])
                }
                .disabled(name.isEmpty || email.isEmpty || password.isEmpty)
            }

            Section {
                Button("Already have an account? Log in") { navigator.visit("/login") }
            }
        }
    }
}
