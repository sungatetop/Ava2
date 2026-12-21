//! `bash_persistent` 工具：跨调用保持 cwd / env 的长驻 bash。
//!
//! 与 `bash`（每次 fresh 进程）的差异：`cd` / `export` 在后续调用中仍然生效，
//! 适合需要连续状态的多步操作（如先 `cd` 到子目录再连续构建）。代价是命令串行
//! 执行且不经 OS 沙箱，因此风险恒为 `Escalating`（fail-closed，与后台执行器同口径）。
//!
//! 输出有界（超出丢弃最旧并显式标注丢弃字节数）；超时 / 取消会终止 shell，
//! 下次调用自动重启（cwd / env 重置，结果里 `timed_out` 为真）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::ToolPort;
use crate::approval::ToolRisk;
use crate::session_cwd::SessionCwd;
use crate::shell_exec::persistent::PersistentShell;
use crate::shell_exec::ShellDialect;
use crate::types::{ContentBlock, ToolCall, ToolDefinition};
use crate::waterfall::BoxFuture;

/// 默认单次超时（与一次性 shell 同量级）。
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// 长驻 bash 工具（会话级单实例，跨调用共享同一 shell 进程）。
pub struct PersistentBashTool {
    shell: Arc<PersistentShell>,
    cwd: Arc<SessionCwd>,
}

impl PersistentBashTool {
    pub fn new(cwd: Arc<SessionCwd>) -> Self {
        Self {
            shell: Arc::new(PersistentShell::new(ShellDialect::Bash)),
            cwd,
        }
    }
}

impl ToolPort for PersistentBashTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "bash_persistent".to_string(),
            description: "Execute a bash command in a long-lived shell so that `cd` and `export` \
                persist across calls. Use this when a sequence of commands must share state; use \
                `bash` for isolated one-shot commands. Commands run one at a time and are not \
                sandboxed, so they always require approval. Output is bounded (oldest lines are \
                dropped and the dropped byte count is reported). A timeout kills the shell and the \
                next call starts a fresh one (state is lost). Set `reset` to discard the current \
                shell explicitly."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "description": { "type": "string", "description": "Clear, concise description of what this command does in active voice, 5-10 words (shown in the UI)." },
                    "command": { "type": "string", "description": "The bash command to execute in the persistent shell." },
                    "timeoutMs": { "type": "number", "description": "Timeout in milliseconds (default 120000). On timeout the shell is killed and restarted on the next call." },
                    "reset": { "type": "boolean", "description": "Discard the current shell (cwd/env reset) before running. Default false." }
                },
                "required": ["description", "command"]
            }),
        }
    }

    fn modes(&self) -> Option<Vec<String>> {
        Some(vec!["work".to_string()])
    }

    fn risk(&self) -> ToolRisk {
        // 长驻 shell 不经 OS 沙箱（沙箱是逐命令独立 exe），无强制遏制 → 恒升级审批。
        ToolRisk::Escalating
    }

    fn execute(
        &self,
        call: ToolCall,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Vec<ContentBlock>, String>> {
        let shell = self.shell.clone();
        let cwd = self.cwd.clone();
        Box::pin(async move {
            let command = call
                .input
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if command.trim().is_empty() {
                return Err("command must be a non-empty string".to_string());
            }
            if call.input.get("reset").and_then(Value::as_bool).unwrap_or(false) {
                shell.reset().await;
            }
            let timeout = call
                .input
                .get("timeoutMs")
                .and_then(Value::as_f64)
                .map(|ms| Duration::from_millis(ms.max(0.0) as u64))
                .unwrap_or(DEFAULT_TIMEOUT);
            let start_cwd = cwd.ensure();
            let run = shell.run(&command, Some(timeout), Some(&start_cwd));
            let outcome = tokio::select! {
                _ = cancel.cancelled() => {
                    shell.reset().await;
                    return Err("tool call aborted".to_string());
                }
                result = run => result?,
            };
            Ok(vec![ContentBlock::Text {
                text: render(&outcome),
            }])
        })
    }
}

/// 模型可见结果：退出码 + cwd + 输出 + 截断/超时标注。
fn render(outcome: &crate::shell_exec::persistent::PersistentOutcome) -> String {
    let mut text = format!("[exit code: {}]", outcome.exit_code);
    if outcome.timed_out {
        text.push_str("\n[timed out: the persistent shell was killed and will restart on the next call]");
    }
    if !outcome.cwd.is_empty() {
        text.push_str(&format!("\n[cwd: {}]", outcome.cwd));
    }
    if outcome.dropped_bytes > 0 {
        text.push_str(&format!(
            "\n[output truncated: {} earlier bytes dropped]",
            outcome.dropped_bytes
        ));
    }
    if !outcome.output.is_empty() {
        text.push('\n');
        text.push_str(&outcome.output);
    }
    text
}

#[cfg(test)]
#[path = "persistent_shell_tests.rs"]
mod tests;
