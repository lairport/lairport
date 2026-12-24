import SwiftUI

/// The password settings page, drawn natively. It sends PUT through `_method`, a wrong password
/// shows under its field, and the fields clear once the server says "Password updated.".
struct PasswordScreen: View {
    let props: StatusProps
    @ObservedObject var navigator: NativeNavigator

    @State private var current = ""
    @State private var password = ""
    @State private var confirmation = ""

    var body: some View {
        Form {
            StatusMessage(status: props.status)

            Section {
                FormField(navigator, "current_password", "Current password", $current, .password)
                FormField(navigator, "password", "New password", $password, .newPassword)
                FormField(navigator, "password_confirmation", "Confirm password", $confirmation, .newPassword)

                SubmitButton(navigator, "Save password", enabled: !current.isEmpty && !password.isEmpty) {
                    navigator.post("/settings/password", [
                        "_method": "put", "current_password": current, "password": password, "password_confirmation": confirmation,
                    ])
                }
                FormErrors(navigator, shown: ["current_password", "password", "password_confirmation"])
            } header: {
                Text("Update password")
            }
        }
        // The same screen gets the page again after the form, so it reacts to the new props.
        .onChange(of: props.status) { status in
            if status != nil {
                current = ""
                password = ""
                confirmation = ""
            }
        }
    }
}
