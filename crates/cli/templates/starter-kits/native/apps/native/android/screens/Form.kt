package screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// The parts your forms are made of. Change them here to change every form.

/**
 * A text field for one field of a form, with its label above it and its validation error from the
 * last form sent under it, as the web pages show them. The content type picks the keyboard and lets
 * a password manager fill the field in. The keyboard's Next key moves to the next field. Give the
 * last one `onDone`, which sends the form. A field with `multiline` grows with its text, and the key
 * starts a new line there. With `showError` off, it hides the error, such as one from before a
 * dialog opened. `action` sits at the end of the label's line, such as a "Forgot your password?"
 * link, and `trailing` in the field. Use [PasswordField] for a password.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FormField(
    navigator: NativeNavigator,
    field: String,
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    contentType: ContentType? = null,
    placeholder: String = label,
    readOnly: Boolean = false,
    multiline: Boolean = false,
    secret: Boolean = contentType == ContentType.Password || contentType == ContentType.NewPassword,
    showError: Boolean = true,
    onDone: (() -> Unit)? = null,
    action: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val error = if (showError) navigator.error(field) else null
    val keyboardType = when (contentType) {
        ContentType.Password, ContentType.NewPassword -> KeyboardType.Password
        // The email address, which is what the user logs in with.
        ContentType.Username -> KeyboardType.Email
        else -> KeyboardType.Text
    }
    val colors = MaterialTheme.colorScheme
    val fieldColors = OutlinedTextFieldDefaults.colors(
        unfocusedBorderColor = colors.outline,
        focusedBorderColor = colors.outlineVariant,
        unfocusedPlaceholderColor = colors.onSurfaceVariant,
        focusedPlaceholderColor = colors.onSurfaceVariant,
    )
    val interaction = remember { MutableInteractionSource() }
    val visual = if (secret) PasswordVisualTransformation() else VisualTransformation.None
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = !multiline,
        minLines = if (multiline) 6 else 1,
        readOnly = readOnly,
        textStyle = TextStyle(fontSize = 16.sp, color = colors.onSurface),
        cursorBrush = SolidColor(colors.onSurface),
        visualTransformation = visual,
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
        interactionSource = interaction,
        modifier = Modifier
            .fillMaxWidth()
            .testTag(field)
            .semantics {
                contentType?.let { this.contentType = it }
                error?.let { error(it) }
            },
        // The label and the error are part of the field, so TalkBack reads them with it, and a tap
        // on the label opens the keyboard.
        decorationBox = { input ->
            // The action's line is higher, for the finger, so it needs no space under it.
            Column(verticalArrangement = Arrangement.spacedBy(if (action == null) 8.dp else 0.dp)) {
                // Large text puts the action on a line of its own.
                FlowRow(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(label, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium), color = colors.onSurface)
                    action?.invoke()
                }
                Box(Modifier.fillMaxWidth().heightIn(min = 48.dp), propagateMinConstraints = true) {
                    OutlinedTextFieldDefaults.DecorationBox(
                        value = value,
                        innerTextField = input,
                        enabled = true,
                        singleLine = !multiline,
                        visualTransformation = visual,
                        interactionSource = interaction,
                        isError = error != null,
                        // TalkBack has the label already.
                        placeholder = {
                            Text(
                                placeholder,
                                Modifier.clearAndSetSemantics {},
                                style = TextStyle(fontSize = 16.sp),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        },
                        trailingIcon = trailing,
                        colors = fieldColors,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
                        container = {
                            OutlinedTextFieldDefaults.Container(
                                enabled = true,
                                isError = error != null,
                                interactionSource = interaction,
                                colors = fieldColors,
                                shape = MaterialTheme.shapes.small,
                            )
                        },
                    )
                }
                error?.let { Text(it, Modifier.padding(top = if (action == null) 0.dp else 8.dp), style = TextStyle(fontSize = 14.sp), color = colors.error) }
            }
        },
    )
}

/** A [FormField] for a password, with the web pages' eye button, which shows what was typed. */
@Composable
fun PasswordField(
    navigator: NativeNavigator,
    field: String,
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    contentType: ContentType = ContentType.Password,
    showError: Boolean = true,
    onDone: (() -> Unit)? = null,
    action: (@Composable () -> Unit)? = null,
) {
    var shown by remember { mutableStateOf(false) }
    FormField(
        navigator, field, label, value, onValueChange, contentType,
        secret = !shown, showError = showError, onDone = onDone, action = action,
        trailing = {
            Box(
                Modifier
                    .minimumInteractiveComponentSize()
                    .size(36.dp)
                    .clip(MaterialTheme.shapes.small)
                    .clickable(role = Role.Button) { shown = !shown },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (shown) Lucide.eyeOff else Lucide.eye,
                    contentDescription = if (shown) "Hide password" else "Show password",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
            }
        },
    )
}

/** The button that sends a form. It is off and shows progress while a form is on its way. */
@Composable
fun SubmitButton(
    navigator: NativeNavigator,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    variant: Variant = Variant.Default,
    onClick: () -> Unit,
) {
    AppButton(label, onClick, modifier.testTag("submit"), enabled && !navigator.processing, variant, busy = navigator.processing)
}

/**
 * Why the last form failed, such as without a connection. The app says so over the page, where a
 * dialog covers it, so a dialog with a form shows it itself.
 */
@Composable
fun FormFailure(navigator: NativeNavigator) {
    navigator.failure?.let { Text(it, style = TextStyle(fontSize = 14.sp), color = MaterialTheme.colorScheme.error) }
}

/** The message a handler flashed with `.with("status", ...)`, when there is one. */
@Composable
fun StatusMessage(status: String?) {
    if (status != null) SmallText(status)
}
