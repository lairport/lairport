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
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.JsonObject

/**
 * The profile settings page, drawn natively. The name and email start from the shared `auth.user`
 * prop, the save sends PATCH through `_method`, and the server's "Profile saved." comes back as
 * the `status` prop.
 */
@Composable
fun ProfileScreen(props: JsonObject, navigator: NativeNavigator) {
    var name by rememberSaveable { mutableStateOf(props.text("auth", "user", "name") ?: "") }
    var email by rememberSaveable { mutableStateOf(props.text("auth", "user", "email") ?: "") }
    var password by remember { mutableStateOf("") }
    var confirmingDelete by remember { mutableStateOf(false) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Profile", style = MaterialTheme.typography.headlineSmall)
        props.text("status")?.let { Text(it, color = MaterialTheme.colorScheme.primary) }

        FormField("Name", name, { name = it }, props.text("errors", "name"))
        FormField("Email address", email, { email = it }, props.text("errors", "email"), KeyboardType.Email)
        if (props.text("auth", "user", "email_verified_at") == null) {
            Text("Your email address is unverified.", style = MaterialTheme.typography.bodySmall)
            TextButton(onClick = { navigator.post("/verify-email", emptyMap()) }) { Text("Resend the verification email") }
        }
        Button(
            onClick = { navigator.post("/settings/profile", mapOf("_method" to "patch", "name" to name, "email" to email)) },
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Save")
        }

        HorizontalDivider()
        OutlinedButton(onClick = { navigator.visit("/settings/password") }, modifier = Modifier.fillMaxWidth()) { Text("Password") }
        OutlinedButton(onClick = { navigator.visit("/settings/appearance") }, modifier = Modifier.fillMaxWidth()) { Text("Appearance") }

        HorizontalDivider()
        Text("Delete account", style = MaterialTheme.typography.titleMedium)
        Text("Enter your password to delete your account and all of its data.", style = MaterialTheme.typography.bodySmall)
        FormField("Password", password, { password = it }, props.text("errors", "password"), KeyboardType.Password)
        Button(
            onClick = { confirmingDelete = true },
            enabled = password.isNotEmpty(),
            colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Delete account")
        }
    }

    // A destructive form asks first, as the web page's dialog does.
    if (confirmingDelete) {
        AlertDialog(
            onDismissRequest = { confirmingDelete = false },
            title = { Text("Delete your account?") },
            text = { Text("This can't be undone.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmingDelete = false
                    navigator.post("/settings/profile", mapOf("_method" to "delete", "password" to password))
                }) {
                    Text("Delete account", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirmingDelete = false }) { Text("Cancel") } },
        )
    }
}
