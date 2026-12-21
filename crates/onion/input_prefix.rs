//! 输入前缀：`!` 本地直通命令 与 `@` 文件提及 的单一解析/执行实现。
//!
//! 两个宿主（onion-cli 的 REPL、onion-tui 的输入行）在这里共用一套语义，
//! 避免各写一份解析而漂移（对照 Claude Code 的 `inputModes.ts` /
//! `processAtMentionedFiles`，但只取「本地执行 + 文件内联」两件事）：
//!
//! - [`Bang`]：行首 `!` 视作**用户直通的本地 shell 命令**。执行结果只回显给用户，
//!   **不进入模型上下文、不触发新轮次**——用户只是想跑条命令看输出，不是提问。
//! - [`AtMention`]：行内 `@path` 提及。命中的文件在构造消息时把内容内联进 user
//!   消息（图片走多模态块），让模型不必再调 read 工具。
//!
//! 两者的解析都保持「只认前缀、不猜意图」：`!` 必须紧邻行首（`!ls`，不是 `! ls`
//! 之外的任何变体），`@` 必须落在行首或空白之后（`mail@host` 不算提及）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use crate::sandbox::Sandbox;
use crate::shell_exec::oneshot::OneshotExecutor;
use crate::shell_exec::{ExecOutcome, ShellDialect};
use crate::types::{AgentMessage, ContentBlock};

/// 本地直通命令（行首 `!`）的解析结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bang {
    /// 去掉 `!` 与首尾空白后的命令正文。
    pub command: String,
}

impl Bang {
    /// 解析整行输入：仅当去掉前导空白后以 `!` 开头、且 `!` 之后有非空正文时命中。
    ///
    /// 单独的 `!`（或 `!   `）不视为命令——那是用户想输入感叹号，交给普通消息通路。
    pub fn parse(line: &str) -> Option<Self> {
        let rest = line.trim_start().strip_prefix('!')?;
        let command = rest.trim();
        if command.is_empty() {
            return None;
        }
        Some(Self { command: command.to_string() })
    }
}

/// 本地直通命令的执行结果（宿主据此回显，不进 transcript / 不进模型上下文）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BangOutcome {
    /// 命令正文（回显用，含用户敲的那份）。
    pub command: String,
    /// 结果正文：`[exit code: N]` + stderr + spill 提示（执行器统一产出，
    /// 与 shell 工具看到的一致，便于宿主直接原样回显）。
    pub output: String,
    /// 原始 stderr（宿主若要单独染色用）。
    pub stderr: String,
    /// 退出码（取消 / 启动失败归一为 `-1`）。
    pub exit_code: i32,
    /// 是否超时被 kill。
    pub timed_out: bool,
    /// 是否被 OS 级沙箱拒绝。
    pub sandbox_denied: bool,
}

impl BangOutcome {
    /// 是否成功（退出码 0 且未超时、未被沙箱拒绝）。
    pub fn is_success(&self) -> bool {
        self.exit_code == 0 && !self.timed_out && !self.sandbox_denied
    }

    /// 面向人的单行摘要（宿主的错误提示 / 状态行用）。
    pub fn status_line(&self) -> String {
        if self.sandbox_denied {
            return "（命令被沙箱拒绝，未执行）".to_string();
        }
        if self.timed_out {
            return "（命令超时，已终止）".to_string();
        }
        format!("（退出码 {}）", self.exit_code)
    }
}

