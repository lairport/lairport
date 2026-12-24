import SwiftUI

// The parts your screens are made of. Change them here to change every screen.

/// A screen's title, with a line of text under it when you give one. Use it as the `header` of the
/// first section. VoiceOver users jump from one heading to the next.
struct Heading: View {
    private let text: String
    private let detail: String?

    init(_ text: String, _ detail: String? = nil) {
        self.text = text
        self.detail = detail
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(text)
                .font(.title2.bold())
                .foregroundColor(.primary)
                .accessibilityAddTraits(.isHeader)
            if let detail = detail {
                Text(detail).font(.subheadline).foregroundColor(.secondary)
            }
        }
        // A section draws its header in capitals, and can cut large text to one line.
        .textCase(nil)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.bottom, 8)
    }
}

/// A text field for one field of a form, with its validation error from the last form sent. The
/// content type picks the keyboard, hides a password, and lets a password manager fill the field in.
/// The keyboard's Next key moves to the field that `next` names. Without `next`, the key is Done, and
/// runs `onDone`, which sends the form.
struct FormField: View {
    @ObservedObject private var navigator: NativeNavigator
    private let field: String
    private let label: String
    @Binding private var value: String
    private let contentType: UITextContentType?
    private let focus: FocusState<String?>.Binding
    private let next: String?
    private let onDone: () -> Void

    init(
        _ navigator: NativeNavigator, _ field: String, _ label: String, _ value: Binding<String>,
        _ contentType: UITextContentType?, _ focus: FocusState<String?>.Binding, next: String? = nil,
        onDone: @escaping () -> Void = {}
    ) {
        self.navigator = navigator
        self.field = field
        self.label = label
        _value = value
        self.contentType = contentType
        self.focus = focus
        self.next = next
        self.onDone = onDone
    }

    var body: some View {
        let error = navigator.error(field)
        // VoiceOver reads the label and the error with the field, so it skips the two texts.
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.subheadline).foregroundColor(.secondary).accessibilityHidden(true)
            input
                .textContentType(contentType)
                .focused(focus, equals: field)
                .submitLabel(next == nil ? .done : .next)
                .onSubmit {
                    focus.wrappedValue = next
                    if next == nil { onDone() }
                }
                .accessibilityLabel(error.map { "\(label), \($0)" } ?? label)
                .accessibilityIdentifier(field)
            if let error = error {
                Text(error).font(.footnote).foregroundColor(.red).accessibilityHidden(true)
            }
        }
        // A tap on the label counts too, which makes the field at least 44 points high.
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(Rectangle())
        .onTapGesture { focus.wrappedValue = field }
    }

    @ViewBuilder
    private var input: some View {
        if contentType == .password || contentType == .newPassword {
            SecureField("", text: $value)
        } else if contentType == .username {
            // The email address, which is what the user logs in with.
            TextField("", text: $value)
                .keyboardType(.emailAddress)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
        } else {
            TextField("", text: $value)
        }
    }
}

/// The button that sends a form. It is off and shows progress while a form is on its way.
struct SubmitButton: View {
    @ObservedObject private var navigator: NativeNavigator
    private let label: String
    private let enabled: Bool
    private let role: ButtonRole?
    private let action: () -> Void

    init(
        _ navigator: NativeNavigator, _ label: String, enabled: Bool = true, role: ButtonRole? = nil,
        action: @escaping () -> Void
    ) {
        self.navigator = navigator
        self.label = label
        self.enabled = enabled
        self.role = role
        self.action = action
    }

    var body: some View {
        Button(role: role, action: action) {
            HStack(spacing: 8) {
                if navigator.processing { ProgressView() }
                Text(label)
            }
        }
        .disabled(!enabled || navigator.processing)
        .accessibilityIdentifier("submit")
    }
}

/// The message a handler flashed with `.with("status", ...)`, when there is one. Put it first in the
/// section under the heading.
struct StatusMessage: View {
    let status: String?

    var body: some View {
        if let status = status {
            Label {
                Text(status)
            } icon: {
                Image(systemName: "checkmark.circle").foregroundColor(.green).accessibilityHidden(true)
            }
        }
    }
}
