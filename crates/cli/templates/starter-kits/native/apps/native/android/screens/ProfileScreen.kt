package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The profile settings page, drawn natively. The name and email start from the shared `auth.user`
 * prop, the save sends PATCH through `_method`, and the server's "Profile saved." comes back as
 * the `status` prop.
 */
@Composable
fun ProfileScreen(props: AccountProps, navigator: NativeNavigator) {
    var name by rememberSaveable { mutableStateOf(props.auth.user.name) }
    var email by rememberSaveable { mutableStateOf(props.auth.user.email) }
    var deleting by rememberSaveable { mutableStateOf(false) }

    fun save() = navigator.post("/settings/profile", mapOf("_method" to "patch", "name" to name, "email" to email))

    SettingsLayout("/settings/profile", navigator) {
        Heading("Profile", "Update your name and email address", small = true)
        StatusMessage(props.status)

        FormField(navigator, "name", "Name", name, { name = it }, ContentType.PersonFullName, placeholder = "Full name")
        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username, onDone = ::save)
        if (props.auth.user.email_verified_at == null) {
            Column {
                SmallText("Your email address is unverified.")
                TextLink(
                    "Click here to re-send the verification email.",
                    onClick = { navigator.post("/verify-email") },
                    enabled = !navigator.processing,
                )
            }
        }
        SubmitButton(navigator, "Save", onClick = ::save)
        FormErrors(navigator, shown = listOf("name", "email", "password"))

        Heading("Delete account", "Delete your account and all of its resources", small = true)
        DangerZone {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("Warning", style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.Medium), color = MaterialTheme.colorScheme.error)
                Text("Please proceed with caution, this cannot be undone.", style = TextStyle(fontSize = 14.sp), color = MaterialTheme.colorScheme.error)
            }
            AppButton("Delete account", onClick = { deleting = true }, enabled = !navigator.processing, variant = Variant.Destructive)
        }
    }

    if (deleting) DeleteAccountDialog(navigator, onDismiss = { deleting = false })
}

/** Asks for the password first, as the web page's dialog does, and shows here when it is wrong. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun DeleteAccountDialog(navigator: NativeNavigator, onDismiss: () -> Unit) {
    var password by remember { mutableStateOf("") }
    // The navigator keeps the last form's errors and failure, which can be from before this dialog opened.
    var sent by remember { mutableStateOf(false) }

    fun send() {
        if (password.isEmpty()) return
        sent = true
        // Without this, a form that gets no answer would show the error of the one before it.
        navigator.clearErrors()
        navigator.post("/settings/profile", mapOf("_method" to "delete", "password" to password))
    }

    AlertDialog(
        // Closing the dialog would not stop a form on its way.
        onDismissRequest = { if (!navigator.processing) onDismiss() },
        // A dialog is a window of its own, so UI tests need this here too.
        modifier = Modifier.semantics { testTagsAsResourceId = true },
        shape = MaterialTheme.shapes.large,
        title = {
            Text(
                "Are you sure you want to delete your account?",
                style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.SemiBold),
            )
        },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                SmallText(
                    "Once your account is deleted, all of its resources and data will also be permanently deleted. " +
                        "Please enter your password to confirm you would like to permanently delete your account.",
                )
                PasswordField(navigator, "password", "Password", password, { password = it }, showError = sent, onDone = ::send)
                if (sent) {
                    FormErrors(navigator, shown = listOf("name", "email", "password"))
                    FormFailure(navigator)
                }
            }
        },
        confirmButton = {
            SubmitButton(navigator, "Delete account", enabled = password.isNotEmpty(), variant = Variant.Destructive, onClick = ::send)
        },
        dismissButton = { AppButton("Cancel", onDismiss, enabled = !navigator.processing, variant = Variant.Secondary) },
    )
}
