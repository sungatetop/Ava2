//! 脚本化输出契约：`--output-format text|json|stream-json` 的行投影。
//!
//! 三档格式（对齐 Claude 的三档语义）：
//! - `text`：只打印最终 assistant 文本（默认）；
//! - `json`：终态单条 JSON（`thread_id` / `usage` / 轮次统计），不输出过程事件；
//! - `stream-json`：全过程 NDJSON（`item.*` + `text`/`thinking` 增量 + 终态行）。
//!
//! `--json` 是 `--output-format stream-json` 的历史别名，二者等价互斥。
//!
//! 事件契约：
//! - `system`（`subtype: init`）：订阅起点，携带可回传给 `--resume` 的 `thread_id`；
//! - `item.started` / `item.updated` / `item.completed`：工具调用与消息的条目生命周期；
//! - `text` / `thinking`：流式增量；
//! - `final` / `error`：终态汇总（含 `usage`）。
//!
//! **成本（cost）不由 CLI 计算**：内核没有模型定价表，凭空估算会给出错误账单；
//! 这里只暴露供应商真实返回的 token 用量，定价由消费方按自己的价目表折算。

use onion::session::{SessionEvent, StreamChunk};
use onion::types::Usage;
use serde_json::{json, Value};

use crate::cli::{OutputFormat, RunArgs};
/// 一轮的终态（`--print` / `--connect` 共用，避免两套输出契约漂移）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TurnOutcome {
    /// 正常完成，携带最终 assistant 文本与轮次用量。
    Completed {
        text: String,
        steps: u32,
        usage: Usage,
    },
    /// 轮次失败（模型 / 工具错误未恢复）。
    Failed { reason: String },
    /// 审批被拒（fail-closed，独立退出码 4）。
    ApprovalRejected { reason: String },
    /// 宿主策略限额耗尽（`--max-turns`，独立退出码 5）。
    LimitExceeded { reason: String },
    /// 超时。
    TimedOut,
    /// 被 SIGINT 中断。
    Interrupted,
}

/// 解析生效的输出格式（`--json` 归一为 `stream-json`）。
pub(crate) fn format(cli: &RunArgs) -> OutputFormat {
    match cli.output_format {
        Some(format) => format,
        None if cli.json => OutputFormat::StreamJson,
        None => OutputFormat::Text,
    }
}

/// 是否输出过程事件（`stream-json` 独有）。
pub(crate) fn streams_events(cli: &RunArgs) -> bool {
    format(cli) == OutputFormat::StreamJson
}

/// 会话起点行（`stream-json` 首帧）：`thread_id` 可直接回传 `--resume`。
pub(crate) fn init_line(session_id: &str, model: &str) -> String {
    json!({
        "type": "system",
        "subtype": "init",
        "session_id": session_id,
        "thread_id": session_id,
        "model": model,
    })
    .to_string()
}

/// 单条 durable 事件的过程行投影。
///
/// 工具调用 / 工具结果 / assistant 消息映射为 `item.*` 条目生命周期；
/// 其余事件保留 `{"type":<事件名>,"event":<原样载荷>}` 的全量透传形态
/// （审计类事件不丢字段）。
pub(crate) fn event_line(event: &SessionEvent) -> Option<String> {
    let payload = serde_json::to_value(event).ok()?;
    Some(project_payload(&payload).to_string())
}

/// 过程行投影的 JSON 形态（`--connect` 直接拿到服务端 JSON，走同一份契约）。
///
/// 与 [`event_line`] 同源：本地事件先序列化再投影，服务端事件原样投影，
/// 两条通路的 `item.*` 结构因此完全一致。
pub(crate) fn project_payload(payload: &Value) -> Value {
    let field = |key: &str| payload.get(key).cloned().unwrap_or(Value::Null);
    match payload.get("type").and_then(Value::as_str) {
        Some("tool_call") => {
            let call = field("call");
            json!({
                "type": "item.started",
                "item": {
                    "id": call.get("id").cloned().unwrap_or(Value::Null),
                    "type": "tool_call",
                    "name": call.get("name").cloned().unwrap_or(Value::Null),
                    "input": call.get("input").cloned().unwrap_or(Value::Null),
                    "status": "started",
                },
            })
        }
        Some("tool_result") => {
            let result = field("result");
            json!({
                "type": "item.completed",
                "item": {
                    "id": result.get("tool_call_id").cloned().unwrap_or(Value::Null),
                    "type": "tool_result",
                    "name": result.get("name").cloned().unwrap_or(Value::Null),
                    "status": if result.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
                        "failed"
                    } else {
                        "completed"
                    },
                    "output": result.get("content").map(content_text).unwrap_or_default(),
                },
            })
        }
        Some("assistant_message") => {
            let message = field("message");
            let blocks = message.get("blocks").cloned().unwrap_or(Value::Array(Vec::new()));
            let tool_calls = blocks
                .as_array()
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
                        .count()
                })
                .unwrap_or(0);
            json!({
                "type": "item.completed",
                "item": {
                    "id": format!("msg-{}-{}", field("turn"), field("step")),
                    "type": "message",
                    "role": "assistant",
                    "text": content_text(&blocks),
                    "tool_calls": tool_calls,
                    "usage": field("usage"),
                },
            })
        }
        Some(kind) => json!({ "type": kind, "event": payload }),
        None => json!({ "type": "unknown", "event": payload }),
    }
}

