# Lairport for Laravel Rust

The Laravel Rust side of [Lairport](https://lairport.app): the `lairport:*` commands, the app's well-known files, and request helpers that tell the app from a browser.

`lairport init` adds it to your app. Register the provider, then read the `native` prop or `Native` from a request:

```rust
use lairport::NativeServiceProvider;

providers.add(NativeServiceProvider);
```

Read the [documentation](https://docs.lairport.app).
