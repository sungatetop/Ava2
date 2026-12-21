//! 任务输入源（`--input-format text|stream-json`）。
//!
//! 两种形态统一收敛为「一串 user 消息」：
//! - `text`：整个 PROMPT / stdin 作为**一条**消息（既有语义）；
//! - `stream-json`：stdin 逐行 NDJSON，每行一条消息，按序串行驱动多轮。
//!
//! 行格式（宽松，兼容常见 SDK 写法）：
//! - `{"type":"user","content":"..."}`；
//! - `{"type":"user","message":{"content":"..."}}`（Anthropic 消息壳）；
//! - 裸文本行（非 JSON 对象）按纯文本消息处理。
//!
//! 空行与 `type` 非 `user` 的行跳过；整份输入无有效消息视为参数错误。

use crate::cli::{InputFormat, RunArgs};

/// 解析后的任务输入。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TaskInput {
    /// 单条消息（`text` 格式）。
    Single(String),
    /// 多条消息（`stream-json` 格式），按序逐轮投递。
    Stream(Vec<String>),
}

/// 按 `--input-format` 解析任务输入。
pub(crate) fn resolve(cli: &RunArgs) -> Result<TaskInput, String> {
    match cli.input_format.unwrap_or(InputFormat::Text) {
        InputFormat::Text => crate::headless::resolve_prompt(cli).map(TaskInput::Single),
        InputFormat::StreamJson => {
            if cli.prompt.is_some() {
                return Err(
                    "--input-format stream-json 从 stdin 读取，不接受 PROMPT 位置参数".to_string(),
                );
            }
            let raw = read_stdin()?;
            let messages = parse_ndjson(&raw)?;
            if messages.is_empty() {
                return Err("stdin 中没有有效的 user 消息".to_string());
            }
            Ok(TaskInput::Stream(messages))
        }
    }
}

/// 读 stdin 全文（空输入视为参数错误）。
fn read_stdin() -> Result<String, String> {
    use std::io::Read;

    let mut buffer = String::new();
    std::io::stdin()
        .read_to_string(&mut buffer)
        .map_err(|error| format!("读取 stdin 失败: {error}"))?;
    if buffer.trim().is_empty() {
        return Err("stdin 为空，未提供任务输入".to_string());
    }
    Ok(buffer)
}

/// NDJSON 逐行解析为 user 消息文本（跳过空行与非 user 行）。
pub(crate) fn parse_ndjson(raw: &str) -> Result<Vec<String>, String> {
    let mut messages = Vec::new();
    for (index, line) in raw.lines().enumerate() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<serde_json::Value>(line) {
            Ok(serde_json::Value::Object(object)) => {
                let kind = object.get("type").and_then(serde_json::Value::as_str);
                if kind.is_some_and(|kind| kind != "user") {
                    continue;
                }
                let text = object
                    .get("content")
                    .and_then(serde_json::Value::as_str)
                    .or_else(|| {
                        object
                            .get("message")
                            .and_then(|message| message.get("content"))
                            .and_then(serde_json::Value::as_str)
                    });
                match text {
                    Some(text) if !text.trim().is_empty() => messages.push(text.to_string()),
                    Some(_) => {}
                    None => {
                        return Err(format!(
                            "第 {} 行缺少 content 字段（需字符串）",
                            index + 1
                        ));
                    }
                }
            }
            // 裸文本行：按纯文本消息处理（便于 `echo "hi" | onion-cli -p --input-format stream-json`）。
            Ok(_) | Err(_) => messages.push(line.to_string()),
        }
    }
    Ok(messages)
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
