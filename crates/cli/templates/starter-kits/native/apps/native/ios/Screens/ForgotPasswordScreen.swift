import SwiftUI

/// The forgot password page, drawn natively. It posts to `/forgot-password` like the web form, and
/// the server gives the same answer whether or not the email has an account.
struct ForgotPasswordScreen: View {
    let props: StatusProps
    @ObservedObject var navigator: NativeNavigator

    @State private var email = ""
    @FocusState private var focus: String?

    var body: some View {
        Form {
            Section {
                StatusMessage(status: props.status)
                FormField(navigator, "email", "Email address", $email, .username, $focus) { send() }
            } header: {
                Heading("Forgot password", "Enter your email to receive a password reset link.")
            }

            Section {
                SubmitButton(navigator, "Email password reset link", enabled: ready) { send() }
                FormErrors(navigator, shown: ["email"])
            }

            Section {
                Button("Return to log in") { navigator.visit("/login") }
            }
        }
    }

    private var ready: Bool { !email.isEmpty }

    private func send() {
        if ready { navigator.post("/forgot-password", ["email": email]) }
    }
}
