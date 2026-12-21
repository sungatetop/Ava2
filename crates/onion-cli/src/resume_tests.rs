//! `resume` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//!
//! 覆盖三种恢复入口的归一语义：`--continue` 取最近、`--resume <id>` 直取、
//! `--resume` 无值在非交互前端报错并列候选、`--fork-session` 生成子会话且源零改写。

use std::path::{Path, PathBuf};

use clap::Parser;

use super::resolve_in;
use crate::cli::{Cli, RunArgs};

/// 解析运行参数（与 CLI 真实解析同源，避免测试自造结构体）。
fn run(args: &[&str]) -> RunArgs {
    Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse")
        .run
}

/// 临时会话容器目录（进程级唯一，测试结束由调用方清理）。
fn temp_sessions_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("onion_cli_resume_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp sessions dir");
    dir
}

/// 写一份最小会话日志：会话开始 + 一条用户输入（`list_sessions` 据此取标题）。
fn write_session(log_dir: &Path, session_id: &str) {
    let dir = log_dir.join(onion::paths::encode_session_id(session_id));
    std::fs::create_dir_all(&dir).expect("create session dir");
    let events = [
        onion::session::SessionEvent::SessionStarted {
            session_id: session_id.to_string(),
            model: "test-model".to_string(),
        },
        onion::session::SessionEvent::UserMessage {
            turn: 0,
            step: 0,
            message: onion::types::AgentMessage::user(format!("hello {session_id}")),
        },
    ];
    let mut out = String::new();
    for (index, event) in events.iter().enumerate() {
        let line = serde_json::json!({ "ts": 1_700_000_000_000u64 + index as u64, "event": event });
        out.push_str(&serde_json::to_string(&line).expect("serialize event"));
        out.push('\n');
    }
    std::fs::write(onion::paths::session_log_file(&dir), out).expect("write session log");
}

#[test]
fn no_resume_flags_means_new_session() {
    let log_dir = temp_sessions_dir("none");
    let resolved = resolve_in(&run(&[]), &log_dir, false);
    assert_eq!(resolved, Ok(None));
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn resume_with_explicit_id_passes_through() {
    let log_dir = temp_sessions_dir("explicit");
    let resolved = resolve_in(&run(&["--resume", "onion-1-0"]), &log_dir, false);
    assert_eq!(resolved, Ok(Some("onion-1-0".to_string())));
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn continue_picks_most_recent_session() {
    let log_dir = temp_sessions_dir("continue");
    write_session(&log_dir, "older");
    // mtime 分辨率有限，间隔后再写第二个会话，保证倒序稳定。
    std::thread::sleep(std::time::Duration::from_millis(50));
    write_session(&log_dir, "newer");

    let resolved = resolve_in(&run(&["--continue"]), &log_dir, false);
    assert_eq!(resolved, Ok(Some("newer".to_string())));
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn continue_without_history_reports_error() {
    let log_dir = temp_sessions_dir("empty");
    let error = resolve_in(&run(&["-c"]), &log_dir, false).expect_err("no history");
    assert!(error.contains("没有可继续的历史会话"), "unexpected error: {error}");
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn resume_without_id_lists_candidates_when_non_interactive() {
    let log_dir = temp_sessions_dir("picker");
    write_session(&log_dir, "alpha");
    // `--resume` 无值 → clap 填空串 → 选择器；非交互前端必须报错并列候选。
    let error = resolve_in(&run(&["--resume"]), &log_dir, false).expect_err("needs id");
    assert!(error.contains("需要会话 ID"), "unexpected error: {error}");
    assert!(error.contains("alpha"), "候选会话未列出: {error}");
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn fork_requires_resume_or_continue() {
    let log_dir = temp_sessions_dir("fork_guard");
    let error = resolve_in(&run(&["--fork-session"]), &log_dir, false).expect_err("fork guard");
    assert!(error.contains("--fork-session 需要配合"), "unexpected error: {error}");
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn fork_creates_child_and_keeps_source_untouched() {
    let log_dir = temp_sessions_dir("fork");
    write_session(&log_dir, "source");
    let source_file = onion::paths::session_log_file(&log_dir.join("source"));
    let before = std::fs::read_to_string(&source_file).expect("read source");

    let resolved = resolve_in(&run(&["--resume", "source", "--fork-session"]), &log_dir, false)
        .expect("fork ok");
    let child_id = resolved.expect("child id");
    assert_ne!(child_id, "source");

    // 源日志零改写。
    assert_eq!(std::fs::read_to_string(&source_file).expect("read source"), before);

    // 子会话日志已落盘，且带 `fork_seed` 事件（前缀复制的落点）。
    let child_file =
        onion::paths::session_log_file(&log_dir.join(onion::paths::encode_session_id(&child_id)));
    let child = std::fs::read_to_string(&child_file).expect("read child");
    assert!(child.contains("fork_seed"), "子会话缺少 fork_seed 事件: {child}");
    assert!(child.contains("hello source"), "子会话未继承源前缀: {child}");

    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn fork_missing_source_reports_error() {
    let log_dir = temp_sessions_dir("fork_missing");
    let error = resolve_in(&run(&["--resume", "ghost", "--fork-session"]), &log_dir, false)
        .expect_err("missing source");
    assert!(error.contains("会话不存在"), "unexpected error: {error}");
    let _ = std::fs::remove_dir_all(&log_dir);
}
