//! `rpc_ops` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证方法路由与参数校验；真实会话操作由集成测试覆盖。

use serde_json::json;

use onion_rpc::dispatch::Dispatcher;
use onion_rpc::error::codes;
use onion_rpc::method;

/// 构造一个最小 `RouterState`（仅用于参数校验路径，不触达真实会话）。
fn state() -> crate::router::RouterState {
    let config = onion::config::Config::from_env();
    let root = std::env::temp_dir();
    let sessions_dir = root.join("onion_rpc_ops_test_sessions");
    let registry = crate::session::SessionRegistry::new(
        config.clone(),
        root,
        sessions_dir,
        std::sync::Arc::new(crate::bridge::Bridge::new(
            Vec::new(),
            String::new(),
            None,
        )),
    );
    crate::router::RouterState {
        registry,
        agent_card: std::sync::Arc::new(crate::a2a::AgentCard {
            name: "test".to_string(),
            description: None,
            url: "http://127.0.0.1".to_string(),
            provider: None,
            version: "0.1.0".to_string(),
            documentation_url: None,
            capabilities: crate::a2a::AgentCapabilities {
                streaming: Some(true),
                push_notifications: None,
                state_transition_history: None,
            },
            default_input_modes: Vec::new(),
            default_output_modes: Vec::new(),
            skills: Vec::new(),
            instance_id: None,
        }),
        config: std::sync::Arc::new(config),
        token: None,
        a2a_token: None,
        started_at_ms: 0,
        cors: None,
        instance_id: "test".to_string(),
        peers: std::sync::Arc::new(Vec::new()),
        apps_dir: std::sync::Arc::new(std::env::temp_dir()),
    }
}

#[tokio::test]
async fn initialize_returns_capabilities() {
    let dispatcher = super::dispatcher(state());
    let result = dispatcher
        .dispatch(method::lifecycle::INITIALIZE, serde_json::Value::Null)
        .await
        .expect("initialize");
    assert_eq!(result["protocolVersion"], "2.0");
    assert!(result["capabilities"]["methods"].as_array().is_some());
}

#[tokio::test]
async fn prompt_requires_session_id() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(method::session::PROMPT, json!({ "text": "hi" }))
        .await
        .expect_err("missing session_id");
    assert_eq!(error.code, codes::INVALID_PARAMS);
}

#[tokio::test]
async fn prompt_requires_text() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(method::session::PROMPT, json!({ "session_id": "s1" }))
        .await
        .expect_err("missing text");
    assert_eq!(error.code, codes::INVALID_PARAMS);
}

#[tokio::test]
async fn prompt_rejects_malformed_parts() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(
            method::session::PROMPT,
            json!({ "session_id": "s1", "parts": [{ "kind": "unknown" }] }),
        )
        .await
        .expect_err("malformed parts");
    assert_eq!(error.code, codes::INVALID_PARAMS);
}

#[tokio::test]
async fn wait_requires_session_id() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(method::session::WAIT, json!({}))
        .await
        .expect_err("missing session_id");
    assert_eq!(error.code, codes::INVALID_PARAMS);
}

#[tokio::test]
async fn unknown_capability_kind_is_method_not_found() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch("capabilities/nonexistent", serde_json::Value::Null)
        .await
        .expect_err("unknown capability");
    assert_eq!(error.code, codes::METHOD_NOT_FOUND);
}

#[tokio::test]
async fn session_scoped_capabilities_require_session_id() {
    let dispatcher = super::dispatcher(state());
    for method_name in [
        method::capability::TOOLS,
        method::capability::SKILLS,
        method::capability::MCP_SERVERS,
        method::capability::SCHEDULES,
    ] {
        let error = dispatcher
            .dispatch(method_name, json!({}))
            .await
            .expect_err("missing session_id");
        assert_eq!(error.code, codes::INVALID_PARAMS, "{method_name}");
    }
}

#[tokio::test]
async fn session_capabilities_map_unknown_session() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(
            method::capability::TOOLS,
            json!({ "session_id": "no-such-session" }),
        )
        .await
        .expect_err("unknown session");
    assert_eq!(error.code, codes::SESSION_NOT_FOUND);
}

