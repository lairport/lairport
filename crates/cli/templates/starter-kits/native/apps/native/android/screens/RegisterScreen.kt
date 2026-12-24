package screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType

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

    AuthLayout("Create an account", "Enter your details below to create your account", props.status) {
        FormField(navigator, "name", "Name", name, { name = it }, ContentType.PersonFullName, placeholder = "Full name")
        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username, placeholder = "email@example.com")
        PasswordField(navigator, "password", "Password", password, { password = it }, ContentType.NewPassword)
        PasswordField(
            navigator, "password_confirmation", "Confirm password", confirmation, { confirmation = it },
            ContentType.NewPassword, onDone = ::send,
        )

        SubmitButton(navigator, "Create account", Modifier.fillMaxWidth(), ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("name", "email", "password", "password_confirmation"))

        LinkLine("Already have an account?", "Log in", onClick = { navigator.visit("/login") })
    }
}
