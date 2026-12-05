use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn users_can_update_their_profile(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .form([("name", "Taylor Otwell"), ("email", "taylor@laravel.com")])
        .await
        .assert_redirect_to("/settings/profile");

    let user = User::find(user.id).await?.expect("still there");
    assert_eq!(user.name, "Taylor Otwell");
    assert_eq!(user.email, "taylor@laravel.com");
    assert!(user.email_verified_at.is_none(), "a new address needs verifying again");
    Ok(())
}

#[laravel::test]
async fn keeping_the_email_keeps_it_verified(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .form([("name", "Taylor"), ("email", user.email.as_str())])
        .await
        .assert_redirect_to("/settings/profile");

    assert!(
        User::find(user.id)
            .await?
            .expect("still there")
            .email_verified_at
            .is_some()
    );
    Ok(())
}

#[laravel::test]
async fn the_email_must_not_belong_to_someone_else(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .form([("name", "Taylor"), ("email", other.email.as_str())])
        .await
        .assert_invalid(&["email"]);
    Ok(())
}

#[laravel::test]
async fn the_password_changes_only_with_the_current_one(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "wrong-password"),
            ("password", "new-password-123"),
            ("password_confirmation", "new-password-123"),
        ])
        .await
        .assert_invalid(&["current_password"]);

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "new-password-123"),
            ("password_confirmation", "new-password-123"),
        ])
        .await
        .assert_redirect_to("/settings/password");

    // The new password logs in.
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password-123")])
        .await
        .assert_authenticated();
    Ok(())
}

#[laravel::test]
async fn changing_the_password_keeps_this_session_logged_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let login = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let changed = app
        .put("/settings/password")
        .with_cookies_from(&login)
        .form([
            ("current_password", "password"),
            ("password", "new-password-123"),
            ("password_confirmation", "new-password-123"),
        ])
        .await;
    changed.assert_redirect_to("/settings/password");

    app.get("/settings/password")
        .with_cookies_from(&changed)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn users_can_delete_their_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete("/settings/profile")
        .acting_as(&user)
        .form([("password", "wrong-password")])
        .await
        .assert_invalid(&["password"]);
    assert!(User::find(user.id).await?.is_some(), "a wrong password deletes nothing");

    app.delete("/settings/profile")
        .acting_as(&user)
        .form([("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_guest();
    assert!(User::find(user.id).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn guests_cannot_open_settings(app: Application) {
    app.get("/settings/profile").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn users_can_open_each_settings_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/profile");

    for (uri, component) in [
        ("/settings/profile", "settings/Profile"),
        ("/settings/password", "settings/Password"),
        ("/settings/appearance", "settings/Appearance"),
    ] {
        app.get(uri)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .component(component);
    }
    Ok(())
}
