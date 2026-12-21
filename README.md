# hrpc-rs

`hrpc-rs` (library crate `hrpc`) is a pure-Rust code generator that compiles Holepunch `hrpc.json` specifications into typed async clients and server routers. It is built for Rust services communicating over `bare-rpc-rs` with `hyperschema-rs`-generated `compact-encoding` codecs.

## What It Generates

Given an `hrpc.json` spec and the path to your generated `hyperschema` module, `hrpc::generate` and `hrpc::build` emit a single Rust source file containing:

- `pub mod commands`: `u64` command ID constants in `SCREAMING_SNAKE_CASE` derived from each handler's `id` and `name`.
- `pub struct TypedStream<T>`: Async wrapper around `bare_rpc::IncomingStream` with `next(&mut self) -> Option<bare_rpc::Result<T>>` and `cancel(self, reason: bare_rpc::RemoteError)` for schema-decoded server streams.
- `pub struct HrpcClient`: Cloneable wrapper around `bare_rpc::Rpc` (`HrpcClient::new(rpc)`, `rpc(&self)`) with one method per handler:
  - Unary request/response: `pub async fn <name>(&self, val: &Req) -> bare_rpc::Result<Res>`.
  - Raw server-streaming (`"name": "raw"` or `"buffer"` with `"stream": true`): `pub async fn <name>(&self, val: &Req) -> bare_rpc::Result<bare_rpc::IncomingStream>`.
  - Typed server-streaming (`"stream": true` with a schema or primitive type): `pub async fn <name>(&self, val: &Req) -> bare_rpc::Result<TypedStream<Res>>`.
  - Fire-and-forget events (`"send": true` or omitted `response`): `pub fn <name>(&self, val: &Req) -> bare_rpc::Result<()>`.
- `pub trait HrpcHandler: Send + Sync + 'static`: Async server trait with `on_<name>` methods receiving decoded requests, `bare_rpc::CancelSignal` (for unary and streaming handlers), and `bare_rpc::OutgoingStream` (for streaming handlers).
- `pub fn into_router<H: HrpcHandler>(handler: Arc<H>) -> bare_rpc::CommandRouter`: Wires all handlers onto a `bare_rpc::CommandRouter`, rejecting malformed request payloads with `bare_rpc::RemoteError`.

### Type Bindings and Errors

- Built-in primitive bindings: `buffer`/`raw` (`bare_rpc::Bytes`), `string`/`utf8` (`String`), `uint` (`u64`), `int` (`i64`), and `bool`.
- Schema references: `@namespace/item-name` maps to `<schema_module>::<snake_ns>::<CamelItem>` encoded via `compact_encoding::{encode, decode}`.
- `hrpc::Error` variants: `Io(std::io::Error)`, `Json(serde_json::Error)`, `Invalid(String)`, and `NoOutDir`.
- Enforces `#![forbid(unsafe_code)]`.

## Quickstart

Add `hrpc-rs` as a build dependency (requires Rust 1.90+, edition 2024):

```toml
[build-dependencies]
hrpc-rs = { git = "https://github.com/ayooooo123/hrpc-rs" }
```

Invoke `hrpc::build` from `build.rs` (writes `OUT_DIR/<out_file>` and emits `cargo:rerun-if-changed`):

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

Include the generated modules in your crate:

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
