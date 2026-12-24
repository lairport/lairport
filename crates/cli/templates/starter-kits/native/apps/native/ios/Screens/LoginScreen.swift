import SwiftUI

/// The login page, drawn natively. It posts to the same `/login` route as the web form, so
/// validation errors and the redirect after logging in work as they do on the web.
struct LoginScreen: View {
    let props: StatusProps
    @ObservedObject var navigator: NativeNavigator

    @State private var email = ""
    @State private var password = ""
    @State private var remember = true
    @FocusState private var focus: String?

    var body: some View {
        Form {
            Section {
                StatusMessage(status: props.status)
                FormField(navigator, "email", "Email address", $email, .username, $focus, next: "password")
                FormField(navigator, "password", "Password", $password, .password, $focus) { send() }
                Toggle(isOn: $remember) {
                    // A tap on the label counts too.
                    Text("Remember me")
                        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                        .contentShape(Rectangle())
                        .onTapGesture { remember.toggle() }
                }
                .accessibilityIdentifier("remember")
            } header: {
                Heading("Log in to your account")
            }

            Section {
                SubmitButton(navigator, "Log in", enabled: ready) { send() }
                FormErrors(navigator, shown: ["email", "password"])
            }

            Section {
                Button("Forgot your password?") { navigator.visit("/forgot-password") }
                Button("Create an account") { navigator.visit("/register") }
            }
        }
    }

    private var ready: Bool { !email.isEmpty && !password.isEmpty }

    private func send() {
        if ready { navigator.post("/login", ["email": email, "password": password, "remember": remember]) }
    }
}
