//! `mux` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use serde_json::{json, Value};

use super::handle_frame;
use crate::dispatch::{BoxFuture, Dispatcher};
use crate::error::{codes, RpcError};

/// 假分派器：`echo` 原样回参，其余方法视为不存在。
struct Fake;

impl Dispatcher for Fake {
    fn dispatch(&self, method: &str, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let method = method.to_string();
        Box::pin(async move {
            if method == "echo" {
                Ok(params)
            } else {
                Err(RpcError::method_not_found(&method))
            }
        })
    }
}

#[tokio::test]
async fn request_frame_gets_response() {
    let frame = handle_frame(
        &Fake,
        r#"{"jsonrpc":"2.0","id":1,"method":"echo","params":{"a":1}}"#,
    )
    .await
    .expect("请求帧应有响应");
    assert_eq!(frame.id, json!(1));
    assert_eq!(frame.result, Some(json!({ "a": 1 })));
}

#[tokio::test]
async fn unknown_method_is_method_not_found() {
    let frame = handle_frame(&Fake, r#"{"jsonrpc":"2.0","id":"x","method":"nope"}"#)
        .await
        .expect("请求帧应有响应");
    let error = frame.error.expect("应为错误响应");
    assert_eq!(error.code, codes::METHOD_NOT_FOUND);
}

#[tokio::test]
async fn invalid_json_is_parse_error_with_null_id() {
    let frame = handle_frame(&Fake, "not json").await.expect("应回解析错误");
    assert_eq!(frame.id, Value::Null);
    assert_eq!(frame.error.expect("应为错误响应").code, codes::PARSE_ERROR);
}

#[tokio::test]
async fn notification_gets_no_response() {
    let frame = handle_frame(&Fake, r#"{"jsonrpc":"2.0","method":"echo"}"#).await;
    assert!(frame.is_none(), "通知帧不应回响应");
}
