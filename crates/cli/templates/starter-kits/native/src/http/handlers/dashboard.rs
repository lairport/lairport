use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Note, User};

#[laravel::auth::page(home)]
pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let notes = Note::query()
        .filter(Note::user_id.eq(user.id))
        .order_by(Note::id.desc())
        .limit(5)
        .get()
        .await?;
    // Only the titles: the app keeps this page on the phone for offline.
    let notes: Vec<_> = notes
        .iter()
        .map(|note| json!({ "id": note.id, "title": note.title }))
        .collect();

    Ok(inertia::render("Dashboard", props! { notes }))
}
