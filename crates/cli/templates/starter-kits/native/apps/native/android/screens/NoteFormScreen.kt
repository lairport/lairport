package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** The form for a note, drawn natively. It writes a new note, or changes the one in its props. */
@Composable
fun NoteFormScreen(props: NoteFormProps, navigator: NativeNavigator) {
    val note = props.note
    var title by rememberSaveable { mutableStateOf(note?.title.orEmpty()) }
    var body by rememberSaveable { mutableStateOf(note?.body.orEmpty()) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(24.dp),
    ) {
        Heading(if (note == null) "New note" else "Edit note")

        FormField(navigator, "title", "Title", title, { title = it })
        FormField(navigator, "body", "Note", body, { body = it }, multiline = true)

        SubmitButton(navigator, "Save", enabled = title.isNotBlank() && body.isNotBlank()) {
            val form = mapOf("title" to title, "body" to body)
            if (note == null) {
                // The new note takes the form's place, so Back does not open an empty form.
                navigator.post("/notes", form, replace = true)
            } else {
                navigator.post("/notes/${note.id}", form + ("_method" to "put"))
            }
        }
        FormErrors(navigator, shown = listOf("title", "body"))
    }
}
