use laravel::auth::{Auth, EmailVerification};
use laravel::inertia::{self, Page};
use laravel::model::update;
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileUpdate {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = user))]
    email: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AccountDeletion {
    #[validate(required, current_password)]
    password: String,
}

pub async fn edit() -> Page {
    inertia::render("settings/Profile", ())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    verification: EmailVerification<User>,
    Valid(form): Valid<ProfileUpdate>,
) -> laravel::Result<Redirect> {
    // A new address has to be verified again, as Laravel's starter kits do.
    let changed = user.email != form.email;
    let verified_at = user.email_verified_at.filter(|_| !changed);
    update!(user {
        name: &form.name,
        email: &form.email,
        email_verified_at: verified_at,
    })
    .await?;

    if changed {
        verification.send_link(&user).await?;
    }

    Ok(redirect!(edit).with("status", "Profile saved."))
}

pub async fn destroy(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    Valid(_): Valid<AccountDeletion>,
) -> laravel::Result<Redirect> {
    auth.logout().await?;
    user.delete().await?;

    Ok(Redirect::to("/"))
}
