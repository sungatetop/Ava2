//! WS mux 的帧语义：一条连接既承载 unary 分派，也承载服务端通知。
//!
//! 传输适配（axum `WebSocketUpgrade` / `tokio-tungstenite`）在各应用层，
//! 本模块只定义与传输无关的「一帧进 → 一帧出」语义，便于不启服务器即单测。

use serde_json::Value;

use crate::dispatch::Dispatcher;
use crate::envelope::{JsonRpcRequest, JsonRpcResponse, RpcMessage};
use crate::error::{codes, RpcError};

/// 处理一个入站文本帧。
///
/// - 请求帧（`id` + `method`）→ 分派 → 返回响应帧；
/// - 通知帧（只有 `method`）与非请求帧（客户端→服务端的响应帧）→ 返回 `None`；
/// - 非法 JSON → 返回 `PARSE_ERROR` 响应（`id` 为 `null`，符合 JSON-RPC 2.0）。
pub async fn handle_frame(dispatcher: &dyn Dispatcher, text: &str) -> Option<JsonRpcResponse> {
    let message = match serde_json::from_str::<RpcMessage>(text) {
        Ok(message) => message,
        Err(error) => return Some(parse_error(&error.to_string())),
    };
    let request = JsonRpcRequest::from_message(message)?;
    Some(
        match dispatcher.dispatch(&request.method, request.params).await {
            Ok(result) => JsonRpcResponse::success(request.id, result),
            Err(error) => JsonRpcResponse::error(request.id, error),
        },
    )
}

/// 解析错误响应（无法识别 `id` 时按规范填 `null`）。
pub fn parse_error(message: &str) -> JsonRpcResponse {
    JsonRpcResponse::error(Value::Null, RpcError::new(codes::PARSE_ERROR, message))
}

#[cfg(test)]
#[path = "mux_tests.rs"]
mod tests;
