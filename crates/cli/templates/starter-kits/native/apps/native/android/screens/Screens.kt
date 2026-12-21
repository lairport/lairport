package screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Add a screen by adding an entry. A component with no entry opens as a
// web page, as it does in the browser.

/**
 * What a native screen can do: visit a route, send a form to one, or go back. A route that isn't
 * native opens as a web page, and Back returns here. A pull on a screen that scrolls, such as a
 * column with `verticalScroll`, loads its props again, unless its rule says `pull_to_refresh = false`.
 */
interface NativeNavigator {
    fun visit(url: String)

    /**
     * Sends the form like an Inertia form: validation errors come back as `props["errors"]`, and a
     * redirect opens its page. For a route that takes PATCH, PUT, or DELETE, add
     * `"_method" to "patch"`, as a Laravel form does.
     */
    fun post(url: String, data: Map<String, Any?>)

    fun back()

    /** The app's Appearance setting: `light`, `dark`, or `system`. */
    fun theme(): String = "system"

    /** Changes it for the whole app: the screens, the header and tab bar, and the web pages. */
    fun setTheme(theme: String) {}
}

val screens: Map<String, @Composable (JsonObject, NativeNavigator) -> Unit> = mapOf(
    "Dashboard" to { props, navigator -> DashboardScreen(props, navigator) },
    "auth/Login" to { props, navigator -> LoginScreen(props, navigator) },
    "auth/Register" to { props, navigator -> RegisterScreen(props, navigator) },
    "settings/Profile" to { props, navigator -> ProfileScreen(props, navigator) },
    "settings/Password" to { props, navigator -> PasswordScreen(props, navigator) },
    "settings/Appearance" to { props, navigator -> AppearanceScreen(props, navigator) },
)

/** A prop as text, such as `props.text("auth", "user", "name")`. */
fun JsonObject.text(vararg path: String): String? {
    var value: JsonObject = this
    for (key in path.dropLast(1)) {
        value = runCatching { value[key]?.jsonObject }.getOrNull() ?: return null
    }
    return runCatching { value[path.last()]?.jsonPrimitive?.contentOrNull }.getOrNull()
}

/** A form field with its validation error from the last form sent, `props["errors"][field]`. */
@Composable
fun FormField(
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    error: String?,
    keyboardType: KeyboardType = KeyboardType.Text,
) {
    val secret = keyboardType == KeyboardType.Password
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        singleLine = true,
        isError = error != null,
        supportingText = error?.let { { Text(it) } },
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(keyboardType = keyboardType),
        modifier = Modifier.fillMaxWidth(),
    )
}
