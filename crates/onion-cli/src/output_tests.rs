//! `output` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//!
//! 覆盖三档格式归一、`item.*` 条目生命周期投影（本地事件与服务端 JSON 同源）、
//! usage 透传与终态行字段。

use clap::Parser;
use onion::types::{ContentBlock, Usage};
use serde_json::json;

use super::{
    event_line, format, init_line, project_payload, stream_line, streams_events, terminal_payload,
    usage_json, TurnOutcome,
};
use crate::cli::{Cli, OutputFormat, RunArgs};

fn parse(args: &[&str]) -> RunArgs {
    Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse")
        .run
}

fn usage() -> Usage {
    Usage {
        input_tokens: 10,
        output_tokens: 5,
        cache_read_tokens: 2,
        cache_write_tokens: 1,
    }
}

#[test]
fn format_normalizes_json_alias() {
    // 默认 text；`--json` 归一为 stream-json；显式值优先。
    assert_eq!(format(&parse(&["-p", "hi"])), OutputFormat::Text);
    assert_eq!(format(&parse(&["-p", "--json", "hi"])), OutputFormat::StreamJson);
    assert_eq!(
        format(&parse(&["-p", "--output-format", "json", "hi"])),
        OutputFormat::Json
    );
    assert_eq!(
        format(&parse(&["-p", "--output-format", "stream-json", "hi"])),
        OutputFormat::StreamJson
    );
    // 只有 stream-json 输出过程事件。
    assert!(streams_events(&parse(&["-p", "--json", "hi"])));
    assert!(!streams_events(&parse(&["-p", "--output-format", "json", "hi"])));
    assert!(!streams_events(&parse(&["-p", "hi"])));
}

#[test]
fn json_and_output_format_conflict() {
    let error = Cli::try_parse_from(["onion-cli", "-p", "--json", "--output-format", "text", "hi"])
        .expect_err("aliases must conflict");
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
}

#[test]
fn init_line_exposes_resumable_thread_id() {
    let line = init_line("s1", "m1");
    let value: serde_json::Value = serde_json::from_str(&line).expect("json");
    assert_eq!(value["type"], "system");
    assert_eq!(value["subtype"], "init");
    assert_eq!(value["session_id"], "s1");
    // `thread_id` 是可直接回传 `--resume` 的标识。
    assert_eq!(value["thread_id"], "s1");
    assert_eq!(value["model"], "m1");
}

#[test]
fn tool_call_becomes_item_started() {
    let call = onion::types::ToolCall {
        id: "c1".to_string(),
        name: "read".to_string(),
        input: json!({ "path": "a.txt" }),
    };
    let event = onion::session::SessionEvent::ToolCall { turn: 1, step: 0, call };
    let line = event_line(&event).expect("line");
    let value: serde_json::Value = serde_json::from_str(&line).expect("json");
    assert_eq!(value["type"], "item.started");
    assert_eq!(value["item"]["id"], "c1");
    assert_eq!(value["item"]["name"], "read");
    assert_eq!(value["item"]["status"], "started");
    assert_eq!(value["item"]["input"]["path"], "a.txt");
}

#[test]
fn tool_result_projects_status_from_is_error() {
    let call = onion::types::ToolCall {
        id: "c1".to_string(),
        name: "read".to_string(),
        input: json!({}),
    };
    let ok = onion::session::SessionEvent::ToolResult {
        turn: 1,
        step: 0,
        result: onion::types::ToolResult::text(&call, "done"),
    };
    let value: serde_json::Value =
        serde_json::from_str(&event_line(&ok).expect("line")).expect("json");
    assert_eq!(value["type"], "item.completed");
    assert_eq!(value["item"]["status"], "completed");
    assert_eq!(value["item"]["output"], "done");

    let failed = onion::session::SessionEvent::ToolResult {
        turn: 1,
        step: 0,
        result: onion::types::ToolResult::error(&call, "boom"),
    };
    let value: serde_json::Value =
        serde_json::from_str(&event_line(&failed).expect("line")).expect("json");
    assert_eq!(value["item"]["status"], "failed");
}

#[test]
fn assistant_message_carries_usage() {
    let event = onion::session::SessionEvent::AssistantMessage {
        turn: 2,
        step: 1,
        message: onion::types::AgentMessage::assistant(vec![ContentBlock::Text {
            text: "hi".to_string(),
        }]),
        usage: usage(),
    };
    let value: serde_json::Value =
        serde_json::from_str(&event_line(&event).expect("line")).expect("json");
    assert_eq!(value["type"], "item.completed");
    assert_eq!(value["item"]["id"], "msg-2-1");
    assert_eq!(value["item"]["text"], "hi");
    assert_eq!(value["item"]["tool_calls"], 0);
    assert_eq!(value["item"]["usage"]["input_tokens"], 10);
}

