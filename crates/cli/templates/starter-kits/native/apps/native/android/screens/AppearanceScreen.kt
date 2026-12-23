package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.JsonObject

/**
 * The appearance settings page, drawn natively. The setting lives in the app rather than on the
 * server, so the screen reads and changes it through the navigator, and the web pages follow it.
 */
@Composable
fun AppearanceScreen(@Suppress("UNUSED_PARAMETER") props: JsonObject, navigator: NativeNavigator) {
    var theme by remember { mutableStateOf(navigator.theme()) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text("Appearance", style = MaterialTheme.typography.headlineSmall)
        for ((value, label) in listOf("light" to "Light", "dark" to "Dark", "system" to "System")) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .selectable(selected = theme == value, role = Role.RadioButton) {
                        theme = value
                        navigator.setTheme(value)
                    }
                    .padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = theme == value, onClick = null)
                Text(label, Modifier.padding(start = 12.dp))
            }
        }
        Text("System follows your phone's setting.", style = MaterialTheme.typography.bodySmall)
    }
}
