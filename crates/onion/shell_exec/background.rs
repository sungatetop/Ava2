//! 后台执行器：把一次性命令晋升为后台任务。
//!
//! 与 [`OneshotExecutor`] 互补：oneshot 同步返回，本执行器 spawn 后台进程、
//! 注册进 `JobRegistry`、流式累积输出到 `OutputRing`，结束后 settle 并经
//! inbox 注入完成通知（`user/message`）。
//!
//! 完成通知按会话忙闲分流（对齐 dsh `tool-jobs`）：会话空闲经 `followup`
//! 独立成轮；会话运行中经 `inject` 交给当前轮的下一步。后台任务本身永不
//! 阻塞当前轮——Agent 在 `run_in_background` 处立即拿回控制权，而结果既不
//! 会插队打断当前 step，也不会让正在跑的轮次干等到结束才看到。
//! `job_kill` 经本执行器的 `kill` 取消进程（registry 标 Killed + 取消 token）。
//!
//! 进程句柄与取消经每任务 `CancellationToken` 关联：`kill` 先以 first-wins 在
//! 注册表落地 Killed，再取消 token 让在飞任务 kill 子进程——已落地事实不被
//! 后续真实退出覆盖（settle first-wins）。

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use onion_jobs::{
    JobId, JobKind, JobOutcome, JobRegistry, JobSpec, KillResult, OutputRing, SessionId, SettledEvent,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::inbox::Inbox;
use crate::types::AgentMessage;

use super::{ShellDialect, SpawnPlan};

/// 任务 id 分配器（进程级单调递增，避免同毫秒碰撞）。
static JOB_SEQ: AtomicU64 = AtomicU64::new(0);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 后台任务执行器（进程级单例或会话级共享）。
pub struct BackgroundExecutor {
    registry: Arc<JobRegistry>,
    /// 在飞任务 → 取消句柄（`job_kill` 用它终止进程）。
    cancels: Arc<Mutex<HashMap<String, CancellationToken>>>,
    /// 完成通知注入点（宿主装配完成后经 `wire_inbox` 接线）。
    inbox: Arc<OnceLock<Arc<Inbox>>>,
    /// 会话唤醒回调（宿主装配期注入）：通知落 next-turn 后驱动会话开新轮。
    /// 未注入时无唤醒者，通知滞留到下一条用户输入（同 subagent 的 `parent_wake`）。
    wake: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
    /// 会话「是否空闲」探测器（宿主注入）：settle 投递据此选择分区
    /// （空闲 → 开新轮，运行中 → 当前轮下一步）。同 subagent 的 `parent_idle`。
    idle: Arc<Mutex<Option<Arc<dyn Fn() -> bool + Send + Sync>>>>,
}

impl BackgroundExecutor {
    pub fn new(registry: Arc<JobRegistry>) -> Self {
        Self {
            registry,
            cancels: Arc::new(Mutex::new(HashMap::new())),
            inbox: Arc::new(OnceLock::new()),
            wake: Arc::new(Mutex::new(None)),
            idle: Arc::new(Mutex::new(None)),
        }
    }

    /// 延迟接线 inbox：宿主装配完成后调用（进程完成通知注入点）。
    /// 未接线时完成通知静默跳过（进程照常落地与 settle）。
    pub fn wire_inbox(&self, inbox: Arc<Inbox>) {
        let _ = self.inbox.set(inbox);
    }

    /// 注入会话唤醒回调（宿主装配期调用一次，与 `wire_inbox` 配对）。
    ///
    /// 完成通知落 next-turn 后由它驱动会话开新轮——后台任务不阻塞当前轮，
    /// 其结果必须在会话空闲时也能自成一轮（对齐 subagent 的 `set_parent_wake`）。
    pub fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.wake) = Some(wake);
    }

    /// 注入会话「是否空闲」探测器（宿主装配期调用一次，与 `set_wake` 配对）。
    ///
    /// settle 投递按它选择分区（对齐 dsh `tool-jobs` 与本地 subagent 的
    /// `parent_idle`）：空闲 → next-turn 开**新轮**；运行中 → next-step 交给
    /// **当前轮**的下一步。未注入时视为运行中（保守选择：通知立刻被当前轮
    /// 看到，不会滞留到下一次用户输入）。
    pub fn set_idle(&self, idle: Arc<dyn Fn() -> bool + Send + Sync>) {
        *lock(&self.idle) = Some(idle);
    }

    /// 取「会话是否空闲」（未注入 → false = 视作运行中）。
    fn is_idle(idle: &Arc<Mutex<Option<Arc<dyn Fn() -> bool + Send + Sync>>>>) -> bool {
        lock(idle).as_ref().is_some_and(|probe| probe())
    }

    /// spawn 一个后台进程并注册为 Running 任务。返回任务 id。
    /// spawn 计划解析或进程启动失败时注册表落地 Failed 并返回 Err。
    pub fn spawn(
        &self,
        dialect: ShellDialect,
        command: &str,
        cwd: Option<PathBuf>,
        owner: SessionId,
    ) -> Result<JobId, String> {
        // 解析 spawn 计划（program 解析失败不注册占位任务，直接报错）。
        let plan = dialect.spawn_plan(command)?;
        let SpawnPlan { program, args } = plan;
        let id = JobId(format!(
            "job-{}-{}",
            crate::session::epoch_millis(),
            JOB_SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        // 预注册（Running）；spawn 失败则落地 Failed。
        self.registry.register(
            JobSpec { id: id.clone(), owner, kind: JobKind::Shell, command: command.to_string() },
            OutputRing::new(),
        );

        let mut cmd = Command::new(&program);
        cmd.args(&args);
        if let Some(cwd) = &cwd {
            cmd.current_dir(cwd);
        }
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.kill_on_drop(true);

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(error) => {
                let message = format!(
                    "failed to start {program}: {error} (is it installed and on PATH?)"
                );
                if let Some(event) =
                    self.registry.settle_with_event(&id.0, JobOutcome::Failed { error: message.clone() })
                {
                    self.notify(&self.inbox, &self.wake, &self.idle, &event);
                }
                return Err(message);
            }
        };

        let cancel = CancellationToken::new();
        lock(&self.cancels).insert(id.0.clone(), cancel.clone());

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let registry = self.registry.clone();
        let cancels = self.cancels.clone();
        let inbox = self.inbox.clone();
        let wake = self.wake.clone();
        let idle = self.idle.clone();
        let id2 = id.clone();
        tokio::spawn(async move {
            // 流式排空 stdout / stderr 到输出环（并发，避免子进程写满管道阻塞）。
            let drain_stdout = drain(registry.clone(), &id2.0, stdout, "");
            let drain_stderr = drain(registry.clone(), &id2.0, stderr, "[stderr] ");
            tokio::pin!(drain_stdout);
            tokio::pin!(drain_stderr);

            let outcome = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    JobOutcome::Killed
                }
                status = child.wait() => {
                    let code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
                    JobOutcome::Exited { code }
                }
            };
            // 等输出排空后再 settle（保证 job_output 读到完整尾窗）。
            let (_, _) = tokio::join!(drain_stdout, drain_stderr);
            let event = registry.settle_with_event(&id2.0, outcome);
            // 清理取消句柄（任务已终态，kill 无需再取消）。
            lock(&cancels).remove(&id2.0);
            // 抑制位（awaited）在 notify_with 内判定。
            if let Some(event) = event {
                Self::notify_with(&inbox, &wake, &idle, &event);
            }
        });

        Ok(id)
    }

    /// 取消任务：注册表 first-wins 标 Killed + 取消 token 终止进程。
    /// 已结束 / 不存在的任务不覆盖（返回对应 KillResult）。
    pub fn kill(&self, id: &str) -> KillResult {
        let result = self.registry.kill(id);
        if let Some(cancel) = lock(&self.cancels).get(id).cloned() {
            cancel.cancel();
        }
        result
    }

    /// 完成通知注入 inbox（按会话忙闲分流 + 抑制位过滤，见 [`Self::notify_with`]）。
    fn notify(
        &self,
        inbox: &Arc<OnceLock<Arc<Inbox>>>,
        wake: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
        idle: &Arc<Mutex<Option<Arc<dyn Fn() -> bool + Send + Sync>>>>,
        event: &SettledEvent,
    ) {
        Self::notify_with(inbox, wake, idle, event);
    }

    /// 完成通知文案与投递（单一来源）。
    ///
    /// **投递按会话忙闲分流**（对齐 dsh `tool-jobs` 的 `deliverSettlement`：
    /// 忙 → `inject` 进 next-step，闲 → `followup` 开新轮）：
    /// - 会话**空闲**（无在飞轮次）→ `followup`：通知独占一轮，独立成轮；
    /// - 会话**运行中** → `inject`：通知进 next-step，由**当前轮**在下一个
    ///   step 边界领取，不唤醒、不另起一轮。
    ///
    /// 这样后台任务本身不阻塞当前轮（Agent 转后台即在 `run_in_background`
    /// 处立即拿回控制权继续干活），而结果又能被正在进行的轮次自然消化；
    /// 若一律走 next-turn，正在跑的轮次永远等不到这条结果，只能等它结束
    /// 后再开一轮，白白多花一轮上下文。
    ///
    /// **抑制位**（对齐 Ava `background_notify` 的 `awaited`）：终态已随前台
    /// 等待型工具（`job_output(wait=true)`）结果交付时不再发通知，否则同一结果
    /// 被模型看到两次。模型主动 `job_kill` 无需抑制位——`kill` 在注册表内
    /// first-wins 落地 Killed，本执行器的 `settle_with_event` 随即返回 None，
    /// 根本不会走到通知。
    ///
    /// 标签包裹对齐 Ava / dsh / Trae：外层 `<system-reminder>`（dsh 的 reminder
    /// 帧，声明「这是系统注入而非用户输入」），内层 `<task-notification>`（Ava
    /// `background_exit_notice_text` 的任务通知语义）。裸文本会让模型把完成通知
    /// 误读成用户新指令或对某个待答问题的回应。
    ///
    /// 状态词与退出结果严格一致（对齐 Ava）：`Exited{0}` → 成功完成、
    /// `Exited{n}` → 失败（退出码 n）、`Killed` → 被终止——避免「已完成（退出码 1）」
    /// 式矛盾措辞。
    fn notify_with(
        inbox: &Arc<OnceLock<Arc<Inbox>>>,
        wake: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
        idle: &Arc<Mutex<Option<Arc<dyn Fn() -> bool + Send + Sync>>>>,
        event: &SettledEvent,
    ) {
        // 终态已经由前台等待型工具（`job_output(wait=true)`）交付 → 不重复通知。
        if event.awaited {
            return;
        }
        let Some(inbox) = inbox.get() else { return };
        // 命令原文可能含 `</system-reminder>`，经统一转义防注入逃逸。
        let body = crate::reminders::escape_reminder_body(&notice_body(event));
        let text = crate::reminders::system_reminder(&body);
        if Self::is_idle(idle) {
            // 空闲：通知独占一轮，独立成轮；入队后唤醒会话消费。
            let _ = inbox.followup(AgentMessage::user(text));
            if let Some(wake) = lock(wake).as_ref() {
                wake();
            }
            return;
        }
        // 运行中：交给当前轮的下一步，不唤醒（不因它另起一轮）。
        let _ = inbox.inject(AgentMessage::user(text));
    }
}

