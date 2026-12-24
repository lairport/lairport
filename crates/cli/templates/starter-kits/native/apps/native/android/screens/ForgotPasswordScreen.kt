package screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType

/**
 * The forgot password page, drawn natively. It posts to `/forgot-password` like the web form, and
 * the server gives the same answer whether or not the email has an account.
 */
@Composable
fun ForgotPasswordScreen(props: StatusProps, navigator: NativeNavigator) {
    var email by rememberSaveable { mutableStateOf("") }
    val ready = email.isNotEmpty()

    fun send() {
        if (ready) navigator.post("/forgot-password", mapOf("email" to email))
    }

    AuthLayout("Forgot password", "Enter your email to receive a password reset link", props.status) {
        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username, placeholder = "email@example.com", onDone = ::send)

        SubmitButton(navigator, "Email password reset link", Modifier.fillMaxWidth(), ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("email"))

        LinkLine("Or, return to", "log in", onClick = { navigator.visit("/login") })
    }
}
