package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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

/**
 * The password settings page, drawn natively. It sends PUT through `_method`, a wrong password shows
 * under its field, and the fields clear once the server says "Password updated.".
 */
@Composable
fun PasswordScreen(props: StatusProps, navigator: NativeNavigator) {
    var current by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }

    // The same screen gets the page again after the form, so it reacts to the new props.
    LaunchedEffect(props.status) {
        if (props.status != null) {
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
        StatusMessage(props.status)

        FormField(navigator, "current_password", "Current password", current, { current = it }, KeyboardType.Password)
        FormField(navigator, "password", "New password", password, { password = it }, KeyboardType.Password)
        FormField(navigator, "password_confirmation", "Confirm password", confirmation, { confirmation = it }, KeyboardType.Password)

        SubmitButton(navigator, "Save password", enabled = current.isNotEmpty() && password.isNotEmpty()) {
            navigator.post(
                "/settings/password",
                mapOf("_method" to "put", "current_password" to current, "password" to password, "password_confirmation" to confirmation),
            )
        }
        FormErrors(navigator, shown = listOf("current_password", "password", "password_confirmation"))
    }
}
