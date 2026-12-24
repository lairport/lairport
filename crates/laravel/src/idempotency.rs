//! Runs a retried request once, by its `Idempotency-Key` header.

use std::pin::pin;
use std::sync::{Arc, Weak};

use laravel::axum::body::{Body, HttpBody, to_bytes};
use laravel::axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use laravel::cache;
use laravel::config::session::Driver;
use laravel::http::{Next, Request, Response, middleware};
use laravel::session::Session;
use laravel::task;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Larger response bodies are not kept; a retry then gets the status and headers alone.
const LARGEST_BODY: u64 = 1024 * 1024;

/// Larger request bodies are refused, because the middleware reads the body to fingerprint it.
const LARGEST_REQUEST: usize = 16 * 1024 * 1024;

/// How long a response is kept.
const KEPT_HOURS: i64 = 24;

/// How long a response to an offline request is kept: 7 days, because a phone can be offline for days.
const OFFLINE_KEPT_HOURS: i64 = 7 * 24;

/// How long the marker of a running request lasts, so that a crash frees its key.
const MARKER_MINUTES: i64 = 1;

/// How often the marker is written again while the handler runs.
const RENEWAL_SECONDS: i64 = 20;

/// The session key where `laravel-rust` keeps the logged-in user's ID. It doesn't export the name.
const USER_ID: &str = "_auth.web.id";

/// The header of the `409` that `inertia::location` answers an Inertia form with.
const INERTIA_LOCATION: &str = "x-inertia-location";

