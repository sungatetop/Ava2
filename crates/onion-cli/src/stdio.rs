//! RPC server 模式（`--stdio sdk`）：stdin/stdout NDJSON JSON-RPC。
//!
//! 与 `onion-sdk-server` 等价，但复用 `onion-runtime` 统一装配与 `onion-rpc`
//! 协议层（方法表 / 错误码 / 分派 / 传输），不再维护第二份装配与方法集。
//!
//! 输出约定：stdout 只承载协议帧；所有诊断信息走 stderr。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use onion::approval::ApprovalDecision;
use onion::ask_user::service::AskUserRequest;
use onion::ask_user::types::{AskUserAnswer, AskUserAnswerItem};
use onion::kernel::TurnReport;
use onion::listeners::ApprovalRequest;
use onion::plan::service::{PlanReviewRequest, PlanVerdict};
use onion::preset::AgentCatalog;
use onion::runtime::Runtime;
use onion::session::LiveEvent;
use onion::tools::ToolRegistry;
use onion::types::AgentMessage;
use onion_rpc::dispatch::{BoxFuture, Dispatcher, EngineDispatcher, SessionOps};
use onion_rpc::error::RpcError;
use onion_rpc::notify;
use onion_rpc::transport::stdio::StdioTransport;
use onion_rpc::transport::Transport;
use onion_rpc::Notification;
use onion_runtime::assemble::{assemble_session, Assembled, AssemblyOptions, FrontDoor};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use crate::cli::{exit_code, RunArgs, StdioMode};
use crate::headless::{build_config, resolve_root};
use crate::turn::{spawn_turn, Reporter};

