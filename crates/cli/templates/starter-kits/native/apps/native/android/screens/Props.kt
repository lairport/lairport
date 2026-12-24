package screens

import kotlinx.serialization.Serializable

// The props your screens read, under the names your handlers give them. A prop that the server can
// leave out or send as null has a nullable type. When a page lacks any other prop, it opens as a
// web page, and the log names the prop.

/** The props of a page that shows only the message a handler flashed with `.with("status", ...)`. */
@Serializable
class StatusProps(val status: String?)

/** The props of a page that shows the logged in user, which `HandleInertiaRequests` shares. */
@Serializable
class AccountProps(val auth: Auth, val status: String?)

/** The props of the page a password reset link opens. The token and the email come from the link. */
@Serializable
class ResetPasswordProps(val token: String, val email: String)

/** The props of the page that asks a new user to verify their email address. */
@Serializable
class VerifyEmailProps(val email: String, val status: String?)

/** The props of the dashboard: the user's last notes, by title. */
@Serializable
class DashboardProps(val auth: Auth, val notes: List<NoteTitle>, val status: String?)

/** The props of the list of notes. Its rows are an `inertia::scroll` prop, so more can load. */
@Serializable
class NotesProps(val search: String?, val notes: NotePage, val status: String?)

/** The props of the page that shows one note. */
@Serializable
class NoteProps(val note: Note, val status: String?)

/** The props of the form for a note: the one to change, or null for a new one. */
@Serializable
class NoteFormProps(val note: Note?)

@Serializable
class Auth(val user: User)

@Serializable
class User(val name: String, val email: String, val email_verified_at: String?, val updated_at: String)

@Serializable
class Note(val id: Long, val title: String, val body: String)

@Serializable
class NoteTitle(val id: Long, val title: String)

@Serializable
class NotePage(val data: List<Note>)
