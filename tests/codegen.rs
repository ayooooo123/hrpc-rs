//! Verifies `hrpc-rs` code generation for PearTube's 8-command hybrid IPC spec.

const PEARTUBE_IPC_HRPC_JSON: &str = r#"{
  "version": 1,
  "schema": [
    {
      "id": 0,
      "name": "@peartube-ipc/media-open",
      "request": { "name": "@peartube-ipc/media-open-req", "stream": false },
      "response": { "name": "@peartube-ipc/media-open-res", "stream": false },
      "version": 1
    },
    {
      "id": 1,
      "name": "@peartube-ipc/media-read",
      "request": { "name": "@peartube-ipc/media-read-req", "stream": false },
      "response": { "name": "raw", "stream": true },
      "version": 1
    },
    {
      "id": 2,
      "name": "@peartube-ipc/media-close",
      "request": { "name": "@peartube-ipc/media-close-req", "stream": false },
      "response": { "name": "@peartube-ipc/ok-res", "stream": false },
      "version": 1
    },
    {
      "id": 3,
      "name": "@peartube-ipc/art-get",
      "request": { "name": "@peartube-ipc/art-get-req", "stream": false },
      "response": { "name": "@peartube-ipc/art-get-res", "stream": false },
      "version": 1
    },
    {
      "id": 4,
      "name": "@peartube-ipc/control-call",
      "request": { "name": "@peartube-ipc/control-req", "stream": false },
      "response": { "name": "@peartube-ipc/control-res", "stream": false },
      "version": 1
    },
    {
      "id": 5,
      "name": "@peartube-ipc/control-stream",
      "request": { "name": "@peartube-ipc/control-req", "stream": false },
      "response": { "name": "raw", "stream": true },
      "version": 1
    },
    {
      "id": 6,
      "name": "@peartube-ipc/worker-event",
      "request": { "name": "@peartube-ipc/event-msg", "send": true },
      "version": 1
    },
    {
      "id": 7,
      "name": "@peartube-ipc/host-event",
      "request": { "name": "@peartube-ipc/event-msg", "send": true },
      "version": 1
    }
  ]
}"#;

#[test]
fn generates_peartube_ipc_client_and_server() {
    let code = hrpc::generate(PEARTUBE_IPC_HRPC_JSON, "super::ipc_schema").unwrap();
    for expected in [
        "pub const MEDIA_OPEN: u64 = 0;",
        "pub const MEDIA_READ: u64 = 1;",
        "pub const HOST_EVENT: u64 = 7;",
        "pub async fn media_open(&self, val: &super::ipc_schema::peartube_ipc::MediaOpenReq) -> bare_rpc::Result<super::ipc_schema::peartube_ipc::MediaOpenRes>",
        "pub async fn media_read(&self, val: &super::ipc_schema::peartube_ipc::MediaReadReq) -> bare_rpc::Result<bare_rpc::IncomingStream>",
        "pub async fn control_stream(&self, val: &super::ipc_schema::peartube_ipc::ControlReq) -> bare_rpc::Result<bare_rpc::IncomingStream>",
        "pub fn worker_event(&self, val: &super::ipc_schema::peartube_ipc::EventMsg) -> bare_rpc::Result<()>",
        "pub trait HrpcHandler",
        "pub fn into_router<H: HrpcHandler>",
    ] {
        assert!(
            code.contains(expected),
            "generated code missing `{expected}`:\n{code}"
        );
    }
}
