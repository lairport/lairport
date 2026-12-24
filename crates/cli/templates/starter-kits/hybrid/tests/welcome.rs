use laravel::testing::prelude::*;

#[laravel::test]
async fn the_welcome_page_renders(app: Application) {
    app.get("/").await.assert_ok();
}

#[laravel::test]
async fn the_app_starts_at_logging_in(app: Application) {
    app.get("/")
        .header("user-agent", "Mozilla/5.0 (Linux; Android 15) Lairport/1.0.0 (android)")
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

#[laravel::test]
async fn only_the_apps_own_scripts_run_on_a_page(app: Application) {
    // There is no policy while Vite's dev server runs.
    if std::path::Path::new("public/hot").exists() {
        return;
    }

    let page = app.get("/").await;
    page.assert_ok();
    let policy = page.headers()["content-security-policy"].to_str().unwrap();
    let nonce = policy.split('\'').find_map(|source| source.strip_prefix("nonce-"));
    let nonce = format!(r#"nonce="{}""#, nonce.expect("the policy has a nonce"));

    let html = page.text();
    let tags = html
        .split("<script")
        .skip(1)
        .filter_map(|script| script.split('>').next());
    // Inertia's page data is JSON, which never runs.
    let scripts: Vec<_> = tags.filter(|tag| !tag.contains("application/json")).collect();
    assert!(!scripts.is_empty(), "run `npm run build` first");
    for script in scripts {
        assert!(script.contains(&nonce), "<script{script}> has no nonce");
    }
}
