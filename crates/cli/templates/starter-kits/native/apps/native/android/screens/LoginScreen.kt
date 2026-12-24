package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

/**
 * The login page, drawn natively. It posts to the same `/login` route as the web form, so
 * validation errors and the redirect after logging in work as they do on the web.
 */
@Composable
fun LoginScreen(props: StatusProps, navigator: NativeNavigator) {
    var email by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var remember by rememberSaveable { mutableStateOf(true) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Log in to your account", style = MaterialTheme.typography.headlineSmall)
        StatusMessage(props.status)

        FormField(navigator, "email", "Email address", email, { email = it }, KeyboardType.Email)
        FormField(navigator, "password", "Password", password, { password = it }, KeyboardType.Password)
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(checked = remember, onCheckedChange = { remember = it })
            Text("Remember me")
        }

        SubmitButton(navigator, "Log in", enabled = email.isNotEmpty() && password.isNotEmpty()) {
            navigator.post("/login", mapOf("email" to email, "password" to password, "remember" to remember))
        }
        FormErrors(navigator, shown = listOf("email", "password"))

        TextButton(onClick = { navigator.visit("/forgot-password") }) { Text("Forgot your password?") }
        TextButton(onClick = { navigator.visit("/register") }) { Text("Create an account") }
    }
}
