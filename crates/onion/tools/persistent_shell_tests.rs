//! `persistent_shell` 工具单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证 schema / 风险档 / 结果渲染；真实 shell 行为由 `shell_exec::persistent` 覆盖。

use serde_json::json;

use super::PersistentBashTool;
use crate::approval::ToolRisk;
use crate::session_cwd::SessionCwd;
use crate::shell_exec::persistent::PersistentOutcome;
use crate::tools::ToolPort;

fn tool() -> PersistentBashTool {
    PersistentBashTool::new(std::sync::Arc::new(SessionCwd::new(std::env::temp_dir())))
}

#[test]
fn definition_exposes_persistent_semantics() {
    let definition = tool().definition();
    assert_eq!(definition.name, "bash_persistent");
    assert!(definition.description.contains("persist"));
    let required = definition.parameters["required"].as_array().expect("required array");
    assert_eq!(required.len(), 2);
}

#[test]
fn risk_is_always_escalating() {
    // 长驻 shell 不经 OS 沙箱 → 恒升级审批（fail-closed）。
    assert_eq!(tool().risk(), ToolRisk::Escalating);
}

#[test]
fn render_reports_exit_code_cwd_and_output() {
    let outcome = PersistentOutcome {
        exit_code: 0,
        output: "hello\n".to_string(),
        cwd: "/tmp".to_string(),
        dropped_bytes: 0,
        timed_out: false,
    };
    let text = super::render(&outcome);
    assert!(text.contains("[exit code: 0]"));
    assert!(text.contains("[cwd: /tmp]"));
    assert!(text.contains("hello"));
    assert!(!text.contains("truncated"));
}

#[test]
fn render_marks_truncation_and_timeout() {
    let outcome = PersistentOutcome {
        exit_code: -1,
        output: String::new(),
        cwd: String::new(),
        dropped_bytes: 4096,
        timed_out: true,
    };
    let text = super::render(&outcome);
    assert!(text.contains("timed out"));
    assert!(text.contains("4096 earlier bytes dropped"));
}

#[tokio::test]
async fn empty_command_is_rejected() {
    let call = crate::types::ToolCall {
        id: "c1".into(),
        name: "bash_persistent".into(),
        input: json!({ "description": "noop", "command": "  " }),
    };
    let result = tool()
        .execute(call, tokio_util::sync::CancellationToken::new())
        .await;
    assert!(result.is_err());
}
