//! 记忆查看与打开（`/memory` 的单一实现）。
//!
//! 对齐主流 CLI 的做法：`/memory` 是**既有记忆文件的查看 / 打开入口**，
//! 不新建记忆体系。
//! - Claude Code：文件选择器 + `$EDITOR` 打开；
//! - Codex：`/memories` 弹窗配置。
//!
//! onion 的记忆子系统（[`crate::memory`]）已定义完整规范：`MEMORY.md` 索引
//! + 主题文件 + 四型分类。本模块只做两件事：
//! 1. **列出**：索引内容 + 主题文件清单（供宿主渲染）；
//! 2. **打开**：用 `$VISUAL` / `$EDITOR` 打开指定文件（无编辑器时回执路径）。
//!
//! 不在这里写记忆——写入是模型经 `memory` 工具完成的（规范层职责分离）。

use std::path::{Path, PathBuf};

use crate::memory::{self, MemoryPaths};

/// 记忆概览（宿主渲染用）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryOverview {
    /// 记忆根目录。
    pub root: PathBuf,
    /// 索引文件路径（`root/MEMORY.md`）。
    pub entrypoint: PathBuf,
    /// 索引内容（已按上限截断；空串 = 尚无索引）。
    pub index: String,
    /// 主题文件清单（按修改时间倒序）。
    pub files: Vec<MemoryFileEntry>,
}

/// 一条主题文件条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryFileEntry {
    /// 文件名（如 `user_role.md`）。
    pub filename: String,
    /// 绝对路径。
    pub path: PathBuf,
    /// 记忆类型标签（`user` / `feedback` / `project` / `reference` / `unknown`）。
    pub kind: String,
    /// 单行描述。
    pub description: String,
}

impl MemoryOverview {
    /// 是否尚无任何记忆（索引与主题文件都为空）。
    pub fn is_empty(&self) -> bool {
        self.index.trim().is_empty() && self.files.is_empty()
    }

    /// 渲染为可读文本（各宿主共用同一份措辞）。
    pub fn render(&self) -> String {
        let mut lines = vec![format!("记忆目录：{}", self.root.display())];
        if self.is_empty() {
            lines.push("（暂无记忆；模型可经 memory 工具写入）".to_string());
            return lines.join("\n");
        }
        if self.index.trim().is_empty() {
            lines.push("索引：MEMORY.md 尚未创建".to_string());
        } else {
            lines.push(format!("索引：{}", self.entrypoint.display()));
            for line in self.index.lines() {
                lines.push(format!("  {line}"));
            }
        }
        if !self.files.is_empty() {
            lines.push(format!("主题文件（{} 个）：", self.files.len()));
            for file in &self.files {
                let hook = if file.description.trim().is_empty() {
                    String::new()
                } else {
                    format!(" — {}", file.description.trim())
                };
                lines.push(format!("  [{}] {}{hook}", file.kind, file.filename));
            }
        }
        lines.join("\n")
    }
}

/// 采集记忆概览。
///
/// 记忆根经 [`MemoryPaths::resolve`] 解析（`ONION_MEMORY_PATH_OVERRIDE` 优先，
/// 否则 `<data_home>/projects/<normalized-cwd>/memory/`），与模型侧工具同源。
pub fn overview(cwd: &Path) -> Result<MemoryOverview, memory::MemoryError> {
    let paths = MemoryPaths::resolve(cwd);
    let index = memory::read_entrypoint(&paths.root)?;
    let files = memory::scan_memory_files(&paths.root)?
        .into_iter()
        .map(|header| MemoryFileEntry {
            filename: header.filename,
            path: header.file_path,
            kind: header
                .memory_type
                .map(|ty| ty.as_str().to_string())
                .unwrap_or_else(|| "unknown".to_string()),
            description: header.description,
        })
        .collect();
    Ok(MemoryOverview {
        entrypoint: paths.entrypoint(),
        root: paths.root,
        index,
        files,
    })
}

/// 解析 `/memory` 的参数为要打开的目标文件。
///
/// - 无参：打开索引 `MEMORY.md`（不存在时返回 `None`，由宿主提示先创建）；
/// - 带参：按文件名匹配主题文件（也接受 `MEMORY.md`）。
pub fn resolve_target<'a>(
    overview: &'a MemoryOverview,
    arg: &str,
) -> Option<&'a Path> {
    let arg = arg.trim();
    if arg.is_empty() {
        return overview.entrypoint.exists().then_some(overview.entrypoint.as_path());
    }
    if arg == memory::ENTRYPOINT_NAME {
        return overview.entrypoint.exists().then_some(overview.entrypoint.as_path());
    }
    overview
        .files
        .iter()
        .find(|file| file.filename == arg)
        .map(|file| file.path.as_path())
}

/// 打开文件用的编辑器命令（`$VISUAL` 优先，其次 `$EDITOR`）。
///
/// 返回 `None` 表示未配置编辑器——宿主应回执路径而非静默失败。
pub fn editor_command() -> Option<String> {
    for key in ["VISUAL", "EDITOR"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "memory_cmd_tests.rs"]
mod tests;
