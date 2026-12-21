//! 持久 shell：单一长驻进程跨调用保持 cwd / env。
//!
//! 与 [`super::oneshot::OneshotExecutor`] 的差异：oneshot 每次 fresh 进程（`cd` /
//! `export` 不跨调用）；本模块维持一个长驻 shell，命令经 stdin 逐条送入，用哨兵行
//! 判定结束并回读退出码与当前目录。输出有界（超出丢弃最旧并计数），超时 / 取消
//! 会终止进程（下次调用自动重启）。
//!
//! 方言：仅 bash（`--noprofile --norc -s` 从 stdin 读脚本）。pwsh 的
//! `-Command -` 不保证逐行增量执行（可能先读满 stdin），故不提供持久 pwsh——
//! 需要持久 PowerShell 会话时用 `terminal_*`（PTY 后端）。
//!
//! 安全：持久 shell 不经过 OS 沙箱（沙箱是逐命令的独立 exe），因此工具层把风险
//! 恒定为 `Escalating`（fail-closed，与后台执行器同口径）。

use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Semaphore;

use super::ShellDialect;

/// 单次持久命令的输出上限（字节；超出丢弃最旧并计数）。
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 64 * 1024;

/// 结束哨兵前缀（后接 nonce 与退出码）。
const END_PREFIX: &str = "__ONION_END_";
/// 当前目录哨兵前缀。
const CWD_PREFIX: &str = "__ONION_CWD_";

/// 一次持久命令的执行结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistentOutcome {
    /// 命令退出码（无法解析时为 -1）。
    pub exit_code: i32,
    /// 合并后的 stdout + stderr（有界，超出部分已丢弃）。
    pub output: String,
    /// 命令执行后的 shell 当前目录（跨调用持久）。
    pub cwd: String,
    /// 因超出上限被丢弃的字节数（0 = 未截断）。
    pub dropped_bytes: u64,
    /// 是否因超时被终止（此时 shell 已重启，cwd / env 丢失）。
    pub timed_out: bool,
}

/// 长驻 shell 进程句柄。
struct ShellProc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// 持久 shell：`run` 串行化（同一时刻只有一条命令在飞）。
///
/// 串行化用 [`Semaphore`]（1 permit）而非异步 Mutex：进程句柄在命令执行期间被
/// **移出**共享槽位（`std::sync::Mutex` 只在取/放句柄的瞬间持有），因此不存在
/// 跨 await 持锁。
pub struct PersistentShell {
    dialect: ShellDialect,
    state: Mutex<Option<ShellProc>>,
    gate: Semaphore,
    max_output_bytes: usize,
    nonce: AtomicU64,
}

impl PersistentShell {
    pub fn new(dialect: ShellDialect) -> Self {
        Self {
            dialect,
            state: Mutex::new(None),
            gate: Semaphore::new(1),
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            nonce: AtomicU64::new(0),
        }
    }

    /// 覆写单次输出上限（字节）。
    pub fn with_max_output_bytes(mut self, bytes: usize) -> Self {
        self.max_output_bytes = bytes;
        self
    }

    /// 终止并丢弃当前 shell（下次 `run` 自动重启，cwd / env 重置）。
    pub async fn reset(&self) {
        let _permit = self.gate.acquire().await;
        let proc = self.take_proc();
        if let Some(mut proc) = proc {
            let _ = proc.child.kill().await;
        }
    }

    /// 执行一条命令：必要时启动 shell，写入命令 + 哨兵，读到哨兵为止。
    ///
    /// `start_cwd` 仅在本次调用需要新建 shell 时生效（已存在的 shell 保持自身 cwd）。
    pub async fn run(
        &self,
        command: &str,
        timeout: Option<Duration>,
        start_cwd: Option<&Path>,
    ) -> Result<PersistentOutcome, String> {
        let _permit = self.gate.acquire().await;
        let mut proc = match self.take_proc() {
            Some(proc) => proc,
            None => self.start(start_cwd).await?,
        };
        let nonce = self.nonce.fetch_add(1, Ordering::SeqCst);
        let end_marker = format!("{END_PREFIX}{nonce}_");
        let script = self.script(command, nonce);

        let read = async {
            proc.stdin
                .write_all(script.as_bytes())
                .await
                .map_err(|e| format!("failed to write to persistent shell: {e}"))?;
            proc.stdin
                .flush()
                .await
                .map_err(|e| format!("failed to flush persistent shell: {e}"))?;
            read_until_end(&mut proc.stdout, &end_marker, self.max_output_bytes).await
        };
        let read = match timeout {
            Some(limit) => tokio::time::timeout(limit, read).await,
            None => Ok(read.await),
        };

        match read {
            Ok(Ok(read)) => {
                // 成功：句柄放回槽位（cwd / env 继续沿用）。
                self.put_proc(proc);
                Ok(PersistentOutcome {
                    exit_code: read.exit_code,
                    output: read.output,
                    cwd: read.cwd,
                    dropped_bytes: read.dropped,
                    timed_out: false,
                })
            }
            Ok(Err(error)) => {
                // 读失败（shell 已死 / 管道断裂）：丢弃句柄，下次重启。
                let _ = proc.child.kill().await;
                Err(error)
            }
            Err(_) => {
                // 超时：终止进程并丢弃句柄（cwd / env 随之丢失）。
                let _ = proc.child.kill().await;
                Ok(PersistentOutcome {
                    exit_code: -1,
                    output: String::new(),
                    cwd: String::new(),
                    dropped_bytes: 0,
                    timed_out: true,
                })
            }
        }
    }

