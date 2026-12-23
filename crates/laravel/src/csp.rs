//! Limits the scripts a page may run, with a `Content-Security-Policy` header.

use laravel::axum::http::header::CONTENT_SECURITY_POLICY;
use laravel::http::{Next, Request, Response, middleware};
use laravel::{str, view};

/// Sends a `Content-Security-Policy` header, so the browser and the app refuse a script that
/// someone managed to put on your page. In the app such a script could use the device features your
/// pages use.
///
/// Add it to the `web` group in `src/app.rs`:
///
/// ```no_run
/// # use laravel::Application;
/// # let _ = Application::configure()
/// .with_middleware(|middleware, _| {
///     middleware.web(|web| {
///         web.append(lairport::content_security_policy);
///     });
/// })
/// # ;
/// ```
///
/// Each request gets a new nonce, and the header is:
///
/// ```text
/// script-src 'self' 'nonce-…'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'
/// ```
///
/// The tags of `vite(...)` and `vite_react_refresh()` carry the nonce. Give it to each inline
/// script in your views yourself. Attributes such as `onclick="..."` can't have one and don't run:
///
/// ```html
/// <script nonce="{{ csp_nonce() }}">
/// ```
///
/// While Vite's dev server runs, there is no nonce and no header.
///
/// # What it does not stop
///
/// - A JavaScript file on your own host, such as an upload that you serve from it. Serve what users
///   upload from another host.
/// - A script that runs anyway can send data to any server. The policy has no `connect-src`, which
///   would break Reverb, uploads to S3, and analytics until you list their hosts.
/// - It doesn't replace escaping. Keep user content out of `dangerouslySetInnerHTML` and the `safe`
///   filter.
///
/// # Scripts from another host
///
/// A `Content-Security-Policy` header that your app sets stays as it is. To load a script from a CDN
/// or from Stripe, send your own policy with the same nonce, from a middleware next to this one:
///
/// ```no_run
/// use laravel::http::{Next, Request, Response, middleware};
/// use laravel::view;
///
/// #[middleware]
/// pub async fn allow_stripe(request: Request, next: Next) -> Response {
///     let response = next.run(request).await;
///     // There is no nonce while Vite's dev server runs.
///     let Some(nonce) = view::csp_nonce() else {
///         return response;
///     };
///     response.with_header(
///         "content-security-policy",
///         format!(
///             "script-src 'self' 'nonce-{nonce}' https://js.stripe.com; \
///              object-src 'none'; base-uri 'self'; frame-ancestors 'self'"
///         ),
///     )
/// }
/// ```
#[middleware]
pub async fn content_security_policy(request: Request, next: Next) -> laravel::Result<Response> {
    // The file `vite(...)` looks for. The dev server's scripts come from another origin.
    if laravel::config().app.public_path("hot").exists() {
        return Ok(next.run(request).await);
    }

    // A middleware of the app may have set a nonce for its own policy.
    let nonce = view::csp_nonce().unwrap_or_else(|| str::random(32));
    view::use_csp_nonce(&nonce);

    let response = next.run(request).await;
    if response.headers().contains_key(CONTENT_SECURITY_POLICY) {
        return Ok(response);
    }
    Ok(response.with_header(
        CONTENT_SECURITY_POLICY,
        format!("script-src 'self' 'nonce-{nonce}'; object-src 'none'; base-uri 'self'; frame-ancestors 'self'"),
    ))
}
