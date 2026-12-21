//! 仓库指令文件初始化（`/init` 的单一实现）。
//!
//! 对齐主流 CLI 的做法：`/init` **不是模板生成器**，而是把一段 prompt 交给
//! 模型，由模型读仓库后写出指令文件。
//! - Codex：`submit_user_message(INIT_PROMPT)`，prompt 里要求「已存在则不改」；
//! - Claude Code：同样提交 prompt，要求「已存在则提改进建议」。
//!
//! onion 的指令文件是 `AGENTS.md`（与 [`crate::workspace::Workspace::discover`]
//! 的发现面一致），落在项目根（有 `.git` 的目录），没有 git 时落 cwd。
//!
//! 本地只做一件事：**判定目标文件是否已存在**，据此选择 prompt 变体。
//! 这样「已存在」的分支是确定性的，不依赖模型是否老实遵守指令。

use std::path::{Path, PathBuf};

/// 指令文件名（与 workspace 发现面同源）。
pub const INSTRUCTION_FILE: &str = "AGENTS.md";

/// 目标文件状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitTarget {
    /// 文件不存在：生成新文件。
    Missing,
    /// 文件已存在：只提改进建议，不覆盖。
    Exists,
}

/// 解析 `/init` 的目标路径与状态。
///
/// 项目根 = 最近的含 `.git` 的祖先目录；没有 git 时用 `cwd` 本身
/// （与 [`crate::workspace`] 的 `find_project_root` 同口径）。
pub fn resolve(cwd: &Path) -> (PathBuf, InitTarget) {
    let root = find_project_root(cwd).unwrap_or_else(|| cwd.to_path_buf());
    let path = root.join(INSTRUCTION_FILE);
    let target = if path.exists() {
        InitTarget::Exists
    } else {
        InitTarget::Missing
    };
    (path, target)
}

/// 生成交给模型的 prompt。
///
/// 两个变体共用同一份结构要求，只在「已存在」时追加「不要覆盖」的硬约束。
pub fn prompt(target: InitTarget) -> String {
    let head = match target {
        InitTarget::Missing => format!(
            "请分析本仓库并创建 {INSTRUCTION_FILE}，作为后续 agent 在本仓库工作的指南。\n\
             写入前先确认当前工作目录下是否已有 {INSTRUCTION_FILE}；若已存在，不要覆盖或修改它。\n"
        ),
        InitTarget::Exists => format!(
            "{INSTRUCTION_FILE} 已存在。请先完整阅读它，然后**只提出改进建议**，\
             不要覆盖、不要重写、不要删除既有内容。\n\
             建议以「建议补充 / 建议修正」两节列出，每条给出理由与具体位置。\n"
        ),
    };
    format!(
        "{head}\n\
         文档要求：\n\
         - 标题用「Repository Guidelines」，Markdown 标题分层；\n\
         - 篇幅控制在 200-400 字，只写「不写就会让 agent 做错」的内容；\n\
         - 每条说明简短、具体到本仓库，必要时给命令或路径示例；\n\
         - 语气专业、指导性，不写泛泛而谈的通用建议。\n\
         \n\
         建议覆盖的小节（按仓库实际情况增删）：\n\
         - 项目结构与模块划分（源码 / 测试 / 资源各在哪）；\n\
         - 构建、测试、本地运行命令（含如何只跑单个测试）；\n\
         - 代码风格与命名约定（缩进、格式化与 lint 工具）；\n\
         - 测试约定（框架、命名、如何运行）；\n\
         - 提交与 PR 约定（从 git 历史归纳）。\n\
         \n\
         不要编造仓库里没有的信息；读不到的内容直接省略该小节。\n"
    )
}

/// 最近的含 `.git` 的祖先目录（无 git 返回 None）。
fn find_project_root(cwd: &Path) -> Option<PathBuf> {
    let mut current = Some(cwd);
    while let Some(dir) = current {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

#[cfg(test)]
#[path = "init_tests.rs"]
mod tests;
