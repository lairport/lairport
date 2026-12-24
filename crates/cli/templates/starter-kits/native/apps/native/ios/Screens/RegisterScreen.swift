import SwiftUI

/// The register page, drawn natively. It posts to `/register` like the web form, so a taken email
/// shows under its field, and the redirect opens the dashboard.
struct RegisterScreen: View {
    let props: StatusProps
    @ObservedObject var navigator: NativeNavigator

    @State private var name = ""
    @State private var email = ""
    @State private var password = ""
    @State private var confirmation = ""
    @FocusState private var focus: String?

    var body: some View {
        Form {
            Section {
                StatusMessage(status: props.status)
                FormField(navigator, "name", "Name", $name, .name, $focus, next: "email")
                FormField(navigator, "email", "Email address", $email, .username, $focus, next: "password")
                FormField(navigator, "password", "Password", $password, .newPassword, $focus, next: "password_confirmation")
                FormField(navigator, "password_confirmation", "Confirm password", $confirmation, .newPassword, $focus) { send() }
            } header: {
                Heading("Create an account")
            }

            Section {
                SubmitButton(navigator, "Create account", enabled: ready) { send() }
                FormErrors(navigator, shown: ["name", "email", "password", "password_confirmation"])
            }

            Section {
                Button("Already have an account? Log in") { navigator.visit("/login") }
            }
        }
    }

    private var ready: Bool { !name.isEmpty && !email.isEmpty && !password.isEmpty }

    private func send() {
        guard ready else { return }
        navigator.post("/register", [
            "name": name, "email": email, "password": password, "password_confirmation": confirmation,
        ])
    }
}
