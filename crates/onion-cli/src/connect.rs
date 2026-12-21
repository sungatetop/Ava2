//! RPC client 模式（`--connect <URL>`）：连远端 `onion-server` 干活。
//!
//! 与 `--print` 的关系：`--print` 是「本地嵌入 harness」，`--connect` 是「远端 RPC」；
//! 二者共享同一套输出 / 退出码约定（见 [`crate::cli::exit_code`]）。
//!
//! 流程：`session/create` → `session/prompt` → 订阅 `GET /rpc/events`（SSE）
//! → 等 `turn_end` → 打印结果 → 退出。

use std::time::Duration;

use futures_util::StreamExt;
use onion::types::Usage;
use onion_rpc::method;
use onion_rpc::transport::http::HttpClient;
use serde_json::{json, Value};

use crate::cli::{exit_code, OutputFormat, RunArgs};
use crate::output::{self, TurnOutcome};

/// RPC client 入口：返回进程退出码。
pub async fn run(cli: &RunArgs) -> i32 {
    let Some(url) = cli.connect.clone() else {
        eprintln!("error: --connect requires a URL");
        return exit_code::BAD_ARGS;
    };
    let Some(prompt) = cli.prompt.clone() else {
        eprintln!("error: --connect requires a PROMPT argument");
        return exit_code::BAD_ARGS;
    };
    let mut client = HttpClient::new(url);
    if let Ok(token) = std::env::var("ONION_SERVER_TOKEN") {
        if !token.trim().is_empty() {
            client = client.with_token(token.trim());
        }
    }

    // 握手：确认服务可达并拿到能力位。
    if let Err(error) = client.call(method::lifecycle::INITIALIZE, json!({})).await {
        eprintln!("error: 连接失败: {error}");
        return exit_code::TURN_FAILED;
    }

    // 建会话（cwd 由 `--cwd` 指定，缺省由服务端兜底工作区决定）。
    // 恢复目标解析（`--continue` / `--resume[=ID]` / `--fork-session` 归一）。
    // 会话容器按工作区隔离，故先解析工作目录。
    // `--connect` 是流水线前端，不提供交互式选择器。
    let root = match crate::headless::resolve_root(cli) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let resume = match crate::resume::resolve(cli, &root, false) {
        Ok(resume) => resume,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let mut create_params = json!({});
    if let Some(cwd) = &cli.cwd {
        create_params["cwd"] = json!(cwd);
    }
    if let Some(agent) = &cli.agent {
        create_params["agent"] = json!(agent);
    }
    if let Some(resume) = &resume {
        create_params["session_id"] = json!(resume);
    }
    let session = match client.call(method::session::CREATE, create_params).await {
        Ok(session) => session,
        Err(error) => {
            eprintln!("error: 创建会话失败: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    let Some(session_id) = session.get("session_id").and_then(Value::as_str).map(str::to_string)
    else {
        eprintln!("error: 服务端未返回 session_id");
        return exit_code::TURN_FAILED;
    };

    // 先订阅事件流，再投递 prompt（避免漏掉首轮事件）。
    let mut events = match client.events(&session_id).await {
        Ok(events) => events,
        Err(error) => {
            eprintln!("error: 订阅事件失败: {error}");
            return exit_code::TURN_FAILED;
        }
    };

    if let Err(error) = client
        .call(
            method::session::PROMPT,
            json!({ "session_id": session_id, "text": prompt }),
        )
        .await
    {
        eprintln!("error: 投递消息失败: {error}");
        return exit_code::TURN_FAILED;
    }

    let timeout = cli.timeout.map(Duration::from_secs);
    if output::streams_events(cli) {
        // 首帧交出可回传 `--resume` 的 thread_id（与服务端会话 id 一致）。
        println!("{}", output::init_line(&session_id, cli.model.as_deref().unwrap_or("")));
    }
    let outcome = drive(&mut events, cli, timeout).await;
    output::emit_terminal(cli, &session_id, &outcome);
    match outcome {
        TurnOutcome::Completed { text, .. } => {
            if output::format(cli) == OutputFormat::Text {
                output::emit_result(cli, &text);
            }
            exit_code::SUCCESS
        }
        TurnOutcome::Failed { reason } => {
            eprintln!("error: 轮次失败: {reason}");
            exit_code::TURN_FAILED
        }
        TurnOutcome::ApprovalRejected { reason } => {
            eprintln!("error: 审批被拒绝: {reason}");
            exit_code::APPROVAL_REJECTED
        }
        TurnOutcome::LimitExceeded { reason } => {
            eprintln!("error: 超出 step 预算: {reason}");
            exit_code::LIMIT_EXCEEDED
        }
        TurnOutcome::TimedOut => {
            eprintln!("error: 轮次超时");
            exit_code::TIMEOUT
        }
        TurnOutcome::Interrupted => {
            eprintln!("error: 已被 SIGINT 中断");
            exit_code::INTERRUPTED
        }
    }
}

/// 消费事件流直到 `turn_end`（或超时）。
///
/// 事件投影与服务端透传的载荷共用 [`output::project_payload`]，
/// 因此 `--connect` 与 `--print` 的 NDJSON 契约逐字段一致。
async fn drive<S>(events: &mut S, cli: &RunArgs, timeout: Option<Duration>) -> TurnOutcome
where
    S: futures_util::Stream<Item = onion_rpc::Notification> + Unpin,
{
    let consume = async {
        let mut last_text = String::new();
        let mut usage = Usage::default();
        let mut steps = 0u32;
        while let Some(notification) = events.next().await {
            if notification.method != method::notification::SESSION_EVENT {
                continue;
            }
            let Some(event) = notification.params.as_ref().and_then(|p| p.get("event")) else {
                continue;
            };
            if output::streams_events(cli) {
                println!("{}", output::project_payload(event));
            }
            match event.get("type").and_then(Value::as_str) {
                Some("assistant_message") => {
                    steps += 1;
                    if let Some(value) = event.get("usage") {
                        usage = serde_json::from_value(value.clone()).unwrap_or(usage);
                    }
                    if let Some(text) = assistant_text(event) {
                        if !text.trim().is_empty() {
                            last_text = text;
                        }
                    }
                }
                Some("turn_end") => {
                    let reason = event
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("completed");
                    // 服务端 `turn_end.reason` 是 `TurnEndReason::label()` 字符串，
                    // 审批拒绝带 `rejected: ` 前缀 → 独立终态与退出码。
                    return if reason == "completed" {
                        TurnOutcome::Completed { text: last_text, steps, usage }
                    } else if let Some(detail) = reason.strip_prefix("rejected: ") {
                        TurnOutcome::ApprovalRejected { reason: detail.to_string() }
                    } else {
                        TurnOutcome::Failed { reason: reason.to_string() }
                    };
                }
                _ => {}
            }
        }
        TurnOutcome::Failed {
            reason: "事件流已关闭（未收到 turn_end）".to_string(),
        }
    };

    // SIGINT：显式中断收场（130），与 `--print` 同一约定。
    let sigint = async {
        crate::interrupt::wait().await;
        TurnOutcome::Interrupted
    };
    let raced = async {
        tokio::select! {
            outcome = consume => outcome,
            outcome = sigint => outcome,
        }
    };

    match timeout {
        Some(limit) => match tokio::time::timeout(limit, raced).await {
            Ok(outcome) => outcome,
            Err(_) => TurnOutcome::TimedOut,
        },
        None => raced.await,
    }
}

/// 从 `assistant_message` 事件提取文本（拼接所有 text 块）。
fn assistant_text(event: &Value) -> Option<String> {
    let blocks = event.get("message")?.get("blocks")?.as_array()?;
    let text: String = blocks
        .iter()
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("");
    Some(text)
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
