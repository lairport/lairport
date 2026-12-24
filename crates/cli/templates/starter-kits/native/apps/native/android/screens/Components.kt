package screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// The kit's own building blocks, drawn after its web pages' components, so a native screen looks
// like the page it stands in for. Change them here to change every screen.

/**
 * A screen's title, or a section's with `small`, with its description, as the web pages' `Heading`.
 * TalkBack users jump from one heading to the next.
 */
@Composable
fun Heading(title: String, description: String? = null, small: Boolean = false, centered: Boolean = false) {
    val align = if (centered) TextAlign.Center else TextAlign.Start
    Column(
        Modifier.fillMaxWidth(),
        horizontalAlignment = if (centered) Alignment.CenterHorizontally else Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(if (small) 2.dp else 8.dp),
    ) {
        Text(
            title,
            Modifier.semantics { heading() },
            style = TextStyle(fontSize = if (small) 16.sp else 20.sp, fontWeight = FontWeight.Medium),
            textAlign = align,
        )
        description?.let { SmallText(it, textAlign = align) }
    }
}

/** Small gray text, as `text-sm text-muted-foreground` on the web pages. */
@Composable
fun SmallText(text: String, modifier: Modifier = Modifier, textAlign: TextAlign = TextAlign.Start) {
    Text(
        text,
        modifier,
        style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = textAlign,
    )
}

enum class Variant { Default, Outline, Secondary, Destructive }

/**
 * A button, as the web pages' `Button`: solid, with small corners, and faded while it is off. With
 * `busy`, it shows progress. Use [SubmitButton] for the one that sends a form.
 */
@Composable
fun AppButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    variant: Variant = Variant.Default,
    busy: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    val (container, content) = when (variant) {
        Variant.Default -> colors.primary to colors.onPrimary
        Variant.Outline -> colors.surface to colors.onSurface
        Variant.Secondary -> colors.secondaryContainer to colors.onSecondaryContainer
        Variant.Destructive -> colors.error to colors.onError
    }
    Button(
        onClick = onClick,
        enabled = enabled,
        shape = MaterialTheme.shapes.small,
        colors = ButtonDefaults.buttonColors(
            containerColor = container,
            contentColor = content,
            disabledContainerColor = container.copy(alpha = 0.5f),
            disabledContentColor = content.copy(alpha = 0.5f),
        ),
        border = if (variant == Variant.Outline) BorderStroke(1.dp, colors.outline) else null,
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
        modifier = modifier.heightIn(min = 44.dp),
    ) {
        if (busy) {
            CircularProgressIndicator(Modifier.size(18.dp), color = LocalContentColor.current, strokeWidth = 2.dp)
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium), textAlign = TextAlign.Center)
    }
}

/** An underlined link, as the web pages' `TextLink`. */
@Composable
fun TextLink(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Text(
        text,
        style = TextStyle(fontSize = 14.sp, textDecoration = TextDecoration.Underline),
        color = MaterialTheme.colorScheme.onSurface,
        modifier = modifier
            .minimumInteractiveComponentSize()
            .clickable(enabled, role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp),
    )
}

/** The line under an auth page's form, with a link to another page. */
@Composable
fun LinkLine(text: String, link: String, onClick: () -> Unit) {
    // Large text puts the link on a line of its own.
    FlowRow(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        SmallText(text)
        TextLink(link, onClick)
    }
}

/**
 * The auth pages' layout: the logo, a centered title and description, and the form under them,
 * in the middle of the screen. The status, such as "We have emailed your password reset link.",
 * shows above the form.
 */
@Composable
fun AuthLayout(title: String, description: String, status: String? = null, content: @Composable ColumnScope.() -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val height = maxHeight
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            Column(
                Modifier.fillMaxWidth().heightIn(min = height).padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Column(Modifier.widthIn(max = 384.dp), verticalArrangement = Arrangement.spacedBy(32.dp)) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                        Icon(LaravelLogo, contentDescription = null, tint = MaterialTheme.colorScheme.onSurface, modifier = Modifier.size(36.dp))
                        Heading(title, description, centered = true)
                    }
                    Column(verticalArrangement = Arrangement.spacedBy(24.dp)) {
                        status?.let {
                            Text(
                                it,
                                Modifier.fillMaxWidth(),
                                style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium),
                                color = Color(0xFF16A34A),
                                textAlign = TextAlign.Center,
                            )
                        }
                        content()
                    }
                }
            }
        }
    }
}

/**
 * The settings pages' layout: the Settings heading, the links to each settings page with the
 * current one shaded, Log out, and the page's own content under them.
 */
@Composable
fun SettingsLayout(current: String, navigator: NativeNavigator, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 24.dp),
    ) {
        Heading("Settings", "Manage your profile and account settings")
        Column(Modifier.padding(top = 32.dp)) {
            for ((url, label) in listOf("/settings/profile" to "Profile", "/settings/password" to "Security", "/settings/appearance" to "Appearance")) {
                NavItem(label, selected = url == current, onClick = { if (url != current) navigator.visit(url) })
            }
        }
        HorizontalDivider(Modifier.padding(vertical = 16.dp), color = MaterialTheme.colorScheme.outline)
        NavItem(
            "Log out",
            onClick = {
                // The phone keeps the dashboard for offline, and the next user must not see it.
                navigator.forgetPages()
                navigator.post("/logout")
            },
            enabled = !navigator.processing,
            icon = Lucide.logOut,
            color = MaterialTheme.colorScheme.error,
        )
        HorizontalDivider(Modifier.padding(vertical = 16.dp), color = MaterialTheme.colorScheme.outline)
        Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(24.dp), content = content)
    }
}

@Composable
private fun NavItem(
    label: String,
    onClick: () -> Unit,
    selected: Boolean = false,
    enabled: Boolean = true,
    icon: ImageVector? = null,
    color: Color = MaterialTheme.colorScheme.onSurface,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .minimumInteractiveComponentSize()
            .clip(MaterialTheme.shapes.small)
            .background(if (selected) MaterialTheme.colorScheme.surfaceVariant else Color.Transparent)
            .clickable(enabled, role = Role.Button, onClick = onClick)
            .semantics { if (selected) this.selected = true }
            .heightIn(min = 40.dp)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        icon?.let { Icon(it, contentDescription = null, tint = color, modifier = Modifier.size(16.dp)) }
        Text(label, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium), color = color)
    }
}

/** The warning box around the account's Delete button, as on the profile page. */
@Composable
fun DangerZone(content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.medium)
            .background(MaterialTheme.colorScheme.errorContainer)
            .border(BorderStroke(1.dp, MaterialTheme.colorScheme.error.copy(alpha = 0.15f)), MaterialTheme.shapes.medium)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        content = content,
    )
}
