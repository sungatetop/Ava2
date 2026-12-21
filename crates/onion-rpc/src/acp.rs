//! ACP（Agent Client Protocol）stdio 适配：NDJSON 帧循环 + durable 事件投影。
//!
//! ACP 是与 JSON-RPC 主面并行的**第二协议面**：它有自己的方法名（`session/new`、
//! `session/prompt`、`session/cancel`）与通知形态（`session/update`），因此不进
//! [`crate::method`] 方法表。帧循环与投影逻辑放在协议层，宿主只需实现
//! [`AcpHost`] 提供「建会话 / 驱动轮次 / 取消」三件事，避免 server 与 cli 各写一份。
//!
//! 已实现方法（其余一律 `-32601`，便于客户端显式识别能力边界）：
//! - `initialize` → 协议版本 + agent 能力；
//! - `authenticate` → 空结果（本实现不设鉴权方法，`authMethods` 为空）；
//! - `session/new` → 按 `cwd`（权限根）建立会话；
//! - `session/prompt` → 驱动一轮，期间以 `session/update` 流式回推
//!   `agent_message_chunk` / `agent_thought_chunk` / `tool_call` / `tool_call_update`，
//!   结束后返回 `{ stopReason: end_turn | cancelled | max_tokens }`；
//! - `session/cancel`（通知）→ 取消在飞轮次。
//!
//! 未实现能力（诚实降级）：不做 `session/load`、不注入 MCP server、不支持图片 /
//! 音频等非文本内容块（跳过；全为非文本则 `-32602`）。

use std::sync::Arc;
use std::time::Duration;

use onion::session::SessionEvent;
use onion::types::{ContentBlock, ToolResult};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::dispatch::BoxFuture;
use crate::error::codes;

/// ACP 协议版本（对齐 agent-client-protocol v1）。
pub const PROTOCOL_VERSION: u64 = 1;

/// 单条更新文本上限（工具输出可能很大，流式帧保持可读）。
pub const MAX_UPDATE_TEXT_CHARS: usize = 20_000;

/// 轮询步长：驱动轮次期间按此间隔扫描 durable 事件并转成 `session/update`。
pub const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// stdin 关闭后在飞请求的收尾窗口（把响应与更新帧写完再退出）。
pub const CLOSE_GRACE: Duration = Duration::from_secs(2);

/// 宿主侧失败（带 JSON-RPC 错误码，帧循环直接投影为 error 响应）。
#[derive(Debug, Clone)]
pub struct AcpError {
    /// JSON-RPC 错误码（`-32602` 参数类 / `-32603` 内部类）。
    pub code: i64,
    /// 面向客户端的错误描述。
    pub message: String,
}

impl AcpError {
    /// 参数类错误（`-32602`）。
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self { code: codes::INVALID_PARAMS, message: message.into() }
    }

    /// 内部类错误（`-32603`）。
    pub fn internal(message: impl Into<String>) -> Self {
        Self { code: codes::INTERNAL_ERROR, message: message.into() }
    }
}

impl std::fmt::Display for AcpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

/// ACP 宿主能力：帧循环只依赖这三件事，具体会话表由宿主持有。
///
/// 实现方（`onion-server` 的会话注册表 / `onion-cli` 的装配产物）须保证
/// `session_id` 未知时返回 [`AcpError::invalid_params`]，不得 panic。
pub trait AcpHost: Send + Sync + 'static {
    /// `session/new`：按 `cwd` 建立会话，返回其 id。
    fn new_session(&self, cwd: Option<String>) -> BoxFuture<Result<String, AcpError>>;

    /// `session/prompt`：投递用户文本并驱动至轮次终态；期间经 `tx` 推送
    /// `session/update` 帧，返回 ACP `stopReason`。
    fn prompt(
        &self,
        session_id: String,
        text: String,
        tx: mpsc::Sender<Value>,
    ) -> BoxFuture<Result<&'static str, AcpError>>;

    /// `session/cancel`：取消在飞轮次（未知会话幂等忽略）。
    fn cancel(&self, session_id: String) -> BoxFuture<()>;
}

/// 以本进程 stdin/stdout 提供 ACP 服务（正常结束 = 客户端关闭 stdin）。
pub async fn serve<H: AcpHost>(host: H) -> std::io::Result<()> {
    serve_io(host, tokio::io::stdin(), tokio::io::stdout()).await
}

