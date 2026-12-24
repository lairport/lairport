package screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/**
 * The Dashboard page, drawn natively. Its props come from `dashboard::show`, like the web page's.
 * Log out is on the settings pages.
 */
@Composable
fun DashboardScreen(props: DashboardProps, navigator: NativeNavigator) {
    val line = MaterialTheme.colorScheme.outline
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Heading("Welcome back, ${props.auth.user.name}.", small = true)
        StatusMessage(props.status)

        Heading("Latest notes", small = true)
        if (props.notes.isEmpty()) {
            SmallText("You have no notes yet.")
        } else {
            OutlinedCard(Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.large, border = BorderStroke(1.dp, line)) {
                props.notes.forEachIndexed { index, note ->
                    if (index > 0) HorizontalDivider(color = line)
                    NoteRow(note.title) { navigator.visit("/notes/${note.id}") }
                }
            }
        }
        AppButton("All notes", onClick = { navigator.visit("/notes") }, variant = Variant.Outline)
    }
}
