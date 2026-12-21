//! `diff` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{collect, truncate, DiffError, DiffReport, MAX_DIFF_CHARS};
use std::path::Path;
use std::process::Command;

/// 建一个临时 git 仓库（git 不可用时返回 None，跳过依赖 git 的用例）。
fn init_repo(name: &str) -> Option<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("onion_diff_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let ok = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    // 提交身份：CI / 干净环境可能未配置，显式给局部值避免 commit 失败。
    for (key, value) in [("user.email", "t@example.com"), ("user.name", "t")] {
        let _ = Command::new("git")
            .args(["config", key, value])
            .current_dir(&dir)
            .status();
    }
    Some(dir)
}

fn commit_all(dir: &Path, message: &str) {
    let _ = Command::new("git").args(["add", "-A"]).current_dir(dir).status();
    let _ = Command::new("git")
        .args(["commit", "-q", "-m", message])
        .current_dir(dir)
        .status();
}

#[test]
fn empty_report_renders_placeholder() {
    let report = DiffReport::default();
    assert!(report.is_empty());
    assert_eq!(report.render(MAX_DIFF_CHARS), "（工作区无改动）");
}

#[test]
fn render_lists_untracked_after_tracked() {
    let report = DiffReport {
        tracked: "diff --git a/x b/x\n+1\n".to_string(),
        untracked: vec!["new.txt".to_string(), "dir/other.txt".to_string()],
    };
    let text = report.render(MAX_DIFF_CHARS);
    assert!(text.starts_with("diff --git a/x b/x"), "{text}");
    assert!(text.contains("未跟踪文件（2 个）："), "{text}");
    assert!(text.contains("  new.txt"), "{text}");
    assert!(text.contains("  dir/other.txt"), "{text}");
}

#[test]
fn render_untracked_only_has_no_leading_blank() {
    let report = DiffReport {
        tracked: String::new(),
        untracked: vec!["a.txt".to_string()],
    };
    let text = report.render(MAX_DIFF_CHARS);
    assert!(text.starts_with("未跟踪文件（1 个）："), "{text}");
}

#[test]
fn truncate_keeps_head_and_reports_omitted() {
    let text = "abcdefghij";
    assert_eq!(truncate(text, 0), text);
    assert_eq!(truncate(text, 100), text);
    let cut = truncate(text, 4);
    assert!(cut.starts_with("abcd"), "{cut}");
    assert!(cut.contains("省略 6 字符"), "{cut}");
}

#[test]
fn truncate_does_not_split_multibyte_chars() {
    let text = "中文改动内容";
    let cut = truncate(text, 2);
    assert!(cut.starts_with("中文"), "{cut}");
    assert!(cut.contains("省略 4 字符"), "{cut}");
}

#[tokio::test]
async fn non_repository_is_an_error_not_empty_diff() {
    let dir = std::env::temp_dir().join(format!("onion_diff_norepo_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let result = collect(&dir).await;
    let _ = std::fs::remove_dir_all(&dir);
    // 「不在仓库里」必须与「无改动」区分开。
    assert!(matches!(result, Err(DiffError::NotARepository(_))), "{result:?}");
}

#[tokio::test]
async fn collects_tracked_change_and_untracked_file() {
    let Some(dir) = init_repo("collect") else { return };
    std::fs::write(dir.join("tracked.txt"), "v1\n").expect("write");
    commit_all(&dir, "init");
    std::fs::write(dir.join("tracked.txt"), "v2\n").expect("write");
    std::fs::write(dir.join("untracked.txt"), "new\n").expect("write");

    let report = collect(&dir).await.expect("collect");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(report.tracked.contains("+v2"), "{}", report.tracked);
    assert_eq!(report.untracked, vec!["untracked.txt".to_string()]);
    assert!(!report.is_empty());
}

#[tokio::test]
async fn clean_repository_yields_empty_report() {
    let Some(dir) = init_repo("clean") else { return };
    std::fs::write(dir.join("a.txt"), "v1\n").expect("write");
    commit_all(&dir, "init");

    let report = collect(&dir).await.expect("collect");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(report.is_empty(), "{report:?}");
}