/// The session keys that hold a refused form's errors until a page shows them: a redirect's, and
/// those of `Inertia::with_errors`. `laravel-rust` exports neither name.
const ERRORS: [&str; 2] = ["errors", "inertia.errors"];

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
/// ```no_run
/// # fn configure() -> laravel::foundation::ApplicationBuilder {
/// # laravel::Application::configure()
/// .with_middleware(|middleware, _| {
///     middleware.web(|web| {
///         web.append(lairport::idempotent);
///     });
/// })
/// # }
/// ```
///
/// The first successful (`2xx`) response to a POST, PUT, PATCH, or DELETE request is kept in the
/// default cache store, and a request with the same key, method, path, and query gets it back, with
/// an `Idempotent-Replayed: true` header, instead of running your handler again. The same key with
/// a different body gets a `422`. A request whose first attempt is still running gets a `409`.
/// Error responses are not kept, and neither are redirects, except those of Inertia forms and
/// offline requests, so a retry runs again. Requests without the header, and Precognition checks,
/// are untouched.
///
/// A form with files counts as the same body when its files and fields are the same, even though a
/// retry separates them with a new multipart boundary.
///
/// # Who a key belongs to
///
/// A key belongs to the logged-in user, so a retry still gets the first response after the user
/// logs out and in again. A guest's key belongs to the session, and the key of a request without a
/// session to its `Authorization` header. One user never gets another's response. A request with
/// none of these runs as usual.
///
/// # Inertia forms
///
/// An Inertia form usually answers with a redirect, so the redirect of a request with an
/// `X-Inertia` header and a session is kept too, unchanged. When the session still holds validation
/// errors, no page has shown them yet and the first attempt was refused, so a retry runs your
/// handler again and the next page shows the errors. The `409` of `inertia::location` counts as a
/// redirect here.
///
/// The `cookie` session driver loses those errors together with the response, so a refused form
/// would look saved. With that driver, redirects are not kept and a retry runs again. Set
/// `SESSION_DRIVER` to `database`, `file`, or `redis` to run each form once.
///
/// # Offline requests
///
/// `native.offline` marks its requests with an `X-Lairport-Offline: 1` header. Their responses are
/// kept for 7 days, because a phone can be offline for days. Other responses are kept for 24 hours.
///
/// A page can't read a redirect that it doesn't follow. So when your handler answers a logged-in
/// user's offline request with a redirect, the response becomes a `204` with the redirect's target
/// in an `X-Lairport-Redirect` header. It is kept, and the request counts as sent. A guest's
/// redirect goes on unchanged and is not kept.
///
/// A redirect counts as sent even when it carries errors. A handler that redirects `with_errors`,
/// and your own middleware that redirects a logged-in user, must answer an offline request with
/// JSON instead, such as a `422` with the errors. A [`ValidRequest`](laravel::validation::ValidRequest)
/// already does.
///
/// # Lost connections
///
/// Your handler runs to its end and its response is kept, even when the phone disconnects first.
/// `laravel-rust` doesn't save the session then, so changes that your handler made to it are lost.
///
/// The redirect of an Inertia form is the exception. Its validation errors are lost with the
/// session, so a refused form would look saved. When the phone disconnects before your handler
/// ends, the redirect is not kept and a retry runs your handler again, even when the first attempt
/// saved the form.
///
/// A graceful shutdown of the server doesn't wait for a handler whose phone has disconnected.
/// After a crash, the key is free again within a minute.
///
/// # SQLite
///
/// SQLite lets one connection write at a time. With the cache or the sessions in the same SQLite
/// file as your data, a retry during a long transaction can get a `500` instead of a `409`. Your
/// handler still runs once when the transaction takes less than 20 seconds. A longer one can keep
/// `idempotent` from marking the request as still running, so a retry can run your handler again.
/// Redis, PostgreSQL, and MySQL do not have this limit.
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
    let offline = request.header("x-lairport-offline") == Some("1");
    let session = request.session().ok().cloned();
    // Without stored errors, a refused form's redirect looks the same as a saved one's.
    let keep_redirect = !offline
        && request.header("x-inertia").is_some()
        && session.is_some()
        && laravel::config().session.driver != Driver::Cookie;
    let Some(owner) = owner(&request, session.as_ref()).await else {
        return Ok(next.run(request).await);
    };
    let target = request.uri().path_and_query().map_or_else(|| request.path().to_owned(), |path| path.to_string());
    let name = format!("lairport:idempotency:{}", hash(&[&owner, &request.method().as_str(), &target, &key]));

    let boundary = request.header("content-type").and_then(boundary);
    // Read the body to fingerprint it, then hand the same bytes on.
    let (parts, body) = request.into_http().into_parts();
    let Ok(bytes) = to_bytes(body, LARGEST_REQUEST).await else {
        return Ok(problem(StatusCode::PAYLOAD_TOO_LARGE, "The request body is too large."));
    };
    let fingerprint = fingerprint(&bytes, boundary.as_deref());
    let request = Request::from_http(laravel::axum::http::Request::from_parts(parts, Body::from(bytes)));

    match cache::get::<Saved>(&name).await? {
        Some(saved) if saved.body() != fingerprint => return Ok(mismatch()),
        Some(Saved::Running { .. }) => return Ok(still_running()),
        Some(Saved::Done { status, headers, content, .. }) => {
            let redirect = (300..400).contains(&status) || headers.iter().any(|(name, _)| name == INERTIA_LOCATION);
            match &session {
                Some(session) if redirect && ERRORS.iter().any(|key| session.has(key)) => {
                    cache::forget(&name).await?;
                }
                Some(session) if redirect => {
                    // Such as a status message, which the page after the redirect still has to show.
                    session.reflash();
                    return Ok(replay(status, headers, content));
                }
                _ => return Ok(replay(status, headers, content)),
            }
        }
        None => {}
    }
    if !cache::add(&name, Saved::Running { body: fingerprint.clone() }, MARKER_MINUTES.minutes()).await? {
        return Ok(still_running());
    }

    // Dropped together with this request when the phone disconnects.
    let connection = Arc::new(());
    let redirects = keep_redirect.then(|| Arc::downgrade(&connection));
    // In a task of its own, so a dropped connection doesn't stop the handler or lose its response.
    let attempt = task::spawn({
        let name = name.clone();
        async move {
            let response = run(next, request, &name, &fingerprint).await;
            let signed_in = session.is_some_and(|session| user_id(&session).is_some());
            let response = if offline && signed_in { mark_redirect(response) } else { response };
            let hours = if offline { OFFLINE_KEPT_HOURS } else { KEPT_HOURS };
            keep(response, &name, fingerprint, hours, redirects).await
        }
    });
    let attempt = attempt.await;
    drop(connection);
    match attempt {
        Ok(response) => response,
        Err(error) if error.is_panic() => {
            forget(&name).await;
            std::panic::resume_unwind(error.into_panic())
        }
        Err(error) => Err(error.into()),
    }
}

/// Runs the handler, and writes its marker again while it runs.
async fn run(next: Next, request: Request, name: &str, fingerprint: &str) -> Response {
    let mut handler = pin!(next.run(request));
    loop {
        task::select! {
            response = &mut handler => return response,
            () = task::sleep(RENEWAL_SECONDS.seconds()) => {}
        }
        let marker = Saved::Running { body: fingerprint.to_owned() };
        let mut renewal = pin!(cache::put(name, marker, MARKER_MINUTES.minutes()));
        // The handler goes on during the write, which may need a database lock that it holds.
        task::select! {
            response = &mut handler => {
                // Let the write end first, so that it can't replace the finished response.
                if let Err(error) = renewal.await {
                    laravel::report(error);
                }
                return response;
            }
            renewed = &mut renewal => {
                if let Err(error) = renewed {
                    laravel::report(error);
                }
            }
        }
    }
}

