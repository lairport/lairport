package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.JsonObject

/** The Dashboard page, drawn natively. Its props come from `dashboard::show`, like the web page's. */
@Composable
fun DashboardScreen(props: JsonObject, navigator: NativeNavigator) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Welcome back, ${props.text("auth", "user", "name") ?: "there"}.", style = MaterialTheme.typography.headlineSmall)

        props.text("status")?.let { Text(it, color = MaterialTheme.colorScheme.primary) }

        OutlinedButton(onClick = { navigator.visit("/settings/profile") }, modifier = Modifier.fillMaxWidth()) {
            Text("Settings")
        }
        TextButton(onClick = { navigator.post("/logout", emptyMap()) }, modifier = Modifier.fillMaxWidth()) {
            Text("Log out", color = MaterialTheme.colorScheme.error)
        }
    }
}