/// RPC server 入口：返回进程退出码。
pub async fn run(cli: &RunArgs, mode: StdioMode) -> i32 {
    if mode == StdioMode::Acp {
        // ACP 是第二协议面（帧循环在 onion-rpc::acp，宿主在本 crate 的 acp 模块）。
        return crate::acp::run(cli).await;
    }
    let root = match resolve_root(cli) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let config = build_config(cli);
    // 恢复目标解析（`--continue` / `--resume[=ID]` / `--fork-session` 归一）；
    // RPC server 由客户端驱动，不提供交互式选择器。
    let resume = match crate::resume::resolve(cli, &root, false) {
        Ok(resume) => resume,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let assembled = match assemble_session(
        AssemblyOptions::new(&root, &config, FrontDoor::Headless)
            .with_resume(resume.as_deref()),
    ) {
        Ok(assembled) => assembled,
        Err(error) => {
            eprintln!("error: 装配失败: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    for note in &assembled.notes {
        eprintln!("{note}");
    }

    let (out_tx, out_rx) = mpsc::unbounded_channel::<Notification>();
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let session = Arc::new(StdioSession::new(assembled, root, out_tx.clone(), shutdown_tx));

    // 事件转发：Runtime live 事件 → `session.event` / `subagent.*` 通知。
    spawn_event_forwarder(session.runtime.clone(), out_tx.clone());
    // 控制面循环：人机交互挂起 → 通知；inbox 唤醒 → 开轮。
    spawn_control_loop(session.clone());

    let dispatcher: Arc<dyn Dispatcher> = Arc::new(EngineDispatcher::new(session.clone()));
    let serve = tokio::spawn(async move { StdioTransport::new().serve(dispatcher, out_rx).await });

    tokio::select! {
        result = serve => match result {
            Ok(Ok(())) => exit_code::SUCCESS,
            Ok(Err(error)) => {
                eprintln!("error: stdio 传输失败: {error}");
                exit_code::TURN_FAILED
            }
            Err(error) => {
                eprintln!("error: stdio 传输任务异常: {error}");
                exit_code::TURN_FAILED
            }
        },
        _ = shutdown_rx => {
            // `shutdown` 响应由传输层在分派返回后写出；留出写出窗口再退出，
            // 避免客户端收不到回执（stdin 未关闭时传输循环不会自行结束）。
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            exit_code::SUCCESS
        }
    }
}

/// 单会话 RPC 宿主：持有装配产物与在飞人机交互句柄。
struct StdioSession {
    runtime: Arc<Runtime>,
    tools_handle: ToolRegistry,
    agent_catalog: AgentCatalog,
    active_agent: Arc<Mutex<String>>,
    goal_driver: Arc<onion::goal::driver::GoalRoundDriver>,
    plan_mode: Arc<onion::plan::service::PlanMode>,
    compaction_listener: Arc<onion::compaction::listener::CompactionListener>,
    compact_tx: mpsc::UnboundedSender<()>,
    busy: Arc<AtomicBool>,
    done_tx: mpsc::UnboundedSender<TurnReport>,
    working_dir: Arc<Mutex<PathBuf>>,
    pending_approval: Arc<Mutex<Option<oneshot::Sender<ApprovalDecision>>>>,
    pending_plan_review: Arc<Mutex<Option<oneshot::Sender<PlanVerdict>>>>,
    pending_ask_user: Arc<Mutex<Option<oneshot::Sender<AskUserAnswer>>>>,
    /// 人机交互请求接收端（控制面循环独占消费）。
    approval_rx: Mutex<Option<mpsc::UnboundedReceiver<ApprovalRequest>>>,
    plan_review_rx: Mutex<Option<mpsc::UnboundedReceiver<PlanReviewRequest>>>,
    ask_user_rx: Mutex<Option<mpsc::UnboundedReceiver<AskUserRequest>>>,
    done_rx: Mutex<Option<mpsc::UnboundedReceiver<TurnReport>>>,
    out_tx: mpsc::UnboundedSender<Notification>,
    shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

impl StdioSession {
    fn new(
        assembled: Assembled,
        root: PathBuf,
        out_tx: mpsc::UnboundedSender<Notification>,
        shutdown_tx: oneshot::Sender<()>,
    ) -> Self {
        let Assembled {
            runtime,
            tools_handle,
            goal_driver,
            plan_mode,
            compaction_listener,
            compact_tx,
            busy,
            done_tx,
            done_rx,
            approval_rx,
            plan_review_rx,
            ask_user_rx,
            active_agent,
            agent_catalog,
            ..
        } = assembled;
        Self {
            runtime,
            tools_handle,
            agent_catalog,
            active_agent: Arc::new(Mutex::new(active_agent)),
            goal_driver,
            plan_mode,
            compaction_listener,
            compact_tx,
            busy,
            done_tx,
            working_dir: Arc::new(Mutex::new(root)),
            pending_approval: Arc::new(Mutex::new(None)),
            pending_plan_review: Arc::new(Mutex::new(None)),
            pending_ask_user: Arc::new(Mutex::new(None)),
            approval_rx: Mutex::new(Some(approval_rx)),
            plan_review_rx: Mutex::new(Some(plan_review_rx)),
            ask_user_rx: Mutex::new(Some(ask_user_rx)),
            done_rx: Mutex::new(Some(done_rx)),
            out_tx,
            shutdown_tx: Arc::new(Mutex::new(Some(shutdown_tx))),
        }
    }

    /// 会话 id（通知与 `initialize` 回执共用）。
    fn session_id(&self) -> String {
        self.runtime.session().session_id().to_string()
    }

    /// 取走人机交互接收端（控制面循环启动时调用一次）。
    fn take_receivers(
        &self,
    ) -> (
        Option<mpsc::UnboundedReceiver<ApprovalRequest>>,
        Option<mpsc::UnboundedReceiver<PlanReviewRequest>>,
        Option<mpsc::UnboundedReceiver<AskUserRequest>>,
        Option<mpsc::UnboundedReceiver<TurnReport>>,
    ) {
        (
            take_slot(&self.approval_rx),
            take_slot(&self.plan_review_rx),
            take_slot(&self.ask_user_rx),
            take_slot(&self.done_rx),
        )
    }
}

/// 取走 `Mutex<Option<T>>` 中的值。
fn take_slot<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
}

/// 取参数中的字符串字段。
fn param_str<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

impl SessionOps for StdioSession {
    fn prompt(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let message = param_str(&params, "message").map(str::to_string);
        let partition = param_str(&params, "partition").unwrap_or("followup").to_string();
        let inbox = self.runtime.inbox();
        let busy = self.busy.clone();
        let done_tx = self.done_tx.clone();
        let runtime = self.runtime.clone();
        let goal_driver = self.goal_driver.clone();
        let plan_mode = self.plan_mode.clone();
        Box::pin(async move {
            let message = message.ok_or_else(|| RpcError::invalid_params("缺少 message"))?;
            let agent_message = AgentMessage::user(message);
            match partition.as_str() {
                "followup" | "next-turn" => inbox
                    .followup(agent_message)
                    .map_err(|error| RpcError::business(format!("followup 失败: {error}")))?,
                "steer" | "next-step" => inbox
                    .steer(agent_message)
                    .map_err(|error| RpcError::business(format!("steer 失败: {error}")))?,
                "inject" => inbox
                    .inject(agent_message)
                    .map_err(|error| RpcError::business(format!("inject 失败: {error}")))?,
                other => {
                    return Err(RpcError::invalid_params(format!("未知 partition {other}")));
                }
            }
            // 空闲时立即开轮（busy 期间由活跃 driver 内循环接管）。
            if !busy.load(Ordering::SeqCst) && inbox.has_pending() {
                spawn_turn(runtime, done_tx, busy, goal_driver, plan_mode, Reporter::Stderr);
            }
            Ok(json!({ "message_id": format!("m{}", onion::session::epoch_millis()) }))
        })
    }

    fn wait(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let timeout_ms = params.get("timeout_ms").and_then(Value::as_u64);
        let busy = self.busy.clone();
        Box::pin(async move {
            let deadline = timeout_ms
                .map(|ms| tokio::time::Instant::now() + std::time::Duration::from_millis(ms));
            loop {
                if !busy.load(Ordering::SeqCst) {
                    return Ok(json!({ "idle": true }));
                }
                if let Some(deadline) = deadline {
                    if tokio::time::Instant::now() >= deadline {
                        return Ok(json!({ "idle": false }));
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
    }

    fn compact(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let busy = self.busy.clone();
        let compact_tx = self.compact_tx.clone();
        let listener = self.compaction_listener.clone();
        let session = self.runtime.session();
        Box::pin(async move {
            if busy.load(Ordering::SeqCst) {
                let _ = compact_tx.send(());
                return Ok(json!({ "scheduled": true }));
            }
            listener.compact_now(&session).await;
            Ok(json!({ "scheduled": false }))
        })
    }

    fn agent_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let active = self.active_agent.clone();
        let available = self.agent_catalog.ids();
        Box::pin(async move {
            let current = active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            Ok(json!({ "agent": current, "available": available }))
        })
    }

    fn agent_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let id = param_str(&params, "agent").map(str::to_string);
        let catalog = self.agent_catalog.clone();
        let tools = self.tools_handle.clone();
        let active = self.active_agent.clone();
        Box::pin(async move {
            let id = id.ok_or_else(|| RpcError::invalid_params("缺少 agent"))?;
            let Some(agent) = catalog.get(&id).cloned() else {
                return Err(RpcError::invalid_params(format!(
                    "未知 Agent {id}，可选：{}",
                    catalog.ids().join(", ")
                )));
            };
            tools.state().set_agent(agent.tools);
            *active.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = id.clone();
            Ok(json!({ "agent": id }))
        })
    }

    fn cwd_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let working_dir = self.working_dir.clone();
        Box::pin(async move {
            let dir = working_dir
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            Ok(json!({ "path": dir.display().to_string() }))
        })
    }

    fn cwd_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let path = param_str(&params, "path").map(str::to_string);
        let working_dir = self.working_dir.clone();
        Box::pin(async move {
            let path = path.ok_or_else(|| RpcError::invalid_params("缺少 path"))?;
            *working_dir.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                PathBuf::from(&path);
            Ok(json!({ "path": path }))
        })
    }

    fn approval_reply(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let approve = params.get("approve").and_then(Value::as_bool).unwrap_or(false);
        let pending = self.pending_approval.clone();
        Box::pin(async move {
            let reply = pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            match reply {
                Some(reply) => {
                    let decision = if approve {
                        ApprovalDecision::AllowedOnce
                    } else {
                        ApprovalDecision::Rejected
                    };
                    let _ = reply.send(decision);
                    Ok(json!({ "ok": true }))
                }
                None => Err(RpcError::business("当前无待审批请求")),
            }
        })
    }

    fn plan_review_reply(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let approve = params.get("approve").and_then(Value::as_bool).unwrap_or(false);
        let pending = self.pending_plan_review.clone();
        Box::pin(async move {
            let reply = pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            match reply {
                Some(reply) => {
                    let verdict = if approve {
                        PlanVerdict::Approve
                    } else {
                        PlanVerdict::KeepPlanning
                    };
                    let _ = reply.send(verdict);
                    Ok(json!({ "ok": true }))
                }
                None => Err(RpcError::business("当前无待 plan-review 请求")),
            }
        })
    }

    fn question_reply(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let answers = params.get("answers").cloned();
        let pending = self.pending_ask_user.clone();
        Box::pin(async move {
            let answers = answers.ok_or_else(|| RpcError::invalid_params("缺少 answers"))?;
            let items: Vec<AskUserAnswerItem> = serde_json::from_value(answers)
                .map_err(|error| RpcError::invalid_params(format!("answers 格式错误: {error}")))?;
            let reply = pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            match reply {
                Some(reply) => {
                    let _ = reply.send(AskUserAnswer { answers: items });
                    Ok(json!({ "ok": true }))
                }
                None => Err(RpcError::business("当前无待答问询")),
            }
        })
    }

    fn shutdown(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let runtime = self.runtime.clone();
        let shutdown_tx = self.shutdown_tx.clone();
        Box::pin(async move {
            runtime
                .end("rpc shutdown")
                .await
                .map_err(|error| RpcError::internal(error.to_string()))?;
            let tx = shutdown_tx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some(tx) = tx {
                let _ = tx.send(());
            }
            Ok(json!({ "ok": true }))
        })
    }

    fn initialize_extra(&self) -> Value {
        json!({ "session_id": self.session_id() })
    }
}

/// 事件转发：Runtime live 事件 → RPC 通知。
fn spawn_event_forwarder(runtime: Arc<Runtime>, out_tx: mpsc::UnboundedSender<Notification>) {
    let session_id = runtime.session().session_id().to_string();
    tokio::spawn(async move {
        let mut rx = runtime.subscribe();
        loop {
            let Ok(event) = rx.recv().await else { break };
            let notification = match event {
                LiveEvent::Durable(event) => {
                    let payload = serde_json::to_value(&event).unwrap_or(Value::Null);
                    notify::session_event(&session_id, "durable", &payload)
                }
                LiveEvent::SubagentStart { run_id, agent_id, name, depth, parent_session_id } => {
                    notify::subagent_started(&run_id, &agent_id, &name, depth, &parent_session_id)
                }
                LiveEvent::SubagentEnd {
                    run_id,
                    agent_id,
                    stop_reason,
                    last_assistant_message,
                    ..
                } => notify::subagent_finished(
                    &run_id,
                    &agent_id,
                    &stop_reason,
                    last_assistant_message.as_deref(),
                ),
                // 其余瞬时事件（状态迁移 / inbox / 流式帧）不进协议通知面。
                LiveEvent::StateChanged { .. }
                | LiveEvent::InboxInserted { .. }
                | LiveEvent::InboxClaimed { .. }
                | LiveEvent::AssistantStream(_) => continue,
            };
            if out_tx.send(notification).is_err() {
                break;
            }
        }
    });
}

/// 控制面循环：人机交互挂起 → 通知；inbox 唤醒 → 开轮。
fn spawn_control_loop(session: Arc<StdioSession>) {
    let (approval_rx, plan_review_rx, ask_user_rx, done_rx) = session.take_receivers();
    let (Some(mut approval_rx), Some(mut plan_review_rx), Some(mut ask_user_rx), Some(mut done_rx)) =
        (approval_rx, plan_review_rx, ask_user_rx, done_rx)
    else {
        eprintln!("error: 控制面接收端已被取走（重复启动）");
        return;
    };
    tokio::spawn(async move {
        let inbox = session.runtime.inbox();
        let session_id = session.session_id();
        loop {
            tokio::select! {
                request = approval_rx.recv() => {
                    let Some(ApprovalRequest { name, input, reply, .. }) = request else { break };
                    let summary = truncate(&input.to_string(), 80);
                    eprintln!("[onion-cli] ⏸ 待审批 {name}({summary}) — approval/reply");
                    *session.pending_approval.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(reply);
                    let _ = session.out_tx.send(notify::approval_requested(
                        &session_id,
                        &format!("approval-{}", onion::session::epoch_millis()),
                        &name,
                        &input,
                    ));
                }
                review = plan_review_rx.recv() => {
                    let Some(PlanReviewRequest { plan, reply }) = review else { break };
                    let summary = truncate(&plan, 80);
                    eprintln!("[onion-cli] ⏸ 待审批 exit_plan_mode（{summary}）— plan/review/reply");
                    *session.pending_plan_review.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(reply);
                    let _ = session.out_tx.send(notify::plan_review_requested(
                        &session_id,
                        &format!("plan-{}", onion::session::epoch_millis()),
                        &plan,
                    ));
                }
                ask = ask_user_rx.recv() => {
                    let Some(AskUserRequest { questions, reply, .. }) = ask else { break };
                    eprintln!("[onion-cli] ⏸ 待答复 ask_user_question（{} 问）— question/reply", questions.len());
                    *session.pending_ask_user.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(reply);
                    let payload = serde_json::to_value(&questions).unwrap_or(Value::Null);
                    let _ = session.out_tx.send(notify::question_requested(
                        &session_id,
                        &format!("question-{}", onion::session::epoch_millis()),
                        &payload,
                    ));
                }
                report = done_rx.recv() => {
                    let Some(report) = report else { break };
                    eprintln!(
                        "[onion-cli] [turn] t{} · {} steps · {}",
                        report.turn, report.steps, report.reason_label()
                    );
                }
                _ = inbox.notified() => {
                    if !session.busy.load(Ordering::SeqCst) && inbox.has_pending() {
                        spawn_turn(
                            session.runtime.clone(),
                            session.done_tx.clone(),
                            session.busy.clone(),
                            session.goal_driver.clone(),
                            session.plan_mode.clone(),
                            Reporter::Stderr,
                        );
                    }
                }
            }
        }
    });
}

/// 截断长文本（诊断输出用）。
fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() > limit {
        format!("{}…", text.chars().take(limit).collect::<String>())
    } else {
        text.to_string()
    }
}

#[cfg(test)]
#[path = "stdio_tests.rs"]
mod tests;