#[tokio::test]
async fn workspace_capabilities_work_without_session() {
    let dispatcher = super::dispatcher(state());
    let agents = dispatcher
        .dispatch(method::capability::AGENTS, json!({}))
        .await
        .expect("agents");
    assert!(agents.is_array(), "agents 应为数组: {agents}");
    let memory = dispatcher
        .dispatch(method::capability::MEMORY, json!({}))
        .await
        .expect("memory");
    assert!(memory["memories"].is_array(), "memory 应含索引: {memory}");
}

#[tokio::test]
async fn health_is_ok() {
    let dispatcher = super::dispatcher(state());
    let result = dispatcher
        .dispatch(method::capability::HEALTH, serde_json::Value::Null)
        .await
        .expect("health");
    assert_eq!(result["status"], "ok");
    assert!(
        result["version"].as_str().is_some_and(|version| !version.is_empty()),
        "health 应含版本: {result}"
    );
}

/// 服务级投影与 REST 面同源：字段齐全，`meta.protocol` 按面标识为 RPC。
#[tokio::test]
async fn service_projections_match_rest_dtos() {
    let dispatcher = super::dispatcher(state());
    let meta = dispatcher
        .dispatch(method::capability::META, serde_json::Value::Null)
        .await
        .expect("meta");
    assert_eq!(meta["protocol"], "onion-rpc/v1");
    assert!(
        meta["features"].as_array().is_some_and(|items| !items.is_empty()),
        "meta 应含能力清单: {meta}"
    );
    assert!(meta["sessionsDir"].as_str().is_some(), "meta 应含落盘路径: {meta}");
    // 命令目录随 meta 下发：前端菜单与帮助同源，不再各自硬编码命令表。
    let commands = meta["commands"].as_array().expect("meta 应含命令目录");
    assert_eq!(
        commands.len(),
        onion::command::COMMANDS.len(),
        "命令目录应覆盖单一权威表: {meta}"
    );
    let goal = commands
        .iter()
        .find(|item| item["name"] == "goal")
        .expect("命令目录应含 goal");
    assert_eq!(goal["scope"], "host");
    assert_eq!(goal["usage"], "/goal [obj]");
    assert_eq!(goal["aliases"][0], "目标");
    let resume = commands
        .iter()
        .find(|item| item["name"] == "resume")
        .expect("命令目录应含 resume");
    assert_eq!(resume["scope"], "ui");

    let config = dispatcher
        .dispatch(method::capability::CONFIG, serde_json::Value::Null)
        .await
        .expect("config");
    assert!(config.get("maxTokens").is_some(), "config 应含 maxTokens: {config}");
    assert!(config.get("agentPreset").is_some(), "config 应含 agentPreset: {config}");

    let peers = dispatcher
        .dispatch(method::capability::PEERS, serde_json::Value::Null)
        .await
        .expect("peers");
    assert!(peers["peers"].is_array(), "peers 应为数组: {peers}");

    let models = dispatcher
        .dispatch(method::capability::MODELS, serde_json::Value::Null)
        .await
        .expect("models");
    assert!(models.get("defaultModel").is_some(), "models 应含默认模型: {models}");
    assert!(models["providers"].is_array(), "models 应含供应商表: {models}");
}

/// 新增方法在缺 `session_id` 时统一报 `INVALID_PARAMS`（不触达真实会话）。
#[tokio::test]
async fn session_scoped_methods_require_session_id() {
    let dispatcher = super::dispatcher(state());
    for name in [
        method::session::GET,
        method::session::DELETE,
        method::session::MESSAGES,
        method::session::INTERRUPT,
        method::session::FORK,
        method::session::RESUME,
        method::session::PENDING,
        method::session::TODOS,
        method::session::DELIVERABLES,
        method::session::COMMANDS_RUN,
        method::control::AGENT_GET,
        method::control::AGENT_SET,
        method::control::MODEL_SET,
        method::control::APPROVAL_SET,
        method::control::GOAL_GET,
        method::control::GOAL_SET,
        method::control::GOAL_ACTION,
        method::control::PLAN_GET,
        method::control::PLAN_SET,
        method::control::CWD_GET,
        method::control::CWD_SET,
        method::input::APPROVAL_REPLY,
        method::input::PLAN_REVIEW_REPLY,
        method::input::QUESTION_REPLY,
        method::jobs::TASKS,
        method::jobs::TASK,
        method::jobs::TASK_CANCEL,
        method::jobs::LIST,
        method::jobs::GET,
        method::jobs::KILL,
    ] {
        let error = dispatcher
            .dispatch(name, json!({}))
            .await
            .expect_err("missing session_id");
        assert_eq!(error.code, codes::INVALID_PARAMS, "{name} 应要求 session_id");
    }
}