/// 任意字节流上的 ACP 服务（测试与嵌入宿主共用；stdout 端由写任务独占）。
pub async fn serve_io<H, R, W>(host: H, reader: R, writer: W) -> std::io::Result<()>
where
    H: AcpHost,
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let host = Arc::new(host);
    let (tx, rx) = mpsc::channel::<Value>(256);
    // 写任务：单点串行化 stdout，避免并发响应/通知帧交错。
    let writer_task = tokio::spawn(async move {
        let mut writer = tokio::io::BufWriter::new(writer);
        let mut rx = rx;
        while let Some(message) = rx.recv().await {
            let Ok(line) = serde_json::to_string(&message) else {
                continue;
            };
            if writer.write_all(line.as_bytes()).await.is_err()
                || writer.write_all(b"\n").await.is_err()
                || writer.flush().await.is_err()
            {
                break;
            }
        }
    });

    let mut handlers = tokio::task::JoinSet::new();
    let mut lines = BufReader::new(reader).lines();
    loop {
        let line = match lines.next_line().await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(error) => {
                eprintln!("[onion-acp] stdin 读取失败: {error}");
                break;
            }
        };
        // Windows 客户端可能把 BOM 写进首行（PowerShell 重定向常见），先剥掉。
        let line = line.trim_start_matches('\u{feff}').trim().to_string();
        if line.is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(message) => message,
            Err(error) => {
                let _ = tx
                    .send(error_response(
                        Value::Null,
                        codes::PARSE_ERROR,
                        &format!("invalid JSON: {error}"),
                    ))
                    .await;
                continue;
            }
        };
        let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_string) else {
            let id = message.get("id").cloned().unwrap_or(Value::Null);
            let _ = tx
                .send(error_response(id, codes::INVALID_REQUEST, "missing `method`"))
                .await;
            continue;
        };
        let id = message.get("id").cloned();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        // 通知（无 id）在读取循环内就地处理：取消必须能在 prompt 在飞时插队。
        let Some(id) = id else {
            if method == "session/cancel" {
                cancel_turn(host.as_ref(), &params).await;
            }
            continue;
        };
        let host = host.clone();
        let tx = tx.clone();
        handlers.spawn(async move {
            let response = match method.as_str() {
                "initialize" => success_response(id, initialize_result()),
                "authenticate" => success_response(id, json!({})),
                "session/new" => match new_session(host.as_ref(), &params).await {
                    Ok(session_id) => success_response(id, json!({ "sessionId": session_id })),
                    Err(error) => error_response(id, error.code, &error.message),
                },
                "session/prompt" => prompt(host.as_ref(), &params, &tx, id.clone()).await,
                other => error_response(
                    id,
                    codes::METHOD_NOT_FOUND,
                    &format!("unsupported ACP method `{other}`"),
                ),
            };
            let _ = tx.send(response).await;
        });
    }
    // 客户端关闭输入：给在飞请求一个收尾窗口（把响应 / 更新帧写完），超时后放弃。
    let deadline = tokio::time::sleep(CLOSE_GRACE);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => {
                handlers.shutdown().await;
                break;
            }
            next = handlers.join_next() => {
                if next.is_none() {
                    break;
                }
            }
        }
    }
    drop(tx);
    let _ = writer_task.await;
    Ok(())
}

/// `initialize` 结果：协议版本 + agent 能力 + 鉴权方法（本实现无鉴权方式）。
pub fn initialize_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "agentCapabilities": {
            "loadSession": false,
            "promptCapabilities": {
                "image": false,
                "audio": false,
                "embeddedContext": false
            },
            "mcpCapabilities": {
                "http": false,
                "sse": false
            }
        },
        "authMethods": []
    })
}

/// `session/new`：取 `cwd`（权限根）后交给宿主建会话。
async fn new_session<H: AcpHost>(host: &H, params: &Value) -> Result<String, AcpError> {
    let cwd = params
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    host.new_session(cwd).await
}

/// `session/prompt`：取文本 → 交宿主驱动 → 投影为 JSON-RPC 响应。
async fn prompt<H: AcpHost>(
    host: &H,
    params: &Value,
    tx: &mpsc::Sender<Value>,
    id: Value,
) -> Value {
    let Some(session_id) = params.get("sessionId").and_then(Value::as_str) else {
        return error_response(id, codes::INVALID_PARAMS, "`sessionId` is required");
    };
    let text = match prompt_text(params) {
        Ok(text) => text,
        Err(error) => return error_response(id, codes::INVALID_PARAMS, &error),
    };
    match host.prompt(session_id.to_string(), text, tx.clone()).await {
        Ok(stop_reason) => success_response(id, json!({ "stopReason": stop_reason })),
        Err(error) => error_response(id, error.code, &error.message),
    }
}

