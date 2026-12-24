package screens

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Keep the web page: browsers use it, and so does the app when a
// component has no screen here or its props don't fit.

/** The colors of every screen, in light and dark mode. Change them to match your app. */
val colors = ScreenColors(light = lightColorScheme(), dark = darkColorScheme())

/**
 * The screen of each component. A line names the component, the class that holds its props, and
 * the composable that draws it.
 */
val screens = mapOf<String, NativeScreen>(
    "Dashboard" to screen<AccountProps> { props, navigator -> DashboardScreen(props, navigator) },
    "auth/Login" to screen<StatusProps> { props, navigator -> LoginScreen(props, navigator) },
    "auth/Register" to screen<StatusProps> { props, navigator -> RegisterScreen(props, navigator) },
    "settings/Profile" to screen<AccountProps> { props, navigator -> ProfileScreen(props, navigator) },
    "settings/Password" to screen<StatusProps> { props, navigator -> PasswordScreen(props, navigator) },
    "settings/Appearance" to screen<StatusProps> { props, navigator -> AppearanceScreen(props, navigator) },
)
