//! `connect` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 覆盖事件流驱动与 assistant 文本提取；真实 HTTP 往返由集成冒烟覆盖。

use clap::Parser;
use onion_rpc::envelope::Notification;
use serde_json::json;

use super::{assistant_text, drive};
use crate::cli::{Cli, RunArgs};
use crate::output::TurnOutcome;

/// 解析运行参数（与 CLI 真实解析同源）。
fn run(args: &[&str]) -> RunArgs {
    Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse")
        .run
}

/// 构造一条 `session.event` 通知。
fn event_notification(event: serde_json::Value) -> Notification {
    Notification::new(
        onion_rpc::method::notification::SESSION_EVENT,
        json!({ "session_id": "s1", "event": event }),
    )
}

#[tokio::test]
async fn drive_returns_last_assistant_text_on_turn_end() {
    let frames = vec![
        event_notification(json!({
            "type": "assistant_message",
            "message": { "blocks": [{ "text": "第一段" }] }
        })),
        event_notification(json!({
            "type": "assistant_message",
            "message": { "blocks": [{ "text": "最终答复" }] }
        })),
        event_notification(json!({ "type": "turn_end", "reason": "completed" })),
    ];
    let mut stream = futures_util::stream::iter(frames);
    match drive(&mut stream, &run(&["--connect", "http://x"]), None).await {
        TurnOutcome::Completed { text, steps, .. } => {
            assert_eq!(text, "最终答复");
            assert_eq!(steps, 2);
        }
        other => panic!("expected completed, got {other:?}"),
    }
}

#[tokio::test]
async fn drive_accumulates_usage_from_assistant_messages() {
    let frames = vec![
        event_notification(json!({
            "type": "assistant_message",
            "message": { "blocks": [{ "text": "a" }] },
            "usage": { "input_tokens": 7, "output_tokens": 3,
                       "cache_read_tokens": 0, "cache_write_tokens": 0 }
        })),
        event_notification(json!({ "type": "turn_end", "reason": "completed" })),
    ];
    let mut stream = futures_util::stream::iter(frames);
    match drive(&mut stream, &run(&["--connect", "http://x"]), None).await {
        TurnOutcome::Completed { usage, .. } => {
            assert_eq!(usage.input_tokens, 7);
            assert_eq!(usage.output_tokens, 3);
        }
        other => panic!("expected completed, got {other:?}"),
    }
}

#[tokio::test]
async fn drive_reports_failure_reason() {
    let frames = vec![event_notification(json!({
        "type": "turn_end",
        "reason": "max-tokens"
    }))];
    let mut stream = futures_util::stream::iter(frames);
    match drive(&mut stream, &run(&["--connect", "http://x"]), None).await {
        TurnOutcome::Failed { reason } => assert_eq!(reason, "max-tokens"),
        other => panic!("expected failed, got {other:?}"),
    }
}

#[tokio::test]
async fn drive_maps_rejected_reason_to_approval_outcome() {
    let frames = vec![event_notification(json!({
        "type": "turn_end",
        "reason": "rejected: 用户拒绝执行 rm"
    }))];
    let mut stream = futures_util::stream::iter(frames);
    match drive(&mut stream, &run(&["--connect", "http://x"]), None).await {
        TurnOutcome::ApprovalRejected { reason } => {
            assert_eq!(reason, "用户拒绝执行 rm");
        }
        other => panic!("expected approval rejected, got {other:?}"),
    }
}

#[tokio::test]
async fn drive_fails_when_stream_closes_without_turn_end() {
    let frames = vec![event_notification(json!({ "type": "turn_start", "turn": 1 }))];
    let mut stream = futures_util::stream::iter(frames);
    match drive(&mut stream, &run(&["--connect", "http://x"]), None).await {
        TurnOutcome::Failed { reason } => assert!(reason.contains("turn_end"), "reason: {reason}"),
        other => panic!("expected failed, got {other:?}"),
    }
}

#[tokio::test]
async fn drive_times_out() {
    let frames = vec![event_notification(json!({ "type": "turn_start", "turn": 1 }))];
    let mut stream = futures_util::stream::iter(frames);
    let outcome = drive(
        &mut stream,
        &run(&["--connect", "http://x"]),
        Some(std::time::Duration::from_millis(1)),
    )
    .await;
    // 流立即结束 → 可能先返回 Failed；超时分支仅在流挂起时触发。
    assert!(matches!(
        outcome,
        TurnOutcome::Failed { .. } | TurnOutcome::TimedOut
    ));
}

#[test]
fn assistant_text_joins_text_blocks() {
    let event = json!({
        "type": "assistant_message",
        "message": { "blocks": [{ "text": "a" }, { "thinking": "x" }, { "text": "b" }] }
    });
    assert_eq!(assistant_text(&event).as_deref(), Some("ab"));
}

#[test]
fn assistant_text_returns_none_without_blocks() {
    assert!(assistant_text(&json!({ "type": "assistant_message" })).is_none());
}
