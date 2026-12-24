import SwiftUI

/// The login page, drawn natively. It posts to the same `/login` route as the web form, so
/// validation errors and the redirect after logging in work as they do on the web.
struct LoginScreen: View {
    let props: StatusProps
    @ObservedObject var navigator: NativeNavigator

    @State private var email = ""
    @State private var password = ""
    @State private var remember = true

    var body: some View {
        Form {
            StatusMessage(status: props.status)

            Section {
                FormField(navigator, "email", "Email address", $email, .username)
                FormField(navigator, "password", "Password", $password, .password)
                Toggle("Remember me", isOn: $remember)
            } header: {
                Text("Log in to your account")
            }

            Section {
                SubmitButton(navigator, "Log in", enabled: !email.isEmpty && !password.isEmpty) {
                    navigator.post("/login", ["email": email, "password": password, "remember": remember])
                }
                FormErrors(navigator, shown: ["email", "password"])
            }

            Section {
                Button("Forgot your password?") { navigator.visit("/forgot-password") }
                Button("Create an account") { navigator.visit("/register") }
            }
        }
    }
}
