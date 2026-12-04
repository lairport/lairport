//! Code shared by the server (`use shared::...` in `src/`) and the mobile app
//! (`apps/mobile/src/lib.rs`). To use it from either, add `shared.workspace = true` to that
//! crate's `[dependencies]`. Keep it free of server-only dependencies such as `laravel-rust`,
//! because it also compiles for iOS and Android.

/// The longest username both the server and the app accept.
pub const MAX_USERNAME_LENGTH: usize = 32;

/// Whether `name` is a valid username: 3 to 32 letters, digits, `_`, or `-`.
pub fn is_valid_username(name: &str) -> bool {
    (3..=MAX_USERNAME_LENGTH).contains(&name.chars().count())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames() {
        assert!(is_valid_username("taylor_otwell"));
        assert!(!is_valid_username("ab"));
        assert!(!is_valid_username("has space"));
    }
}
