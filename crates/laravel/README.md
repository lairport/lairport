# Lairport for Laravel Rust

The Laravel Rust side of [Lairport](https://lairport.app): the `mobile:*` commands, the app's well-known files, and request helpers that tell the app from a browser.

`lairport init` adds it to your app. Register the provider, then read the `mobile` prop or `Mobile` from a request:

```rust
use lairport::MobileServiceProvider;

providers.add(MobileServiceProvider);
```

Read the [documentation](https://docs.lairport.app).
