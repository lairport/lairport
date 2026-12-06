use laravel::inertia::{self, props};
use laravel::prelude::*;
use lairport::NativeRequest;

use crate::http::handlers::auth::sessions;

pub async fn show(request: Request) -> Response {
    // The app has no use for a welcome page, so it starts at logging in instead.
    if request.is_native_app() {
        return redirect!(sessions::create).into_response();
    }

    inertia::render("Welcome", props! { laravelVersion => laravel::VERSION }).into_response()
}
