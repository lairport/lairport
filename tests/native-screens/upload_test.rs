use app::models::{Note, User};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;

// The form as `@lairport/core` sends it: a POST with `_method` in front of the file.
#[laravel::test]
async fn a_form_with_a_file_reaches_a_patch_route(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/upload")
        .acting_as(&user)
        .form([("_method", "patch"), ("title", "Upload")])
        .attach("file", Attachment::from_data("abc", "check.bin"))
        .await
        .assert_redirect_to("/upload");

    let note = Note::query().first().await?.expect("saved");
    assert_eq!(note.title, "Upload");
    assert_eq!(
        note.body,
        "check.bin 3 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    Ok(())
}

#[laravel::test]
async fn a_plain_post_does_not_reach_it(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/upload")
        .acting_as(&user)
        .form([("title", "Upload")])
        .attach("file", Attachment::from_data("abc", "check.bin"))
        .await
        .assert_status(405);
    app.assert_database_empty("notes").await;
    Ok(())
}
