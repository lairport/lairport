package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.JsonObject

/**
 * The password settings page, drawn natively. It sends PUT through `_method`, wrong passwords come
 * back as `props["errors"]`, and the fields clear once the server says "Password updated.".
 */
@Composable
fun PasswordScreen(props: JsonObject, navigator: NativeNavigator) {
    var current by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }

    // The same screen gets the page again after the form, so it reacts to the new props.
    val status = props.text("status")
    LaunchedEffect(status) {
        if (status != null) {
            current = ""
            password = ""
            confirmation = ""
        }
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Update password", style = MaterialTheme.typography.headlineSmall)
        status?.let { Text(it, color = MaterialTheme.colorScheme.primary) }

        FormField("Current password", current, { current = it }, props.text("errors", "current_password"), KeyboardType.Password)
        FormField("New password", password, { password = it }, props.text("errors", "password"), KeyboardType.Password)
        FormField("Confirm password", confirmation, { confirmation = it }, null, KeyboardType.Password)

        Button(
            onClick = {
                navigator.post(
                    "/settings/password",
                    mapOf("_method" to "put", "current_password" to current, "password" to password, "password_confirmation" to confirmation),
                )
            },
            enabled = current.isNotEmpty() && password.isNotEmpty(),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Save password")
        }
    }
}
