import SwiftUI

/// The password settings page, drawn natively. It sends PUT through `_method`, wrong passwords
/// come back as `props["errors"]`, and the fields clear once the server says "Password updated.".
struct PasswordScreen: View {
    let props: [String: Any]
    let navigator: NativeNavigator

    @State private var current = ""
    @State private var password = ""
    @State private var confirmation = ""

    var body: some View {
        Form {
            if let status = props.text("status") {
                Section {
                    Label(status, systemImage: "checkmark.circle").foregroundStyle(.green)
                }
            }

            Section {
                SecureField("Current password", text: $current)
                    .textContentType(.password)
                FieldError(props, "current_password")

                SecureField("New password", text: $password)
                    .textContentType(.newPassword)
                FieldError(props, "password")

                SecureField("Confirm password", text: $confirmation)
                    .textContentType(.newPassword)

                Button("Save password") {
                    navigator.post("/settings/password", [
                        "_method": "put", "current_password": current, "password": password, "password_confirmation": confirmation,
                    ])
                }
                .disabled(current.isEmpty || password.isEmpty)
            } header: {
                Text("Update password")
            }
        }
        // The same screen gets the page again after the form, so it reacts to the new props.
        .onChange(of: props.text("status")) { status in
            if status != nil {
                current = ""
                password = ""
                confirmation = ""
            }
        }
    }
}
