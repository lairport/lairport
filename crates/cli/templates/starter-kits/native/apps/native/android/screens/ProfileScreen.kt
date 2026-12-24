package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.unit.dp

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

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Heading("Profile")
        StatusMessage(props.status)

        FormField(navigator, "name", "Name", name, { name = it }, ContentType.PersonFullName)
        FormField(navigator, "email", "Email address", email, { email = it }, ContentType.Username, onDone = ::save)
        if (props.auth.user.email_verified_at == null) {
            Text("Your email address is unverified.", style = MaterialTheme.typography.bodySmall)
            TextButton(onClick = { navigator.post("/verify-email") }, enabled = !navigator.processing) {
                Text("Resend the verification email")
            }
        }
        SubmitButton(navigator, "Save", onClick = ::save)
        FormErrors(navigator, shown = listOf("name", "email", "password"))

        HorizontalDivider()
        OutlinedButton(onClick = { navigator.visit("/settings/password") }, modifier = Modifier.fillMaxWidth()) { Text("Password") }
        OutlinedButton(onClick = { navigator.visit("/settings/appearance") }, modifier = Modifier.fillMaxWidth()) { Text("Appearance") }
        TextButton(
            onClick = {
                // The phone keeps the dashboard for offline, and the next user must not see it.
                navigator.forgetPages()
                navigator.post("/logout")
            },
            enabled = !navigator.processing,
            colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Log out")
        }

        HorizontalDivider()
        Heading("Delete account", MaterialTheme.typography.titleMedium)
        Text("Delete your account and all of its data.", style = MaterialTheme.typography.bodySmall)
        Button(
            onClick = { deleting = true },
            enabled = !navigator.processing,
            colors = destructiveColors(),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Delete account")
        }
    }

    if (deleting) DeleteAccountDialog(navigator, onDismiss = { deleting = false })
}

/** Asks for the password first, as the web page's dialog does, and shows here when it is wrong. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun DeleteAccountDialog(navigator: NativeNavigator, onDismiss: () -> Unit) {
    var password by remember { mutableStateOf("") }
    // The navigator keeps the last form's errors, which can be from before this dialog opened.
    var sent by remember { mutableStateOf(false) }

    fun send() {
        if (password.isEmpty()) return
        sent = true
        navigator.post("/settings/profile", mapOf("_method" to "delete", "password" to password))
    }

    AlertDialog(
        // Closing the dialog would not stop a form on its way.
        onDismissRequest = { if (!navigator.processing) onDismiss() },
        // A dialog is a window of its own, so UI tests need this here too.
        modifier = Modifier.semantics { testTagsAsResourceId = true },
        title = { Text("Delete your account?") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("Enter your password to delete your account and all of its data. This can't be undone.")
                FormField(navigator, "password", "Password", password, { password = it }, ContentType.Password, showError = sent, onDone = ::send)
                if (sent) FormErrors(navigator, shown = listOf("name", "email", "password"))
            }
        },
        confirmButton = {
            SubmitButton(navigator, "Delete account", password.isNotEmpty(), destructiveColors(), onClick = ::send)
        },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !navigator.processing) { Text("Cancel") } },
    )
}
