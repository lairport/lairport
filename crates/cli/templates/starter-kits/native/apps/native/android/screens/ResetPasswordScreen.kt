package screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType

/**
 * The page a password reset link opens, drawn natively. It sends the link's token with the new
 * password, and the redirect opens the login page. An old link shows its error under the email.
 */
@Composable
fun ResetPasswordScreen(props: ResetPasswordProps, navigator: NativeNavigator) {
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    val ready = password.isNotEmpty() && confirmation.isNotEmpty()

    fun send() {
        if (!ready) return
        navigator.post(
            "/reset-password",
            mapOf("token" to props.token, "email" to props.email, "password" to password, "password_confirmation" to confirmation),
        )
    }

    AuthLayout("Reset password", "Please enter your new password below") {
        FormField(navigator, "email", "Email address", props.email, {}, ContentType.Username, readOnly = true)
        PasswordField(navigator, "password", "New password", password, { password = it }, ContentType.NewPassword)
        PasswordField(
            navigator, "password_confirmation", "Confirm password", confirmation, { confirmation = it },
            ContentType.NewPassword, onDone = ::send,
        )

        SubmitButton(navigator, "Reset password", Modifier.fillMaxWidth(), ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("email", "password", "password_confirmation"))
    }
}
