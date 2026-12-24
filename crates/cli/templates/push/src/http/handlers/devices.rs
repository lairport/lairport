use laravel::auth::Authenticated;
use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Device, User};

/// The `{ token, platform }` that `native.push.registerWith('/devices')` posts.
#[laravel::input]
#[validate(authenticated)]
pub struct StoreDevice {
    #[validate(required, max_length(4096))]
    token: String,
    #[validate(required, one_of(["android", "ios"]))]
    platform: String,
}

/// Remembers the phone for this user. A token moves to whoever signed in on the phone last.
pub async fn store(user: Authenticated<User>, Valid(device): Valid<StoreDevice>) -> laravel::Result<NoContent> {
    Device::query().filter(Device::token.eq(&device.token)).delete().await?;
    create!(Device {
        user_id: user.id,
        token: &device.token,
        platform: &device.platform
    })
    .await?;

    Ok(NoContent)
}
