//! `acp` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//!
//! 覆盖协议形状、事件投影与帧循环；真实轮次链路由宿主侧（`onion-server` /
//! `onion-cli`）的 stdio 冒烟验证。

use onion::session::SessionEvent;
use onion::types::{AgentMessage, ContentBlock, ToolCall, ToolResult, Usage};
use serde_json::json;

use super::*;

#[test]
fn initialize_reports_protocol_version_and_capabilities() {
    let result = initialize_result();
    assert_eq!(result["protocolVersion"], json!(PROTOCOL_VERSION));
    assert_eq!(result["agentCapabilities"]["loadSession"], json!(false));
    assert_eq!(result["agentCapabilities"]["promptCapabilities"]["image"], json!(false));
    assert_eq!(result["authMethods"], json!([]));
}

#[test]
fn prompt_text_joins_text_blocks_and_skips_other_kinds() {
    let params = json!({
        "sessionId": "s1",
        "prompt": [
            { "type": "text", "text": "first" },
            { "type": "image", "data": "…", "mimeType": "image/png" },
            { "type": "text", "text": "second" }
        ]
    });
    assert_eq!(prompt_text(&params).unwrap(), "first\nsecond");
}

#[test]
fn prompt_text_rejects_missing_or_non_text_prompt() {
    assert!(prompt_text(&json!({})).unwrap_err().contains("must be an array"));
    let only_image = json!({ "prompt": [{ "type": "image", "data": "" }] });
    assert!(prompt_text(&only_image).unwrap_err().contains("no text content"));
}

#[test]
fn assistant_message_projects_to_message_and_thought_chunks() {
    let message = AgentMessage::assistant(vec![
        ContentBlock::Thinking { thinking: "hmm".to_string() },
        ContentBlock::Text { text: "answer".to_string() },
    ]);
    let updates = session_updates(&SessionEvent::AssistantMessage {
        turn: 1,
        step: 1,
        message,
        usage: Usage::default(),
    });
    assert_eq!(
        updates,
        vec![
            json!({
                "sessionUpdate": "agent_thought_chunk",
                "content": { "type": "text", "text": "hmm" }
            }),
            json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "answer" }
            }),
        ]
    );
}

#[test]
fn tool_call_and_result_project_to_acp_tool_updates() {
    let call = ToolCall {
        id: "call-1".to_string(),
        name: "Read".to_string(),
        input: json!({ "path": "a.txt" }),
    };
    assert_eq!(
        session_updates(&SessionEvent::ToolCall { turn: 1, step: 1, call }),
        vec![json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "call-1",
            "title": "Read",
            "kind": "other",
            "status": "pending",
            "rawInput": { "path": "a.txt" }
        })]
    );
    let result = ToolResult {
        tool_call_id: "call-1".to_string(),
        name: "Read".to_string(),
        is_error: false,
        content: vec![ContentBlock::Text { text: "contents".to_string() }],
    };
    assert_eq!(
        session_updates(&SessionEvent::ToolResult { turn: 1, step: 1, result }),
        vec![json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "completed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "contents" } }]
        })]
    );
}

#[test]
fn tool_result_text_truncates_long_output() {
    let result = ToolResult {
        tool_call_id: "call-2".to_string(),
        name: "Bash".to_string(),
        is_error: true,
        content: vec![ContentBlock::Text { text: "x".repeat(MAX_UPDATE_TEXT_CHARS + 10) }],
    };
    let text = tool_result_text(&result);
    assert!(text.ends_with("[truncated]"));
    assert_eq!(text.chars().count(), MAX_UPDATE_TEXT_CHARS + "\n… [truncated]".chars().count());
    let updates = session_updates(&SessionEvent::ToolResult { turn: 1, step: 1, result });
    assert_eq!(updates[0]["status"], json!("failed"));
}

#[test]
fn unprojected_events_yield_no_updates() {
    assert!(session_updates(&SessionEvent::TurnStart { turn: 1 }).is_empty());
    assert!(session_updates(&SessionEvent::TurnEnd { turn: 1, reason: "completed".to_string() })
        .is_empty());
}

