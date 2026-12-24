import SwiftUI

/// The password settings page, drawn natively. It sends PUT through `_method`, a wrong password
/// shows under its field, and the fields clear once the server has changed the password.
struct PasswordScreen: View {
    let props: AccountProps
    @ObservedObject var navigator: NativeNavigator

    @State private var current = ""
    @State private var password = ""
    @State private var confirmation = ""
    @FocusState private var focus: String?

    var body: some View {
        Form {
            Section {
                StatusMessage(status: props.status)
                FormField(navigator, "current_password", "Current password", $current, .password, $focus, next: "password")
                FormField(navigator, "password", "New password", $password, .newPassword, $focus, next: "password_confirmation")
                FormField(navigator, "password_confirmation", "Confirm password", $confirmation, .newPassword, $focus) { send() }
                SubmitButton(navigator, "Save password", enabled: ready) { send() }
                FormErrors(navigator, shown: ["current_password", "password", "password_confirmation"])
            } header: {
                Heading("Update password")
            }
        }
        // The same screen gets the page again after the form. The status is the same text each time,
        // but the user's `updated_at` changes with every new password.
        .onChange(of: props.auth.user.updated_at) { _ in
            current = ""
            password = ""
            confirmation = ""
        }
    }

    private var ready: Bool { !current.isEmpty && !password.isEmpty }

    private func send() {
        guard ready else { return }
        navigator.post("/settings/password", [
            "_method": "put", "current_password": current, "password": password, "password_confirmation": confirmation,
        ])
    }
}
