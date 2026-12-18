package screens

import androidx.compose.runtime.Composable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Add a screen by adding an entry. A component with no entry opens as a
// web page, as it does in the browser.

/** What a native screen can do: visit a route, send a form to one, or go back. */
interface NativeNavigator {
    fun visit(url: String)

    /**
     * Sends the form like an Inertia form, with the method its route takes, such as `"patch"`:
     * validation errors come back as `props["errors"]`.
     */
    fun send(method: String, url: String, data: Map<String, Any?>)

    fun post(url: String, data: Map<String, Any?>) = send("post", url, data)

    fun back()
}

val screens: Map<String, @Composable (JsonObject, NativeNavigator) -> Unit> = mapOf(
    "Dashboard" to { props, navigator -> DashboardScreen(props, navigator) },
    "auth/Login" to { props, navigator -> LoginScreen(props, navigator) },
)

/** A prop as text, such as `props.text("auth", "user", "name")`. */
fun JsonObject.text(vararg path: String): String? {
    var value: JsonObject = this
    for (key in path.dropLast(1)) {
        value = runCatching { value[key]?.jsonObject }.getOrNull() ?: return null
    }
    return runCatching { value[path.last()]?.jsonPrimitive?.contentOrNull }.getOrNull()
}
