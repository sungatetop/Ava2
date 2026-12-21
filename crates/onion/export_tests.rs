//! `export` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{
    default_filename, render_markdown, resolve_target, slugify, write_new, ExportError,
};
use crate::session::SessionEvent;
use crate::types::{AgentMessage, ContentBlock, Role, ToolCall, ToolResult, Usage};
use serde_json::json;

fn user(text: &str) -> SessionEvent {
    SessionEvent::UserMessage {
        turn: 1,
        step: 1,
        message: AgentMessage {
            role: Role::User,
            blocks: vec![ContentBlock::Text { text: text.to_string() }],
            source: None,
        },
    }
}

fn assistant(text: &str) -> SessionEvent {
    SessionEvent::AssistantMessage {
        turn: 1,
        step: 1,
        message: AgentMessage {
            role: Role::Assistant,
            blocks: vec![ContentBlock::Text { text: text.to_string() }],
            source: None,
        },
        usage: Usage::default(),
    }
}

#[test]
fn markdown_contains_user_and_assistant_sections() {
    let events = vec![user("帮我看看登录"), assistant("已定位到问题")];
    let text = render_markdown(&events, "s1");
    assert!(text.starts_with("# onion 会话 s1"), "{text}");
    assert!(text.contains("## User\n\n帮我看看登录"), "{text}");
    assert!(text.contains("## Assistant\n\n已定位到问题"), "{text}");
}

#[test]
fn markdown_includes_tool_call_and_result() {
    let events = vec![
        SessionEvent::ToolCall {
            turn: 1,
            step: 1,
            call: ToolCall {
                id: "c1".into(),
                name: "read_file".into(),
                input: json!({"path": "a.rs"}),
            },
        },
        SessionEvent::ToolResult {
            turn: 1,
            step: 1,
            result: ToolResult {
                tool_call_id: "c1".into(),
                name: "read_file".into(),
                is_error: false,
                content: vec![ContentBlock::Text { text: "内容".into() }],
            },
        },
    ];
    let text = render_markdown(&events, "s1");
    assert!(text.contains("### Tool call · read_file"), "{text}");
    assert!(text.contains("\"path\": \"a.rs\""), "{text}");
    assert!(text.contains("### Tool result · ok"), "{text}");
    assert!(text.contains("内容"), "{text}");
}

#[test]
fn markdown_skips_operational_events() {
    let events = vec![
        SessionEvent::TurnStart { turn: 1 },
        user("hi"),
        SessionEvent::StepStart { turn: 1, step: 1 },
        SessionEvent::TurnEnd { turn: 1, reason: "completed".into() },
    ];
    let text = render_markdown(&events, "s1");
    // 运维事件不进导出：只有对话内容。
    assert!(!text.contains("TurnStart"), "{text}");
    assert!(!text.contains("completed"), "{text}");
    assert!(text.contains("## User"), "{text}");
}

#[test]
fn markdown_marks_images_with_placeholder() {
    let events = vec![SessionEvent::UserMessage {
        turn: 1,
        step: 1,
        message: AgentMessage {
            role: Role::User,
            blocks: vec![
                ContentBlock::Text { text: "看图".into() },
                ContentBlock::Image { image_url: "data:image/png;base64,xx".into() },
            ],
            source: None,
        },
    }];
    let text = render_markdown(&events, "s1");
    assert!(text.contains("看图\n[图片]"), "{text}");
}

#[test]
fn markdown_skips_runtime_injected_messages() {
    // 运行时注入（带 source）不是用户敲的字，导出里不应出现。
    let events = vec![
        SessionEvent::UserMessage {
            turn: 1,
            step: 1,
            message: AgentMessage {
                role: Role::User,
                blocks: vec![ContentBlock::Text {
                    text: "<environment os=\"windows\"/>".into(),
                }],
                source: Some(crate::types::MessageSource::RuntimeContext),
            },
        },
        user("真正的问题"),
    ];
    let text = render_markdown(&events, "s1");
    assert!(!text.contains("<environment"), "{text}");
    assert!(text.contains("真正的问题"), "{text}");
}

#[test]
fn default_filename_ignores_runtime_injected_messages() {
    let events = vec![
        SessionEvent::UserMessage {
            turn: 1,
            step: 1,
            message: AgentMessage {
                role: Role::User,
                blocks: vec![ContentBlock::Text { text: "runtime context".into() }],
                source: Some(crate::types::MessageSource::RuntimeContext),
            },
        },
        user("Fix login bug"),
    ];
    let name = default_filename(&events, 0);
    assert!(name.ends_with("-fix-login-bug.md"), "{name}");
}

#[test]
fn slugify_keeps_ascii_and_drops_non_ascii() {
    assert_eq!(slugify("Fix login bug"), "fix-login-bug");
    assert_eq!(slugify("  a__b  "), "a-b");
    assert_eq!(slugify("修复登录"), "");
    assert_eq!(slugify("修复 login 失败"), "login");
}

#[test]
fn default_filename_uses_first_prompt_slug() {
    let events = vec![user("Fix login bug\n第二行不参与")];
    let name = default_filename(&events, 0);
    assert!(name.ends_with("-fix-login-bug.md"), "{name}");
    assert!(name.starts_with("19700101-000000"), "{name}");
}

#[test]
fn default_filename_falls_back_when_no_ascii_slug() {
    let events = vec![user("修复登录")];
    let name = default_filename(&events, 0);
    assert!(name.starts_with("conversation-"), "{name}");
    assert!(name.ends_with(".md"), "{name}");
}

#[test]
fn default_filename_without_user_message() {
    let name = default_filename(&[], 0);
    assert_eq!(name, "conversation-19700101-000000.md");
}

#[test]
fn resolve_target_expands_home_and_relative() {
    let cwd = std::path::Path::new("C:/work");
    assert_eq!(resolve_target(cwd, "out.md"), cwd.join("out.md"));
    let absolute = resolve_target(cwd, "C:/tmp/out.md");
    assert!(absolute.is_absolute(), "{absolute:?}");
    // `~` 展开依赖环境变量，只断言不再以 `~` 开头。
    let home = resolve_target(cwd, "~/out.md");
    assert!(!home.to_string_lossy().starts_with('~'), "{home:?}");
}

#[test]
fn write_new_refuses_to_overwrite() {
    let dir = std::env::temp_dir().join(format!("onion_export_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let path = dir.join("out.md");

    write_new(&path, "第一版").expect("首次写入");
    let error = write_new(&path, "第二版").expect_err("不得覆盖");
    assert!(matches!(error, ExportError::AlreadyExists(_)), "{error:?}");
    // 原内容保持不变。
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "第一版");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_new_creates_parent_directories() {
    let dir = std::env::temp_dir().join(format!("onion_export_nested_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("a").join("b").join("out.md");
    write_new(&path, "内容").expect("写入");
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "内容");
    let _ = std::fs::remove_dir_all(&dir);
}
