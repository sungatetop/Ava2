//! ACP 宿主（`--stdio acp`）：编辑器接入。
//!
//! 帧循环 / 错误信封 / `session/update` 投影 / `stopReason` 映射统一由
//! [`onion_rpc::acp`] 承载（协议层），本模块只提供宿主能力：
//! - `session/new` → 按 `cwd` 装配一份会话（[`FrontDoor::Headless`]，非交互）；
//! - `session/prompt` → 入队 + 开轮，等轮次终态后返回 `stopReason`；
//! - `session/cancel` → 取消在飞轮次。
//!
//! 与 `--stdio sdk` 的差异：SDK 面是单会话 + 人机交互回执；ACP 面由客户端
//! 驱动多会话，且**无审批通道**，故会话按非交互装配（升级操作一律拒绝）。
//!
//! 输出约定：stdout 只承载协议帧；诊断信息（装配说明 / 轮次摘要）走 stderr。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use onion::config::Config;
use onion::goal::driver::GoalRoundDriver;
use onion::kernel::TurnReport;
use onion::plan::service::PlanMode;
use onion::runtime::Runtime;
use onion::types::AgentMessage;
use onion_rpc::acp::{self, AcpError, AcpHost};
use onion_rpc::BoxFuture;
use onion_runtime::assemble::{assemble_session, Assembled, AssemblyOptions, FrontDoor};
use serde_json::Value;
use tokio::sync::{mpsc, Mutex as AsyncMutex};

use crate::cli::{exit_code, RunArgs};
use crate::headless::{build_config, resolve_root};
use crate::turn::{spawn_turn, Reporter};

/// ACP 入口：返回进程退出码（客户端关闭 stdin 即正常结束）。
pub(crate) async fn run(cli: &RunArgs) -> i32 {
    let root = match resolve_root(cli) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let host = CliHost {
        base: Arc::new(root),
        config: Arc::new(build_config(cli)),
        resume: Arc::new(Mutex::new(cli.resume.clone())),
        sessions: Arc::new(AsyncMutex::new(HashMap::new())),
    };
    let served = acp::serve(host.clone()).await;
    // 收尾：优雅结束所有会话（各写 SessionEnd），再判定退出码。
    let sessions: Vec<Arc<CliSession>> = {
        let guard = host.sessions.lock().await;
        guard.values().cloned().collect()
    };
    for session in sessions {
        let _ = session.runtime.end("acp done").await;
    }
    match served {
        Ok(()) => exit_code::SUCCESS,
        Err(error) => {
            eprintln!("error: ACP 传输失败: {error}");
            exit_code::TURN_FAILED
        }
    }
}

/// 连接级宿主：装配基线 + 会话表。
#[derive(Clone)]
struct CliHost {
    /// 未指定 `cwd` 时的权限根（`--cwd` 或当前目录）。
    base: Arc<PathBuf>,
    /// 运行配置基线（各会话共享，会话内切换不影响他人）。
    config: Arc<Config>,
    /// 待消费的 `--resume`（仅首个会话生效）。
    resume: Arc<Mutex<Option<String>>>,
    /// `session/new` 建立的会话（`session/prompt` / `session/cancel` 消费）。
    sessions: Arc<AsyncMutex<HashMap<String, Arc<CliSession>>>>,
}

impl AcpHost for CliHost {
    fn new_session(&self, cwd: Option<String>) -> BoxFuture<Result<String, AcpError>> {
        let base = self.base.clone();
        let config = self.config.clone();
        let resume = self.resume.clone();
        let sessions = self.sessions.clone();
        Box::pin(async move {
            let root = match cwd {
                Some(dir) => {
                    let path = PathBuf::from(&dir);
                    if !path.is_dir() {
                        return Err(AcpError::invalid_params(format!("cwd 不是目录: {dir}")));
                    }
                    path
                }
                None => base.as_ref().clone(),
            };
            // `--resume` 只作用于首个会话：客户端新建的后续会话一律新开。
            let resume = resume.lock().unwrap_or_else(PoisonError::into_inner).take();
            let assembled = assemble_session(
                AssemblyOptions::new(&root, config.as_ref(), FrontDoor::Headless)
                    .with_resume(resume.as_deref())
                    .with_interactive(false),
            )
            .map_err(|error| AcpError::internal(format!("装配失败: {error}")))?;
            for note in &assembled.notes {
                eprintln!("{note}");
            }
            let session = Arc::new(CliSession::new(assembled));
            let session_id = session.session_id();
            sessions.lock().await.insert(session_id.clone(), session);
            Ok(session_id)
        })
    }