/// 内容块数组拼接为纯文本（只取 `text` 块，其余块类型忽略）。
fn content_text(blocks: &Value) -> String {
    blocks
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

/// 流式增量行投影：`text` / `thinking` 增量 + 工具入参增量（`item.updated`）。
///
/// `Start` / `End` 帧不单独发——它们已由 durable 事件（`step_start` /
/// `assistant_message`）覆盖，重复发会让消费方重复计次。
pub(crate) fn stream_line(chunk: &StreamChunk) -> Option<String> {
    let line = match chunk {
        StreamChunk::Text(delta) if !delta.is_empty() => json!({ "type": "text", "delta": delta }),
        StreamChunk::Thinking(delta) if !delta.is_empty() => {
            json!({ "type": "thinking", "delta": delta })
        }
        StreamChunk::ToolCallInput { index, partial_json } => json!({
            "type": "item.updated",
            "item": {
                "type": "tool_call_input",
                "index": index,
                "delta": partial_json,
            },
        }),
        _ => return None,
    };
    Some(line.to_string())
}

/// token 用量投影（供应商真实返回值，不做估算）。
pub(crate) fn usage_json(usage: &Usage) -> Value {
    json!({
        "input_tokens": usage.input_tokens,
        "output_tokens": usage.output_tokens,
        "cache_read_tokens": usage.cache_read_tokens,
        "cache_write_tokens": usage.cache_write_tokens,
        "total_tokens": usage.input_tokens + usage.output_tokens,
    })
}

/// 终态行投影（`json` / `stream-json` 共用）：成功 `final`，其余 `error`。
pub(crate) fn terminal_payload(session_id: &str, outcome: &TurnOutcome) -> Value {
    match outcome {
        TurnOutcome::Completed { text, steps, usage } => json!({
            "type": "final",
            "session_id": session_id,
            "thread_id": session_id,
            "reason": "completed",
            "text": text,
            "steps": steps,
            "usage": usage_json(usage),
        }),
        TurnOutcome::Failed { reason } => json!({
            "type": "error",
            "session_id": session_id,
            "thread_id": session_id,
            "reason": reason,
        }),
        TurnOutcome::ApprovalRejected { reason } => json!({
            "type": "error",
            "session_id": session_id,
            "thread_id": session_id,
            "reason": "approval_rejected",
            "detail": reason,
        }),
        TurnOutcome::LimitExceeded { reason } => json!({
            "type": "error",
            "session_id": session_id,
            "thread_id": session_id,
            "reason": "limit_exceeded",
            "detail": reason,
        }),
        TurnOutcome::TimedOut => json!({
            "type": "error",
            "session_id": session_id,
            "thread_id": session_id,
            "reason": "timeout",
        }),        TurnOutcome::Interrupted => json!({
            "type": "error",
            "session_id": session_id,
            "thread_id": session_id,
            "reason": "interrupted",
        }),
    }
}

/// 打印终态行（`text` 格式不打印——最终文本由调用方按 `--output` 落位）。
pub(crate) fn emit_terminal(cli: &RunArgs, session_id: &str, outcome: &TurnOutcome) {
    if format(cli) == OutputFormat::Text {
        return;
    }
    println!("{}", terminal_payload(session_id, outcome));
}

/// 打印一条过程事件（仅 `stream-json`）。
pub(crate) fn emit_event(cli: &RunArgs, event: &SessionEvent) {
    if !streams_events(cli) {
        return;
    }
    if let Some(line) = event_line(event) {
        println!("{line}");
    }
}

/// 打印一条流式增量（仅 `stream-json`）。
pub(crate) fn emit_stream(cli: &RunArgs, chunk: &StreamChunk) {
    if !streams_events(cli) {
        return;
    }
    if let Some(line) = stream_line(chunk) {
        println!("{line}");
    }
}

/// 输出最终结果（stdout 或 `--output` 文件）。
pub(crate) fn emit_result(cli: &RunArgs, text: &str) {
    match &cli.output {
        Some(path) => {
            if let Err(error) = std::fs::write(path, text) {
                eprintln!("error: 写入 {path} 失败: {error}");
            }
        }
        None => println!("{text}"),
    }
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
