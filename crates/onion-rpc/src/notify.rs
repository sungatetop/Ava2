//! 通知构造（服务端 → 客户端）。
//!
//! 统一通知面：所有传输（stdio / SSE / WS）共用同一份构造逻辑，
//! 避免各入口自定义载荷导致客户端无法统一处理。

use serde_json::{json, Value};

use crate::envelope::Notification;
use crate::method;

/// 会话事件通知（durable / live 单条）。
///
/// `kind` 为 `"durable"`（已落盘）或 `"live"`（流式），客户端据此分派。
pub fn session_event(session_id: &str, kind: &str, event: &Value) -> Notification {
    Notification::new(
        method::notification::SESSION_EVENT,
        json!({ "session_id": session_id, "kind": kind, "event": event }),
    )
}

/// 会话快照通知（订阅握手首帧：durable 事件全量 + 连接就绪信号）。
pub fn session_snapshot(session_id: &str, events: &Value) -> Notification {
    Notification::new(
        method::notification::SESSION_SNAPSHOT,
        json!({ "session_id": session_id, "events": events }),
    )
}

/// 轮次收束摘要通知（`usage` 为本轮各步累计用量）。
pub fn session_turn_report(
    session_id: &str,
    turn: u32,
    steps: u32,
    reason: &str,
    usage: &Value,
) -> Notification {
    Notification::new(
        method::notification::SESSION_TURN_REPORT,
        json!({
            "session_id": session_id,
            "turn": turn,
            "steps": steps,
            "reason": reason,
            "usage": usage,
        }),
    )
}

/// 会话关闭通知。
pub fn session_closed(session_id: &str, reason: &str) -> Notification {
    Notification::new(
        method::notification::SESSION_CLOSED,
        json!({ "session_id": session_id, "reason": reason }),
    )
}

/// 会话状态通知。
pub fn session_status(session_id: &str, busy: bool, turn: u32) -> Notification {
    Notification::new(
        method::notification::SESSION_STATUS,
        json!({ "session_id": session_id, "busy": busy, "turn": turn }),
    )
}

/// 子代理开始通知。
pub fn subagent_started(
    run_id: &str,
    agent_id: &str,
    name: &str,
    depth: u32,
    parent_session_id: &str,
) -> Notification {
    Notification::new(
        method::notification::SUBAGENT_STARTED,
        json!({
            "run_id": run_id,
            "agent_id": agent_id,
            "name": name,
            "depth": depth,
            "parent_session_id": parent_session_id,
        }),
    )
}

/// 子代理结束通知。
pub fn subagent_finished(
    run_id: &str,
    agent_id: &str,
    stop_reason: &str,
    last_assistant_message: Option<&str>,
) -> Notification {
    let mut params = json!({
        "run_id": run_id,
        "agent_id": agent_id,
        "stop_reason": stop_reason,
    });
    if let Some(message) = last_assistant_message {
        if let Some(object) = params.as_object_mut() {
            object.insert("last_assistant_message".to_string(), json!(message));
        }
    }
    Notification::new(method::notification::SUBAGENT_FINISHED, params)
}

/// 审批请求通知（客户端据此回填 `approval/reply`）。
pub fn approval_requested(session_id: &str, request_id: &str, tool: &str, input: &Value) -> Notification {
    Notification::new(
        method::notification::APPROVAL_REQUESTED,
        json!({
            "session_id": session_id,
            "request_id": request_id,
            "tool": tool,
            "input": input,
        }),
    )
}

/// 计划评审请求通知。
pub fn plan_review_requested(session_id: &str, request_id: &str, plan: &str) -> Notification {
    Notification::new(
        method::notification::PLAN_REVIEW_REQUESTED,
        json!({ "session_id": session_id, "request_id": request_id, "plan": plan }),
    )
}

/// 问询请求通知。
pub fn question_requested(session_id: &str, request_id: &str, questions: &Value) -> Notification {
    Notification::new(
        method::notification::QUESTION_REQUESTED,
        json!({ "session_id": session_id, "request_id": request_id, "questions": questions }),
    )
}

/// 待回填输入批量撤回通知（会话中断 / 关闭时服务端主动撤下前端审批卡）。
pub fn inputs_cancelled(session_id: &str, request_ids: &[String], reason: &str) -> Notification {
    Notification::new(
        method::notification::INPUTS_CANCELLED,
        json!({ "session_id": session_id, "request_ids": request_ids, "reason": reason }),
    )
}

#[cfg(test)]
#[path = "notify_tests.rs"]
mod tests;