/// `session/cancel` 通知：取消在飞轮次（未知会话幂等忽略）。
async fn cancel_turn<H: AcpHost>(host: &H, params: &Value) {
    let Some(session_id) = params.get("sessionId").and_then(Value::as_str) else {
        return;
    };
    host.cancel(session_id.to_string()).await;
}

/// 把 `seen` 之后的新事件转成 `session/update` 通知；返回新的游标。
pub async fn flush_events(
    events: &[SessionEvent],
    seen: usize,
    session_id: &str,
    tx: &mpsc::Sender<Value>,
) -> usize {
    for event in events.iter().skip(seen) {
        for update in session_updates(event) {
            if tx.send(update_frame(session_id, update)).await.is_err() {
                return events.len();
            }
        }
    }
    events.len()
}

/// 单条 `session/update` 通知帧。
pub fn update_frame(session_id: &str, update: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "session/update",
        "params": { "sessionId": session_id, "update": update }
    })
}

/// 轮次终态标签 → ACP `stopReason`（宿主传入 `TurnReport::reason_label()` 等标签）。
pub fn stop_reason(reason: Option<&str>) -> &'static str {
    match reason {
        Some(reason) if reason.contains("cancel") => "cancelled",
        Some(reason) if reason.contains("max") => "max_tokens",
        _ => "end_turn",
    }
}

/// 从 `session/prompt` 的 `prompt` 数组提取用户文本（非文本内容块跳过）。
pub fn prompt_text(params: &Value) -> Result<String, String> {
    let Some(blocks) = params.get("prompt").and_then(Value::as_array) else {
        return Err("`prompt` must be an array of content blocks".to_string());
    };
    let mut parts: Vec<&str> = Vec::new();
    for block in blocks {
        // 非文本内容块（图片/音频/嵌入上下文）本实现不支持：跳过而非报错。
        if let Some("text") = block.get("type").and_then(Value::as_str) {
            if let Some(text) = block.get("text").and_then(Value::as_str) {
                if !text.trim().is_empty() {
                    parts.push(text);
                }
            }
        }
    }
    if parts.is_empty() {
        return Err("`prompt` contains no text content".to_string());
    }
    Ok(parts.join("\n"))
}

/// durable 事件 → ACP `session/update` 负载（其余事件不投影）。
pub fn session_updates(event: &SessionEvent) -> Vec<Value> {
    match event {
        SessionEvent::AssistantMessage { message, .. } => message
            .blocks
            .iter()
            .filter_map(|block| match block {
                ContentBlock::Text { text } if !text.trim().is_empty() => Some(json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": text }
                })),
                ContentBlock::Thinking { thinking } if !thinking.trim().is_empty() => Some(json!({
                    "sessionUpdate": "agent_thought_chunk",
                    "content": { "type": "text", "text": thinking }
                })),
                _ => None,
            })
            .collect(),
        SessionEvent::ToolCall { call, .. } => vec![json!({
            "sessionUpdate": "tool_call",
            "toolCallId": call.id,
            "title": call.name,
            "kind": "other",
            "status": "pending",
            "rawInput": call.input
        })],
        SessionEvent::ToolResult { result, .. } => vec![json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": result.tool_call_id,
            "status": if result.is_error { "failed" } else { "completed" },
            "content": [{
                "type": "content",
                "content": { "type": "text", "text": tool_result_text(result) }
            }]
        })],
        _ => Vec::new(),
    }
}

/// 工具结果文本（多个文本块换行拼接，超长截断）。
pub fn tool_result_text(result: &ToolResult) -> String {
    let joined = result
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    if joined.chars().count() <= MAX_UPDATE_TEXT_CHARS {
        return joined;
    }
    let mut truncated: String = joined.chars().take(MAX_UPDATE_TEXT_CHARS).collect();
    truncated.push_str("\n… [truncated]");
    truncated
}

/// JSON-RPC 成功响应。
pub fn success_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// JSON-RPC 错误响应。
pub fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

#[cfg(test)]
#[path = "acp_tests.rs"]
mod tests;