/// Turns a redirect into a `204` that a page can read. Other responses are unchanged.
fn mark_redirect(response: Response) -> Response {
    let mut response = response.into_http();
    if response.status().is_redirection()
        && let Some(location) = response.headers_mut().remove("location")
    {
        *response.status_mut() = StatusCode::NO_CONTENT;
        *response.body_mut() = Body::empty();
        let headers = response.headers_mut();
        headers.remove("content-length");
        headers.remove("content-type");
        headers.insert("x-lairport-redirect", location);
    }
    Response::from_http(response)
}

/// Keeps a successful response, and frees the key of any other. With `redirects`, also keeps a
/// redirect while that connection lasts: only then does the session save the redirect's errors,
/// which are out of reach here.
async fn keep(
    response: Response,
    name: &str,
    fingerprint: String,
    hours: i64,
    redirects: Option<Weak<()>>,
) -> laravel::Result<Response> {
    let status = response.status();
    // `lairport::minimum_version` sends an old app to the update page before the handler runs, so the
    // form must run after the update.
    let location = status == StatusCode::CONFLICT
        && response.headers().get(INERTIA_LOCATION).is_some_and(|location| location != crate::update::PATH);
    let redirect = status.is_redirection() || location;
    let connected = || redirects.as_ref().is_some_and(|connection| connection.strong_count() > 0);
    if !status.is_success() && !(redirect && connected()) {
        forget(name).await;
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

    // The handler has done its work, so a cache that fails must not turn the response into an error.
    let saved = Saved::Done { body: fingerprint, status: parts.status.as_u16(), headers, content };
    if cache::put(name, &saved, hours.hours()).await.is_err()
        && let Err(error) = cache::put(name, &saved, hours.hours()).await
    {
        laravel::report(error);
    }
    // The phone may have disconnected during the write.
    if redirect && !connected() {
        forget(name).await;
    }

    Ok(Response::from_http(laravel::axum::http::Response::from_parts(parts, body)))
}

/// Frees a key, so a retry runs again.
async fn forget(name: &str) {
    if let Err(error) = cache::forget(name).await {
        laravel::report(error);
    }
}

/// Who the key belongs to: the logged-in user, or else the session, or else the credentials in the
/// `Authorization` header.
async fn owner(request: &Request, session: Option<&Session>) -> Option<String> {
    if let Some(session) = session {
        // This also logs in a user who comes back with a remember cookie.
        let signed_in = request.authenticated().await.unwrap_or(false);
        return Some(match user_id(session) {
            Some(id) if signed_in => format!("user:{id}"),
            _ => format!("session:{}", session.id()),
        });
    }
    request.header("authorization").map(|credentials| format!("authorization:{credentials}"))
}

/// The logged-in user's ID as JSON, so that `1` and `"1"` are different users.
fn user_id(session: &Session) -> Option<serde_json::Value> {
    session.get(USER_ID)
}

/// The hash of a request's body. A multipart body is hashed without its boundary, which is new on
/// every attempt.
fn fingerprint(body: &[u8], boundary: Option<&str>) -> String {
    let Some(boundary) = boundary else {
        return hash(&[&body]);
    };
    let delimiter = format!("\r\n--{boundary}").into_bytes();
    let mut parts: Vec<&[u8]> = Vec::new();
    let mut rest = body;
    // The first delimiter has no line break before it when the body starts with it.
    if let Some(after) = body.strip_prefix(&delimiter[2..]) {
        parts.push(&[]);
        rest = after;
    }
    while let Some(end) = rest.windows(delimiter.len()).position(|bytes| bytes == delimiter) {
        parts.push(&rest[..end]);
        rest = &rest[end + delimiter.len()..];
    }
    parts.push(rest);
    hash(&parts.iter().map(|part| part as &dyn AsRef<[u8]>).collect::<Vec<_>>())
}

/// The boundary in a `multipart/form-data` content type.
fn boundary(content_type: &str) -> Option<String> {
    let (kind, parameters) = content_type.split_once(';')?;
    if !kind.trim().eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    parameters.split(';').find_map(|parameter| {
        let (name, value) = parameter.split_once('=')?;
        let value = value.trim().trim_matches('"');
        (name.trim().eq_ignore_ascii_case("boundary") && !value.is_empty()).then(|| value.to_owned())
    })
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
