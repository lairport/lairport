use app::models::User;
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::mail;
use laravel::model::create;
use laravel::task;
use laravel::testing::prelude::*;

const APP: &str = "Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android)";

#[laravel::test]
async fn guests_are_redirected_from_the_dashboard_to_login(app: Application) {
    app.get("/dashboard").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn users_can_view_the_dashboard(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("auth.user.email", user.email.as_str());

    Ok(())
}

#[laravel::test]
async fn new_users_can_register(app: Application) {
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("name", "Taylor Otwell"),
            ("email", "taylor@laravel.com"),
            ("password", "password123"),
            ("password_confirmation", "password123"),
        ])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated();
    assert_eq!(
        mail.queued::<VerificationEmail>().len(),
        1,
        "a verification link goes out"
    );

    app.assert_database_has(
        "users",
        json!({ "name": "Taylor Otwell", "email": "taylor@laravel.com" }),
    )
    .await;
}

#[laravel::test]
async fn users_cannot_register_with_an_email_that_is_taken(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/register")
        .form([
            ("name", "Taylor Otwell"),
            ("email", user.email.as_str()),
            ("password", "password123"),
            ("password_confirmation", "password123"),
        ])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn an_email_matches_in_any_case(app: Application) -> laravel::Result<()> {
    let register = |email| {
        app.post("/register").form([
            ("name", "Taylor Otwell"),
            ("email", email),
            ("password", "password123"),
            ("password_confirmation", "password123"),
        ])
    };

    register("Taylor@Laravel.com").await.assert_authenticated();
    register("TAYLOR@laravel.com").await.assert_invalid(&["email"]);

    for email in ["taylor@laravel.com", "Taylor@Laravel.com"] {
        app.post("/login")
            .form([("email", email), ("password", "password123")])
            .await
            .assert_authenticated();
    }

    Ok(())
}

#[laravel::test]
async fn the_app_remembers_new_users(app: Application) {
    let register = |email| {
        app.post("/register").form([
            ("name", "Taylor Otwell"),
            ("email", email),
            ("password", "password123"),
            ("password_confirmation", "password123"),
        ])
    };

    register("app@laravel.com")
        .header("user-agent", APP)
        .await
        .assert_authenticated()
        .assert_cookie_present("remember_web");
    register("browser@laravel.com")
        .await
        .assert_authenticated()
        .assert_cookie_missing("remember_web");
}

#[laravel::test]
async fn the_login_page_knows_when_it_is_in_the_app(app: Application) {
    app.get("/login")
        .header("user-agent", APP)
        .await
        .assert_inertia()
        .component("auth/Login")
        .equals("native.is_app", true);
    app.get("/login").await.assert_inertia().equals("native.is_app", false);
}

#[laravel::test]
async fn users_can_log_in(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    Ok(())
}

/// Your app as it runs on your machine. It has no `refresh_database`, which only runs in the
/// `testing` environment, so a test of it must not write to the database.
fn local_app() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "local"),
            ("CACHE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("SESSION_DRIVER", "memory"),
        ])
        .create()
}

#[laravel::test(app = local_app)]
async fn the_login_form_keeps_its_session_through_a_tunnel(app: Application) {
    // `lairport dev --tunnel` forwards https from this machine. A phone blocks a redirect to http.
    let login = app
        .post("/login")
        .header("host", "tunnel.example.com")
        .header("x-forwarded-proto", "https")
        .header("referer", "https://tunnel.example.com/login")
        .form([("email", ""), ("password", "")])
        .await;
    login.assert_redirect_to("https://tunnel.example.com/login");

    app.get("/login")
        .header("host", "tunnel.example.com")
        .header("x-forwarded-proto", "https")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_inertia()
        .has("errors.email");
}

#[laravel::test]
async fn users_cannot_log_in_with_the_wrong_password(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "wrong-password")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_attempts_are_throttled_after_five_failures(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    for _ in 0..5 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "wrong-password")])
            .await
            .assert_invalid(&["email"]);
    }

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_invalid_messages(&[("email", "Too many login attempts.")])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_attempts_sent_at_once_are_throttled_too(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    let answers = task::map(0..10, 10, async |_| {
        let response = app
            .post("/login")
            .json(json!({ "email": user.email, "password": "wrong-password" }))
            .await;
        Ok::<_, laravel::Error>(response.text())
    })
    .await?;

    let checked = answers
        .iter()
        .filter(|answer| answer.contains("These credentials do not match our records."))
        .count();
    let throttled = answers
        .iter()
        .filter(|answer| answer.contains("Too many login attempts."))
        .count();
    assert_eq!((checked, throttled), (5, 5));

    Ok(())
}

#[laravel::test]
async fn users_can_log_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn users_can_reset_their_password(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.to_uppercase())])
        .await
        .assert_redirect();

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = &emails[0].mailable().token;

    app.get(format!("/reset-password/{token}?email={}", user.email))
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ResetPassword")
        .equals("email", user.email.as_str());

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.to_uppercase().as_str()),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_redirect_to("/login");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}
