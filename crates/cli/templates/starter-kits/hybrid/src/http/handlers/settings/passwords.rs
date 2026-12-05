use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Page};
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct PasswordUpdate {
    #[validate(required, current_password)]
    current_password: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn edit() -> Page {
    inertia::render("settings/Password", ())
}

pub async fn update(auth: Auth<User>, Valid(form): Valid<PasswordUpdate>) -> laravel::Result<Redirect> {
    // Keeps this session logged in, and logs the user out everywhere else.
    auth.update_password(&form.password).await?;

    Ok(redirect!(edit).with("status", "Password updated."))
}
