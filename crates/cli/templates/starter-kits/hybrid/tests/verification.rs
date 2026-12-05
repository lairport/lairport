use app::models::User;
use laravel::auth::VerificationEmail;
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn unverified_users_are_sent_to_the_notice(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");
    app.get("/verify-email")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/VerifyEmail");
    Ok(())
}

#[laravel::test]
async fn users_can_verify_their_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();

    let emails = mail.queued::<VerificationEmail>();
    let link = &emails[0].mailable().url;
    app.get(link).acting_as(&user).await.assert_redirect_to("/dashboard");

    let user = User::find(user.id).await?.expect("still there");
    assert!(user.email_verified_at.is_some());
    app.get("/dashboard").acting_as(&user).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn a_link_for_an_old_address_is_refused(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();
    let link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();

    app.patch("/settings/profile")
        .acting_as(&user)
        .form([("name", user.name.as_str()), ("email", "new@example.com")])
        .await
        .assert_redirect_to("/settings/profile");
    assert_eq!(
        mail.queued::<VerificationEmail>().len(),
        2,
        "the new address gets its own link"
    );

    let user = User::find(user.id).await?.expect("still there");
    app.get(&link)
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");
    assert!(
        User::find(user.id)
            .await?
            .expect("still there")
            .email_verified_at
            .is_none()
    );
    Ok(())
}
