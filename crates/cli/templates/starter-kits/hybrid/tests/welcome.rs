use laravel::testing::prelude::*;

#[laravel::test]
async fn the_welcome_page_renders(app: Application) {
    app.get("/").await.assert_ok();
}

#[laravel::test]
async fn the_app_starts_at_logging_in(app: Application) {
    app.get("/")
        .header(
            "user-agent",
            "Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android)",
        )
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn the_app_gets_its_styles_from_the_server(app: Application) {
    let page = app
        .get("/login")
        .header(
            "user-agent",
            "Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android; header; tabs)",
        )
        .await;
    page.assert_ok();
    page.assert_see_html("<html data-app");

    let page = app.get("/login").await;
    page.assert_ok();
    page.assert_dont_see("data-app");
}
