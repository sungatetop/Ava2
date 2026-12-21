//! `envelope` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use serde_json::json;

use super::{JsonRpcRequest, JsonRpcResponse, Notification, RpcMessage};

#[test]
fn request_roundtrip() {
    let raw = json!({ "jsonrpc": "2.0", "id": 1, "method": "session/prompt", "params": { "text": "hi" } });
    let message: RpcMessage = serde_json::from_value(raw).expect("parse");
    assert!(message.is_request());
    assert!(!message.is_notification());
    let request = JsonRpcRequest::from_message(message).expect("request");
    assert_eq!(request.id, json!(1));
    assert_eq!(request.method, "session/prompt");
    assert_eq!(request.params["text"], "hi");
}

#[test]
fn notification_has_no_id() {
    let raw = json!({ "jsonrpc": "2.0", "method": "session.event", "params": {} });
    let message: RpcMessage = serde_json::from_value(raw).expect("parse");
    assert!(message.is_notification());
    assert!(!message.is_request());
    assert!(JsonRpcRequest::from_message(message).is_none());
}

#[test]
fn success_response_omits_error() {
    let response = JsonRpcResponse::success(json!(7), json!({ "ok": true }));
    let value = serde_json::to_value(&response).expect("serialize");
    assert_eq!(value["jsonrpc"], "2.0");
    assert_eq!(value["id"], 7);
    assert_eq!(value["result"]["ok"], true);
    assert!(value.get("error").is_none(), "error must be omitted");
}

#[test]
fn error_response_omits_result() {
    let response = JsonRpcResponse::error(json!(8), crate::error::RpcError::internal("boom"));
    let value = serde_json::to_value(&response).expect("serialize");
    assert_eq!(value["error"]["code"], -32603);
    assert!(value.get("result").is_none(), "result must be omitted");
}

#[test]
fn notification_serializes_without_id() {
    let notification = Notification::new("session.status", json!({ "busy": false }));
    let value = serde_json::to_value(&notification).expect("serialize");
    assert_eq!(value["jsonrpc"], "2.0");
    assert_eq!(value["method"], "session.status");
    assert!(value.get("id").is_none(), "notification must not carry id");
}
