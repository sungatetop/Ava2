//! `dispatch` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用假 `SessionOps` 验证方法路由、能力位与未知方法处理。

use std::sync::Arc;

use serde_json::{json, Value};

use super::{BoxFuture, Dispatcher, EngineDispatcher, SessionOps};
use crate::error::{codes, RpcError};
use crate::method;

/// 假会话操作：记录调用并回显。
struct FakeOps;

impl SessionOps for FakeOps {
    fn create(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async move { Ok(json!({ "session_id": "s1", "echo": params })) })
    }

    fn list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Ok(json!({ "sessions": [] })) })
    }

    fn prompt(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async move {
            if params.get("text").is_none() {
                return Err(RpcError::invalid_params("`text` is required"));
            }
            Ok(json!({ "message_id": "m1" }))
        })
    }

    fn capabilities(&self, kind: &str, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let kind = kind.to_string();
        Box::pin(async move { Ok(json!({ "kind": kind })) })
    }
}

fn dispatcher() -> EngineDispatcher {
    EngineDispatcher::new(Arc::new(FakeOps))
}

#[tokio::test]
async fn initialize_returns_server_info_and_capabilities() {
    let result = dispatcher()
        .dispatch(method::lifecycle::INITIALIZE, Value::Null)
        .await
        .expect("initialize");
    assert_eq!(result["serverInfo"]["name"], "onion");
    assert_eq!(result["protocolVersion"], "2.0");
    let methods = result["capabilities"]["methods"].as_array().expect("methods");
    assert_eq!(methods.len(), method::ALL_REQUEST_METHODS.len());
}

#[tokio::test]
async fn shutdown_returns_ok() {
    let result = dispatcher()
        .dispatch(method::lifecycle::SHUTDOWN, Value::Null)
        .await
        .expect("shutdown");
    assert_eq!(result["ok"], true);
}

#[tokio::test]
async fn session_create_routes_to_ops() {
    let result = dispatcher()
        .dispatch(method::session::CREATE, json!({ "cwd": "/tmp" }))
        .await
        .expect("create");
    assert_eq!(result["session_id"], "s1");
    assert_eq!(result["echo"]["cwd"], "/tmp");
}

#[tokio::test]
async fn session_prompt_validates_params() {
    let error = dispatcher()
        .dispatch(method::session::PROMPT, json!({}))
        .await
        .expect_err("missing text");
    assert_eq!(error.code, codes::INVALID_PARAMS);
}

#[tokio::test]
async fn capability_methods_route_by_kind() {
    let result = dispatcher()
        .dispatch(method::capability::TOOLS, Value::Null)
        .await
        .expect("tools");
    assert_eq!(result["kind"], "tools");
}

#[tokio::test]
async fn health_is_always_ok() {
    let result = dispatcher()
        .dispatch(method::capability::HEALTH, Value::Null)
        .await
        .expect("health");
    assert_eq!(result["status"], "ok");
}

#[tokio::test]
async fn unknown_method_returns_method_not_found() {
    let error = dispatcher()
        .dispatch("session/nonexistent", Value::Null)
        .await
        .expect_err("unknown method");
    assert_eq!(error.code, codes::METHOD_NOT_FOUND);
    assert!(error.message.contains("session/nonexistent"));
}

#[tokio::test]
async fn unimplemented_ops_method_returns_method_not_found() {
    // FakeOps 未实现 `wait` → 默认实现返回 method_not_found。
    let error = dispatcher()
        .dispatch(method::session::WAIT, Value::Null)
        .await
        .expect_err("wait unimplemented");
    assert_eq!(error.code, codes::METHOD_NOT_FOUND);
}
