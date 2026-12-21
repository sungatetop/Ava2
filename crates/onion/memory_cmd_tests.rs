//! `memory_cmd` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{editor_command, overview, resolve_target, MemoryFileEntry, MemoryOverview};
use std::path::PathBuf;

/// 建临时记忆目录并指向 `ONION_MEMORY_PATH_OVERRIDE`。
///
/// 环境变量是进程级的，故本文件内所有用例串行（`serial` 语义用互斥锁模拟）。
fn with_memory_dir<T>(name: &str, body: impl FnOnce(&std::path::Path) -> T) -> T {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = std::env::temp_dir().join(format!("onion_memcmd_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    // SAFETY: 测试内串行执行，且用例结束即恢复。
    std::env::set_var("ONION_MEMORY_PATH_OVERRIDE", &dir);
    let out = body(&dir);
    std::env::remove_var("ONION_MEMORY_PATH_OVERRIDE");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn empty_memory_dir_reports_no_memories() {
    with_memory_dir("empty", |dir| {
        let view = overview(dir).expect("overview");
        assert!(view.is_empty());
        let text = view.render();
        assert!(text.contains("暂无记忆"), "{text}");
    });
}

#[test]
fn overview_lists_index_and_topic_files() {
    with_memory_dir("files", |dir| {
        std::fs::write(
            dir.join("MEMORY.md"),
            "- [用户角色](user_role.md) — 后端工程师\n",
        )
        .expect("write index");
        std::fs::write(
            dir.join("user_role.md"),
            "---\ntype: user\ndescription: 后端工程师\n---\n\n正文\n",
        )
        .expect("write topic");

        let view = overview(dir).expect("overview");
        assert!(!view.is_empty());
        assert!(view.index.contains("用户角色"), "{}", view.index);
        assert_eq!(view.files.len(), 1);
        assert_eq!(view.files[0].filename, "user_role.md");
        assert_eq!(view.files[0].kind, "user");

        let text = view.render();
        assert!(text.contains("记忆目录："), "{text}");
        assert!(text.contains("[user] user_role.md"), "{text}");
    });
}

#[test]
fn resolve_target_defaults_to_entrypoint() {
    with_memory_dir("default", |dir| {
        std::fs::write(dir.join("MEMORY.md"), "索引\n").expect("write");
        let view = overview(dir).expect("overview");
        let target = resolve_target(&view, "");
        assert_eq!(target, Some(view.entrypoint.as_path()));
    });
}

#[test]
fn resolve_target_missing_entrypoint_returns_none() {
    with_memory_dir("noindex", |dir| {
        let view = overview(dir).expect("overview");
        // 索引不存在时无参不返回路径（宿主据此提示先创建）。
        assert_eq!(resolve_target(&view, ""), None);
    });
}

#[test]
fn resolve_target_matches_topic_filename() {
    let view = MemoryOverview {
        root: PathBuf::from("/mem"),
        entrypoint: PathBuf::from("/mem/MEMORY.md"),
        index: String::new(),
        files: vec![MemoryFileEntry {
            filename: "user_role.md".to_string(),
            path: PathBuf::from("/mem/user_role.md"),
            kind: "user".to_string(),
            description: String::new(),
        }],
    };
    assert_eq!(
        resolve_target(&view, "user_role.md"),
        Some(std::path::Path::new("/mem/user_role.md"))
    );
    assert_eq!(resolve_target(&view, "nope.md"), None);
}

#[test]
fn render_marks_missing_index_but_lists_files() {
    let view = MemoryOverview {
        root: PathBuf::from("/mem"),
        entrypoint: PathBuf::from("/mem/MEMORY.md"),
        index: String::new(),
        files: vec![MemoryFileEntry {
            filename: "a.md".to_string(),
            path: PathBuf::from("/mem/a.md"),
            kind: "project".to_string(),
            description: "发布冻结".to_string(),
        }],
    };
    let text = view.render();
    assert!(text.contains("索引：MEMORY.md 尚未创建"), "{text}");
    assert!(text.contains("[project] a.md — 发布冻结"), "{text}");
}

#[test]
fn editor_command_reads_env() {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let saved_visual = std::env::var("VISUAL").ok();
    let saved_editor = std::env::var("EDITOR").ok();

    std::env::remove_var("VISUAL");
    std::env::remove_var("EDITOR");
    assert_eq!(editor_command(), None);

    std::env::set_var("EDITOR", "vim");
    assert_eq!(editor_command(), Some("vim".to_string()));

    // VISUAL 优先于 EDITOR。
    std::env::set_var("VISUAL", "code");
    assert_eq!(editor_command(), Some("code".to_string()));

    match saved_visual {
        Some(value) => std::env::set_var("VISUAL", value),
        None => std::env::remove_var("VISUAL"),
    }
    match saved_editor {
        Some(value) => std::env::set_var("EDITOR", value),
        None => std::env::remove_var("EDITOR"),
    }
}
