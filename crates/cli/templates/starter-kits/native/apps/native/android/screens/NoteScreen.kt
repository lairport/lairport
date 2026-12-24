package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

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

        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            AppButton("Edit", onClick = { navigator.visit("/notes/${props.note.id}/edit") }, variant = Variant.Outline)
            AppButton(
                "Delete",
                onClick = {
                    // The dialog shows why its form failed, and not a form before it.
                    navigator.clearErrors()
                    deleting = true
                },
                enabled = !navigator.processing,
                variant = Variant.Destructive,
            )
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
        shape = MaterialTheme.shapes.large,
        title = { Text("Delete this note?", style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.SemiBold)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                SmallText("You cannot get it back.")
                FormErrors(navigator, shown = emptyList())
                FormFailure(navigator)
            }
        },
        confirmButton = {
            SubmitButton(navigator, "Delete note", variant = Variant.Destructive) {
                // The list takes this page's place, so Back does not open a deleted note.
                navigator.post("/notes/${note.id}", mapOf("_method" to "delete"), replace = true)
            }
        },
        dismissButton = { AppButton("Cancel", onDismiss, enabled = !navigator.processing, variant = Variant.Secondary) },
    )
}
