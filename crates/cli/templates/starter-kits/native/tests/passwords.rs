use app::models::User;
use laravel::testing::prelude::*;

// The native password screens clear their fields when the user's `updated_at` changes.
#[laravel::test]
async fn each_new_password_changes_when_the_user_was_updated(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mut last = user.updated_at.clone();

    for (current, password) in [
        ("password", "first-new-password"),
        ("first-new-password", "second-new-password"),
    ] {
        let user = User::find(user.id).await?.expect("still there");
        app.put("/settings/password")
            .acting_as(&user)
            .form([
                ("current_password", current),
                ("password", password),
                ("password_confirmation", password),
            ])
            .await
            .assert_redirect_to("/settings/password");
        let user = User::find(user.id).await?.expect("still there");
        assert_ne!(user.updated_at, last);
        last = user.updated_at.clone();

        app.get("/settings/password")
            .acting_as(&user)
            .await
            .assert_inertia()
            .equals("auth.user.updated_at", serde_json::json!(last));
    }
    Ok(())
}
