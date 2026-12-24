import SwiftUI

/// The page that asks a new user to verify their email address, drawn natively. The emailed link
/// opens in the phone's browser, so the app checks again when asked.
struct VerifyEmailScreen: View {
    let props: VerifyEmailProps
    @ObservedObject var navigator: NativeNavigator

    var body: some View {
        Form {
            Section {
                StatusMessage(status: props.status)
                Button("I've verified my email") { navigator.visit("/verify-email") }
                SubmitButton(navigator, "Resend verification email") { navigator.post("/verify-email") }
                FormErrors(navigator, shown: [])
            } header: {
                Heading("Verify your email address", "We've sent a verification link to \(props.email).")
            }

            Section {
                Button("Log out") {
                    navigator.forgetPages()
                    navigator.post("/logout")
                }
                .disabled(navigator.processing)
            }
        }
    }
}
