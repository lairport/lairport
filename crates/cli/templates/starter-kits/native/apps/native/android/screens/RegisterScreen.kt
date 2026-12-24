package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.unit.dp

/**
 * The register page, drawn natively. It posts to `/register` like the web form, so a taken email
 * shows under its field, and the redirect opens the dashboard.
 */
@Composable
fun RegisterScreen(props: StatusProps, navigator: NativeNavigator) {
    var name by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    val ready = name.isNotEmpty() && email.isNotEmpty() && password.isNotEmpty()

    fun send() {
        if (!ready) return
        navigator.post(
            "/register",
            mapOf("name" to name, "email" to email, "password" to password, "password_confirmation" to confirmation),
        )
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Heading("Create an account")
        StatusMessage(props.status)

        FormField(navigator, "name", "Name", name, { name = it }, ContentType.PersonFullName)
        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username)
        FormField(navigator, "password", "Password", password, { password = it }, ContentType.NewPassword)
        FormField(
            navigator, "password_confirmation", "Confirm password", confirmation, { confirmation = it },
            ContentType.NewPassword, onDone = ::send,
        )

        SubmitButton(navigator, "Create account", ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("name", "email", "password", "password_confirmation"))

        TextButton(onClick = { navigator.visit("/login") }) { Text("Already have an account? Log in") }
    }
}
