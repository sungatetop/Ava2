//! 会话导出（`/export` 的单一实现）。
//!
//! 对齐主流 CLI 的做法：
//! - Claude Code：写纯文本到 cwd，默认名 `<时间戳>-<首条提问 slug>.txt`，
//!   带参直接落盘、无参弹对话框；
//! - Codex：写 markdown，`~` 展开，`persist_noclobber` **拒绝覆盖**。
//!
//! onion 取两者交集：**markdown 格式**（信息比纯文本全）+ **默认名派生**
//! + **不覆盖既有文件**（导出是旁路动作，静默覆盖用户文件不可接受）。
//!
//! 数据源是 durable 日志（`SessionEvent`），不是宿主内存里的渲染缓存——
//! 这样 CLI / TUI / 边车导出同一会话得到同一份内容。

use std::path::{Path, PathBuf};

use crate::session::SessionEvent;
use crate::types::{AgentMessage, ContentBlock, Role};

/// 导出失败原因。
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("目标文件已存在：{0}（不覆盖，请换一个文件名）")]
    AlreadyExists(String),
    #[error("写入失败：{0}")]
    Io(#[from] std::io::Error),
}

/// 把 durable 事件渲染为 markdown。
///
/// 只导出**对话内容**：user / assistant 文本、工具调用与结果摘要。
/// 系统消息、状态迁移、压缩事务等运维事件不进导出——它们是运行时账目，
/// 不是对话记录（与 Codex 的 `visible_export_items` 过滤同思路）。
///
/// 带 [`MessageSource`] 的消息同样跳过：运行时上下文快照、工作空间指令基线、
/// 钩子注入、subagent 中继都是**运行时注入**，不是用户敲的字。把它们当
/// User 段落导出会让导出文件充满 `<environment/>` / 技能清单之类的噪声。
pub fn render_markdown(events: &[SessionEvent], session_id: &str) -> String {
    let mut out = format!("# onion 会话 {session_id}\n");
    for event in events {
        match event {
            SessionEvent::UserMessage { message, .. } => {
                push_message(&mut out, "User", message);
            }
            SessionEvent::AssistantMessage { message, .. } => {
                push_message(&mut out, "Assistant", message);
            }
            SessionEvent::ToolCall { call, .. } => {
                out.push_str(&format!("\n### Tool call · {}\n\n", call.name));
                out.push_str("```json\n");
                out.push_str(&serde_json::to_string_pretty(&call.input).unwrap_or_default());
                out.push_str("\n```\n");
            }
            SessionEvent::ToolResult { result, .. } => {
                let status = if result.is_error { "error" } else { "ok" };
                out.push_str(&format!("\n### Tool result · {status}\n\n"));
                let text = blocks_text(&result.content);
                if !text.trim().is_empty() {
                    out.push_str("```\n");
                    out.push_str(text.trim_end());
                    out.push_str("\n```\n");
                }
            }
            _ => {}
        }
    }
    out
}

/// 追加一条角色消息（只取文本块；图片与思考块不进导出）。
///
/// 带 `source` 的消息是运行时注入，跳过（见 [`render_markdown`] 文档）。
fn push_message(out: &mut String, heading: &str, message: &AgentMessage) {
    if message.source.is_some() {
        return;
    }
    let text = blocks_text(&message.blocks);
    if text.trim().is_empty() {
        return;
    }
    out.push_str(&format!("\n## {heading}\n\n"));
    out.push_str(text.trim_end());
    out.push('\n');
}

/// 拼接消息里的文本块（图片以占位符标注，避免导出后丢失「这里有图」的事实）。
fn blocks_text(blocks: &[ContentBlock]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in blocks {
        match block {
            ContentBlock::Text { text } => parts.push(text.clone()),
            ContentBlock::Image { .. } => parts.push("[图片]".to_string()),
            ContentBlock::ToolResult { content, .. } => parts.push(blocks_text(content)),
            // 思考块与工具调用块不重复导出（工具调用已有独立小节）。
            ContentBlock::Thinking { .. } | ContentBlock::ToolUse { .. } => {}
        }
    }
    parts.join("\n")
}

/// 默认导出文件名：`<时间戳>-<首条提问 slug>.md`。
///
/// 时间戳取 `YYYYMMDD-HHMMSS`（本地时区由调用方传入的毫秒时间戳决定，
/// 这里只做格式化，不引入时区依赖）。首条提问取不到时退化为 `conversation`。
pub fn default_filename(events: &[SessionEvent], epoch_millis: u64) -> String {
    let stamp = format_stamp(epoch_millis);
    match first_user_text(events) {
        Some(text) => {
            let slug = slugify(&text);
            if slug.is_empty() {
                format!("conversation-{stamp}.md")
            } else {
                format!("{stamp}-{slug}.md")
            }
        }
        None => format!("conversation-{stamp}.md"),
    }
}

/// 首条 user 消息的首行文本（截断到 50 字符，与 Claude Code 同口径）。
///
/// 跳过带 `source` 的运行时注入消息——否则默认文件名会变成
/// `runtime-context` 之类的噪声。
fn first_user_text(events: &[SessionEvent]) -> Option<String> {
    for event in events {
        if let SessionEvent::UserMessage { message, .. } = event {
            if message.role != Role::User || message.source.is_some() {
                continue;
            }
            let text = blocks_text(&message.blocks);
            let line = text.lines().next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            return Some(line.chars().take(50).collect());
        }
    }
    None
}

/// 文件名 slug 化：保留 ASCII 字母数字，其余转连字符。
///
/// 中文等非 ASCII 字符会被剔除——与 Claude Code 的 `sanitizeFilename` 同口径
/// （文件名跨平台安全优先于可读性，中文标题在文件内容里仍完整保留）。
pub fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '-' || ch == '_' {
            out.push('-');
        }
    }
    // 折叠连续连字符并去首尾。
    let collapsed: String = out
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    collapsed
}

/// 毫秒时间戳 → `YYYYMMDD-HHMMSS`（UTC，避免引入时区依赖）。
fn format_stamp(epoch_millis: u64) -> String {
    let secs = epoch_millis / 1000;
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// 天数（1970-01-01 起）→ 公历年月日（Howard Hinnant 的 civil_from_days）。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 解析导出目标路径：`~` 展开、相对路径基于 `cwd`。
pub fn resolve_target(cwd: &Path, requested: &str) -> PathBuf {
    let requested = requested.trim();
    if let Some(rest) = requested.strip_prefix('~') {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']));
        }
    }
    let path = Path::new(requested);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

/// 写文件（**不覆盖**既有文件）。
///
/// 用 `create_new` 而非「先 exists 再 write」：后者在并发下存在 TOCTOU 窗口，
/// 且 `create_new` 是原子语义（与 Codex 的 `persist_noclobber` 同目的）。
pub fn write_new(path: &Path, content: &str) -> Result<(), ExportError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => {
            use std::io::Write;
            file.write_all(content.as_bytes())?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(ExportError::AlreadyExists(path.display().to_string()))
        }
        Err(error) => Err(ExportError::Io(error)),
    }
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;
