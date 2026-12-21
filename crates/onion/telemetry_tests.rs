//! `telemetry` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::Telemetry;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "onion_telemetry_{}_{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");
    root
}

#[test]
fn disabled_telemetry_writes_nothing() {
    let root = temp_root("disabled");
    let telemetry = Telemetry::new(&root, false);
    assert!(!telemetry.enabled());
    assert_eq!(telemetry.anonymous_id(), "");
    telemetry.record("session_started", &[("model", serde_json::json!("m"))]);
    // 未启用：不生成匿名 id 文件，也不写遥测日志。
    assert!(!root.join(".anonymous-user-id").exists());
    assert!(!crate::paths::logs_dir(&root).join("telemetry.jsonl").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn anonymous_id_is_stable_across_instances() {
    let root = temp_root("stable");
    let first = Telemetry::new(&root, true);
    let id = first.anonymous_id().to_string();
    assert!(!id.is_empty(), "enabled telemetry must mint an id");
    // 新实例读同一文件 → 同一 id（跨会话稳定）。
    let second = Telemetry::new(&root, true);
    assert_eq!(second.anonymous_id(), id);
    // 落盘文件内容即该 id。
    let on_disk = std::fs::read_to_string(root.join(".anonymous-user-id")).expect("id file");
    assert_eq!(on_disk.trim(), id);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn record_appends_jsonl_with_anonymous_id() {
    let root = temp_root("record");
    let telemetry = Telemetry::new(&root, true);
    telemetry.record("turn_end", &[("reason", serde_json::json!("completed"))]);
    telemetry.record("tool_call", &[("name", serde_json::json!("read"))]);
    let path = crate::paths::logs_dir(&root).join("telemetry.jsonl");
    let content = std::fs::read_to_string(&path).expect("telemetry log");
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines.len(), 2, "each record appends one line");
    let first: serde_json::Value = serde_json::from_str(lines[0]).expect("valid json line");
    assert_eq!(first["event"], "turn_end");
    assert_eq!(first["reason"], "completed");
    assert_eq!(first["anonymous_id"], telemetry.anonymous_id());
    assert!(first["ts"].as_u64().unwrap_or(0) > 0, "ts must be set");
    let _ = std::fs::remove_dir_all(&root);
}

/// listener 覆盖全部 durable 事件（含此前未观测的 StepStart / ToolCall 等），
/// 且未启用时零写入。
#[test]
fn listener_records_all_durable_events() {
    use crate::listener::{Listener, ListenerCtx};
    use crate::session::{LiveEvent, SessionEvent};

    let root = temp_root("listener");
    let telemetry = Telemetry::new(&root, true);
    let listener = super::TelemetryListener::new(telemetry);
    let session = std::sync::Arc::new(crate::session::SessionLog::in_memory());
    let ctx = ListenerCtx {
        inbox: std::sync::Arc::new(crate::inbox::Inbox::new(session.bus().clone())),
        session: session.clone(),
        state: String::new(),
    };
    listener.on_event(
        &ctx,
        &LiveEvent::Durable(SessionEvent::SessionStarted {
            session_id: "s1".to_string(),
            model: "test-model".to_string(),
        }),
    );
    listener.on_event(
        &ctx,
        &LiveEvent::Durable(SessionEvent::TurnEnd { turn: 1, reason: "completed".to_string() }),
    );
    // 此前被过滤的事件现在也必须落遥测。
    listener.on_event(&ctx, &LiveEvent::Durable(SessionEvent::StepStart { turn: 1, step: 1 }));
    listener.on_event(
        &ctx,
        &LiveEvent::Durable(SessionEvent::PlanMode { active: true }),
    );

    let path = crate::paths::logs_dir(&root).join("telemetry.jsonl");
    let content = std::fs::read_to_string(&path).expect("telemetry log");
    let events: Vec<String> = content
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|value| value["event"].as_str().map(str::to_string))
        .collect();
    assert_eq!(
        events,
        vec!["session_started", "turn_end", "step_start", "plan_mode"]
    );
    // 事件体整体进 payload（含 serde 的 type tag）。
    let first: serde_json::Value =
        serde_json::from_str(content.lines().next().expect("first line")).expect("json");
    assert_eq!(first["payload"]["type"], "session_started");
    assert_eq!(first["payload"]["model"], "test-model");
    let _ = std::fs::remove_dir_all(&root);
}

/// 非流式 live 事件同样落遥测；token 级流帧被排除。
#[test]
fn listener_records_live_events_but_skips_stream_chunks() {
    use crate::listener::{Listener, ListenerCtx};
    use crate::session::{LiveEvent, StreamChunk};

    let root = temp_root("live");
    let telemetry = Telemetry::new(&root, true);
    let listener = super::TelemetryListener::new(telemetry);
    let session = std::sync::Arc::new(crate::session::SessionLog::in_memory());
    let ctx = ListenerCtx {
        inbox: std::sync::Arc::new(crate::inbox::Inbox::new(session.bus().clone())),
        session: session.clone(),
        state: String::new(),
    };
    listener.on_event(
        &ctx,
        &LiveEvent::StateChanged { from: "Idle".to_string(), to: "Executing".to_string() },
    );
    listener.on_event(
        &ctx,
        &LiveEvent::SubagentStart {
            run_id: "r1".to_string(),
            agent_id: "a1".to_string(),
            name: "worker".to_string(),
            depth: 1,
            parent_session_id: "s1".to_string(),
        },
    );
    listener.on_event(
        &ctx,
        &LiveEvent::SubagentEnd {
            run_id: "r1".to_string(),
            agent_id: "a1".to_string(),
            name: "worker".to_string(),
            depth: 1,
            parent_session_id: "s1".to_string(),
            stop_reason: "completed".to_string(),
            last_assistant_message: None,
        },
    );
    // token 级流帧：不落遥测。
    listener.on_event(
        &ctx,
        &LiveEvent::AssistantStream(StreamChunk::Text("hello".to_string())),
    );

    let path = crate::paths::logs_dir(&root).join("telemetry.jsonl");
    let content = std::fs::read_to_string(&path).expect("telemetry log");
    let events: Vec<String> = content
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|value| value["event"].as_str().map(str::to_string))
        .collect();
    assert_eq!(events, vec!["state_changed", "subagent_start", "subagent_end"]);
    let _ = std::fs::remove_dir_all(&root);
}

/// 未启用遥测时 listener 零写入。
#[test]
fn disabled_listener_writes_nothing() {
    use crate::listener::{Listener, ListenerCtx};
    use crate::session::{LiveEvent, SessionEvent};

    let root = temp_root("disabled_listener");
    let telemetry = Telemetry::new(&root, false);
    let listener = super::TelemetryListener::new(telemetry);
    let session = std::sync::Arc::new(crate::session::SessionLog::in_memory());
    let ctx = ListenerCtx {
        inbox: std::sync::Arc::new(crate::inbox::Inbox::new(session.bus().clone())),
        session: session.clone(),
        state: String::new(),
    };
    listener.on_event(
        &ctx,
        &LiveEvent::Durable(SessionEvent::TurnEnd { turn: 1, reason: "completed".to_string() }),
    );
    assert!(!crate::paths::logs_dir(&root).join("telemetry.jsonl").exists());
    let _ = std::fs::remove_dir_all(&root);
}
