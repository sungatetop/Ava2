//! `hooks_codex` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用真实子进程（echo / exit 2）验证 Codex 方言差异：matcher 恒 regex、
//! stdin 无尾换行、`ONION_HOOK_DIALECT=codex`、决策映射与事件派发。

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::CodexHooksListener;
use crate::hooks::config::SubstitutionVars;
use crate::hooks::types::MergedDecision;
use crate::listener::{ClaimedInput, ClaimSource, Listener, ListenerCtx, PreStepDecision, ToolAdmission};
use crate::session::{LiveEvent, SessionEvent, SessionLog};
use crate::types::{AgentMessage, ToolCall};
use crate::waterfall::Next;

fn in_memory_session() -> Arc<SessionLog> {
    Arc::new(SessionLog::in_memory())
}

fn ctx_for(session: &Arc<SessionLog>) -> ListenerCtx {
    ListenerCtx {
        inbox: Arc::new(crate::inbox::Inbox::new(session.bus().clone())),
        session: session.clone(),
        state: String::new(),
    }
}

fn config_with(point: &str, command: &str) -> serde_json::Value {
    json!({
        point: [ { "hooks": [ { "type": "command", "command": command } ] } ]
    })
}

fn config_with_matcher(point: &str, matcher: &str, command: &str) -> serde_json::Value {
    json!({
        point: [ { "matcher": matcher, "hooks": [ { "type": "command", "command": command } ] } ]
    })
}

/// 收集审计事件对（hook/invoked + hook/result）。
fn audit_pairs(session: &SessionLog) -> (Vec<SessionEvent>, Vec<SessionEvent>) {
    let mut invoked = Vec::new();
    let mut results = Vec::new();
    for event in session.snapshot() {
        match event {
            SessionEvent::HookInvoked { .. } => invoked.push(event),
            SessionEvent::HookResult { .. } => results.push(event),
            _ => {}
        }
    }
    (invoked, results)
}

