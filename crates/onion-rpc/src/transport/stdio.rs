//! stdio NDJSON 传输：stdin 逐行读请求，stdout 逐行写响应 / 通知。
//!
//! 帧边界：一行一个 JSON 对象（NDJSON）。stdout 只承载协议帧，诊断日志走 stderr。
//! 空行与注释行（`#` 开头）忽略；畸形 JSON 回 `-32700` 解析错误。

use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::dispatch::Dispatcher;
use crate::envelope::{JsonRpcRequest, JsonRpcResponse, Notification, RpcMessage};
use crate::error::{codes, RpcError};
use crate::transport::Transport;

/// stdio 传输（生产用 `process.stdin` / `process.stdout`）。
pub struct StdioTransport;

impl StdioTransport {
    pub fn new() -> Self {
        Self
    }
}

impl Default for StdioTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for StdioTransport {
    fn serve(
        &self,
        dispatcher: Arc<dyn Dispatcher>,
        mut outbound: tokio::sync::mpsc::UnboundedReceiver<Notification>,
    ) -> impl std::future::Future<Output = std::io::Result<()>> + Send {
        async move {
            serve_io(dispatcher, tokio::io::stdin(), tokio::io::stdout(), &mut outbound).await
        }
    }
}

/// 任意字节流上的 stdio 传输（测试与嵌入宿主共用）。
pub async fn serve_io<R, W>(
    dispatcher: Arc<dyn Dispatcher>,
    reader: R,
    writer: W,
    outbound: &mut tokio::sync::mpsc::UnboundedReceiver<Notification>,
) -> std::io::Result<()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    let mut writer = writer;
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { break }; // EOF
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let response = handle_line(dispatcher.as_ref(), trimmed).await;
                write_frame(&mut writer, &response).await?;
            }
            Some(notification) = outbound.recv() => {
                write_frame(&mut writer, &notification).await?;
            }
        }
    }
    Ok(())
}

/// 处理一行输入，返回要写回的响应（解析失败也返回错误响应）。
async fn handle_line(dispatcher: &dyn Dispatcher, line: &str) -> JsonRpcResponse {
    let message: RpcMessage = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(error) => {
            return JsonRpcResponse::error(
                serde_json::Value::Null,
                RpcError::new(codes::PARSE_ERROR, format!("parse error: {error}")),
            )
        }
    };
    // 通知（无 id）：不响应，仅分派（当前无客户端→服务端通知，忽略）。
    if message.is_notification() {
        return JsonRpcResponse::error(
            serde_json::Value::Null,
            RpcError::new(codes::INVALID_REQUEST, "client notifications are not supported"),
        );
    }
    let Some(request) = JsonRpcRequest::from_message(message) else {
        return JsonRpcResponse::error(
            serde_json::Value::Null,
            RpcError::new(codes::INVALID_REQUEST, "invalid request: missing id or method"),
        );
    };
    match dispatcher.dispatch(&request.method, request.params).await {
        Ok(result) => JsonRpcResponse::success(request.id, result),
        Err(error) => JsonRpcResponse::error(request.id, error),
    }
}

/// 写一帧（JSON + 换行）并 flush。
async fn write_frame<W, T>(writer: &mut W, frame: &T) -> std::io::Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
    T: serde::Serialize,
{
    let mut line = serde_json::to_string(frame).unwrap_or_else(|_| "{}".to_string());
    line.push('\n');
    writer.write_all(line.as_bytes()).await?;
    writer.flush().await
}

#[cfg(test)]
#[path = "stdio_tests.rs"]
mod tests;