    fn prompt(
        &self,
        session_id: String,
        text: String,
        tx: mpsc::Sender<Value>,
    ) -> BoxFuture<Result<&'static str, AcpError>> {
        let sessions = self.sessions.clone();
        Box::pin(async move {
            let session = {
                let guard = sessions.lock().await;
                guard.get(&session_id).cloned()
            }
            .ok_or_else(|| AcpError::invalid_params(format!("未知会话 {session_id}")))?;
            session.prompt(&session_id, text, tx).await
        })
    }

    fn cancel(&self, session_id: String) -> BoxFuture<()> {
        let sessions = self.sessions.clone();
        Box::pin(async move {
            let session = {
                let guard = sessions.lock().await;
                guard.get(&session_id).cloned()
            };
            if let Some(session) = session {
                session.runtime.cancel_handle().cancel();
            }
        })
    }
}

/// 单会话宿主状态：装配产物中驱动轮次所需的最小集合。
struct CliSession {
    runtime: Arc<Runtime>,
    busy: Arc<AtomicBool>,
    done_tx: mpsc::UnboundedSender<TurnReport>,
    goal_driver: Arc<GoalRoundDriver>,
    plan_mode: Arc<PlanMode>,
    /// 最近一轮终态标签（`TurnReport::reason_label()`；由 `done_rx` 消费任务写入）。
    last_reason: Arc<Mutex<Option<String>>>,
    /// 串行化：同一会话同时只驱动一次轮次（并发 `session/prompt` 排队）。
    serial: tokio::sync::Semaphore,
}

impl CliSession {
    fn new(assembled: Assembled) -> Self {
        let Assembled { runtime, busy, done_tx, done_rx, goal_driver, plan_mode, .. } = assembled;
        let last_reason = Arc::new(Mutex::new(None));
        // 终态观测：轮次报告的唯一消费者（同时也保证 `done_tx.send` 不失败）。
        let slot = last_reason.clone();
        let mut done_rx = done_rx;
        tokio::spawn(async move {
            while let Some(report) = done_rx.recv().await {
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(report.reason_label());
            }
        });
        Self {
            runtime,
            busy,
            done_tx,
            goal_driver,
            plan_mode,
            last_reason,
            serial: tokio::sync::Semaphore::new(1),
        }
    }

    /// 会话 id（`session/update` 帧与 `session/new` 回执共用的同一 id）。
    fn session_id(&self) -> String {
        self.runtime.session().session_id().to_string()
    }

    /// 投递一轮提示词并等到轮次终态，返回 ACP `stopReason`。
    async fn prompt(
        &self,
        session_id: &str,
        text: String,
        tx: mpsc::Sender<Value>,
    ) -> Result<&'static str, AcpError> {
        let _serial = self
            .serial
            .acquire()
            .await
            .map_err(|_| AcpError::internal("会话轮次锁已关闭"))?;
        let mut seen = self.runtime.session().snapshot().len();
        self.runtime
            .inbox()
            .followup(AgentMessage::user(text))
            .map_err(|error| AcpError::internal(format!("投递消息失败: {error}")))?;
        self.kick();
        loop {
            seen = self.flush(session_id, seen, &tx).await;
            if !self.busy.load(Ordering::SeqCst) {
                // 仍有排队消息（如后台任务完成通知）：再 kick，避免空等。
                if self.runtime.inbox().has_pending() {
                    self.kick();
                } else {
                    break;
                }
            }
            tokio::time::sleep(acp::POLL_INTERVAL).await;
        }
        let _ = self.flush(session_id, seen, &tx).await;
        let reason = self
            .last_reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Ok(acp::stop_reason(reason.as_deref()))
    }

    /// 空闲时开轮（busy 期间由活跃 driver 的内循环接管排队消息）。
    fn kick(&self) {
        let inbox = self.runtime.inbox();
        if !self.busy.load(Ordering::SeqCst) && inbox.has_pending() {
            spawn_turn(
                self.runtime.clone(),
                self.done_tx.clone(),
                self.busy.clone(),
                self.goal_driver.clone(),
                self.plan_mode.clone(),
                Reporter::Stderr,
            );
        }
    }

    /// 把新增 durable 事件投影为 `session/update` 帧，返回新游标。
    async fn flush(&self, session_id: &str, seen: usize, tx: &mpsc::Sender<Value>) -> usize {
        let events = self.runtime.session().snapshot();
        acp::flush_events(&events, seen, session_id, tx).await
    }
}
