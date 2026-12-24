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

    var body: some View {
        Form {
            StatusMessage(status: props.status)

            Section {
                FormField(navigator, "name", "Name", $name, .name)
                FormField(navigator, "email", "Email address", $email, .username)
                FormField(navigator, "password", "Password", $password, .newPassword)
                FormField(navigator, "password_confirmation", "Confirm password", $confirmation, .newPassword)
            } header: {
                Text("Create an account")
            }

            Section {
                SubmitButton(navigator, "Create account", enabled: !name.isEmpty && !email.isEmpty && !password.isEmpty) {
                    navigator.post("/register", [
                        "name": name, "email": email, "password": password, "password_confirmation": confirmation,
                    ])
                }
                FormErrors(navigator, shown: ["name", "email", "password", "password_confirmation"])
            }

            Section {
                Button("Already have an account? Log in") { navigator.visit("/login") }
            }
        }
    }
}
