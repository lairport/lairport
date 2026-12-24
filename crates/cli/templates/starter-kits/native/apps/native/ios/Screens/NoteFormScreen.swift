import SwiftUI

/// The form for a note, drawn natively. It writes a new note, or changes the one in its props.
struct NoteFormScreen: View {
    let props: NoteFormProps
    @ObservedObject var navigator: NativeNavigator

    @State private var title: String
    @State private var text: String
    @FocusState private var focus: String?

    init(props: NoteFormProps, navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _title = State(initialValue: props.note?.title ?? "")
        _text = State(initialValue: props.note?.body ?? "")
    }

    var body: some View {
        Form {
            Section {
                FormField(navigator, "title", "Title", $title, nil, $focus, next: "body")
                FormField(navigator, "body", "Note", $text, nil, $focus, multiline: true)
                SubmitButton(navigator, "Save", enabled: !isBlank(title) && !isBlank(text)) { save() }
                FormErrors(navigator, shown: ["title", "body"])
            } header: {
                Heading(props.note == nil ? "New note" : "Edit note")
            }
        }
    }

    private func isBlank(_ value: String) -> Bool {
        value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private func save() {
        if let note = props.note {
            navigator.post("/notes/\(note.id)", ["_method": "put", "title": title, "body": text])
        } else {
            // The new note takes the form's place, so Back does not open an empty form.
            navigator.post("/notes", ["title": title, "body": text], replace: true)
        }
    }
}
