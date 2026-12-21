//! 会话恢复解析：`--continue` / `--resume[=ID]` / `--fork-session` 三种入口归一。
//!
//! **只做目标解析，不装配会话**：各前门先经 [`resolve`] 得到「要恢复的会话 id」，
//! 再交给 `onion-runtime` 的 `AssemblyOptions::with_resume`，恢复语义（重放日志、
//! 上下文投影）零重复。
//!
//! 三种入口的语义边界：
//! - `--continue`：取会话容器下最近活跃（日志 mtime 倒序）的会话；
//! - `--resume` 无值：交互式选择器；非交互前端不给选择器，直接报错并列出候选，
//!   避免流水线里静默恢复错会话；
//! - `--fork-session`：把源会话前缀复制为**新会话**（`session_fork`），恢复目标
//!   改为子会话 id，源日志零改写。
//!
//! 会话发现与 fork 一律复用内核（`session::list_sessions` /
//! `session_fork::build_fork_seed` + `write_forked_log`），CLI 不自建扫描器。

use std::path::{Path, PathBuf};

use onion::paths::{session_log_file, sessions_dir};

use crate::cli::RunArgs;

/// 解析恢复目标（会话 id；`None` = 新会话）。
///
/// `root` 仅用于定位会话容器（`sessions_dir` 按工作区隔离）；
/// `interactive` 标注该前门能否提供交互式选择器（REPL 为 `true`，
/// `--print` / `--stdio` 为 `false`）。
pub(crate) fn resolve(
    args: &RunArgs,
    root: &Path,
    interactive: bool,
) -> Result<Option<String>, String> {
    let log_dir = sessions_dir(&onion::paths::data_home(), root);
    resolve_in(args, &log_dir, interactive)
}

/// [`resolve`] 的目录形态（调用方/测试直接给容器目录，不经 `ONION_HOME`）。
pub(crate) fn resolve_in(
    args: &RunArgs,
    log_dir: &Path,
    interactive: bool,
) -> Result<Option<String>, String> {
    // fork 必须有源可 fork：单独给 `--fork-session` 属用法错误。
    if args.fork_session && args.resume.is_none() && !args.continue_session {
        return Err("--fork-session 需要配合 --resume / --continue".to_string());
    }
    let target = if args.continue_session {
        let summaries = onion::session::list_sessions(log_dir);
        let Some(latest) = summaries.first() else {
            return Err(format!("没有可继续的历史会话（{}）", log_dir.display()));
        };
        // 摘要 id 即会话目录名（已编码）；再经 `encode_session_id` 幂等，命中同一目录。
        latest.id.clone()
    } else {
        match args.resume.as_deref() {
            None => return Ok(None),
            // `--resume` 无值（clap 的 default_missing_value）：走选择器。
            Some("") => pick(log_dir, interactive)?,
            Some(id) => id.to_string(),
        }
    };
    if args.fork_session {
        return fork(&target, log_dir).map(Some);
    }
    Ok(Some(target))
}

/// 交互式选择器：列出历史会话（最近优先），按序号或完整 id 选择。
///
/// 非交互前端（stdin 非终端）不提供选择器：直接报错并列出候选。
fn pick(log_dir: &Path, interactive: bool) -> Result<String, String> {
    use std::io::IsTerminal;

    let summaries = onion::session::list_sessions(log_dir);
    if summaries.is_empty() {
        return Err("暂无历史会话".to_string());
    }
    if !interactive || !std::io::stdin().is_terminal() {
        let mut list = String::new();
        for summary in &summaries {
            list.push_str(&format!(
                "\n  {} · {} 事件 · {}",
                summary.id, summary.events, summary.title
            ));
        }
        return Err(format!(
            "--resume 需要会话 ID（当前前端不提供交互式选择器）：{list}"
        ));
    }
    eprintln!("历史会话（最近优先）：");
    for (index, summary) in summaries.iter().enumerate() {
        eprintln!(
            "  {}. {} · {} 事件 · {}",
            index + 1,
            summary.id,
            summary.events,
            summary.title
        );
    }
    eprint!("选择序号或会话 ID（回车取消）：");
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|error| format!("读取选择失败: {error}"))?;
    let choice = line.trim();
    if choice.is_empty() {
        return Err("已取消选择会话".to_string());
    }
    if let Ok(index) = choice.parse::<usize>() {
        return summaries
            .get(index.saturating_sub(1))
            .map(|summary| summary.id.clone())
            .ok_or_else(|| format!("序号越界：{choice}（共 {} 个会话）", summaries.len()));
    }
    summaries
        .iter()
        .find(|summary| summary.id == choice)
        .map(|summary| summary.id.clone())
        .ok_or_else(|| format!("未知会话：{choice}"))
}

/// fork 源会话到新子会话，返回子会话 id（源日志只读）。
fn fork(source_id: &str, log_dir: &Path) -> Result<String, String> {
    let source_dir = log_dir.join(source_id);
    let source_file = session_log_file(&source_dir);
    if !source_file.is_file() {
        return Err(format!("会话不存在：{source_id}"));
    }
    let records = onion::session_query::read_session_events(&source_file)
        .map_err(|error| format!("读取会话日志失败: {error}"))?;
    // 边界缺省 = 源日志最后一条（完整前缀）。
    let forked = onion::session_fork::build_fork_seed(&records, None, source_id)
        .map_err(|error| format!("fork 失败: {error}"))?;
    let child_id = onion::session::fresh_session_id();
    let child_dir = child_dir(log_dir, &child_id);
    onion::session_fork::write_forked_log(&child_dir, &forked.records)
        .map_err(|error| format!("写入子会话日志失败: {error}"))?;
    Ok(child_id)
}

/// 子会话目录（新 id 为 ASCII 安全字符，编码后即自身）。
fn child_dir(log_dir: &Path, child_id: &str) -> PathBuf {
    log_dir.join(onion::paths::encode_session_id(child_id))
}

#[cfg(test)]
#[path = "resume_tests.rs"]
mod tests;
