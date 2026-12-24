package screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The appearance settings page, drawn natively, with the web page's Light, Dark, and System tabs.
 * The setting lives in the app rather than on the server, so the screen reads and changes it
 * through the navigator, and the web pages follow it.
 */
@Composable
fun AppearanceScreen(props: StatusProps, navigator: NativeNavigator) {
    var theme by remember { mutableStateOf(navigator.theme()) }

    SettingsLayout("/settings/appearance", navigator) {
        Heading("Appearance settings", "Update the appearance settings for your account", small = true)
        StatusMessage(props.status)
        // Large text wraps the tabs onto more lines.
        FlowRow(
            Modifier
                .clip(MaterialTheme.shapes.small)
                .background(MaterialTheme.colorScheme.surfaceVariant)
                .padding(horizontal = 4.dp)
                .selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            for ((value, label, icon) in listOf(Triple("light", "Light", Lucide.sun), Triple("dark", "Dark", Lucide.moon), Triple("system", "System", Lucide.monitor))) {
                ThemeTab(label, icon, selected = theme == value) {
                    theme = value
                    navigator.setTheme(value)
                }
            }
        }
    }
}

@Composable
private fun ThemeTab(label: String, icon: ImageVector, selected: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val color = if (selected) colors.onSurface else colors.onSurfaceVariant
    Surface(
        shape = MaterialTheme.shapes.extraSmall,
        color = if (selected) colors.surface else colors.surfaceVariant,
        shadowElevation = if (selected) 1.dp else 0.dp,
        modifier = Modifier
            .minimumInteractiveComponentSize()
            .clip(MaterialTheme.shapes.extraSmall)
            .selectable(selected, role = Role.RadioButton, onClick = onClick),
    ) {
        Row(
            Modifier.heightIn(min = 40.dp).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(16.dp))
            Text(label, style = TextStyle(fontSize = 14.sp), color = color)
        }
    }
}
