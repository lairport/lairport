package screens

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.autofill.ContentType

/**
 * The password settings page, drawn natively. It sends PUT through `_method`, a wrong password shows
 * under its field, and the fields clear once the server has changed the password.
 */
@Composable
fun PasswordScreen(props: AccountProps, navigator: NativeNavigator) {
    var current by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    val ready = current.isNotEmpty() && password.isNotEmpty()

    fun send() {
        if (!ready) return
        navigator.post(
            "/settings/password",
            mapOf("_method" to "put", "current_password" to current, "password" to password, "password_confirmation" to confirmation),
        )
    }

    // The same screen gets the page again after the form. The status is the same text each time, but
    // the user's `updated_at` changes with every new password.
    LaunchedEffect(props.auth.user.updated_at) {
        current = ""
        password = ""
        confirmation = ""
    }

    SettingsLayout("/settings/password", navigator) {
        Heading("Update password", "Ensure your account is using a long, random password to stay secure", small = true)
        StatusMessage(props.status)

        PasswordField(navigator, "current_password", "Current password", current, { current = it })
        PasswordField(navigator, "password", "New password", password, { password = it }, ContentType.NewPassword)
        PasswordField(
            navigator, "password_confirmation", "Confirm password", confirmation, { confirmation = it },
            ContentType.NewPassword, onDone = ::send,
        )

        SubmitButton(navigator, "Save", enabled = ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("current_password", "password", "password_confirmation"))
    }
}
