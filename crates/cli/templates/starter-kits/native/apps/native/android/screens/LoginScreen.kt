package screens

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The login page, drawn natively. It posts to the same `/login` route as the web form, so
 * validation errors and the redirect after logging in work as they do on the web.
 */
@Composable
fun LoginScreen(props: StatusProps, navigator: NativeNavigator) {
    var email by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var remember by rememberSaveable { mutableStateOf(true) }
    val ready = email.isNotEmpty() && password.isNotEmpty()

    fun send() {
        if (ready) navigator.post("/login", mapOf("email" to email, "password" to password, "remember" to remember))
    }

    AuthLayout("Log in to your account", "Enter your email and password below to log in", props.status) {
        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username, placeholder = "email@example.com")
        PasswordField(navigator, "password", "Password", password, { password = it }, onDone = ::send, action = {
            TextLink("Forgot your password?", onClick = { navigator.visit("/forgot-password") })
        })
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .toggleable(remember, role = Role.Checkbox) { remember = it }
                .testTag("remember"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // The whole row is the control, so a tap on the label counts too.
            Checkbox(
                checked = remember,
                onCheckedChange = null,
                colors = CheckboxDefaults.colors(uncheckedColor = MaterialTheme.colorScheme.outlineVariant),
            )
            Text(
                "Remember me",
                Modifier.padding(start = 12.dp),
                style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium),
            )
        }

        SubmitButton(navigator, "Log in", Modifier.fillMaxWidth(), ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("email", "password"))

        LinkLine("Don't have an account?", "Sign up", onClick = { navigator.visit("/register") })
    }
}
