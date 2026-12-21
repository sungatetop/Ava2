//! 代码审查（`onion-cli review`）。
//!
//! 与主流 CLI 的 `review` 对齐：**只采集差异 + 拼装审查提示词**，实际审查由
//! 模型在正常会话里完成（复用 `--print` 通路），本模块不实现任何审查逻辑。
//!
//! 差异三级回退（任一层可用即返回）：
//! 1. `--uncommitted`：`git diff HEAD`（含已暂存与未暂存）；
//! 2. `--base <branch>`：`git diff <branch>...HEAD`（三点，只比基线）；
//! 3. `--commit <sha>`：`git show --patch <sha>`。
//!
//! 差异为空 → 直接 `BAD_ARGS` 退出（没有可审查的内容，不浪费一次模型请求）。

use std::path::Path;
use std::process::Command;

use crate::cli::{exit_code, ReviewArgs, ReviewScope};

/// 差异体量上限（字符数）：超限截断并显式提示，避免把巨型 diff 塞爆上下文。
pub const MAX_DIFF_CHARS: usize = 60_000;

/// 采集结果：提示词与统计信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewRequest {
    /// 可直接作为首条 user 消息投递的审查提示词。
    pub prompt: String,
    /// 已采集的差异字符数（截断前）。
    pub diff_chars: usize,
    /// 是否因超限被截断。
    pub truncated: bool,
}

/// `review` 入口：采集差异 → 生成提示词 → 走无头通路跑一轮。
///
/// `root` 与运维子命令共用同一套解析（`--cwd` / 当前目录），保证「审查哪个仓库」
/// 与「CLI 认为的工作目录」一致。
pub async fn run(args: &ReviewArgs, root: &Path) -> i32 {
    let request = match collect(args, root) {
        Ok(request) => request,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    eprintln!(
        "review: 采集差异 {} 字符{}",
        request.diff_chars,
        if request.truncated { "（已截断）" } else { "" }
    );
    // 复用无头通路：把拼装好的提示词作为 PROMPT 投递（单轮 `--print`）。
    let run = crate::cli::RunArgs {
        prompt: Some(request.prompt),
        print: true,
        cwd: Some(root.display().to_string()),
        ..crate::cli::RunArgs::default()
    };
    crate::headless::run(&run).await
}

/// 采集差异并生成审查提示词（纯采集，不发请求）。
pub fn collect(args: &ReviewArgs, root: &Path) -> Result<ReviewRequest, String> {
    let scope = args.scope();
    let diff = git_diff(&scope, root)?;
    let trimmed = diff.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "差异为空（{}），没有可审查的内容",
            describe_scope(&scope)
        ));
    }
    let diff_chars = trimmed.chars().count();
    let (body, truncated) = truncate(trimmed, MAX_DIFF_CHARS);
    Ok(ReviewRequest {
        prompt: build_prompt(&scope, &body, truncated, args.focus.as_deref()),
        diff_chars,
        truncated,
    })
}

/// 差异来源的人类可读描述（错误信息与提示词共用）。
pub fn describe_scope(scope: &ReviewScope) -> String {
    match scope {
        ReviewScope::Uncommitted => "工作区未提交改动".to_string(),
        ReviewScope::Base(base) => format!("相对 {base} 的差异"),
        ReviewScope::Commit(commit) => format!("提交 {commit}"),
    }
}

/// 调 git 采集差异。命令失败时把 stderr 原样带出（便于定位「不是 git 仓库」等）。
fn git_diff(scope: &ReviewScope, root: &Path) -> Result<String, String> {
    let mut command = Command::new("git");
    command.current_dir(root);
    match scope {
        ReviewScope::Uncommitted => {
            command.args(["diff", "HEAD"]);
        }
        ReviewScope::Base(base) => {
            command.args(["diff", &format!("{base}...HEAD")]);
        }
        ReviewScope::Commit(commit) => {
            command.args(["show", "--patch", "--format=medium", commit]);
        }
    }
    let output = command
        .output()
        .map_err(|error| format!("执行 git 失败（是否已安装 git？）: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "git {} 失败: {}",
            describe_scope(scope),
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// 按字符边界截断（不切开多字节字符）。
fn truncate(text: &str, limit: usize) -> (String, bool) {
    if text.chars().count() <= limit {
        return (text.to_string(), false);
    }
    let head: String = text.chars().take(limit).collect();
    (head, true)
}

/// 拼装审查提示词：明确的审查维度 + 差异正文 + 可选聚焦说明。
///
/// 约束：
/// - 只报告**本次差异引入**的问题（不评论既有代码）；
/// - 每条问题必须给出文件路径与行号依据；
/// - 无法从差异证实的问题不报（避免凭空猜测）。
pub fn build_prompt(
    scope: &ReviewScope,
    diff: &str,
    truncated: bool,
    focus: Option<&str>,
) -> String {
    let mut prompt = String::new();
    prompt.push_str("你是代码审查者。请审查下面这次变更（");
    prompt.push_str(&describe_scope(scope));
    prompt.push_str("），只报告本次差异引入的问题。\n\n");
    prompt.push_str("审查维度：正确性（逻辑/边界/错误处理）、安全性（注入/越权/密钥泄露）、");
    prompt.push_str("并发与资源（锁/生命周期/泄漏）、性能（明显的复杂度或重复 IO）、可维护性。\n\n");
    prompt.push_str("输出要求：\n");
    prompt.push_str("1. 每条问题给出：严重级别（阻塞/重要/建议）、文件路径与行号、问题描述、修复建议；\n");
    prompt.push_str("2. 只报能从差异中证实的问题，不要猜测未展示的代码；\n");
    prompt.push_str("3. 没有问题时明确回复「未发现阻塞或重要问题」并简述已检查的维度。\n");
    if let Some(focus) = focus.filter(|text| !text.trim().is_empty()) {
        prompt.push_str("\n额外聚焦：");
        prompt.push_str(focus.trim());
        prompt.push('\n');
    }
    prompt.push_str("\n```diff\n");
    prompt.push_str(diff);
    prompt.push_str("\n```\n");
    if truncated {
        prompt.push_str("\n注意：差异过长已截断，仅审查以上部分；请在结论中说明覆盖范围有限。\n");
    }
    prompt
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;