/// 未知会话：业务层 404 映射为 `SESSION_NOT_FOUND`，并保留原始 code。
#[tokio::test]
async fn unknown_session_maps_to_session_not_found() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(method::session::GET, json!({ "session_id": "no-such-session" }))
        .await
        .expect_err("unknown session");
    assert_eq!(error.code, codes::SESSION_NOT_FOUND);
    assert_eq!(error.data.as_ref().and_then(|d| d.get("kind")), Some(&json!("session_not_found")));
}

/// `fs/dirs` 与 REST `/v1/fs/dirs` 同源：返回规范化路径与子目录数组。
#[tokio::test]
async fn fs_dirs_lists_absolute_directory() {
    let dispatcher = super::dispatcher(state());
    let dir = std::env::temp_dir();
    let listing = dispatcher
        .dispatch(
            method::fs::DIRS,
            json!({ "path": dir.to_string_lossy(), "files": true }),
        )
        .await
        .expect("fs_dirs");
    assert!(listing["path"].as_str().is_some(), "应回显规范化路径: {listing}");
    assert!(listing["entries"].is_array(), "entries 应为数组: {listing}");
}

/// 非绝对路径按业务 400 映射为 `INVALID_PARAMS`。
#[tokio::test]
async fn fs_dirs_rejects_relative_path() {
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(method::fs::DIRS, json!({ "path": "relative/dir" }))
        .await
        .expect_err("relative path");
    assert_eq!(error.code, codes::INVALID_PARAMS);
    assert_eq!(error.data.as_ref().and_then(|d| d.get("kind")), Some(&json!("path_invalid")));
}

/// `fs/read` 文本文件直出 `encoding: "utf8"`；二进制（图片）走 base64。
#[tokio::test]
async fn fs_read_returns_text_and_base64_payloads() {
    let dir = std::env::temp_dir().join(format!("onion_fs_read_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let text_path = dir.join("note.md");
    std::fs::write(&text_path, "# hello\n").expect("write text");
    let image_path = dir.join("dot.png");
    std::fs::write(&image_path, [0x89u8, b'P', b'N', b'G', 0x00, 0x01]).expect("write image");

    let dispatcher = super::dispatcher(state());
    let text = dispatcher
        .dispatch(method::fs::READ, json!({ "path": text_path.to_string_lossy() }))
        .await
        .expect("fs_read text");
    assert_eq!(text["encoding"], "utf8");
    assert_eq!(text["mime"], "text/markdown; charset=utf-8");
    assert_eq!(text["text"], "# hello\n");

    let image = dispatcher
        .dispatch(method::fs::READ, json!({ "path": image_path.to_string_lossy() }))
        .await
        .expect("fs_read image");
    assert_eq!(image["encoding"], "base64");
    assert_eq!(image["mime"], "image/png");
    assert_eq!(image["data"], "iVBORwAB");
    std::fs::remove_dir_all(&dir).ok();
}

/// 缺失文件按业务 404 映射为 `BUSINESS_ERROR`（保留 `file_not_found`）。
#[tokio::test]
async fn fs_read_missing_file_maps_to_business_error() {
    let dir = std::env::temp_dir();
    let missing = dir.join("onion_no_such_file_for_rpc.txt");
    let dispatcher = super::dispatcher(state());
    let error = dispatcher
        .dispatch(method::fs::READ, json!({ "path": missing.to_string_lossy() }))
        .await
        .expect_err("missing file");
    assert_eq!(error.code, codes::BUSINESS_ERROR);
    assert_eq!(error.data.as_ref().and_then(|d| d.get("kind")), Some(&json!("file_not_found")));
}
