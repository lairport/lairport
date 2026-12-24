use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use laravel::routing::{Action, resource};

use crate::http::handlers::auth::{password_reset_links, password_resets, registrations, sessions, verification};
use crate::http::handlers::notes;
use crate::http::handlers::settings::{passwords, profile};
use crate::http::handlers::{dashboard, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", registrations::create);
        route.post("/register", registrations::store);

        route.get("/login", sessions::create);
        route.post("/login", sessions::store);

        route.get("/forgot-password", password_reset_links::create);
        route.post("/forgot-password", password_reset_links::store);

        route.get("/reset-password/{token}", password_resets::create);
        route.post("/reset-password", password_resets::store);
    });

    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/dashboard", dashboard::show);

            // The app may send a form again when the answer was lost. `idempotent` saves it once.
            resource!(notes).middleware_for([Action::Store, Action::Update, Action::Destroy], lairport::idempotent);
        });

    route.middleware(Authenticate).group(|route| {
        route.get("/verify-email", verification::notice);
        route
            .post("/verify-email", verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));

        route.redirect("/settings", "/settings/profile");
        route.get("/settings/profile", profile::edit);
        route.patch("/settings/profile", profile::update);
        route.delete("/settings/profile", profile::destroy);
        route.get("/settings/password", passwords::edit);
        route.put("/settings/password", passwords::update);
        route.inertia("/settings/appearance", "settings/Appearance");

        route.post("/logout", sessions::destroy);
    });

    route.fallback(async || laravel::abort(404));
}
