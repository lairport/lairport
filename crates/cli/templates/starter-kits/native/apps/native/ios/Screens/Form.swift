import SwiftUI

// The parts your forms are made of. Change them here to change every form.

/// A text field for one field of a form, with its validation error from the last form sent. The
/// content type picks the keyboard, hides a password, and lets a password manager fill the field in.
struct FormField: View {
    @ObservedObject private var navigator: NativeNavigator
    private let field: String
    private let label: String
    @Binding private var value: String
    private let contentType: UITextContentType?

    init(_ navigator: NativeNavigator, _ field: String, _ label: String, _ value: Binding<String>, _ contentType: UITextContentType? = nil) {
        self.navigator = navigator
        self.field = field
        self.label = label
        _value = value
        self.contentType = contentType
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            input.textContentType(contentType)
            if let error = navigator.error(field) {
                Text(error).font(.footnote).foregroundStyle(.red)
            }
        }
    }

    @ViewBuilder
    private var input: some View {
        if contentType == .password || contentType == .newPassword {
            SecureField(label, text: $value)
        } else if contentType == .username {
            // The email address, which is what the user logs in with.
            TextField(label, text: $value)
                .keyboardType(.emailAddress)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
        } else {
            TextField(label, text: $value)
        }
    }
}

/// The button that sends a form. It is off and shows progress while a form is on its way.
struct SubmitButton: View {
    @ObservedObject private var navigator: NativeNavigator
    private let label: String
    private let enabled: Bool
    private let action: () -> Void

    init(_ navigator: NativeNavigator, _ label: String, enabled: Bool = true, action: @escaping () -> Void) {
        self.navigator = navigator
        self.label = label
        self.enabled = enabled
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if navigator.processing { ProgressView() }
                Text(label)
            }
        }
        .disabled(!enabled || navigator.processing)
    }
}

/// The message a handler flashed with `.with("status", ...)`, in a section of its own, when there
/// is one.
struct StatusMessage: View {
    let status: String?

    var body: some View {
        if let status = status {
            Section {
                Label(status, systemImage: "checkmark.circle").foregroundStyle(.green)
            }
        }
    }
}
