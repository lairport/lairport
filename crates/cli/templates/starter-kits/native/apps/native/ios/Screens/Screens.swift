import SwiftUI

// Your app's native screens. A route with `presentation = "native"` in lairport.toml's [[rules]]
// opens the screen registered here for the Inertia component its handler renders, with the same
// props the web page gets. Keep the web page: browsers use it, and so does the app when a
// component has no screen here or its props don't fit.

@MainActor
enum Screens {
    /// The color of the buttons and controls on every screen. Change it to match your app.
    static let tint = Color.accentColor

    /// The screen of each component. A line names the component, the struct that holds its props,
    /// and the view that draws it.
    static let all: [String: NativeScreen] = [
        "Dashboard": screen(DashboardProps.self) { props, navigator in DashboardScreen(props: props, navigator: navigator) },
        "auth/Login": screen(StatusProps.self) { props, navigator in LoginScreen(props: props, navigator: navigator) },
        "auth/Register": screen(StatusProps.self) { props, navigator in RegisterScreen(props: props, navigator: navigator) },
        "auth/ForgotPassword": screen(StatusProps.self) { props, navigator in ForgotPasswordScreen(props: props, navigator: navigator) },
        "auth/ResetPassword": screen(ResetPasswordProps.self) { props, navigator in ResetPasswordScreen(props: props, navigator: navigator) },
        "auth/VerifyEmail": screen(VerifyEmailProps.self) { props, navigator in VerifyEmailScreen(props: props, navigator: navigator) },
        "notes/Index": screen(NotesProps.self) { props, navigator in NotesScreen(props: props, navigator: navigator) },
        "notes/Show": screen(NoteProps.self) { props, navigator in NoteScreen(props: props, navigator: navigator) },
        "notes/Form": screen(NoteFormProps.self) { props, navigator in NoteFormScreen(props: props, navigator: navigator) },
        "settings/Profile": screen(AccountProps.self) { props, navigator in ProfileScreen(props: props, navigator: navigator) },
        "settings/Password": screen(AccountProps.self) { props, navigator in PasswordScreen(props: props, navigator: navigator) },
        "settings/Appearance": screen(StatusProps.self) { props, navigator in AppearanceScreen(props: props, navigator: navigator) },
    ]
}