/// 执行行首 `!` 的本地命令。
///
/// 复用内核既有的 [`OneshotExecutor`]（超时 kill / 输出截断 / spill 与 shell 工具
/// 同源），但**不经审批门**：`!` 是用户自己敲的命令，等同于在自己的终端里执行，
/// 语义与 Claude Code 的 `dangerouslyDisableSandbox: true` 一致。
///
/// `cwd` 为 `None` 时由执行器继承当前进程目录（宿主通常传会话工作目录）。
pub async fn run_bang(
    executor: &OneshotExecutor,
    dialect: ShellDialect,
    bang: &Bang,
    cwd: Option<&Path>,
    timeout: Option<std::time::Duration>,
    cancel: CancellationToken,
) -> Result<BangOutcome, String> {
    let timeout = timeout.or(Some(dialect.default_timeout()));
    let outcome: ExecOutcome =
        executor.exec(dialect, &bang.command, cwd, timeout, cancel).await?;
    Ok(BangOutcome {
        command: bang.command.clone(),
        output: outcome.stdout,
        stderr: outcome.stderr,
        exit_code: outcome.exit_code,
        timed_out: outcome.timed_out,
        sandbox_denied: outcome.sandbox_denied,
    })
}

/// 一处 `@` 文件提及（已归一为绝对路径 + 可选行区间）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtMention {
    /// 输入里原本写的路径（展示与 debug 用）。
    pub raw: String,
    /// 解析后的绝对路径。
    pub path: PathBuf,
    /// 行区间（`@file#L10-20`，1 基、闭区间）。
    pub lines: Option<(usize, usize)>,
}

/// 从一行输入里提取全部 `@` 提及的**语法片段**（不做文件系统校验）。
///
/// 语法对齐 Claude Code 的 `extractAtMentionedFiles`：
/// - 必须位于行首或空白之后（`a@b.com` 不算）；
/// - 支持 `@"带 空格 的路径"`；
/// - 支持行区间后缀 `#L10-20` / `#L10`。
///
/// 返回顺序即出现顺序，已去重（同一路径 + 同一区间只留一次）。
pub fn scan_mentions(line: &str) -> Vec<RawMention> {
    let mut found: Vec<RawMention> = Vec::new();
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let at_boundary = index == 0 || bytes[index - 1].is_ascii_whitespace();
        if bytes[index] != b'@' || !at_boundary {
            index += 1;
            continue;
        }
        let start = index + 1;
        // 引号形态：`@"..."`，路径允许含空格。
        let (raw_path, consumed) = if line[start..].starts_with('"') {
            match line[start + 1..].find('"') {
                Some(offset) => {
                    let inner = &line[start + 1..start + 1 + offset];
                    (inner.to_string(), start + 1 + offset + 1)
                }
                // 引号未闭合：不视为提及，跳过这个 `@`。
                None => {
                    index += 1;
                    continue;
                }
            }
        } else {
            let end = line[start..]
                .find(char::is_whitespace)
                .map(|offset| start + offset)
                .unwrap_or(line.len());
            (line[start..end].to_string(), end)
        };
        if raw_path.is_empty() {
            index += 1;
            continue;
        }
        let (path_text, lines) = split_line_range(&raw_path);
        if path_text.is_empty() {
            index = consumed;
            continue;
        }
        let mention = RawMention { raw: path_text, lines };
        if !found.contains(&mention) {
            found.push(mention);
        }
        index = consumed;
    }
    found
}

/// 语法层面的提及（尚未解析为绝对路径）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawMention {
    /// 输入里写的路径正文（已剥掉行区间后缀与引号）。
    pub raw: String,
    /// 行区间（1 基闭区间）。
    pub lines: Option<(usize, usize)>,
}

/// 拆分 `path#L10-20` / `path#L10` 后缀。非行区间形态原样返回。
fn split_line_range(text: &str) -> (String, Option<(usize, usize)>) {
    let Some((path, suffix)) = text.rsplit_once("#L") else {
        return (text.to_string(), None);
    };
    let parse = |value: &str| value.parse::<usize>().ok().filter(|n| *n > 0);
    match suffix.split_once('-') {
        Some((start, end)) => match (parse(start), parse(end)) {
            (Some(start), Some(end)) if start <= end => (path.to_string(), Some((start, end))),
            _ => (text.to_string(), None),
        },
        None => match parse(suffix) {
            Some(line) => (path.to_string(), Some((line, line))),
            None => (text.to_string(), None),
        },
    }
}

