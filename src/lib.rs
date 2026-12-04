//! Rust code generator for [`hrpc`](https://github.com/holepunchto/hrpc)
//! `hrpc.json` specifications, emitting typed async clients and server
//! routers over [`bare_rpc`] and [`hyperschema`]-generated codecs.
//!
//! ```ignore
//! // build.rs
//! hyperschema::build("spec/ipc-schema/schema.json", "ipc_schema.rs", &hyperschema::Options::new()).unwrap();
//! hrpc::build("spec/ipc-hrpc/hrpc.json", "ipc_hrpc.rs", "super::ipc_schema").unwrap();
//! ```

#![forbid(unsafe_code)]

use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    NoOutDir,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Json(e) => write!(f, "invalid hrpc.json: {e}"),
            Self::Invalid(msg) => write!(f, "invalid hrpc spec: {msg}"),
            Self::NoOutDir => write!(f, "OUT_DIR is not set"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Deserialize)]
struct HrpcSpec {
    #[allow(dead_code)]
    version: u64,
    schema: Vec<HandlerSpec>,
}

#[derive(Debug, Deserialize)]
struct HandlerSpec {
    id: u64,
    name: String,
    request: EndpointSpec,
    #[serde(default)]
    response: Option<EndpointSpec>,
}

#[derive(Debug, Deserialize)]
struct EndpointSpec {
    name: String,
    #[serde(default)]
    stream: bool,
    #[serde(default)]
    send: bool,
}

fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_sep = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && !prev_sep {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            out.push('_');
            prev_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

fn screaming_snake(name: &str) -> String {
    snake_case(name).to_ascii_uppercase()
}

fn camel_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if upper {
                out.extend(c.to_uppercase());
                upper = false;
            } else {
                out.push(c);
            }
        } else {
            upper = true;
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'N');
    }
    out
}

/// Splits `@namespace/item-name` into `(namespace, item_name)`.
fn split_fqn(fqn: &str) -> Option<(&str, &str)> {
    let stripped = fqn.strip_prefix('@')?;
    stripped.split_once('/')
}

struct TypeBinding {
    rust_type: String,
    encode_expr: String, // given local `val: &RustType` -> `bytes::Bytes`
    decode_expr: String, // given local `raw: bytes::Bytes` -> `bare_rpc::Result<RustType>`
}

fn bind_type(spec_name: &str, schema_module: &str) -> Result<TypeBinding> {
    match spec_name {
        "buffer" | "raw" => Ok(TypeBinding {
            rust_type: "bare_rpc::Bytes".into(),
            encode_expr: "val.clone()".into(),
            decode_expr: "Ok(raw)".into(),
        }),
        "string" | "utf8" => Ok(TypeBinding {
            rust_type: "String".into(),
            encode_expr: "{ let mut w = compact_encoding::Writer::new(); w.string(val); w.finish() }".into(),
            decode_expr: "compact_encoding::Reader::new(raw).string().map_err(bare_rpc::RpcError::from)".into(),
        }),
        "uint" => Ok(TypeBinding {
            rust_type: "u64".into(),
            encode_expr: "{ let mut w = compact_encoding::Writer::new(); w.uint(*val); w.finish() }".into(),
            decode_expr: "compact_encoding::Reader::new(raw).uint().map_err(bare_rpc::RpcError::from)".into(),
        }),
        "int" => Ok(TypeBinding {
            rust_type: "i64".into(),
            encode_expr: "{ let mut w = compact_encoding::Writer::new(); w.int(*val); w.finish() }".into(),
            decode_expr: "compact_encoding::Reader::new(raw).int().map_err(bare_rpc::RpcError::from)".into(),
        }),
        "bool" => Ok(TypeBinding {
            rust_type: "bool".into(),
            encode_expr: "{ let mut w = compact_encoding::Writer::new(); w.bool(*val); w.finish() }".into(),
            decode_expr: "compact_encoding::Reader::new(raw).bool().map_err(bare_rpc::RpcError::from)".into(),
        }),
        other => {
            let (ns, ty) = split_fqn(other)
                .ok_or_else(|| Error::Invalid(format!("unsupported type reference '{other}'")))?;
            let rust_type = format!("{schema_module}::{}::{}", snake_case(ns), camel_case(ty));
            Ok(TypeBinding {
                rust_type: rust_type.clone(),
                encode_expr: "compact_encoding::encode(val)".into(),
                decode_expr: format!(
                    "compact_encoding::decode::<{rust_type}>(raw).map_err(bare_rpc::RpcError::from)"
                ),
            })
        }
    }
}