#[test]
fn responses_follow_jsonrpc_envelope() {
    assert_eq!(
        success_response(json!(3), json!({ "ok": true })),
        json!({ "jsonrpc": "2.0", "id": 3, "result": { "ok": true } })
    );
    assert_eq!(
        error_response(json!(4), codes::METHOD_NOT_FOUND, "nope"),
        json!({ "jsonrpc": "2.0", "id": 4, "error": { "code": -32601, "message": "nope" } })
    );
}

#[test]
fn stop_reason_maps_turn_labels() {
    assert_eq!(stop_reason(None), "end_turn");
    assert_eq!(stop_reason(Some("completed")), "end_turn");
    assert_eq!(stop_reason(Some("cancelled")), "cancelled");
    assert_eq!(stop_reason(Some("max-tokens")), "max_tokens");
}

#[test]
fn update_frame_carries_session_id() {
    let frame = update_frame("s1", json!({ "sessionUpdate": "agent_message_chunk" }));
    assert_eq!(frame["method"], json!("session/update"));
    assert_eq!(frame["params"]["sessionId"], json!("s1"));
    assert_eq!(frame["params"]["update"]["sessionUpdate"], json!("agent_message_chunk"));
}

/// 桩宿主：`session/new` 固定 id，`prompt` 先推一条 update 再返回 end_turn。
struct StubHost;

impl AcpHost for StubHost {
    fn new_session(&self, cwd: Option<String>) -> BoxFuture<Result<String, AcpError>> {
        Box::pin(async move {
            let cwd = cwd.ok_or_else(|| AcpError::invalid_params("`cwd` is required"))?;
            Ok(format!("stub-{cwd}"))
        })
    }

    fn prompt(
        &self,
        session_id: String,
        text: String,
        tx: mpsc::Sender<Value>,
    ) -> BoxFuture<Result<&'static str, AcpError>> {
        Box::pin(async move {
            if session_id != "stub-root" {
                return Err(AcpError::invalid_params(format!("unknown session `{session_id}`")));
            }
            let update = json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": text }
            });
            let _ = tx.send(update_frame(&session_id, update)).await;
            Ok("end_turn")
        })
    }

    fn cancel(&self, _session_id: String) -> BoxFuture<()> {
        Box::pin(async {})
    }
}

#[test]
fn frame_loop_answers_requests_and_streams_updates() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"root"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId":"stub-root","prompt":[{"type":"text","text":"hi"}]}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"session/bogus","params":{}}"#,
        "\n"
    );
    // 双向管道模拟客户端：写入 NDJSON 后关输入，再读回全部输出帧。
    let (mut client_in, server_in) = tokio::io::duplex(64 * 1024);
    let (server_out, mut client_out) = tokio::io::duplex(64 * 1024);
    let output = runtime.block_on(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let serve = tokio::spawn(async move { serve_io(StubHost, server_in, server_out).await });
        client_in.write_all(input.as_bytes()).await.expect("write input");
        client_in.shutdown().await.expect("shutdown input");
        let mut output = String::new();
        client_out.read_to_string(&mut output).await.expect("read output");
        serve.await.expect("join serve").expect("serve_io");
        output
    });
    let frames: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).expect("frame json"))
        .collect();
    let by_id = |id: i64| {
        frames
            .iter()
            .find(|frame| frame.get("id") == Some(&json!(id)))
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(by_id(1)["result"]["protocolVersion"], json!(PROTOCOL_VERSION));
    assert_eq!(by_id(2)["result"]["sessionId"], json!("stub-root"));
    assert_eq!(by_id(3)["result"]["stopReason"], json!("end_turn"));
    assert_eq!(by_id(4)["error"]["code"], json!(codes::METHOD_NOT_FOUND));
    // 流式更新帧：无 id、method 为 session/update。
    assert!(frames.iter().any(|frame| frame["method"] == json!("session/update")
        && frame["params"]["update"]["sessionUpdate"] == json!("agent_message_chunk")
        && frame["params"]["update"]["content"]["text"] == json!("hi")));
}
