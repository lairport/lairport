package screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/**
 * The page that asks a new user to verify their email address, drawn natively. The emailed link
 * opens in the phone's browser, so the app checks again when asked.
 */
@Composable
fun VerifyEmailScreen(props: VerifyEmailProps, navigator: NativeNavigator) {
    AuthLayout("Verify your email address", "We've sent a verification link to ${props.email}.", props.status) {
        AppButton("I've verified my email", onClick = { navigator.visit("/verify-email") }, modifier = Modifier.fillMaxWidth())
        SubmitButton(navigator, "Resend verification email", Modifier.fillMaxWidth(), variant = Variant.Secondary) {
            navigator.post("/verify-email")
        }
        FormErrors(navigator, shown = emptyList())

        TextLink(
            "Log out",
            onClick = {
                navigator.forgetPages()
                navigator.post("/logout")
            },
            modifier = Modifier.align(Alignment.CenterHorizontally),
            enabled = !navigator.processing,
        )
    }
}