/// Generates one Rust source file containing command IDs, `HrpcClient`,
/// `TypedStream<T>`, `HrpcHandler`, and `into_router`.
pub fn generate(hrpc_json: &str, schema_module: &str) -> Result<String> {
    let spec: HrpcSpec = serde_json::from_str(hrpc_json)?;
    let mut out = String::with_capacity(4096);

    out.push_str("// @generated by hrpc-rs from hrpc.json. Do not edit by hand.\n");
    out.push_str("#[allow(dead_code, unused_imports)]\n");
    out.push_str("use std::sync::Arc;\n\n");

    // 1. Command ID constants
    out.push_str("pub mod commands {\n");
    for h in &spec.schema {
        let short = split_fqn(&h.name).map(|(_, n)| n).unwrap_or(&h.name);
        let _ = writeln!(out, "    pub const {}: u64 = {};", screaming_snake(short), h.id);
    }
    out.push_str("}\n\n");

    // 2. TypedStream<T> wrapper for decoded server-streaming responses
    out.push_str(
        r#"/// Decodes each chunk of a server-streaming `bare_rpc::IncomingStream`.
pub struct TypedStream<T> {
    inner: bare_rpc::IncomingStream,
    decode: fn(bare_rpc::Bytes) -> bare_rpc::Result<T>,
}

impl<T> TypedStream<T> {
    pub fn new(
        inner: bare_rpc::IncomingStream,
        decode: fn(bare_rpc::Bytes) -> bare_rpc::Result<T>,
    ) -> Self {
        Self { inner, decode }
    }

    pub async fn next(&mut self) -> Option<bare_rpc::Result<T>> {
        match self.inner.next().await? {
            Ok(raw) => Some((self.decode)(raw)),
            Err(err) => Some(Err(err)),
        }
    }

    pub fn cancel(self, reason: bare_rpc::RemoteError) {
        self.inner.cancel(reason);
    }
}

"#,
    );

    // 3. HrpcClient
    out.push_str("#[derive(Clone)]\npub struct HrpcClient {\n    rpc: bare_rpc::Rpc,\n}\n\n");
    out.push_str("impl HrpcClient {\n    pub fn new(rpc: bare_rpc::Rpc) -> Self {\n        Self { rpc }\n    }\n\n    pub fn rpc(&self) -> &bare_rpc::Rpc {\n        &self.rpc\n    }\n");

    for h in &spec.schema {
        let short = split_fqn(&h.name).map(|(_, n)| n).unwrap_or(&h.name);
        let method = snake_case(short);
        let cmd = format!("commands::{}", screaming_snake(short));
        let req_ty = bind_type(&h.request.name, schema_module)?;

        if h.request.send || h.response.is_none() {
            let _ = writeln!(
                out,
                "\n    pub fn {method}(&self, val: &{}) -> bare_rpc::Result<()> {{\n        let bytes = {};\n        self.rpc.event({cmd}, bytes)\n    }}",
                req_ty.rust_type, req_ty.encode_expr
            );
        } else if let Some(resp) = &h.response {
            let resp_ty = bind_type(&resp.name, schema_module)?;
            if resp.stream {
                if resp.name == "buffer" || resp.name == "raw" {
                    let _ = writeln!(
                        out,
                        "\n    pub async fn {method}(&self, val: &{}) -> bare_rpc::Result<bare_rpc::IncomingStream> {{\n        let bytes = {};\n        self.rpc.request_stream({cmd}, bytes).await\n    }}",
                        req_ty.rust_type, req_ty.encode_expr
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "\n    pub async fn {method}(&self, val: &{}) -> bare_rpc::Result<TypedStream<{}>> {{\n        let bytes = {};\n        let stream = self.rpc.request_stream({cmd}, bytes).await?;\n        Ok(TypedStream::new(stream, |raw| {}))\n    }}",
                        req_ty.rust_type, resp_ty.rust_type, req_ty.encode_expr, resp_ty.decode_expr
                    );
                }
            } else {
                let _ = writeln!(
                    out,
                    "\n    pub async fn {method}(&self, val: &{}) -> bare_rpc::Result<{}> {{\n        let bytes = {};\n        let raw = self.rpc.request({cmd}, bytes).await?;\n        {}\n    }}",
                    req_ty.rust_type, resp_ty.rust_type, req_ty.encode_expr, resp_ty.decode_expr
                );
            }
        }
    }
    out.push_str("}\n\n");

    // 4. Server HrpcHandler trait + into_router
    out.push_str("pub trait HrpcHandler: Send + Sync + 'static {\n");
    for h in &spec.schema {
        let short = split_fqn(&h.name).map(|(_, n)| n).unwrap_or(&h.name);
        let method = snake_case(short);
        let req_ty = bind_type(&h.request.name, schema_module)?;
        if h.request.send || h.response.is_none() {
            let _ = writeln!(
                out,
                "    fn on_{method}(&self, req: {}) -> bare_rpc::BoxFuture<'static, ()>;",
                req_ty.rust_type
            );
        } else if let Some(resp) = &h.response {
            if resp.stream {
                let _ = writeln!(
                    out,
                    "    fn on_{method}(&self, req: {}, stream: bare_rpc::OutgoingStream, cancel: bare_rpc::CancelSignal) -> bare_rpc::BoxFuture<'static, ()>;",
                    req_ty.rust_type
                );
            } else {
                let resp_ty = bind_type(&resp.name, schema_module)?;
                let _ = writeln!(
                    out,
                    "    fn on_{method}(&self, req: {}, cancel: bare_rpc::CancelSignal) -> bare_rpc::BoxFuture<'static, std::result::Result<{}, bare_rpc::RemoteError>>;",
                    req_ty.rust_type, resp_ty.rust_type
                );
            }
        }
    }
    out.push_str("}\n\n");

    out.push_str("pub fn into_router<H: HrpcHandler>(handler: Arc<H>) -> bare_rpc::CommandRouter {\n    let mut router = bare_rpc::CommandRouter::new();\n");
    for h in &spec.schema {
        let short = split_fqn(&h.name).map(|(_, n)| n).unwrap_or(&h.name);
        let method = snake_case(short);
        let cmd = format!("commands::{}", screaming_snake(short));
        let req_ty = bind_type(&h.request.name, schema_module)?;

        if h.request.send || h.response.is_none() {
            let _ = writeln!(
                out,
                "    {{\n        let h = Arc::clone(&handler);\n        router.on_event({cmd}, move |ev| {{\n            let h = Arc::clone(&h);\n            async move {{\n                let raw = ev.data;\n                if let Ok(req) = {} {{\n                    h.on_{method}(req).await;\n                }}\n            }}\n        }});\n    }}",
                req_ty.decode_expr
            );
        } else if let Some(resp) = &h.response {
            if resp.stream {
                let _ = writeln!(
                    out,
                    "    {{\n        let h = Arc::clone(&handler);\n        router.on_request({cmd}, move |mut incoming| {{\n            let h = Arc::clone(&h);\n            async move {{\n                let raw = incoming.into_data();\n                let req = match {} {{\n                    Ok(v) => v,\n                    Err(e) => {{ let _ = incoming.reject(bare_rpc::RemoteError::new(e.to_string())); return; }}\n                }};\n                let cancel = incoming.cancel_signal();\n                match incoming.create_response_stream().await {{\n                    Ok(stream) => h.on_{method}(req, stream, cancel).await,\n                    Err(_) => {{}}\n                }}\n            }}\n        }});\n    }}",
                    req_ty.decode_expr
                );
            } else {
                let resp_ty = bind_type(&resp.name, schema_module)?;
                let _ = writeln!(
                    out,
                    "    {{\n        let h = Arc::clone(&handler);\n        router.on_request({cmd}, move |mut incoming| {{\n            let h = Arc::clone(&h);\n            async move {{\n                let raw = incoming.into_data();\n                let req = match {} {{\n                    Ok(v) => v,\n                    Err(e) => {{ let _ = incoming.reject(bare_rpc::RemoteError::new(e.to_string())); return; }}\n                }};\n                let cancel = incoming.cancel_signal();\n                match h.on_{method}(req, cancel).await {{\n                    Ok(val_owned) => {{\n                        let val = &val_owned;\n                        let bytes = {};\n                        let _ = incoming.reply(bytes);\n                    }}\n                    Err(err) => {{ let _ = incoming.reject(err); }}\n                }}\n            }}\n        }});\n    }}",
                    req_ty.decode_expr, resp_ty.encode_expr
                );
            }
        }
    }
    out.push_str("    router\n}\n");

    Ok(out)
}

/// Generates `OUT_DIR/<out_file>` from `hrpc_path` and emits `cargo:rerun-if-changed`.
pub fn build(hrpc_path: impl AsRef<Path>, out_file: &str, schema_module: &str) -> Result<()> {
    let path = hrpc_path.as_ref();
    let json = std::fs::read_to_string(path)?;
    let code = generate(&json, schema_module)?;
    let out_dir = std::env::var_os("OUT_DIR").ok_or(Error::NoOutDir)?;
    std::fs::write(PathBuf::from(out_dir).join(out_file), code)?;
    println!("cargo:rerun-if-changed={}", path.display());
    Ok(())
}
