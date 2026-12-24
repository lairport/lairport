package screens

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Keep the web page: browsers use it, and so does the app when a
// component has no screen here or its props don't fit.

/** The colors of every screen, in light and dark mode. They match resources/css/app.css, so change both. */
val colors = ScreenColors(
    light = lightColorScheme(
        primary = Color(0xFF171717), onPrimary = Color(0xFFFAFAFA),
        secondaryContainer = Color(0xFFF5F5F5), onSecondaryContainer = Color(0xFF171717),
        background = Color(0xFFFFFFFF), onBackground = Color(0xFF0A0A0A),
        surface = Color(0xFFFFFFFF), onSurface = Color(0xFF0A0A0A),
        surfaceVariant = Color(0xFFF5F5F5), onSurfaceVariant = Color(0xFF737373),
        surfaceContainerHigh = Color(0xFFFFFFFF), surfaceContainerHighest = Color(0xFFF5F5F5),
        outline = Color(0xFFE5E5E5), outlineVariant = Color(0xFFE5E5E5),
        error = Color(0xFFE7000B), onError = Color(0xFFFAFAFA),
    ),
    dark = darkColorScheme(
        primary = Color(0xFFFAFAFA), onPrimary = Color(0xFF171717),
        secondaryContainer = Color(0xFF262626), onSecondaryContainer = Color(0xFFFAFAFA),
        background = Color(0xFF0A0A0A), onBackground = Color(0xFFFAFAFA),
        surface = Color(0xFF0A0A0A), onSurface = Color(0xFFFAFAFA),
        surfaceVariant = Color(0xFF262626), onSurfaceVariant = Color(0xFFA1A1A1),
        surfaceContainerHigh = Color(0xFF0A0A0A), surfaceContainerHighest = Color(0xFF262626),
        outline = Color(0xFF262626), outlineVariant = Color(0xFF262626),
        error = Color(0xFFFB2C36), onError = Color(0xFF0A0A0A),
    ),
)

/**
 * The screen of each component. A line names the component, the class that holds its props, and
 * the composable that draws it.
 */
val screens = mapOf<String, NativeScreen>(
    "Dashboard" to screen<DashboardProps> { props, navigator -> DashboardScreen(props, navigator) },
    "auth/Login" to screen<StatusProps> { props, navigator -> LoginScreen(props, navigator) },
    "auth/Register" to screen<StatusProps> { props, navigator -> RegisterScreen(props, navigator) },
    "auth/ForgotPassword" to screen<StatusProps> { props, navigator -> ForgotPasswordScreen(props, navigator) },
    "auth/ResetPassword" to screen<ResetPasswordProps> { props, navigator -> ResetPasswordScreen(props, navigator) },
    "auth/VerifyEmail" to screen<VerifyEmailProps> { props, navigator -> VerifyEmailScreen(props, navigator) },
    "notes/Index" to screen<NotesProps> { props, navigator -> NotesScreen(props, navigator) },
    "notes/Show" to screen<NoteProps> { props, navigator -> NoteScreen(props, navigator) },
    "notes/Form" to screen<NoteFormProps> { props, navigator -> NoteFormScreen(props, navigator) },
    "settings/Profile" to screen<AccountProps> { props, navigator -> ProfileScreen(props, navigator) },
    "settings/Password" to screen<AccountProps> { props, navigator -> PasswordScreen(props, navigator) },
    "settings/Appearance" to screen<StatusProps> { props, navigator -> AppearanceScreen(props, navigator) },
)
