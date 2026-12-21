//! HTTP 客户端传输：`POST /rpc`（unary）+ `GET /rpc/events`（SSE 通知流）。
//!
//! 与 `onion-server` 的 `/rpc` 端点对称：请求体是 JSON-RPC 请求帧，
//! 响应体是 JSON-RPC 响应帧；事件流是 SSE，每帧 `data` 为一条通知帧。

use std::sync::Arc;

use futures_util::StreamExt;
use serde_json::Value;

use crate::envelope::{JsonRpcRequest, JsonRpcResponse, Notification};
use crate::error::{codes, RpcError};

/// HTTP RPC 客户端（`--connect` 与脚本/CI 共用）。
#[derive(Clone)]
pub struct HttpClient {
    base: String,
    token: Option<String>,
    client: reqwest::Client,
}

impl HttpClient {
    /// 以服务基址构造（如 `http://127.0.0.1:9800`）。
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            token: None,
            client: reqwest::Client::new(),
        }
    }

    /// 携带运维令牌（`X-Onion-Token`）。
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// 发一次 unary 请求，返回 `result`（错误响应转 [`RpcError`]）。
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let request = JsonRpcRequest {
            id: Value::from(1),
            method: method.to_string(),
            params,
        };
        let mut builder = self.client.post(format!("{}/rpc", self.base)).json(&request);
        if let Some(token) = &self.token {
            builder = builder.header("x-onion-token", token.as_str());
        }
        let response = builder
            .send()
            .await
            .map_err(|error| RpcError::new(codes::INTERNAL_ERROR, format!("请求失败: {error}")))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| RpcError::new(codes::INTERNAL_ERROR, format!("读取响应失败: {error}")))?;
        if !status.is_success() {
            return Err(RpcError::new(
                codes::INTERNAL_ERROR,
                format!("HTTP {status}: {body}"),
            ));
        }
        let frame: JsonRpcResponse = serde_json::from_str(&body).map_err(|error| {
            RpcError::new(codes::PARSE_ERROR, format!("响应解析失败: {error}（body={body}）"))
        })?;
        match (frame.result, frame.error) {
            (_, Some(error)) => Err(error),
            (Some(result), None) => Ok(result),
            (None, None) => Ok(Value::Null),
        }
    }

    /// 订阅会话事件流（SSE），逐条产出通知帧。
    ///
    /// 返回的流在连接断开时结束；解析失败的行被跳过（不中断订阅）。
    /// 返回装箱流（`Pin<Box<dyn Stream>>`）以便调用方直接 `Unpin` 使用。
    pub async fn events(
        &self,
        session_id: &str,
    ) -> Result<std::pin::Pin<Box<dyn futures_util::Stream<Item = Notification> + Send>>, RpcError> {
        let url = format!("{}/rpc/events?session_id={session_id}", self.base);
        let mut builder = self.client.get(url);
        if let Some(token) = &self.token {
            builder = builder.header("x-onion-token", token.as_str());
        }
        let response = builder
            .send()
            .await
            .map_err(|error| RpcError::new(codes::INTERNAL_ERROR, format!("订阅失败: {error}")))?;
        if !response.status().is_success() {
            return Err(RpcError::new(
                codes::INTERNAL_ERROR,
                format!("订阅失败: HTTP {}", response.status()),
            ));
        }
        let bytes = response.bytes_stream();
        let stream = futures_util::stream::unfold(
            (bytes, String::new()),
            |(mut bytes, mut buffer)| async move {
                loop {
                    // 已缓冲完整帧：逐帧产出（解析失败的行跳过，不中断订阅）。
                    if let Some(index) = buffer.find("\n\n") {
                        let frame: String = buffer.drain(..index + 2).collect();
                        if let Some(notification) = parse_sse_frame(&frame) {
                            return Some((notification, (bytes, buffer)));
                        }
                        continue;
                    }
                    match bytes.next().await {
                        Some(Ok(chunk)) => buffer.push_str(&String::from_utf8_lossy(&chunk)),
                        _ => return None,
                    }
                }
            },
        );
        Ok(Box::pin(stream))
    }
}

/// 解析一个 SSE 帧（多行 `data:` 拼接后按 JSON-RPC 通知解析）。
fn parse_sse_frame(frame: &str) -> Option<Notification> {
    let mut data = String::new();
    for line in frame.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.trim_start());
        }
    }
    if data.is_empty() {
        return None;
    }
    serde_json::from_str::<Notification>(&data).ok()
}

/// 共享客户端句柄（多任务订阅同一服务）。
pub type SharedHttpClient = Arc<HttpClient>;

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
