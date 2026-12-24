package screens

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

// The parts your screens are made of. Change them here to change every screen.

/** A screen's title, or a section's. TalkBack users jump from one heading to the next. */
@Composable
fun Heading(text: String, style: TextStyle = MaterialTheme.typography.headlineSmall) {
    Text(text, Modifier.semantics { heading() }, style = style)
}

/**
 * A text field for one field of a form, with its validation error from the last form sent. The
 * content type picks the keyboard, hides a password, and lets a password manager fill the field in.
 * The keyboard's Next key moves to the next field. Give the last one `onDone`, which sends the form.
 * A field with `multiline` grows with its text, and the key starts a new line there. With `showError`
 * off, it hides the error, such as one from before a dialog opened.
 */
@Composable
fun FormField(
    navigator: NativeNavigator,
    field: String,
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    contentType: ContentType? = null,
    readOnly: Boolean = false,
    multiline: Boolean = false,
    showError: Boolean = true,
    onDone: (() -> Unit)? = null,
) {
    val error = if (showError) navigator.error(field) else null
    val secret = contentType == ContentType.Password || contentType == ContentType.NewPassword
    val keyboardType = when {
        secret -> KeyboardType.Password
        // The email address, which is what the user logs in with.
        contentType == ContentType.Username -> KeyboardType.Email
        else -> KeyboardType.Text
    }
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        singleLine = !multiline,
        minLines = if (multiline) 6 else 1,
        readOnly = readOnly,
        isError = error != null,
        supportingText = error?.let { { Text(it) } },
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            keyboardType = keyboardType,
            imeAction = when {
                multiline -> ImeAction.Default
                onDone == null -> ImeAction.Next
                else -> ImeAction.Done
            },
        ),
        keyboardActions = KeyboardActions(onDone = {
            defaultKeyboardAction(ImeAction.Done)
            onDone?.invoke()
        }),
        modifier = Modifier
            .fillMaxWidth()
            .testTag(field)
            .semantics { contentType?.let { this.contentType = it } },
    )
}

/** The button that sends a form. It is off and shows progress while a form is on its way. */
@Composable
fun SubmitButton(
    navigator: NativeNavigator,
    label: String,
    enabled: Boolean = true,
    colors: ButtonColors = ButtonDefaults.buttonColors(),
    onClick: () -> Unit,
) {
    Button(
        onClick = onClick,
        enabled = enabled && !navigator.processing,
        colors = colors,
        modifier = Modifier.fillMaxWidth().testTag("submit"),
    ) {
        if (navigator.processing) {
            CircularProgressIndicator(Modifier.size(18.dp), color = LocalContentColor.current, strokeWidth = 2.dp)
            Spacer(Modifier.width(8.dp))
        }
        Text(label, textAlign = TextAlign.Center)
    }
}

/** The colors of a button that deletes something, for [SubmitButton] and `Button`. */
@Composable
fun destructiveColors() = ButtonDefaults.buttonColors(
    containerColor = MaterialTheme.colorScheme.error,
    contentColor = MaterialTheme.colorScheme.onError,
)

/** The message a handler flashed with `.with("status", ...)`, when there is one. */
@Composable
fun StatusMessage(status: String?) {
    if (status != null) Text(status, color = MaterialTheme.colorScheme.primary)
}
