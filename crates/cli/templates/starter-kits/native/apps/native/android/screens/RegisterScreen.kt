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
 * The register page, drawn natively. It posts to `/register` like the web form, so a taken email
 * comes back as `props["errors"]`, and the redirect opens the dashboard.
 */
@Composable
fun RegisterScreen(props: JsonObject, navigator: NativeNavigator) {
    var name by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Create an account", style = MaterialTheme.typography.headlineSmall)

        FormField("Name", name, { name = it }, props.text("errors", "name"))
        FormField("Email address", email, { email = it }, props.text("errors", "email"), KeyboardType.Email)
        FormField("Password", password, { password = it }, props.text("errors", "password"), KeyboardType.Password)
        FormField("Confirm password", confirmation, { confirmation = it }, null, KeyboardType.Password)

        Button(
            onClick = {
                navigator.post(
                    "/register",
                    mapOf("name" to name, "email" to email, "password" to password, "password_confirmation" to confirmation),
                )
            },
            enabled = name.isNotEmpty() && email.isNotEmpty() && password.isNotEmpty(),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Create account")
        }
        TextButton(onClick = { navigator.visit("/login") }) { Text("Already have an account? Log in") }
    }
}