#[test]
fn audit_events_pass_through_untouched() {
    // 审计类事件（压缩 / 钩子）保持全量载荷，不丢字段。
    let event = onion::session::SessionEvent::SessionEnd { reason: "done".to_string() };
    let value: serde_json::Value =
        serde_json::from_str(&event_line(&event).expect("line")).expect("json");
    assert_eq!(value["type"], "session_end");
    assert_eq!(value["event"]["reason"], "done");
}

#[test]
fn server_payload_projection_matches_local_contract() {
    // 服务端（`--connect`）拿到的是 JSON 载荷，投影结果须与本地事件逐字段一致。
    let payload = json!({
        "type": "tool_result",
        "turn": 1,
        "step": 0,
        "result": {
            "tool_call_id": "c1",
            "name": "read",
            "is_error": false,
            "content": [{ "type": "text", "text": "body" }],
        },
    });
    let value = project_payload(&payload);
    assert_eq!(value["type"], "item.completed");
    assert_eq!(value["item"]["id"], "c1");
    assert_eq!(value["item"]["output"], "body");
}

#[test]
fn stream_line_maps_increments_and_tool_input() {
    assert_eq!(
        stream_line(&onion::session::StreamChunk::Text("hi".to_string())).as_deref(),
        Some(r#"{"delta":"hi","type":"text"}"#)
    );
    // 工具入参增量映射为 `item.updated`。
    let value: serde_json::Value = serde_json::from_str(
        &stream_line(&onion::session::StreamChunk::ToolCallInput {
            index: 0,
            partial_json: "{\"a\":".to_string(),
        })
        .expect("line"),
    )
    .expect("json");
    assert_eq!(value["type"], "item.updated");
    assert_eq!(value["item"]["index"], 0);
    // 空增量与 Start / End 帧不单独发（已由 durable 事件覆盖）。
    assert!(stream_line(&onion::session::StreamChunk::Text(String::new())).is_none());
    assert!(stream_line(&onion::session::StreamChunk::End).is_none());
    assert!(stream_line(&onion::session::StreamChunk::Start { turn: 0, step: 0 }).is_none());
}

#[test]
fn usage_json_reports_real_tokens_without_estimating_cost() {
    let value = usage_json(&usage());
    assert_eq!(value["input_tokens"], 10);
    assert_eq!(value["output_tokens"], 5);
    assert_eq!(value["total_tokens"], 15);
    // CLI 不做定价估算：cost 字段不得凭空出现。
    assert!(value.get("cost").is_none());
    assert!(value.get("cost_usd").is_none());
}

#[test]
fn terminal_payload_reports_final_and_errors() {
    let completed = TurnOutcome::Completed {
        text: "ok".to_string(),
        steps: 3,
        usage: usage(),
    };
    let value = terminal_payload("s1", &completed);
    assert_eq!(value["type"], "final");
    assert_eq!(value["session_id"], "s1");
    assert_eq!(value["thread_id"], "s1");
    assert_eq!(value["reason"], "completed");
    assert_eq!(value["text"], "ok");
    assert_eq!(value["steps"], 3);
    assert_eq!(value["usage"]["total_tokens"], 15);

    for (outcome, reason) in [
        (TurnOutcome::Failed { reason: "boom".to_string() }, "boom"),
        (TurnOutcome::TimedOut, "timeout"),
        (TurnOutcome::Interrupted, "interrupted"),
    ] {
        let value = terminal_payload("s1", &outcome);
        assert_eq!(value["type"], "error");
        assert_eq!(value["reason"], reason);
        assert_eq!(value["thread_id"], "s1");
    }

    // 审批拒绝是独立终态（退出码 4），保留原始拒因到 `detail`。
    let rejected = terminal_payload(
        "s1",
        &TurnOutcome::ApprovalRejected { reason: "user said no".to_string() },
    );
    assert_eq!(rejected["type"], "error");
    assert_eq!(rejected["reason"], "approval_rejected");
    assert_eq!(rejected["detail"], "user said no");

    // 预算耗尽同样是独立终态（退出码 5），与审批拒绝不混淆。
    let limited = terminal_payload(
        "s1",
        &TurnOutcome::LimitExceeded { reason: "step 4 > 3".to_string() },
    );
    assert_eq!(limited["type"], "error");
    assert_eq!(limited["reason"], "limit_exceeded");
    assert_eq!(limited["detail"], "step 4 > 3");
}
