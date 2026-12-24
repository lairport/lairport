import SwiftUI

/// The page a password reset link opens, drawn natively. It sends the link's token with the new
/// password, and the redirect opens the login page. An old link shows its error under the email.
struct ResetPasswordScreen: View {
    let props: ResetPasswordProps
    @ObservedObject var navigator: NativeNavigator

    @State private var password = ""
    @State private var confirmation = ""
    @FocusState private var focus: String?

    var body: some View {
        Form {
            Section {
                // Password managers save the new password under this email.
                FormField(navigator, "email", "Email address", .constant(props.email), .username, $focus)
                    .disabled(true)
                FormField(navigator, "password", "New password", $password, .newPassword, $focus, next: "password_confirmation")
                FormField(navigator, "password_confirmation", "Confirm password", $confirmation, .newPassword, $focus) { send() }
            } header: {
                Heading("Reset password", "Enter your new password.")
            }

            Section {
                SubmitButton(navigator, "Reset password", enabled: ready) { send() }
                FormErrors(navigator, shown: ["email", "password", "password_confirmation"])
            }
        }
    }

    private var ready: Bool { !password.isEmpty && !confirmation.isEmpty }

    private func send() {
        guard ready else { return }
        navigator.post("/reset-password", [
            "token": props.token, "email": props.email, "password": password, "password_confirmation": confirmation,
        ])
    }
}
