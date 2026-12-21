# hrpc-rs

`hrpc-rs` (library crate `hrpc`) is a pure-Rust code generator that compiles Holepunch `hrpc.json` specifications into typed async clients and server routers. It is built for Rust services communicating over `bare-rpc-rs` with `hyperschema-rs`-generated `compact-encoding` codecs.

## What It Generates

Given an `hrpc.json` spec and the path to your generated `hyperschema` module, `hrpc::generate` / `hrpc::build` emits a single Rust file containing:

- `pub mod commands`: `u64` command ID constants derived from each handler's `id` and `name`.
- `pub struct HrpcClient`: Typed wrapper around `bare_rpc::Rpc` with:
  - Unary request/response methods (`async fn ... -> bare_rpc::Result<Res>`).
  - Server-streaming methods returning `bare_rpc::IncomingStream` (for `raw`/`buffer`) or `TypedStream<Res>` (for schema-decoded streams).
  - Fire-and-forget event methods (`fn ... -> bare_rpc::Result<()>`) for `send: true` or response-less handlers.
- `pub trait HrpcHandler` and `pub fn into_router<H: HrpcHandler>(Arc<H>) -> bare_rpc::CommandRouter`: Server-side dispatch with request decoding and cancellation signals.

Built-in primitive type bindings supported alongside `@namespace/type` schema references: `buffer`/`raw` (`bare_rpc::Bytes`), `string`/`utf8` (`String`), `uint` (`u64`), `int` (`i64`), and `bool`. The crate uses `#![forbid(unsafe_code)]`.

## Quickstart

Add `hrpc-rs` as a build dependency (requires Rust 1.90+, edition 2024):

```toml
[build-dependencies]
hrpc-rs = { git = "https://github.com/ayooooo123/hrpc-rs" }
```

Invoke `hrpc::build` from `build.rs` (it writes `OUT_DIR/<out_file>` and emits `cargo:rerun-if-changed`):

```rust
// build.rs
fn main() {
    hyperschema::build(
        "spec/ipc-schema/schema.json",
        "ipc_schema.rs",
        &hyperschema::Options::new(),
    )
    .unwrap();

    hrpc::build(
        "spec/ipc-hrpc/hrpc.json",
        "ipc_hrpc.rs",
        "super::ipc_schema",
    )
    .unwrap();
}
```

Include the generated file in your crate:

```rust
pub mod ipc_schema {
    include!(concat!(env!("OUT_DIR"), "/ipc_schema.rs"));
}

pub mod ipc_hrpc {
    include!(concat!(env!("OUT_DIR"), "/ipc_hrpc.rs"));
}
```

For in-memory code generation (e.g. tests or custom tooling), call `hrpc::generate(hrpc_json, schema_module)`.

## Testing

```bash
cargo test
```

## License

Dual-licensed under `MIT OR Apache-2.0`.
