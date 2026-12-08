# Lairport for Laravel Rust

[Lairport](https://lairport.app) turns a Laravel Rust + Inertia app into native Android, iOS and desktop apps. This crate is its server side: the `lairport:*` commands, the app's well-known files, and request helpers that tell the app from a browser.

`lairport init` adds it to your app's `Cargo.toml` under the `lairport` name, so your code says `lairport::`:

```toml
lairport = { package = "lairport-laravel", version = "0.6" }
```

Register the provider, then read the `native` prop or `Native` from a request:

```rust
use lairport::NativeServiceProvider;

providers.add(NativeServiceProvider);
```

Read the [documentation](https://docs.lairport.app).