    /// 取走当前 shell 句柄（无锁跨 await）。
    fn take_proc(&self) -> Option<ShellProc> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// 放回 shell 句柄。
    fn put_proc(&self, proc: ShellProc) {
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(proc);
    }

    /// 启动长驻 shell（bash 从 stdin 读脚本）。
    async fn start(&self, cwd: Option<&Path>) -> Result<ShellProc, String> {
        if self.dialect != ShellDialect::Bash {
            return Err(
                "persistent shell is only supported for bash; use terminal_* for a persistent \
                 PowerShell session"
                    .to_string(),
            );
        }
        let program = self.dialect.resolve_program()?;
        let mut cmd = Command::new(&program);
        cmd.arg("--noprofile").arg("--norc").arg("-s");
        if let Some(cwd) = cwd {
            cmd.current_dir(cwd);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to start {program}: {e} (is it installed and on PATH?)"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "persistent shell stdin unavailable".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "persistent shell stdout unavailable".to_string())?;
        Ok(ShellProc {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    /// 命令 + 哨兵脚本（bash：`{ … } 2>&1` 合并 stderr，`printf` 回读 `$?` 与 `$PWD`）。
    ///
    /// stderr 在**脚本层**合并进 stdout（而非独立管道）：独立管道无法保证 stderr
    /// 在结束哨兵之前到达，会让「命令已结束但 stderr 还在飞」的读取产生竞态。
    fn script(&self, command: &str, nonce: u64) -> String {
        match self.dialect {
            ShellDialect::Bash => format!(
                "{{ {command}\n}} 2>&1\nprintf '\\n{END_PREFIX}{nonce}_%d\\n{CWD_PREFIX}%s\\n' $? \"$PWD\"\n"
            ),
            // 未启用（`start` 拒绝非 bash）；保留分支以维持 match 穷尽。
            ShellDialect::Pwsh => format!(
                "{command}\nWrite-Output \"\"\nWrite-Output (\"{END_PREFIX}{nonce}_\" + \
                 $LASTEXITCODE)\nWrite-Output (\"{CWD_PREFIX}\" + (Get-Location).Path)\n"
            ),
        }
    }
}

/// 读循环产物。
struct ReadOut {
    output: String,
    exit_code: i32,
    cwd: String,
    dropped: u64,
}

/// 读到结束哨兵为止：输出有界（丢最旧并累计丢弃字节数）。
async fn read_until_end(
    stdout: &mut BufReader<ChildStdout>,
    end_marker: &str,
    max_bytes: usize,
) -> Result<ReadOut, String> {
    let mut lines: Vec<String> = Vec::new();
    let mut total = 0usize;
    let mut dropped = 0u64;
    let mut exit_code: i32;
    let mut out_line = String::new();
    loop {
        out_line.clear();
        let n = stdout
            .read_line(&mut out_line)
            .await
            .map_err(|e| format!("failed to read persistent shell output: {e}"))?;
        if n == 0 {
            return Err("persistent shell exited unexpectedly".to_string());
        }
        let trimmed = out_line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = trimmed.strip_prefix(end_marker) {
            exit_code = rest.trim().parse::<i32>().unwrap_or(-1);
            break;
        }
        total += out_line.len();
        lines.push(out_line.clone());
        while total > max_bytes && lines.len() > 1 {
            let removed = lines.remove(0);
            total -= removed.len();
            dropped += removed.len() as u64;
        }
    }
    // 结束哨兵之后紧跟 cwd 哨兵行。
    let mut cwd_line = String::new();
    let n = stdout
        .read_line(&mut cwd_line)
        .await
        .map_err(|e| format!("failed to read persistent shell cwd: {e}"))?;
    let cwd = if n == 0 {
        String::new()
    } else {
        cwd_line
            .trim_end_matches(['\r', '\n'])
            .strip_prefix(CWD_PREFIX)
            .unwrap_or("")
            .to_string()
    };
    // 结束哨兵前的空行（printf 前置换行）不进入模型可见输出。
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    Ok(ReadOut {
        output: lines.concat(),
        exit_code,
        cwd,
        dropped,
    })
}

#[cfg(test)]
#[path = "persistent_tests.rs"]
mod tests;
