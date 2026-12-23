//! Runs a retried request once, by its `Idempotency-Key` header.

use laravel::axum::body::{Body, HttpBody, to_bytes};
use laravel::axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use laravel::cache;
use laravel::http::{Next, Request, Response, middleware};
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Larger response bodies are not kept; a retry then gets the status and headers alone.
const LARGEST_BODY: u64 = 1024 * 1024;

/// Larger request bodies are refused, because the middleware reads the body to fingerprint it.
const LARGEST_REQUEST: usize = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
enum Saved {
    Running { body: String },
    Done { body: String, status: u16, headers: Vec<(String, String)>, content: Option<String> },
}

impl Saved {
    fn body(&self) -> &str {
        match self {
            Saved::Running { body } | Saved::Done { body, .. } => body,
        }
    }
}

/// Runs a request that carries an `Idempotency-Key` header once, so a retry after a lost
/// response doesn't save the same thing twice. `native.offline` sends the header with every
/// request it sends or queues, and keeps the key the same on every attempt.
///
/// Add it to the `web` group in `src/app.rs`, after the group's session middleware:
///
/// ```ignore
/// .with_middleware(|middleware, _| {
///     middleware.web(|web| {
///         web.append(lairport::idempotent);
///     });
/// })
/// ```
///
/// A key belongs to the session that sent it, or for a request without a session, to its
/// `Authorization` header, so one user never gets another's response. A request with neither
/// runs as usual. The first successful (`2xx`) response to a POST, PUT, PATCH, or DELETE request
/// is kept in the default cache store for 24 hours, and a request with the same key, method, path,
/// and query gets it back, with an `Idempotent-Replayed: true` header, instead of running your
/// handler again. The same key with a different body gets a `422`. A request whose first attempt
/// is still running gets a `409`. Redirects and error responses are not kept, so a retry runs
/// again. Requests without the header, and Precognition checks, are untouched.
#[middleware]
pub async fn idempotent(request: Request, next: Next) -> laravel::Result<Response> {
    // A Precognition check only validates, so its `204` must not stand in for the real submission.
    let precognitive = request.header("precognition") == Some("true");
    let key = match request.header("idempotency-key") {
        Some(key)
            if !precognitive
                && matches!(*request.method(), Method::POST | Method::PUT | Method::PATCH | Method::DELETE) =>
        {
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
    let Some(owner) = owner(&request) else {
        return Ok(next.run(request).await);
    };
    let target = request.uri().path_and_query().map_or_else(|| request.path().to_owned(), |path| path.to_string());
    let name = format!("lairport:idempotency:{}", hash(&[&owner, &request.method().as_str(), &target, &key]));

    // Read the body to fingerprint it, then hand the same bytes on.
    let (parts, body) = request.into_http().into_parts();
    let Ok(bytes) = to_bytes(body, LARGEST_REQUEST).await else {
        return Ok(problem(StatusCode::PAYLOAD_TOO_LARGE, "The request body is too large."));
    };
    let fingerprint = hash(&[&bytes]);
    let request = Request::from_http(laravel::axum::http::Request::from_parts(parts, Body::from(bytes)));

    match cache::get::<Saved>(&name).await? {
        Some(saved) if saved.body() != fingerprint => return Ok(mismatch()),
        Some(Saved::Done { status, headers, content, .. }) => return Ok(replay(status, headers, content)),
        Some(Saved::Running { .. }) => return Ok(still_running()),
        None if !cache::add(&name, Saved::Running { body: fingerprint.clone() }, 1.minutes()).await? => {
            return Ok(still_running());
        }
        None => {}
    }

    let response = next.run(request).await;
    if !response.status().is_success() {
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
    let (body, content) = if small {
        let bytes = to_bytes(body, LARGEST_BODY as usize).await?;
        let text = String::from_utf8(bytes.to_vec()).ok();
        (Body::from(bytes), text)
    } else {
        (body, None)
    };
    let saved = Saved::Done { body: fingerprint, status: parts.status.as_u16(), headers, content };
    cache::put(&name, saved, 24.hours()).await?;

    Ok(Response::from_http(laravel::axum::http::Response::from_parts(parts, body)))
}

/// Who the key belongs to: the session, or else the credentials in the `Authorization` header.
fn owner(request: &Request) -> Option<String> {
    if let Ok(session) = request.session() {
        return Some(format!("session:{}", session.id()));
    }
    request.header("authorization").map(|credentials| format!("authorization:{credentials}"))
}

fn hash(parts: &[&dyn AsRef<[u8]>]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        let part = part.as_ref();
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part);
    }
    digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn replay(status: u16, headers: Vec<(String, String)>, content: Option<String>) -> Response {
    let mut response = laravel::axum::http::Response::new(Body::from(content.unwrap_or_default()));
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

fn mismatch() -> Response {
    problem(
        StatusCode::UNPROCESSABLE_ENTITY,
        "This Idempotency-Key was already used for a different request. Send a new key with each new request.",
    )
}

fn problem(status: StatusCode, message: &str) -> Response {
    Response::new(laravel::http::Json(serde_json::json!({ "message": message }))).with_status(status)
}
