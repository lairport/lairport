// The props your screens read, under the names your handlers give them. A prop that the server can
// leave out or send as null has an optional type. When a page lacks any other prop, it opens as a
// web page, and the log names the prop.

/// The props of a page that shows only the message a handler flashed with `.with("status", ...)`.
struct StatusProps: Decodable {
    let status: String?
}

/// The props of a page that shows the logged in user, which `HandleInertiaRequests` shares.
struct AccountProps: Decodable {
    let auth: Auth
    let status: String?
}

/// The props of the page a password reset link opens. The token and the email come from the link.
struct ResetPasswordProps: Decodable {
    let token: String
    let email: String
}

/// The props of the page that asks a new user to verify their email address.
struct VerifyEmailProps: Decodable {
    let email: String
    let status: String?
}

struct Auth: Decodable {
    let user: User
}

struct User: Decodable {
    let name: String
    let email: String
    let email_verified_at: String?
}
