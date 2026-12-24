# Lairport for Laravel Rust

[Lairport](https://lairport.app) turns a Laravel Rust + Inertia app into native Android, iOS and desktop apps. This crate is its server side: the `lairport:*` commands, the app's well-known files, and request helpers that tell the app from a browser.

`lairport init` adds it to your app's `Cargo.toml` under the `lairport` name, so your code says `lairport::`:

```toml
lairport = { package = "lairport-laravel", version = "0.14" }
```

It also registers the provider in `src/app.rs`:

```rust
.with_providers(|providers| {
    providers.add(lairport::NativeServiceProvider);
})
```

Share the `native` prop from your Inertia middleware, and every page knows whether it is in the app, on which platform, and what the app draws around it:

```rust
props! {
    native => lairport::Native::from(request),
}
```

In a handler, ask the request:

```rust
use lairport::NativeRequest as _;

if request.is_phone_app() && request.native_app_at_least("1.4.0") {
    return inertia::render("Receipts/Camera", ());
}
```

The `lairport::native` middleware keeps a route to the app, and `lairport::phone` to the app on iOS and Android. A browser gets a 404.

Read the [documentation](https://docs.lairport.app).
