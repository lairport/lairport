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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.unit.dp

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

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Heading("Forgot password")
        Text("Enter your email to receive a password reset link.")
        StatusMessage(props.status)

        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username, onDone = ::send)

        SubmitButton(navigator, "Email password reset link", ready, onClick = ::send)
        FormErrors(navigator, shown = listOf("email"))

        TextButton(onClick = { navigator.visit("/login") }) { Text("Return to log in") }
    }
}
