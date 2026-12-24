import SwiftUI

/// The list of notes, drawn natively, with a search. More rows load as the user nears the end.
struct NotesScreen: View {
    let props: NotesProps
    @ObservedObject var navigator: NativeNavigator

    @State private var text: String
    @State private var searched: String
    @FocusState private var typing: Bool

    init(props: NotesProps, navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _text = State(initialValue: props.search ?? "")
        _searched = State(initialValue: props.search ?? "")
    }

    var body: some View {
        ScrollViewReader { list in
            List {
                Section {
                    StatusMessage(status: props.status)
                    searchField.id("search")
                    Button("New note") { visit("/notes/create") }
                } header: {
                    Heading("Notes")
                }

                Section {
                    if props.notes.data.isEmpty { NoNotes(search: props.search ?? "") }
                    ForEach(props.notes.data) { note in
                        NoteRow(title: note.title, text: note.body) { visit("/notes/\(note.id)") }
                            .onAppear { if props.notes.data.suffix(5).contains(where: { $0.id == note.id }) { loadMore() } }
                    }
                    // A new row for each page of notes, so it loads the next one when it appears.
                    if navigator.hasMore("notes") { moreRow.id("more after \(props.notes.data.last?.id ?? 0)") }
                }
            }
            .onChange(of: props.search) { search in
                // The results of another search start at the top. With this row at the bottom of the
                // screen, the title above it shows too.
                list.scrollTo("search", anchor: .bottom)
                if props.notes.data.isEmpty {
                    UIAccessibility.post(notification: .announcement, argument: NoNotes(search: search ?? "").title)
                }
            }
        }
        // Searches once the typing pauses.
        .task(id: text) {
            try? await Task.sleep(nanoseconds: 300_000_000)
            // This screen stays under the next page, for Back. Opening a page ends the typing, and
            // the search must not take that page's place.
            if !Task.isCancelled && typing && !navigator.visiting && text != searched { find() }
        }
        // A page opened outside this screen, such as with a tap on a tab, ends the typing too.
        .onChange(of: navigator.visiting) { if $0 { typing = false } }
    }

    private var searchField: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundColor(.secondary).accessibilityHidden(true)
            TextField("Search notes", text: $text)
                .focused($typing)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .onSubmit { find() }
                .accessibilityIdentifier("search")
        }
        .frame(maxWidth: .infinity, minHeight: 44)
        .contentShape(Rectangle())
        .onTapGesture { typing = true }
        // The server takes a search of up to 255 characters.
        .onChange(of: text) { if $0.count > 255 { text = String($0.prefix(255)) } }
    }

    private var moreRow: some View {
        HStack {
            if navigator.loadingMore {
                ProgressView()
            } else {
                // For when the rows could not load by themselves, such as without a connection.
                Button("Load more") { navigator.loadMore("notes") }
            }
        }
        .frame(maxWidth: .infinity, minHeight: 44)
        .onAppear { loadMore() }
    }

    private func visit(_ url: String) {
        typing = false
        navigator.visit(url)
    }

    private func loadMore() {
        if navigator.hasMore("notes") && !navigator.loadingMore { navigator.loadMore("notes") }
    }

    /// Each search takes the last one's place, so Back leaves the list.
    private func find() {
        searched = text
        let search = text.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? ""
        navigator.visit(search.isEmpty ? "/notes" : "/notes?search=\(search)", replace: true, keepState: true)
    }
}

/// One note in a list. A tap anywhere on the row opens it.
struct NoteRow: View {
    let title: String
    var text: String?
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).foregroundColor(.primary)
                if let text = text {
                    Text(text).font(.subheadline).foregroundColor(.secondary)
                }
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .contentShape(Rectangle())
        }
    }
}

/// What the list says without rows.
private struct NoNotes: View {
    let search: String

    var title: String { search.isEmpty ? "You have no notes yet." : "No notes match “\(search)”." }

    var body: some View {
        VStack(spacing: 4) {
            Text(title)
            Text(search.isEmpty ? "Write your first one, and it shows here." : "Try another word.")
                .font(.footnote)
                .foregroundColor(.secondary)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity)
        .padding(.vertical, 24)
        .accessibilityElement(children: .combine)
    }
}