/// 组装通知正文（不含 reminder 转义，转义由调用方统一施加）。
///
/// 带输出尾部预览（对齐 Ava）：模型多数情况下不必再调 `job_output` 拿结果，
/// 省一次工具往返；输出为空时省略该段。
fn notice_body(event: &SettledEvent) -> String {
    let id = &event.id;
    let status = match &event.outcome {
        JobOutcome::Exited { code: 0 } => "成功完成".to_string(),
        JobOutcome::Exited { code } => format!("失败（退出码 {code}）"),
        JobOutcome::Killed => "被终止".to_string(),
        JobOutcome::Failed { error } => format!("启动失败：{error}"),
    };
    let mut body = format!(
        "<task-notification>\n后台任务 {id} {status}。\n命令：{}\n",
        event.command
    );
    if let Some(tail) = &event.output_tail {
        body.push_str(&format!("输出尾部：\n{tail}\n"));
    }
    body.push_str(&format!(
        "如需查看完整输出，调用 job_output（job_id={id}）；终止用 job_kill。\n</task-notification>"
    ));
    body
}

/// 逐行排空一个输出流到输出环（`read_line` 增量，长跑任务可渐进可见）。
async fn drain<R: AsyncRead + Unpin>(
    registry: Arc<JobRegistry>,
    id: &str,
    reader: Option<R>,
    prefix: &str,
) {
    let Some(reader) = reader else { return };
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => break,
            Ok(_) => registry.push_output(id, &format!("{prefix}{line}")),
            Err(_) => break,
        }
    }
}
