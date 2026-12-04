//! Runs a retried request once, by its `Idempotency-Key` header.

use laravel::axum::body::{Body, HttpBody, to_bytes};
use laravel::axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use laravel::cache;
use laravel::http::{Next, Request, Response, middleware};
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

/// Larger response bodies are not kept; a retry then gets the status and headers alone.
const LARGEST_BODY: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
enum Saved {
    Running,
    Done { status: u16, headers: Vec<(String, String)>, body: Option<String> },
}

/// Runs a request that carries an `Idempotency-Key` header once, so a retry after a lost
/// response doesn't save the same thing twice. `mobile.offline` sends the header with every
/// request it sends or queues, and keeps the key the same on every attempt.
///
/// Add it to the `web` group in `src/app.rs`:
///
/// ```ignore
/// .with_middleware(|middleware, _| {
///     middleware.web(|web| {
///         web.append(laravel_mobile::idempotent);
///     });
/// })
/// ```
///
/// The first successful response to a POST, PUT, PATCH, or DELETE request is kept in the default
/// cache store for 24 hours, and a request with the same key, method, and path gets it back,
/// with an `Idempotent-Replayed: true` header, instead of running your handler again. A request
/// whose first attempt is still running gets a `409`. Error responses are not kept, because the
/// handler changed nothing, so a retry runs again. Requests without the header are untouched.
#[middleware]
pub async fn idempotent(request: Request, next: Next) -> laravel::Result<Response> {
    let key = match request.header("idempotency-key") {
        Some(key) if matches!(*request.method(), Method::POST | Method::PUT | Method::PATCH | Method::DELETE) => {
            key.to_owned()
        }
        _ => return Ok(next.run(request).await),
    };
    if !(16..=255).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Ok(problem(
            StatusCode::BAD_REQUEST,
            "The Idempotency-Key header must be 16 to 255 letters, digits, dashes, or underscores.",
        ));
    }

    let name = format!("laravel-mobile:idempotency:{}:{}:{key}", request.method(), request.path());
    match cache::get::<Saved>(&name).await? {
        Some(Saved::Done { status, headers, body }) => return Ok(replay(status, headers, body)),
        Some(Saved::Running) => return Ok(still_running()),
        None if !cache::add(&name, Saved::Running, 1.minutes()).await? => return Ok(still_running()),
        None => {}
    }

    let response = next.run(request).await;
    if !(response.status().is_success() || response.status().is_redirection()) {
        cache::forget(&name).await?;
        return Ok(response);
    }

    let (parts, body) = response.into_http().into_parts();
    let headers = parts
        .headers
        .iter()
        .filter(|(name, _)| *name != "set-cookie")
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
        .collect();
    let small = body.size_hint().upper().is_some_and(|size| size <= LARGEST_BODY);
    let (body, saved) = if small {
        let bytes = to_bytes(body, LARGEST_BODY as usize).await?;
        let text = String::from_utf8(bytes.to_vec()).ok();
        (Body::from(bytes), text)
    } else {
        (body, None)
    };
    cache::put(&name, Saved::Done { status: parts.status.as_u16(), headers, body: saved }, 24.hours()).await?;

    Ok(Response::from_http(laravel::axum::http::Response::from_parts(parts, body)))
}

fn replay(status: u16, headers: Vec<(String, String)>, body: Option<String>) -> Response {
    let mut response = laravel::axum::http::Response::new(Body::from(body.unwrap_or_default()));
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    for (name, value) in headers {
        if let (Ok(name), Ok(value)) = (HeaderName::try_from(name), HeaderValue::try_from(value)) {
            response.headers_mut().append(name, value);
        }
    }
    response.headers_mut().insert("idempotent-replayed", HeaderValue::from_static("true"));
    Response::from_http(response)
}

fn still_running() -> Response {
    problem(StatusCode::CONFLICT, "A request with this Idempotency-Key is still running. Try again in a moment.")
        .with_header("retry-after", "1")
}

fn problem(status: StatusCode, message: &str) -> Response {
    Response::new(laravel::http::Json(serde_json::json!({ "message": message }))).with_status(status)
}
