//! `review` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::*;
use crate::cli::ReviewArgs;

/// 构造 `ReviewArgs`（缺省三个范围都不指定）。
fn args(uncommitted: bool, base: Option<&str>, commit: Option<&str>) -> ReviewArgs {
    ReviewArgs {
        uncommitted,
        base: base.map(str::to_string),
        commit: commit.map(str::to_string),
        focus: None,
    }
}

#[test]
fn scope_defaults_to_uncommitted() {
    assert_eq!(args(false, None, None).scope(), ReviewScope::Uncommitted);
}

#[test]
fn scope_honors_base_and_commit() {
    assert_eq!(
        args(false, Some("main"), None).scope(),
        ReviewScope::Base("main".to_string())
    );
    assert_eq!(
        args(false, None, Some("abc123")).scope(),
        ReviewScope::Commit("abc123".to_string())
    );
}

#[test]
fn describe_scope_is_human_readable() {
    assert_eq!(describe_scope(&ReviewScope::Uncommitted), "工作区未提交改动");
    assert_eq!(
        describe_scope(&ReviewScope::Base("main".to_string())),
        "相对 main 的差异"
    );
    assert_eq!(
        describe_scope(&ReviewScope::Commit("abc123".to_string())),
        "提交 abc123"
    );
}

#[test]
fn truncate_keeps_short_text_intact() {
    let (text, truncated) = truncate("diff --git a b", MAX_DIFF_CHARS);
    assert_eq!(text, "diff --git a b");
    assert!(!truncated);
}

#[test]
fn truncate_cuts_on_char_boundary() {
    let source = "中文差异内容";
    let (text, truncated) = truncate(source, 3);
    assert_eq!(text, "中文差");
    assert!(truncated);
}

#[test]
fn build_prompt_embeds_diff_and_scope() {
    let prompt = build_prompt(&ReviewScope::Uncommitted, "+let a = 1;", false, None);
    assert!(prompt.contains("工作区未提交改动"));
    assert!(prompt.contains("+let a = 1;"));
    assert!(prompt.contains("```diff"));
    assert!(!prompt.contains("额外聚焦"));
    assert!(!prompt.contains("差异过长已截断"));
}

#[test]
fn build_prompt_includes_focus_and_truncation_notice() {
    let prompt = build_prompt(&ReviewScope::Base("main".to_string()), "-x", true, Some(" 看并发 "));
    assert!(prompt.contains("相对 main 的差异"));
    assert!(prompt.contains("额外聚焦：看并发"));
    assert!(prompt.contains("差异过长已截断"));
}

#[test]
fn collect_rejects_missing_branch() {
    // 不依赖真实仓库：基线分支不存在时 git 必然失败（非 git 仓库同理失败），
    // 两种情况下都应以 Err 返回而不是静默产出空提示词。
    let root = std::env::temp_dir().join(format!("onion_review_collect_{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let request = collect(&args(false, Some("onion-no-such-branch"), None), &root);
    assert!(request.is_err());
    std::fs::remove_dir_all(&root).ok();
}