/// 把语法提及解析为「沙箱内真实存在、可读」的 [`AtMention`]。
///
/// 解析失败的条目**静默丢弃**（对齐 Claude Code 的容错语义）：打错的 `@foo`
/// 不应该让整条消息发不出去。调用方可用返回的空列表判定「这条消息没有有效提及」。
pub fn resolve_mentions(
    sandbox: &Sandbox,
    raws: &[RawMention],
) -> Vec<AtMention> {
    raws.iter()
        .filter_map(|raw| {
            let path = sandbox.resolve_read(&raw.raw).ok()?;
            if !path.is_file() {
                return None;
            }
            Some(AtMention { raw: raw.raw.clone(), path, lines: raw.lines })
        })
        .collect()
}

/// 内联一个文本提及：按行区间切片，包一层来源标注（`<file path="...">…</file>`）。
///
/// 用轻量标签而非纯文本拼接，是为了让模型能分辨「用户说的话」与「文件内容」，
/// 降低把文件内容当指令执行的风险。
pub fn inline_text(text: &str, mention: &AtMention, max_bytes: usize) -> String {
    let body = match mention.lines {
        Some((start, end)) => slice_lines(text, start, end),
        None => text.to_string(),
    };
    let truncated_note = if body.len() > max_bytes {
        format!("\n[... 文件内容超长，已截断到 {max_bytes} 字节]")
    } else {
        String::new()
    };
    let shown = if body.len() > max_bytes {
        // 按字符边界安全截断，避免把多字节字符切碎。
        let mut cut = max_bytes;
        while cut > 0 && !body.is_char_boundary(cut) {
            cut -= 1;
        }
        &body[..cut]
    } else {
        body.as_str()
    };
    let label = match mention.lines {
        Some((start, end)) => format!("{}#L{start}-{end}", mention.path.display()),
        None => mention.path.display().to_string(),
    };
    format!("<file path=\"{label}\">\n{shown}{truncated_note}\n</file>")
}

/// 取 1 基闭区间的行（越界自动收敛到实际行数）。
fn slice_lines(text: &str, start: usize, end: usize) -> String {
    text.lines()
        .skip(start.saturating_sub(1))
        .take(end.saturating_sub(start).saturating_add(1))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `@` 提及内联的默认单文件字节上限（与工具层 read 的截断量级一致）。
pub const DEFAULT_INLINE_MAX_BYTES: usize = 64 * 1024;

/// 把一行输入里的 `@` 提及内联，产出可投递的 [`AgentMessage`]。
///
/// 行为：
/// - 文本提及：内容以 `<file path="…">` 块拼在用户正文之后（正文在前，保留原话）；
/// - 图片提及：转成多模态图片块（模型直接看图，无需再调工具）；
/// - 无有效提及：退化为原样的纯文本消息。
///
/// 返回的消息正文里**保留原始 `@path` 字样**——用户和模型都能看到「这里引用了什么」，
/// 内联内容只是补充，不替换原文。
pub async fn inline_mentions(
    sandbox: &Sandbox,
    line: &str,
    mentions: &[AtMention],
) -> AgentMessage {
    if mentions.is_empty() {
        return AgentMessage::user(line);
    }
    let mut body = String::from(line);
    let mut images: Vec<ContentBlock> = Vec::new();
    for mention in mentions {
        let path = mention.path.clone();
        if crate::sandbox::is_image(&path) {
            match sandbox.read_images(&[path.to_string_lossy().to_string()]).await {
                Ok(blocks) => images.extend(blocks),
                Err(_) => continue,
            }
            continue;
        }
        match sandbox.read_text(&path.to_string_lossy()).await {
            Ok(text) => {
                body.push_str("\n\n");
                body.push_str(&inline_text(&text, mention, DEFAULT_INLINE_MAX_BYTES));
            }
            // 读失败（二进制 / 权限 / 编码）静默跳过：不让提及拖垮整条消息。
            Err(_) => continue,
        }
    }
    AgentMessage::user_with_images(body, images)
}

#[cfg(test)]
#[path = "input_prefix_tests.rs"]
mod tests;
