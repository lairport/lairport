package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** The Dashboard page, drawn natively. Its props come from `dashboard::show`, like the web page's. */
@Composable
fun DashboardScreen(props: DashboardProps, navigator: NativeNavigator) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Heading("Welcome back, ${props.auth.user.name}.")
        StatusMessage(props.status)

        Heading("Latest notes", MaterialTheme.typography.titleMedium)
        if (props.notes.isEmpty()) {
            Text("You have no notes yet.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else {
            OutlinedCard(Modifier.fillMaxWidth()) {
                props.notes.forEachIndexed { index, note ->
                    if (index > 0) HorizontalDivider()
                    NoteRow(note.title) { navigator.visit("/notes/${note.id}") }
                }
            }
        }
        OutlinedButton(onClick = { navigator.visit("/notes") }, modifier = Modifier.fillMaxWidth()) {
            Text("All notes")
        }
        OutlinedButton(onClick = { navigator.visit("/settings/profile") }, modifier = Modifier.fillMaxWidth()) {
            Text("Settings")
        }
        TextButton(
            onClick = {
                // The phone keeps this page for offline, and the next user must not see it.
                navigator.forgetPages()
                navigator.post("/logout")
            },
            enabled = !navigator.processing,
            colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Log out")
        }
    }
}
