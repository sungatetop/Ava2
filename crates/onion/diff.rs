//! 工作区改动视图（`/diff` 的单一数据源）。
//!
//! 对齐主流 CLI 的做法：`/diff` 是**展示层**，diff 本身由 `git` 计算，
//! 不自己实现行级比对。Claude Code 的 `DiffDialog` 与 Codex 的
//! `AppEvent::OpenDiff` 都是同一思路——调 `git diff`，宿主只负责渲染。
//!
//! 覆盖范围与 Codex 一致：**已跟踪文件的改动 + 未跟踪文件清单**。
//! 未跟踪文件不展开内容（`git diff --no-index` 对每个文件起一次子进程，
//! 大仓库下代价不可控），只列路径，由用户自行查看。
//!
//! 子进程约定复用 [`crate::worktree::git`]：`-C` 不依赖进程 cwd、
//! 禁凭据弹窗、stdin null。

use std::path::Path;

use crate::worktree::git::git;
use crate::worktree::WorktreeError;

/// 输出上限（字符数）：超出截断并标注，避免把整仓 diff 灌进终端。
pub const MAX_DIFF_CHARS: usize = 60_000;

/// 工作区改动快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffReport {
    /// 已跟踪文件的改动（`git diff HEAD` 原文）。
    pub tracked: String,
    /// 未跟踪文件路径（`git ls-files --others --exclude-standard`）。
    pub untracked: Vec<String>,
}

impl DiffReport {
    /// 是否没有任何改动（已跟踪与未跟踪都为空）。
    pub fn is_empty(&self) -> bool {
        self.tracked.trim().is_empty() && self.untracked.is_empty()
    }

    /// 渲染为可读文本（各宿主共用同一份措辞）。
    ///
    /// `max_chars` 为 0 表示不截断；截断时保留头部并标注省略量。
    pub fn render(&self, max_chars: usize) -> String {
        if self.is_empty() {
            return "（工作区无改动）".to_string();
        }
        let mut out = String::new();
        if !self.tracked.trim().is_empty() {
            out.push_str(&truncate(self.tracked.trim_end(), max_chars));
        }
        if !self.untracked.is_empty() {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&format!("未跟踪文件（{} 个）：", self.untracked.len()));
            for path in &self.untracked {
                out.push_str(&format!("\n  {path}"));
            }
        }
        out
    }
}

/// 按字符数截断（不切坏 UTF-8），并标注省略量。
fn truncate(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return text.to_string();
    }
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars).collect();
    format!("{head}\n…（已截断，省略 {} 字符）", total - max_chars)
}

/// `/diff` 失败原因。
#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    #[error("当前目录不是 git 仓库：{0}")]
    NotARepository(String),
    #[error("git 调用失败：{0}")]
    Git(#[from] WorktreeError),
}

/// 采集工作区改动。
///
/// 先 `rev-parse --show-toplevel` 判定仓库（非仓库直接报错，不静默返回空——
/// 「无改动」与「不在仓库里」是两件事，混为一谈会误导用户）。
pub async fn collect(cwd: &Path) -> Result<DiffReport, DiffError> {
    let (code, _) = git(&["rev-parse", "--show-toplevel"], cwd).await?;
    if code != 0 {
        return Err(DiffError::NotARepository(cwd.display().to_string()));
    }
    // `git diff HEAD` 覆盖暂存区与工作区（相对最近提交），
    // 比 `git diff`（仅工作区 vs 暂存区）更贴近「我改了什么」。
    let (_, tracked) = git(&["diff", "HEAD"], cwd).await?;
    let (_, untracked_raw) = git(
        &["ls-files", "--others", "--exclude-standard"],
        cwd,
    )
    .await?;
    let untracked = untracked_raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    Ok(DiffReport { tracked, untracked })
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;