/// 轮询等待 detached on_event spawn 落定（带截止时间，避免固定 sleep 竞态）。
async fn wait_for_audit_pairs(
    session: &SessionLog,
    expected: usize,
) -> (Vec<SessionEvent>, Vec<SessionEvent>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let pairs = audit_pairs(session);
        if pairs.1.len() >= expected || std::time::Instant::now() > deadline {
            return pairs;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

// —— 方言差异：matcher 恒 regex ——

#[tokio::test]
async fn matcher_is_always_regex() {
    let session = in_memory_session();
    // CC 下 `read_file` 是字面精确匹配（`read_file_v2` 不命中）；
    // Codex 下按 unanchored regex 解释，`read_file_v2` 命中。
    let raw = config_with_matcher("PreToolUse", "read_file", "echo ok");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let outcome = bridge.run_point("PreToolUse", "read_file_v2", json!({})).await;
    assert_eq!(outcome.decision, MergedDecision::None);
    let (invoked, results) = audit_pairs(&session);
    assert_eq!(invoked.len(), 1);
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn non_matching_regex_skips_hook() {
    let session = in_memory_session();
    let raw = config_with_matcher("PreToolUse", "^write_", "echo ok");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let _ = bridge.run_point("PreToolUse", "read_file", json!({})).await;
    let (invoked, results) = audit_pairs(&session);
    assert!(invoked.is_empty() && results.is_empty());
}

// —— 方言差异：env 前缀 ——

#[tokio::test]
async fn env_exposes_codex_dialect() {
    let session = in_memory_session();
    #[cfg(windows)]
    let command = "echo %ONION_HOOK_DIALECT%";
    #[cfg(not(windows))]
    let command = "echo $ONION_HOOK_DIALECT";
    let raw = config_with("PreToolUse", command);
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let outcome = bridge.run_point("PreToolUse", "write_file", json!({})).await;
    assert_eq!(outcome.decision, MergedDecision::None);
    let (_, results) = audit_pairs(&session);
    assert_eq!(results.len(), 1);
    if let SessionEvent::HookResult { exit_code, .. } = &results[0] {
        assert_eq!(*exit_code, Some(0));
    }
}

// —— 方言差异：stdin 无尾换行 ——

#[tokio::test]
async fn stdin_payload_has_no_trailing_newline() {
    // Windows 无便携的 stdin 字节计数器（cmd 内建命令均会改写输入），
    // 该方言差异仅在非 Windows 做真实子进程验证。
    #[cfg(not(windows))]
    {
        let hook = crate::hooks::types::CommandHook {
            command: "wc -c".to_string(),
            timeout_sec: None,
        };
        let result = crate::hooks::runner::run_hook(
            &hook,
            crate::hooks::runner::RunHookOptions {
                payload: json!({ "a": 1 }),
                env: Vec::new(),
                cwd: None,
                cancel: tokio_util::sync::CancellationToken::new(),
                trailing_newline: false,
                default_timeout_ms: 5000,
                expected_event_name: None,
            },
        )
        .await;
        // `{"a":1}` = 7 字节；带尾换行则为 8。
        assert_eq!(result.output.stdout.trim(), "7");
    }
}

// —— 决策映射 ——

#[tokio::test]
async fn exit_two_decodes_as_deny() {
    let session = in_memory_session();
    #[cfg(windows)]
    let command = "echo blocked 1>&2 & exit 2";
    #[cfg(not(windows))]
    let command = "echo blocked 1>&2; exit 2";
    let raw = config_with("PreToolUse", command);
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let outcome = bridge.run_point("PreToolUse", "write_file", json!({})).await;
    assert_eq!(outcome.decision, MergedDecision::Deny);
    assert_eq!(outcome.reason.as_deref(), Some("blocked"));
    let (_, results) = audit_pairs(&session);
    if let SessionEvent::HookResult { decision, .. } = &results[0] {
        assert_eq!(decision, "deny");
    }
}

#[tokio::test]
async fn top_level_block_decision_denies() {
    #[cfg(not(windows))]
    {
        let session = in_memory_session();
        let raw = config_with("PreToolUse", "echo '{\"decision\":\"block\",\"reason\":\"no\"}'");
        let bridge =
            CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
                .expect("parses");
        let outcome = bridge.run_point("PreToolUse", "write_file", json!({})).await;
        assert_eq!(outcome.decision, MergedDecision::Deny);
        assert_eq!(outcome.reason.as_deref(), Some("no"));
    }
}

// —— Listener 边界映射 ——

fn claimed(messages: Vec<AgentMessage>) -> ClaimedInput {
    ClaimedInput {
        turn: 1,
        step: 1,
        source: ClaimSource::TurnOpen,
        messages,
        starts_request_series: true,
    }
}

#[tokio::test]
async fn pre_step_deny_rejects() {
    let session = in_memory_session();
    #[cfg(windows)]
    let command = "echo no 1>&2 & exit 2";
    #[cfg(not(windows))]
    let command = "echo no 1>&2; exit 2";
    let raw = config_with("UserPromptSubmit", command);
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let next: Next<ClaimedInput, PreStepDecision> = Box::new(move |input| {
        Box::pin(async move {
            PreStepDecision::Enter {
                messages: input.messages,
                starts_request_series: true,
            }
        })
    });
    let decision = bridge
        .pre_step(ctx_for(&session), claimed(vec![AgentMessage::user("hello")]), next)
        .await;
    assert!(matches!(decision, PreStepDecision::Reject { .. }));
}

#[tokio::test]
async fn pre_step_allow_enters() {
    let session = in_memory_session();
    let raw = config_with("UserPromptSubmit", "echo ok");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let next: Next<ClaimedInput, PreStepDecision> = Box::new(move |input| {
        Box::pin(async move {
            PreStepDecision::Enter {
                messages: input.messages,
                starts_request_series: true,
            }
        })
    });
    let decision = bridge
        .pre_step(ctx_for(&session), claimed(vec![AgentMessage::user("hello")]), next)
        .await;
    let PreStepDecision::Enter { messages, .. } = decision else {
        panic!("expected Enter");
    };
    assert_eq!(messages.len(), 1);
}

#[tokio::test]
async fn tool_deny_rejects_tool() {
    let session = in_memory_session();
    #[cfg(windows)]
    let command = "echo no 1>&2 & exit 2";
    #[cfg(not(windows))]
    let command = "echo no 1>&2; exit 2";
    let raw = config_with("PreToolUse", command);
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let call = ToolCall {
        id: "c1".into(),
        name: "write_file".into(),
        input: json!({}),
    };
    let next: Next<ToolCall, ToolAdmission> =
        Box::new(move |call| Box::pin(async move { ToolAdmission::Allow { call } }));
    let admission = bridge.tool(ctx_for(&session), call, next).await;
    assert!(matches!(admission, ToolAdmission::Deny { .. }));
}

#[tokio::test]
async fn tool_allow_passes_through() {
    let session = in_memory_session();
    let raw = config_with("PreToolUse", "echo ok");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    let call = ToolCall {
        id: "c1".into(),
        name: "echo".into(),
        input: json!({}),
    };
    let next: Next<ToolCall, ToolAdmission> =
        Box::new(move |call| Box::pin(async move { ToolAdmission::Allow { call } }));
    let admission = bridge.tool(ctx_for(&session), call, next).await;
    assert!(matches!(admission, ToolAdmission::Allow { .. }));
}

// —— 纯观测事件派发 ——

#[tokio::test]
async fn cwd_changed_observation_fires_hook() {
    let session = in_memory_session();
    let raw = config_with("CwdChanged", "echo moved");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    bridge.on_event(
        &ctx_for(&session),
        &LiveEvent::Durable(SessionEvent::WorkingDir {
            cwd: "/tmp/next".to_string(),
        }),
    );
    let (invoked, results) = wait_for_audit_pairs(&session, 1).await;
    assert_eq!(invoked.len(), 1);
    assert_eq!(results.len(), 1);
    if let SessionEvent::HookInvoked { point, .. } = &invoked[0] {
        assert_eq!(point, "CwdChanged");
    }
}

#[tokio::test]
async fn file_changed_observation_fires_hook() {
    let session = in_memory_session();
    let raw = config_with("FileChanged", "echo touched");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    bridge.on_event(
        &ctx_for(&session),
        &LiveEvent::Durable(SessionEvent::WorkspaceChanged {
            added: vec!["a.rs".to_string()],
            removed: Vec::new(),
            changed: vec!["b.rs".to_string()],
        }),
    );
    let (invoked, results) = wait_for_audit_pairs(&session, 1).await;
    assert_eq!(invoked.len(), 1);
    assert_eq!(results.len(), 1);
    if let SessionEvent::HookInvoked { point, .. } = &invoked[0] {
        assert_eq!(point, "FileChanged");
    }
}

#[tokio::test]
async fn session_end_observation_fires_hook() {
    let session = in_memory_session();
    let raw = config_with("SessionEnd", "echo bye");
    let bridge = CodexHooksListener::from_json(&raw, &SubstitutionVars::default(), session.clone())
        .expect("parses");
    bridge.on_event(
        &ctx_for(&session),
        &LiveEvent::Durable(SessionEvent::SessionEnd {
            reason: "user exit".to_string(),
        }),
    );
    let (invoked, results) = wait_for_audit_pairs(&session, 1).await;
    assert_eq!(invoked.len(), 1);
    assert_eq!(results.len(), 1);
    if let SessionEvent::HookInvoked { point, .. } = &invoked[0] {
        assert_eq!(point, "SessionEnd");
    }
}
