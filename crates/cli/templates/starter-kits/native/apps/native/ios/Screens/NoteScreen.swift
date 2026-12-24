import SwiftUI

/// The page of one note, drawn natively. Deleting it asks first, and then the list opens.
struct NoteScreen: View {
    let props: NoteProps
    @ObservedObject var navigator: NativeNavigator

    @State private var deleting = false

    var body: some View {
        List {
            Section {
                StatusMessage(status: props.status)
                Text(props.note.body)
            } header: {
                Heading(props.note.title)
            }

            Section {
                Button("Edit") { navigator.visit("/notes/\(props.note.id)/edit") }
                Button("Delete", role: .destructive) {
                    // The sheet shows why its form failed, and not a form before it.
                    navigator.clearErrors()
                    deleting = true
                }
                .disabled(navigator.processing)
            }
        }
        .sheet(isPresented: $deleting) { DeleteNoteSheet(note: props.note, navigator: navigator) }
    }
}

private struct DeleteNoteSheet: View {
    let note: Note
    @ObservedObject var navigator: NativeNavigator

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Form {
            Section {
                SubmitButton(navigator, "Delete note", role: .destructive) {
                    // The list takes this page's place, so Back does not open a deleted note.
                    navigator.post("/notes/\(note.id)", ["_method": "delete"], replace: true)
                }
                FormErrors(navigator, shown: [])
                FormFailure(navigator)
            } header: {
                Heading("Delete this note?", "You cannot get it back.")
            }

            Section {
                Button("Cancel", role: .cancel) { dismiss() }
                    .disabled(navigator.processing)
            }
        }
        // Closing the sheet would not stop a form on its way.
        .interactiveDismissDisabled(navigator.processing)
    }
}
