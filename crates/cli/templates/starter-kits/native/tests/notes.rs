use app::models::{Note, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_and_unverified_users_cannot_open_notes(app: Application) -> laravel::Result<()> {
    app.get("/notes").await.assert_redirect_to("/login");

    let user = User::factory().unverified().create().await?;
    app.get("/notes")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");
    Ok(())
}

#[laravel::test]
async fn users_can_write_change_and_delete_a_note(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/notes/create")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("note", json!(null));
    let saved = app
        .post("/notes")
        .acting_as(&user)
        .form([("title", "Groceries"), ("body", "Milk and eggs")])
        .await;
    let note = Note::query().first().await?.expect("saved");
    assert_eq!(note.user_id, user.id);
    let url = format!("/notes/{}", note.id);
    saved.assert_redirect_to(&url);

    app.get(&url)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("note.body", "Milk and eggs");
    app.get(format!("{url}/edit"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("note.title", "Groceries");

    app.put(&url)
        .acting_as(&user)
        .form([("title", "Groceries"), ("body", "Milk, eggs and bread")])
        .await
        .assert_redirect_to(&url);
    let note = Note::find(note.id).await?.expect("still there");
    assert_eq!(note.body, "Milk, eggs and bread");

    app.delete(&url).acting_as(&user).await.assert_redirect_to("/notes");
    app.assert_model_missing(&note).await;
    Ok(())
}

#[laravel::test]
async fn each_page_has_its_component(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().for_(Note::user, &user).create().await?;

    for (uri, component) in [
        ("/notes".to_owned(), "notes/Index"),
        ("/notes/create".to_owned(), "notes/Form"),
        (format!("/notes/{}", note.id), "notes/Show"),
        (format!("/notes/{}/edit", note.id), "notes/Form"),
    ] {
        app.get(&uri)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .component(component);
    }
    Ok(())
}

#[laravel::test]
async fn nobody_opens_changes_or_deletes_someone_elses_note(app: Application) -> laravel::Result<()> {
    let note = Note::factory().create().await?;
    let other = User::factory().create().await?;
    let url = format!("/notes/{}", note.id);

    app.get(&url).acting_as(&other).await.assert_forbidden();
    app.get(format!("{url}/edit"))
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.put(&url)
        .acting_as(&other)
        .form([("title", "Mine now"), ("body", "Mine now")])
        .await
        .assert_forbidden();
    app.delete(&url).acting_as(&other).await.assert_forbidden();

    let kept = Note::find(note.id).await?.expect("still there");
    assert_eq!(kept.title, note.title);
    Ok(())
}

#[laravel::test]
async fn search_finds_only_your_own_notes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for (title, body) in [
        ("Milk", "Two bottles"),
        ("Shopping", "Buy MILK"),
        ("Sale", "100% off"),
        ("Loan", "1000 at 5 percent"),
        ("snake_case", "A name"),
    ] {
        create!(Note {
            user_id: user.id,
            title,
            body
        })
        .await?;
    }
    create!(Note::factory() { title: "Milk", body: "Someone else's" }).await?;

    for (search, titles) in [
        ("milk", vec!["Shopping", "Milk"]),
        ("100%25", vec!["Sale"]),
        ("_", vec!["snake_case"]),
        ("nothing", vec![]),
        ("", vec!["snake_case", "Loan", "Sale", "Shopping", "Milk"]),
    ] {
        app.get(format!("/notes?search={search}"))
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .satisfies("notes.data", |notes: Vec<serde_json::Value>| {
                notes
                    .iter()
                    .map(|note| note["title"].as_str().unwrap())
                    .collect::<Vec<_>>()
                    == titles
            });
    }
    Ok(())
}

#[laravel::test]
async fn the_second_page_has_the_rest(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let notes = Note::factory().count(25).for_(Note::user, &user).create().await?;

    app.get("/notes")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 20)
        .equals("notes.data.0.id", notes[24].id);
    app.get("/notes?page=2")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 5)
        .equals("notes.data.4.id", notes[0].id);
    Ok(())
}

#[laravel::test]
async fn a_note_that_moved_to_the_next_page_shows_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Note::factory().count(25).for_(Note::user, &user).create().await?;

    let list = app.get("/notes").acting_as(&user).await;
    Note::factory().for_(Note::user, &user).create().await?;
    let more = app.get("/notes?page=2").acting_as(&user).await;

    let page = serde_json::to_value(more.assert_inertia().page()).unwrap();
    // Inertia adds the rows of the next page to `notes.data`, except the ones that match on this key.
    assert_eq!(page["mergeProps"], json!(["notes.data"]));
    assert_eq!(page["matchPropsOn"], json!(["notes.data.id"]));
    let last = list.assert_inertia().prop("notes.data.19.id").cloned();
    more.assert_inertia().equals("notes.data.0.id", last);
    Ok(())
}

#[laravel::test]
async fn a_form_sent_twice_saves_one_note(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    // A key belongs to the logged-in user, so this test needs a real login.
    let login = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let mut pages = Vec::new();
    for _ in 0..2 {
        let saved = app
            .post("/notes")
            .with_cookies_from(&login)
            .header("x-inertia", "true")
            .header("idempotency-key", "018f2f4e-4a53-7cc1-9c5e-2b1f0a7d9e10")
            .form([("title", "Groceries"), ("body", "Milk")])
            .await;
        saved.assert_redirect();
        pages.push(saved.header("location").map(str::to_owned));
    }

    assert_eq!(pages[0], pages[1]);
    app.assert_database_count("notes", 1).await;
    Ok(())
}

#[laravel::test]
async fn errors_name_the_field(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/notes")
        .acting_as(&user)
        .form([("title", ""), ("body", "")])
        .await
        .assert_invalid(&["title", "body"]);
    app.post("/notes")
        .acting_as(&user)
        .form([("title", "a".repeat(256).as_str()), ("body", "Milk")])
        .await
        .assert_invalid(&["title"]);
    app.assert_database_empty("notes").await;
    Ok(())
}

#[laravel::test]
async fn deleting_the_account_deletes_its_notes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Note::factory().count(2).for_(Note::user, &user).create().await?;
    let kept = Note::factory().create().await?;

    app.delete("/settings/profile")
        .acting_as(&user)
        .form([("password", "password")])
        .await
        .assert_redirect_to("/");

    app.assert_database_count("notes", 1).await;
    app.assert_model_exists(&kept).await;
    Ok(())
}

#[laravel::test]
async fn the_dashboard_has_the_titles_of_your_last_notes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let notes = Note::factory().count(6).for_(Note::user, &user).create().await?;
    Note::factory().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .has_count("notes", 5)
        // The app keeps this page on the phone, so the text of a note stays out of it.
        .equals("notes.0", json!({ "id": notes[5].id, "title": notes[5].title }))
        .equals("notes.4.id", notes[1].id);
    Ok(())
}
