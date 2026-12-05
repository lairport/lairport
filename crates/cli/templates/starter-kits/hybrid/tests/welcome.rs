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
