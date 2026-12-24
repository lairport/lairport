package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp

/** The page of one note, drawn natively. Deleting it asks first, and then the list opens. */
@Composable
fun NoteScreen(props: NoteProps, navigator: NativeNavigator) {
    var deleting by rememberSaveable { mutableStateOf(false) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Heading(props.note.title)
        StatusMessage(props.status)
        Text(props.note.body)

        OutlinedButton(onClick = { navigator.visit("/notes/${props.note.id}/edit") }, modifier = Modifier.fillMaxWidth()) {
            Text("Edit")
        }
        Button(
            onClick = { deleting = true },
            enabled = !navigator.processing,
            colors = destructiveColors(),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Delete")
        }
    }

    if (deleting) DeleteNoteDialog(props.note, navigator, onDismiss = { deleting = false })
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun DeleteNoteDialog(note: Note, navigator: NativeNavigator, onDismiss: () -> Unit) {
    AlertDialog(
        // Closing the dialog would not stop a form on its way.
        onDismissRequest = { if (!navigator.processing) onDismiss() },
        // A dialog is a window of its own, so UI tests need this here too.
        modifier = Modifier.semantics { testTagsAsResourceId = true },
        title = { Text("Delete this note?") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text("You cannot get it back.")
                FormErrors(navigator, shown = emptyList())
            }
        },
        confirmButton = {
            SubmitButton(navigator, "Delete note", colors = destructiveColors()) {
                navigator.post("/notes/${note.id}", mapOf("_method" to "delete"))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !navigator.processing) { Text("Cancel") } },
    )
}
