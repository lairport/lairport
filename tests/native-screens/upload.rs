//! The page of tests/native-screens/UploadScreen.kt and UploadScreen.swift, which send a file. Only
//! apps from `tests/starter-kits/make-app native` have it.

use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::models::{Note, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required)]
    file: UploadedFile,
}

pub async fn edit() -> Page {
    inertia::render("Upload", props! {})
}

/// Keeps the file's size and hash as a note, which the check reads from the database.
pub async fn update(Authenticated(user): Authenticated<User>, Valid(form): Valid<Upload>) -> laravel::Result<Redirect> {
    let bytes = form.file.bytes().await?;
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    create!(Note {
        user_id: user.id,
        title: &form.title,
        body: format!("{} {} {hash}", form.file.client_name(), bytes.len()),
    })
    .await?;

    Ok(redirect!(edit).with("status", "File saved."))
}
