use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Note, User};

#[laravel::query]
pub struct NoteSearch {
    #[validate(max_length(255))]
    search: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NoteForm {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required, max_length(10000))]
    body: String,
}

pub async fn index(Authenticated(user): Authenticated<User>, Query(NoteSearch { search }): Query<NoteSearch>) -> Page {
    let text = search.clone();

    inertia::render(
        "notes/Index",
        props! {
            search,
            notes => inertia::scroll_with(async move || {
                Note::query()
                    .filter(Note::user_id.eq(user.id))
                    // `contains` takes `%` and `_` as they are, not as wildcards.
                    .when_some(text, |query, text| {
                        query.filter(Note::title.contains(&text) | Note::body.contains(&text))
                    })
                    .order_by(Note::id.desc())
                    .simple_paginate(20)
                    .await
            })
            // A new note moves the others down a page. A row the list already has isn't added again.
            .match_on("data.id"),
        },
    )
}

pub async fn create() -> Page {
    inertia::render("notes/Form", props! { note => None::<Note> })
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<NoteForm>,
) -> laravel::Result<Redirect> {
    let note = create!(Note {
        user_id: user.id,
        title: &form.title,
        body: &form.body,
    })
    .await?;

    Ok(redirect!(show, &note).with("status", "Note saved."))
}

pub async fn show(Authenticated(user): Authenticated<User>, note: Note) -> laravel::Result<Page> {
    laravel::abort_unless(note.user_id == user.id, 403)?;

    Ok(inertia::render("notes/Show", props! { note }))
}

pub async fn edit(Authenticated(user): Authenticated<User>, note: Note) -> laravel::Result<Page> {
    laravel::abort_unless(note.user_id == user.id, 403)?;

    Ok(inertia::render("notes/Form", props! { note }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut note: Note,
    Valid(form): Valid<NoteForm>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(note.user_id == user.id, 403)?;
    update!(note {
        title: &form.title,
        body: &form.body,
    })
    .await?;

    Ok(redirect!(show, &note).with("status", "Note saved."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, note: Note) -> laravel::Result<Redirect> {
    laravel::abort_unless(note.user_id == user.id, 403)?;
    note.delete().await?;

    Ok(redirect!(index).with("status", "Note deleted."))
}
