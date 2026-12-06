import SwiftUI

/// The login page, drawn natively. It posts to the same `/login` route as the web form, so
/// validation errors and the redirect after logging in work as they do on the web.
struct LoginScreen: View {
    let props: [String: Any]
    let navigator: NativeNavigator

    @State private var email = ""
    @State private var password = ""
    @State private var remember = false

    var body: some View {
        Form {
            if let status = props.text("status") {
                Section { Text(status).foregroundStyle(.green) }
            }

            Section {
                TextField("Email address", text: $email)
                    .textContentType(.username)
                    .keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                error("email")

                SecureField("Password", text: $password)
                    .textContentType(.password)
                error("password")

                Toggle("Remember me", isOn: $remember)
            }

            Section {
                Button("Log in") {
                    navigator.post("/login", ["email": email, "password": password, "remember": remember])
                }
                .disabled(email.isEmpty || password.isEmpty)
            }

            Section {
                Button("Forgot your password?") { navigator.visit("/forgot-password") }
                Button("Create an account") { navigator.visit("/register") }
            }
        }
        .navigationTitle("Log in")
    }

    @ViewBuilder
    private func error(_ field: String) -> some View {
        if let message = props.text("errors", field) {
            Text(message).font(.footnote).foregroundStyle(.red)
        }
    }
}
