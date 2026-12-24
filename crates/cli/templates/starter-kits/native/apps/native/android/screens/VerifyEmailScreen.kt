package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/**
 * The page that asks a new user to verify their email address, drawn natively. The emailed link
 * opens in the phone's browser, so the app checks again when asked.
 */
@Composable
fun VerifyEmailScreen(props: VerifyEmailProps, navigator: NativeNavigator) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Heading("Verify your email address")
        Text("We've sent a verification link to ${props.email}.")
        StatusMessage(props.status)

        Button(onClick = { navigator.visit("/verify-email") }, modifier = Modifier.fillMaxWidth()) {
            Text("I've verified my email", textAlign = TextAlign.Center)
        }
        SubmitButton(navigator, "Resend verification email", colors = ButtonDefaults.filledTonalButtonColors()) {
            navigator.post("/verify-email")
        }
        FormErrors(navigator, shown = emptyList())

        TextButton(
            onClick = {
                navigator.forgetPages()
                navigator.post("/logout")
            },
            enabled = !navigator.processing,
        ) {
            Text("Log out")
        }
    }
}
