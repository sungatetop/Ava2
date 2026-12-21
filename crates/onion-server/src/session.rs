//! 会话装配与驱动（onion-server 内部装配单元，蓝本 onion-sdk-server main.rs）。
//!
//! 与 stdio 蓝本的关键差异：多 session —— 每个 A2A context 一个独立
//! Runtime（隔离 prompts / 沙箱 / 工具面 / 审批 / inbox）。装配逻辑
//! `assemble_session` 与 kick 驱动 `spawn_turn` 与蓝本同源，事件经
//! `EventBus` 转发为 A2A Artifact，由 jsonrpc / router 层消费。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::RwLock;

use serde::Serialize;
use tokio::sync::broadcast;

use onion::compaction::listener::CompactionListener;
use onion::config::Config;
use onion::goal::driver::GoalRoundDriver;
use onion::goal::service::GoalService;
use onion::kernel::TurnReport;
use onion::llm::OpenAiSseLlm;
use onion::plan::service::PlanMode;
use onion::runtime::Runtime;
use onion::types::Usage;
use onion::session::LiveEvent;
use onion::tools::ToolRegistry;
use onion::schedule::service::ScheduleService;
use onion::schedule::storage::HostScheduleStore;
use onion::skill::registry::SkillRegistry;
use onion::listeners::ApprovalRequest;

use crate::a2a::{ContextId, TaskId};

/// 会话句柄：一个 session 对应一个 Runtime + 全部服务/通道（共享状态）。
pub(crate) struct SessionHandle {
    pub runtime: Arc<Runtime>,
    /// 事件扇出 + 待回填输入表（REST/A2A 共用）。
    pub channels: Arc<SessionChannels>,
    /// compaction `/compact` 信号发送端。
    pub compact_tx: mpsc::UnboundedSender<()>,
    /// compaction listener（空闲直驱 `compact_now`）。
    pub compaction_listener: Arc<CompactionListener>,
    /// 工具注册表（共享 ToolState，/agent 切换）。
    pub tools_handle: ToolRegistry,
    /// 当前 Agent id（/agent 查询与切换）。
    pub active_agent: Arc<tokio::sync::Mutex<String>>,
    /// 完整 Agent 目录（/agent 选择器：id �每列表 + 解析）。
    pub agent_catalog: onion::preset::AgentCatalog,
    /// goal 服务（REST goal 读面与动作）。
    pub goal_service: Arc<GoalService>,
    pub(crate) goal_driver: Arc<GoalRoundDriver>,
    pub(crate) plan_mode: Arc<PlanMode>,
    /// 轮次闸门（driver 唯一性 + 在飞计数 + 事件驱动等待）。
    pub gate: Arc<crate::turn_gate::TurnGate>,
    /// turn 完成通知。
    pub done_tx: mpsc::UnboundedSender<TurnReport>,
    /// 会话目录单一权威（REST 读面与全部工具共享）。
    pub session_cwd: Arc<onion::session_cwd::SessionCwd>,
    /// 运行期模型目标（kernel 与 llm 共享；REST /model 切换经 swap_current）。
    pub model_target: Arc<onion::model_target::ModelTargetRef>,
    /// 审批配置（ApprovalGate 共享句柄；REST /approval 切换写入口）。
    pub approval_config: Arc<RwLock<onion::approval::ApprovalConfig>>,
    /// 主 LLM 客户端（审批 `auto` 预设重建 LlmReviewer 复用）。
    pub llm: Arc<OpenAiSseLlm>,
    /// 技能注册表（REST 技能枚举）。
    pub skill_registry: Arc<std::sync::Mutex<SkillRegistry>>,
    /// 日程服务（REST 日程读面）。
    pub schedule_service: Arc<ScheduleService>,
    /// 后台作业注册表（REST 作业读面）。
    pub job_registry: Arc<onion_jobs::JobRegistry>,
    /// 本会话的作业归属。
    pub job_owner: onion_jobs::SessionId,
    /// MCP 桥接工具集共享句柄（resync/probe/reconcile 管理面 + 配置/注册名/状态查询）。
    pub mcp_bridge: Arc<onion::mcp_resources::McpBridgeToolSet>,
    /// MCP 资源 provider 服务（reconcile 时按期望配置增删 provider）。
    pub mcp_resources: Arc<onion::mcp_resources::McpResourceService>,
}

use tokio::sync::{mpsc, oneshot};

/// SSE 扇出容量（滞后订阅者收到 `Lagged` 后由客户端重连对齐）。
const CHANNEL_CAPACITY: usize = 512;
/// 已解答输入保留条数（重复回填幂等窗口）。
const RESOLVED_KEEP: usize = 64;

/// 进程内请求序号（`requestId` = `req-<epoch_ms>-<seq>`，进程内唯一）。
static REQUEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_request_id() -> String {
    format!(
        "req-{}-{}",
        onion::session::epoch_millis(),
        REQUEST_SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 会话事件帧（REST SSE `/v1/sessions/{id}/events` 的 `type` 标签）。
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum SessionNotice {
    /// 连接建立快照（durable 事件全量，便于重连对齐）。
    Snapshot {
        events: Vec<onion::session::SessionEvent>,
    },
    /// durable 事件（带落盘时间戳）。
    Durable {
        ts: u64,
        event: onion::session::SessionEvent,
    },
    /// live 瞬时事件（StateChanged / Inbox* / AssistantStream）。
    Live {
        event: LiveEvent,
    },
    /// 待审批。
    ApprovalRequested {
        #[serde(rename = "requestId")]
        request_id: String,
        tool: String,
        input: serde_json::Value,
        /// 审批来源标记（`sandbox-retry` = 沙箱拒绝后的越界执行申请；缺省 = 首次审批）。
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// 待 plan 裁决。
    PlanReviewRequested {
        #[serde(rename = "requestId")]
        request_id: String,
        plan: String,
    },
    /// 待人工问询。
    QuestionRequested {
        #[serde(rename = "requestId")]
        request_id: String,
        #[serde(rename = "callId")]
        call_id: String,
        questions: Vec<onion::ask_user::types::AskUserQuestion>,
    },
    /// 轮次结束。
    TurnReport {
        turn: u32,
        steps: u32,
        reason: String,
        /// 本轮各步 usage 累计（input/output/cache_*，snake_case 与 durable 事件一致）
        usage: Usage,
    },
    /// 会话关闭。
    SessionClosed {
        reason: String,
    },
    /// 待回填输入被批量撤回（会话中断 / 会话关闭）：前端据此撤下审批卡。
    InputsCancelled {
        #[serde(rename = "requestIds")]
        request_ids: Vec<String>,
        reason: String,
    },
}

impl SessionNotice {
    /// SSE `event:` 名（与 `type` 标签一致）。
    pub(crate) fn event_name(&self) -> &'static str {
        match self {
            Self::Snapshot { .. } => "snapshot",
            Self::Durable { .. } => "durable",
            Self::Live { .. } => "live",
            Self::ApprovalRequested { .. } => "approval_requested",
            Self::PlanReviewRequested { .. } => "plan_review_requested",
            Self::QuestionRequested { .. } => "question_requested",
            Self::TurnReport { .. } => "turn_report",
            Self::SessionClosed { .. } => "session_closed",
            Self::InputsCancelled { .. } => "inputs_cancelled",
        }
    }
}

/// 待回填输入的类别（含展示载荷）。
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum PendingKind {
    Approval {
        tool: String,
        input: serde_json::Value,
        /// 审批来源标记（`sandbox-retry` = 沙箱拒绝后的越界执行申请；缺省 = 首次审批）。
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    PlanReview {
        plan: String,
    },
    Question {
        #[serde(rename = "callId")]
        call_id: String,
        questions: Vec<onion::ask_user::types::AskUserQuestion>,
    },
}

impl PendingKind {
    /// 类别标签（日志 / 幂等记录）。
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Approval { .. } => "approval",
            Self::PlanReview { .. } => "plan_review",
            Self::Question { .. } => "question",
        }
    }

    /// 面向裁决方的人读摘要（A2A Task `status.message` 与跨实例确认请求正文）。
    pub(crate) fn summary(&self) -> String {
        match self {
            Self::Approval { tool, input, .. } => {
                format!("工具 `{tool}` 请求放行，输入：{input}")
            }
            Self::PlanReview { plan } => plan.clone(),
            Self::Question { call_id, questions } => format!(
                "callId={call_id}\n{}",
                serde_json::to_string(questions).unwrap_or_default()
            ),
        }
    }
}

/// 待回填输入的一次性答复通道。
pub(crate) enum ReplySender {
    Approval(oneshot::Sender<onion::approval::ApprovalDecision>),
    PlanReview(oneshot::Sender<onion::plan::service::PlanVerdict>),
    Question(oneshot::Sender<onion::ask_user::types::AskUserAnswer>),
}

/// 待回填输入记录。
pub(crate) struct PendingInput {
    pub id: String,
    pub kind: PendingKind,
    pub created_at_ms: u64,
    pub reply: ReplySender,
}

/// 已解答输入（幂等窗口：记录原始决定）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedInput {
    pub id: String,
    pub decision: String,
}

/// 回填错误（404 / 409）。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ResolveError {
    NotFound,
    AlreadyResolved,
}

/// 轮次摘要（`GET /v1/sessions/{id}` 的 lastTurn）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnSummary {
    pub turn: u32,
    pub steps: u32,
    pub reason: String,
    /// 本轮各步 usage 累计
    pub usage: Usage,
}

/// 会话级事件扇出 + 待回填输入表 + 最近轮次摘要。
pub(crate) struct SessionChannels {
    pub interactive: bool,
    events: broadcast::Sender<SessionNotice>,
    pending: std::sync::Mutex<HashMap<String, PendingInput>>,
    resolved: std::sync::Mutex<Vec<ResolvedInput>>,
    last_report: std::sync::Mutex<Option<TurnSummary>>,
}

impl SessionChannels {
    fn new(interactive: bool) -> Self {
        let (events, _rx) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            interactive,
            events,
            pending: std::sync::Mutex::new(HashMap::new()),
            resolved: std::sync::Mutex::new(Vec::new()),
            last_report: std::sync::Mutex::new(None),
        }
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<SessionNotice> {
        self.events.subscribe()
    }

    pub(crate) fn notice(&self, notice: SessionNotice) {
        let _ = self.events.send(notice);
    }

    /// 登记待回填输入，返回服务端 `requestId`。
    pub(crate) fn push(&self, kind: PendingKind, reply: ReplySender) -> String {
        let id = next_request_id();
        let input = PendingInput {
            id: id.clone(),
            kind,
            created_at_ms: onion::session::epoch_millis(),
            reply,
        };
        lock(&self.pending).insert(id.clone(), input);
        id
    }

    /// 取走待回填输入；重复回填返回 `AlreadyResolved`，未知 id 返回 `NotFound`。
    pub(crate) fn resolve(&self, id: &str, decision: &str) -> Result<PendingInput, ResolveError> {
        let mut pending = lock(&self.pending);
        if let Some(input) = pending.remove(id) {
            drop(pending);
            let mut resolved = lock(&self.resolved);
            resolved.push(ResolvedInput {
                id: id.to_string(),
                decision: decision.to_string(),
            });
            if resolved.len() > RESOLVED_KEEP {
                let excess = resolved.len() - RESOLVED_KEEP;
                resolved.drain(..excess);
            }
            return Ok(input);
        }
        drop(pending);
        if lock(&self.resolved).iter().any(|item| item.id == id) {
            return Err(ResolveError::AlreadyResolved);
        }
        Err(ResolveError::NotFound)
    }

    /// 已解答输入的原始决定（重复回填的 409 消息）。
    pub(crate) fn resolved_decision(&self, id: &str) -> Option<String> {
        lock(&self.resolved)
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.decision.clone())
    }

    /// 中止全部待回填输入（会话中断 / 会话关闭）：drop 一次性答复端，等待端 recv Err →
    /// 内核按 `cancelled` 结局落审计。
    /// 返回被中止的请求 id；这些 id 一并进入已解答窗口（后续回填返回 409）。
    pub(crate) fn cancel_all(&self, decision: &str) -> Vec<String> {
        let mut pending = lock(&self.pending);
        if pending.is_empty() {
            return Vec::new();
        }
        let cancelled: Vec<PendingInput> = pending.drain().map(|(_, input)| input).collect();
        drop(pending);
        let mut resolved = lock(&self.resolved);
        let mut ids = Vec::with_capacity(cancelled.len());
        for input in cancelled {
            ids.push(input.id.clone());
            resolved.push(ResolvedInput { id: input.id, decision: decision.to_string() });
            drop(input.reply);
        }
        if resolved.len() > RESOLVED_KEEP {
            let excess = resolved.len() - RESOLVED_KEEP;
            resolved.drain(..excess);
        }
        ids
    }

    /// 改写已解答记录的决定字面值（回填未送达时纠正为 `cancelled`）。
    pub(crate) fn override_decision(&self, id: &str, decision: &str) {
        if let Some(item) = lock(&self.resolved).iter_mut().find(|item| item.id == id) {
            item.decision = decision.to_string();
        }
    }

    /// 待回填列表（`requestId` + 类别 + 登记时间）。
    pub(crate) fn pending_views(&self) -> Vec<(String, PendingKind, u64)> {
        let pending = lock(&self.pending);
        let mut views: Vec<(String, PendingKind, u64)> = pending
            .values()
            .map(|input| (input.id.clone(), input.kind.clone(), input.created_at_ms))
            .collect();
        views.sort_by(|a, b| a.0.cmp(&b.0));
        views
    }

    pub(crate) fn set_last_report(&self, summary: TurnSummary) {
        *lock(&self.last_report) = Some(summary);
    }

    pub(crate) fn last_report(&self) -> Option<TurnSummary> {
        lock(&self.last_report).clone()
    }
}

/// 服务端会话：id + handle + 事件总线 + A2A task 状态。
pub(crate) struct ServerSession {
    /// onion 会话 id（= A2A context_id）。
    pub id: String,
    pub handle: Arc<SessionHandle>,
    pub channels: Arc<SessionChannels>,
    /// 是否有人工输入通道（A2A 会话固定 false）。
    pub interactive: bool,
    /// 会话权限根：装配期固定，`cd` 不可越根。
    pub root: PathBuf,
    /// 该根的会话落盘容器（`<data_home>/sessions/<normalized-cwd>/`）。
    pub sessions_dir: PathBuf,
    pub created_at_ms: u64,
    /// 上下文预算（`Config::context_window_tokens`，装配期固定）：占比展示的分母。
    pub context_window_tokens: u64,
    /// task_id → Task（服务端持有状态机：submitted → working → completed）。
    pub tasks: tokio::sync::Mutex<HashMap<TaskId, TaskRecord>>,
    /// push notification 配置（url/token/authentication）。
    pub push_config: tokio::sync::Mutex<Option<crate::a2a::PushNotificationConfig>>,
    /// 发起方回传地址（`message.metadata.reportTo`，A2A 委派时透传落库；跨实例
    /// 审批桥按它路由）。与 `spawn_session_loops` 共享同一槽位。
    pub report_to: Arc<tokio::sync::Mutex<Option<serde_json::Value>>>,
    /// 本会话最近一次投递的 task id（跨实例确认请求携带，`tasks/provideInput` 反查）。
    pub current_task: Arc<tokio::sync::Mutex<Option<TaskId>>>,
}

/// 服务端 Task 记录（状态机：submitted → working → completed/failed）。
#[derive(Clone, Debug)]
pub(crate) struct TaskRecord {
    pub id: TaskId,
    pub context_id: ContextId,
    pub state: crate::a2a::TaskState,
    /// 任务历史（Message 序列）。
    pub history: Vec<crate::a2a::Message>,
    /// 产出物（Artifact 序列）。
    pub artifacts: Vec<crate::a2a::Artifact>,
    /// `input-required` 时的状态消息（携带 `confirmRequest` 元数据）。
    pub status_message: Option<crate::a2a::Message>,
}

/// 会话注册表：session_id → ServerSession（共享装配参数）。
#[derive(Clone)]
pub(crate) struct SessionRegistry {
    inner: Arc<RegistryInner>,
}

struct RegistryInner {
    /// session_id → 槽位。装配在锁外进行（MCP 发现会 spawn 子进程），锁内只占位判重。
    sessions: tokio::sync::Mutex<HashMap<String, Slot>>,
    config: Config,
    /// 兜底工作目录（`ONION_SERVER_WORKSPACE`）：
    /// 会话未显式给 `cwd` 时用它。
    workspace_root: PathBuf,
    /// 兜底工作目录对应的会话落盘容器。
    default_sessions_dir: PathBuf,
    /// 跨实例审批桥（peers 表 + 自身 URL + mesh 令牌）。
    bridge: Arc<crate::bridge::Bridge>,
    /// 日程存储（进程级单例：同一 `tasks.jsonl` 只允许一个内存投影）。
    schedule_store: Arc<HostScheduleStore>,
}

/// 会话槽：装配中为 `Pending`（装配完成后 `send` 唤醒等待者），完成后为 `Ready`。
///
/// `Pending` 用 `watch` 而非 `Notify`：`watch::Receiver::changed` 记录版本号，
/// 「装配完成」与「开始等待」之间不存在丢唤醒窗口；`Notify::notify_waiters`
/// 只唤醒已注册的等待者，会出现等待者永久阻塞。
enum Slot {
    Pending(Arc<tokio::sync::watch::Sender<()>>),
    Ready(Arc<ServerSession>),
}

impl Slot {
    fn ready_session(&self) -> Option<Arc<ServerSession>> {
        match self {
            Self::Ready(session) => Some(session.clone()),
            Self::Pending(_) => None,
        }
    }
}

/// 装配产出、尚未接入会话循环的四个输入通道。
struct SessionLoops {
    approval_rx: mpsc::UnboundedReceiver<ApprovalRequest>,
    plan_review_rx: mpsc::UnboundedReceiver<onion::plan::service::PlanReviewRequest>,
    question_rx: mpsc::UnboundedReceiver<onion::ask_user::service::AskUserRequest>,
    done_rx: mpsc::UnboundedReceiver<TurnReport>,
}

impl SessionRegistry {
    pub(crate) fn new(
        config: Config,
        workspace_root: PathBuf,
        default_sessions_dir: PathBuf,
        bridge: Arc<crate::bridge::Bridge>,
    ) -> Self {
        Self {
            inner: Arc::new(RegistryInner {
                sessions: tokio::sync::Mutex::new(HashMap::new()),
                config,
                workspace_root,
                default_sessions_dir,
                bridge,
                schedule_store: Arc::new(
                    HostScheduleStore::open(&onion::paths::data_home())
                        .unwrap_or_else(|e| panic!("schedule 存储打开失败: {e}")),
                ),
            }),
        }
    }

    /// 兜底工作目录（`ONION_SERVER_WORKSPACE`）：会话未显式给 `cwd` 时用它。
    pub(crate) fn workspace_root(&self) -> &PathBuf {
        &self.inner.workspace_root
    }

    /// 日程存储（进程级单例）：全局任务面（调度循环 + REST）与会话内
    /// `schedule_create` 共用同一 `tasks.jsonl` 内存投影。
    pub(crate) fn schedule_store(&self) -> Arc<HostScheduleStore> {
        self.inner.schedule_store.clone()
    }

    /// 兜底工作目录对应的会话落盘容器。
    pub(crate) fn default_sessions_dir(&self) -> &PathBuf {
        &self.inner.default_sessions_dir
    }

    /// 会话容器根（`<data_home>/sessions`）：由兜底容器反推，避免运行期再读
    /// `data_home()`（进程环境可能与装配期不一致）。
    pub(crate) fn sessions_root(&self) -> PathBuf {
        self.inner
            .default_sessions_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.inner.default_sessions_dir.clone())
    }

    /// 工作目录 → 该目录专属的会话落盘容器。
    pub(crate) fn sessions_dir_for(&self, root: &Path) -> PathBuf {
        self.sessions_root().join(onion::paths::normalize_cwd(root))
    }

    /// 会话 `cwd` → 权限根（`session.cwd ?? workspaceRoot`）。
    ///
    /// `None` / 空白 = 兜底工作目录；显式值必须是**已存在的绝对路径**（不做
    /// 隐式建目录），否则 `InvalidInput`。保留调用方拼写、不做 `canonicalize`
    ///（Windows 的 `\\?\` 前缀会污染落盘容器名）。
    fn resolve_root(&self, cwd: Option<&str>) -> std::io::Result<PathBuf> {
        let Some(raw) = cwd.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(self.inner.workspace_root.clone());
        };
        let path = Path::new(raw);
        if !path.is_absolute() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("cwd must be an absolute path: {raw}"),
            ));
        }
        if !path.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("cwd is not an existing directory: {raw}"),
            ));
        }
        Ok(path.to_path_buf())
    }

    /// 创建会话（同 id 已存在则返回既有会话）：显式 id 或 `onion-<epoch_ms>`。
    pub(crate) async fn create(
        &self,
        session_id: Option<String>,
        agent_id: Option<String>,
        interactive: bool,
        cwd: Option<String>,
    ) -> std::io::Result<Arc<ServerSession>> {
        let id = session_id.unwrap_or_else(onion::session::fresh_session_id);
        let root = self.resolve_root(cwd.as_deref())?;
        let sessions_dir = self.sessions_dir_for(&root);
        write_workspace_marker(&sessions_dir, &root);
        let assembled = self
            .get_or_assemble(
                id.clone(),
                agent_id,
                interactive,
                onion::session::epoch_millis(),
                root,
                sessions_dir,
            )
            .await?;
        assembled.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, format!("会话 {id} 未能装配"))
        })
    }

    /// 打开会话：live 内存会话优先，未在内存但已落盘的历史会话按需恢复
    /// （进程重启后回放日志重建内存状态）。
    ///
    /// live 优先：内存中已就绪的会话不依赖落盘日志仍然存在（日志可能被
    /// 外部清理，磁盘 `locate` 失败不应把 live 会话误判为不存在）。
    ///
    /// 先查兜底工作目录的容器，再扫 `<data_home>/sessions/*` 全项目枚举定位
    ///（会话 id 在实例内全局唯一）。
    ///
    /// `Ok(None)` = 内存与磁盘皆无该会话；`Err` = 恢复装配失败。
    pub(crate) async fn open(
        &self,
        session_id: &str,
        interactive: bool,
    ) -> std::io::Result<Option<Arc<ServerSession>>> {
        // live 命中即返回；`Pending` 不在此处理，交给下方 `get_or_assemble`
        // 的占位等待逻辑（装配完成后由同一入口返回）。
        {
            let sessions = self.inner.sessions.lock().await;
            if let Some(Slot::Ready(session)) = sessions.get(session_id) {
                return Ok(Some(session.clone()));
            }
        }
        let Some((sessions_dir, created_at_ms)) = self.locate(session_id) else {
            return Ok(None);
        };
        let root = self.root_for_sessions_dir(&sessions_dir);
        // `locate` 已确认磁盘存在，故按「可装配」处理（`create_if_missing=false`
        // 会让冷会话永远返回 None）。
        self.get_or_assemble(
            session_id.to_string(),
            None,
            interactive,
            created_at_ms,
            root,
            sessions_dir,
        )
        .await
    }

    /// 定位会话落盘容器：兜底容器优先，其次扫 `<data_home>/sessions/*`。
    fn locate(&self, session_id: &str) -> Option<(PathBuf, u64)> {
        if let Some(ms) = stored_session_ms(&self.inner.default_sessions_dir, session_id) {
            return Some((self.inner.default_sessions_dir.clone(), ms));
        }
        let sessions_root = self.sessions_root();
        let entries = std::fs::read_dir(&sessions_root).ok()?;
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            if let Some(ms) = stored_session_ms(&dir, session_id) {
                return Some((dir, ms));
            }
        }
        None
    }

    /// 落盘容器 → 权限根：兜底容器用兜底根；其余容器读创建期写入的
    /// `<container>/cwd` 标记（见 [`write_workspace_marker`]）。
    fn root_for_sessions_dir(&self, sessions_dir: &Path) -> PathBuf {
        container_root(
            sessions_dir,
            &self.inner.default_sessions_dir,
            &self.inner.workspace_root,
        )
    }

    /// 两段式取会话：锁内占位判重，锁外装配（MCP 发现会 spawn 子进程），回锁替换。
    ///
    /// 调用方负责先确认「该装配」（`create` 直接装配；`open` 先经 [`Self::locate`]
    /// 确认磁盘存在），因此这里不再区分 create / open。
    #[allow(clippy::too_many_arguments)]
    async fn get_or_assemble(
        &self,
        id: String,
        agent_id: Option<String>,
        interactive: bool,
        created_at_ms: u64,
        root: PathBuf,
        sessions_dir: PathBuf,
    ) -> std::io::Result<Option<Arc<ServerSession>>> {
        // 抢到占位的一方负责装配；其余等待者订阅同一 `watch`，被唤醒后回读槽位
        // （`watch` 记录版本号，「完成」与「开始等待」之间无丢唤醒窗口）。
        let notify = loop {
            let pending = {
                let mut sessions = self.inner.sessions.lock().await;
                match sessions.get(&id) {
                    Some(Slot::Ready(session)) => return Ok(Some(session.clone())),
                    Some(Slot::Pending(notify)) => Some(notify.subscribe()),
                    None => {
                        let (tx, _rx) = tokio::sync::watch::channel(());
                        let notify = Arc::new(tx);
                        sessions.insert(id.clone(), Slot::Pending(notify.clone()));
                        break notify;
                    }
                }
            };
            if let Some(mut rx) = pending {
                rx.changed().await.ok();
            }
        };
        // 锁外装配：慢 MCP server 不再阻塞其他会话的创建。
        let assembled = self.assemble(id.clone(), agent_id, interactive, created_at_ms, root, sessions_dir);
        let (session, loops) = match assembled {
            Ok(assembled) => assembled,
            Err(error) => {
                let mut sessions = self.inner.sessions.lock().await;
                sessions.remove(&id);
                drop(sessions);
                // 占位已撤销：广播唤醒等待者，让它们重新参与占位。
                // `send_replace` 不返回 Result：此处无接收者也是合法的（等待者可能已先离开）。
                notify.send_replace(());
                return Err(error);
            }
        };
        // 回锁替换占位并起会话循环（循环启动必须只做一次，故在替换后执行）。
        let mut sessions = self.inner.sessions.lock().await;
        sessions.insert(id.clone(), Slot::Ready(session.clone()));
        drop(sessions);
        notify.send_replace(());
        self.start_loops(&session, loops);
        Ok(Some(session))
    }

    /// 装配会话（不触碰 `sessions` 锁）：返回会话与尚未启动的四个 receiver。
    #[allow(clippy::type_complexity)]
    fn assemble(
        &self,
        id: String,
        agent_id: Option<String>,
        interactive: bool,
        created_at_ms: u64,
        root: PathBuf,
        sessions_dir: PathBuf,
    ) -> std::io::Result<(Arc<ServerSession>, SessionLoops)> {
        let (handle, approval_rx, plan_review_rx, question_rx, done_rx) = assemble_session(
            self.inner.config.clone(),
            sessions_dir.clone(),
            root.clone(),
            self.inner.schedule_store.clone(),
            id.clone(),
            agent_id,
            interactive,
        )?;
        let channels = handle.channels.clone();
        let session = Arc::new(ServerSession {
            id,
            handle,
            channels,
            interactive,
            root,
            sessions_dir,
            created_at_ms,
            context_window_tokens: self.inner.config.context_window_tokens,
            tasks: tokio::sync::Mutex::new(HashMap::new()),
            push_config: tokio::sync::Mutex::new(None),
            report_to: Arc::new(tokio::sync::Mutex::new(None)),
            current_task: Arc::new(tokio::sync::Mutex::new(None)),
        });
        let loops = SessionLoops {
            approval_rx,
            plan_review_rx,
            question_rx,
            done_rx,
        };
        Ok((session, loops))
    }

    /// 起会话的事件/审批/轮次循环（每个会话只调用一次）。
    fn start_loops(&self, session: &Arc<ServerSession>, loops: SessionLoops) {
        spawn_session_loops(
            session.channels.clone(),
            self.inner.bridge.clone(),
            session.report_to.clone(),
            session.current_task.clone(),
            session.handle.runtime.subscribe(),
            loops.approval_rx,
            loops.plan_review_rx,
            loops.question_rx,
            loops.done_rx,
            session.handle.clone(),
        );
    }

    /// A2A 入口：context_id 即 session_id，固定 `interactive=false`，落兜底工作目录。
    pub(crate) async fn get_or_create(
        &self,
        context_id: &ContextId,
    ) -> std::io::Result<Arc<ServerSession>> {
        self.create(Some(context_id.as_str().to_string()), None, false, None)
            .await
    }

    pub(crate) async fn remove(&self, session_id: &str) -> Option<Arc<ServerSession>> {
        self.inner
            .sessions
            .lock()
            .await
            .remove(session_id)
            .and_then(|slot| slot.ready_session())
    }

    /// 全量 live session 快照（装配中的会话不返回）。
    pub(crate) async fn all(&self) -> Vec<Arc<ServerSession>> {
        self.inner
            .sessions
            .lock()
            .await
            .values()
            .filter_map(Slot::ready_session)
            .collect()
    }
}

/// 历史会话日志文件的修改时间（毫秒）：`None` = 磁盘上没有该会话（同
/// [`onion::session::list_sessions`] 的「目录 + 当前版本日志」判定）。
fn stored_session_ms(sessions_dir: &std::path::Path, session_id: &str) -> Option<u64> {
    let path = onion::paths::session_log_file(&onion::paths::session_dir(sessions_dir, session_id));
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_millis() as u64)
}

/// 构造审批配置（部署侧装配点）：`auto` 预设升级为 LLM 复审裁决者。
pub(crate) fn build_approval_config(
    preset_name: &str,
    llm: &Arc<OpenAiSseLlm>,
    model: &str,
) -> onion::approval::ApprovalConfig {
    let mut config = onion::approval::ApprovalConfig::for_preset(preset_name);
    if config.preset.name == "auto" {
        config.reviewer = Some(Arc::new(onion::approval::LlmReviewer::new(llm.clone(), model)));
    }
    config
}

/// 装配一个 Runtime + 全部 listener + 服务，返回 (共享 handle, 四个输入通道 receiver)。
///
/// 装配本体在 `onion-runtime`（唯一权威）：本函数只做「server 侧宿主能力注入 +
/// 句柄包装」，不再维护第二份工具 / listener 注册逻辑。
#[allow(clippy::type_complexity)]
pub(crate) fn assemble_session(
    config: Config,
    sessions_dir: PathBuf,
    root: PathBuf,
    schedule_store: Arc<HostScheduleStore>,
    session_id: String,
    agent_id: Option<String>,
    interactive: bool,
) -> std::io::Result<(
    Arc<SessionHandle>,
    mpsc::UnboundedReceiver<ApprovalRequest>,
    mpsc::UnboundedReceiver<onion::plan::service::PlanReviewRequest>,
    mpsc::UnboundedReceiver<onion::ask_user::service::AskUserRequest>,
    mpsc::UnboundedReceiver<TurnReport>,
)> {
    // App 贡献（技能 provider / MCP server / hooks）经宿主能力注入统一装配。
    let host = Arc::new(ServerHost::load());
    let assembled = onion_runtime::assemble_session(
        onion_runtime::AssemblyOptions::new(&root, &config, onion_runtime::FrontDoor::Server)
            .with_resume(Some(session_id.as_str()))
            .with_a2a(true)
            .with_agent(agent_id.as_deref())
            .with_schedule_store(schedule_store)
            .with_interactive(interactive)
            .with_sessions_dir(Some(sessions_dir.as_path()))
            .with_host(host),
    )?;
    for note in &assembled.notes {
        eprintln!("[onion-server] {note}");
    }
    eprintln!("[onion-server] 会话日志目录：{}", sessions_dir.display());

    let onion_runtime::Assembled {
        runtime,
        tools_handle,
        goal_service,
        goal_driver,
        plan_mode,
        subagent_runtime,
        approval_config,
        model_target,
        approval_rx,
        plan_review_rx,
        ask_user_rx,
        compaction_listener,
        compact_tx,
        done_tx,
        done_rx,
        active_agent,
        agent_catalog,
        session_cwd,
        skill_registry,
        schedule_service,
        job_registry,
        mcp_bridge,
        mcp_resources,
        llm,
        background,
        ..
    } = assembled;

    let gate = Arc::new(crate::turn_gate::TurnGate::new());
    let channels = Arc::new(SessionChannels::new(interactive));
    let job_owner = onion_jobs::SessionId(runtime.session().session_id().to_string());

    let handle = Arc::new(SessionHandle {
        runtime,
        channels,
        compact_tx,
        compaction_listener,
        tools_handle,
        goal_service,
        goal_driver,
        plan_mode,
        gate,
        done_tx,
        active_agent: Arc::new(tokio::sync::Mutex::new(active_agent)),
        agent_catalog,
        session_cwd,
        model_target,
        approval_config,
        llm,
        skill_registry,
        schedule_service,
        job_registry,
        job_owner,
        mcp_bridge,
        mcp_resources,
    });
    // 父会话唤醒回调：子代理 settle 回投 relay/notice 后立即驱动父会话消费，
    // 避免父会话 idle 时回投滞留到下一次用户输入。
    //
    // 用 Weak 断开 `SessionHandle → SubagentRuntime → wake → SessionHandle` 的循环引用，
    // 会话销毁后回调自动失效。重复唤起由 `TurnGate::try_acquire_driver` 丢弃。
    {
        let weak = Arc::downgrade(&handle);
        subagent_runtime.set_parent_wake(Arc::new(move || {
            if let Some(handle) = weak.upgrade() {
                spawn_turn(&handle);
            }
        }));
    }
    // 投递分区选择：
    // settle 时刻据此判定父会话是否还有在飞/排队的轮次——空闲则落 next-turn 排队，
    // 运行中则落 next-step 插队。同样用 Weak 断开循环引用。
    {
        let weak = Arc::downgrade(&handle);
        subagent_runtime.set_parent_idle(Arc::new(move || {
            weak.upgrade().is_some_and(|handle| !handle.gate.is_busy())
        }));
    }
    // 后台任务唤醒回调 + 忙闲探测：完成通知按会话状态分流（对齐 dsh
    // `tool-jobs` 与本地 subagent 的 `parent_idle`）——会话空闲 → followup
    // 开**新轮**并唤醒；会话运行中 → inject 交给**当前轮**的下一步。
    //
    // 后台任务本身不阻塞当前轮（Agent 在 `run_in_background` 处立即拿回
    // 控制权）；一律走 next-turn 会让正在跑的轮次永远等不到这条结果，只能
    // 结束后再开一轮。同样用 Weak 断开循环引用，重复唤起由
    // `TurnGate::try_acquire_driver` 丢弃。
    {
        let weak = Arc::downgrade(&handle);
        background.set_wake(Arc::new(move || {
            if let Some(handle) = weak.upgrade() {
                spawn_turn(&handle);
            }
        }));
    }
    {
        let weak = Arc::downgrade(&handle);
        background.set_idle(Arc::new(move || {
            weak.upgrade().is_some_and(|handle| !handle.gate.is_busy())
        }));
    }
    Ok((
        handle,
        approval_rx,
        plan_review_rx,
        ask_user_rx,
        done_rx,
    ))
}

/// server 侧宿主能力：把 App 贡献（技能 provider / MCP server / hooks）注入统一装配。
struct ServerHost {
    contributions: crate::app_contrib::AppContributions,
}

impl ServerHost {
    /// 读取已启用 App 的能力贡献（非法项记入 notes，由装配侧打日志）。
    fn load() -> Self {
        let contributions = crate::app_contrib::load();
        for note in &contributions.notes {
            eprintln!("[onion-server] App 贡献: {note}");
        }
        Self { contributions }
    }
}

impl onion_runtime::HostCapabilities for ServerHost {
    fn skill_providers(&self) -> Vec<Arc<dyn onion::skill::registry::SkillProvider>> {
        self.contributions.skills.clone()
    }

    fn mcp_servers(&self) -> Vec<onion::mcp_resources::McpServerConfig> {
        self.contributions.mcp.clone()
    }

    fn hooks_config(&self, root: &Path) -> Option<serde_json::Value> {
        self.contributions.hooks_config(root)
    }
}

/// 常驻 kick 驱动（对齐 CLI `spawn_turn`）：
/// 以空轮启动，由 kernel 内部 `claim_open()`/`drain_next_step()` 消费 inbox 排队
/// 消息。所有外部输入统一经 inbox 投递，由本驱动（或主循环 select 的
/// inbox.notified() 分支）开轮，无带 input 直驱。
///
/// driver 唯一性由 `TurnGate` 的 CAS 保证：抢不到说明已有 driver 在消费 inbox，
/// 直接返回（只在 idle 时起 driver）。
pub(crate) fn spawn_turn(handle: &Arc<SessionHandle>) {
    if !handle.gate.try_acquire_driver() {
        return;
    }
    let handle = handle.clone();
    let runtime = handle.runtime.clone();
    let done = handle.done_tx.clone();
    let gate = handle.gate.clone();
    let channels = handle.channels.clone();
    let goal_driver = handle.goal_driver.clone();
    let plan_mode = handle.plan_mode.clone();
    tokio::spawn(async move {
        loop {
            // Ok(None) = 无轮可开（空输入且无排队消息，正常空转）；Err = 状态机
            // 拒绝开轮，必须给 stderr 反馈，否则 spawn 静默死亡、等待者悬挂。
            let report = match runtime.run(Vec::new()).await {
                Ok(Some(report)) => report,
                Ok(None) => break,
                Err(error) => {
                    eprintln!("[onion-server] turn 启动失败：{error}");
                    break;
                }
            };
            // 先把本轮摘要落到 `last_report`，再推进闸门：`wait=true` 的 HTTP
            // 请求在 `complete_one()` 唤醒后立刻读摘要，若等异步 `done` 消费者
            // 写入会读到上一轮（或 `None`）。
            channels.set_last_report(TurnSummary {
                turn: report.turn,
                steps: report.steps,
                reason: report.reason_label(),
                usage: report.usage,
            });
            // 本轮完成：推进计数并在追平时唤醒 `wait=true` 等待者。
            gate.complete_one();
            if matches!(report.reason, onion::kernel::TurnEndReason::MaxTokens)
                && goal_driver.disarm()
            {
                eprintln!("[onion-server] goal 因 max-tokens 结束已 disarm");
            }
            plan_mode.flush_pending();
            let turn = report.turn;
            // 每轮结束尝试命名（幂等：已有标题即跳过），不阻塞闸门与下一轮。
            crate::title::spawn_auto_title(handle.clone());
            if done.send(report).is_err() {
                break;
            }
            if runtime.inbox().has_next_turn() {
                eprintln!("[onion-server] next-turn 有排队消息，开新一轮 t{}", turn + 1);
                continue;
            }
            if runtime.inbox().has_next_step() && runtime.inbox().take_wakeup() {
                eprintln!("[onion-server] next-step 有引导消息，开新一轮 t{}", turn + 1);
                continue;
            }
            // goal 自动续轮。
            if goal_driver.should_continue() {
                if let Some(continuation) = goal_driver.continuation_input() {
                    eprintln!("[onion-server] goal 自动续轮，开新一轮 t{}", turn + 1);
                    goal_driver.service_enter();
                    // CAS 预留 round（attempt 身份 = 烘焙进消息的轮号）。
                    if goal_driver.record_round(continuation.round).is_err() {
                        goal_driver.service_exit();
                        break;
                    }
                    if runtime.inbox().followup(continuation.message).is_err() {
                        goal_driver.service_exit();
                        break;
                    }
                    continue;
                }
            }
            break;
        }
        goal_driver.service_exit();
        // 收尾兜底：收敛瞬间若 inbox 仍有排队消息，释放 driver 后重抢，防
        // 「队列有 pending 但无人开轮」。
        if runtime.inbox().has_pending() {
            gate.release_driver();
            spawn_turn(&handle);
            return;
        }
        // 无排队：追平计数并唤醒等待者（防 `wait=true` 悬挂），再释放 driver。
        gate.drain_remaining();
        gate.release_driver();
    });
}

/// 非交互会话的确认请求路由：有 `reportTo` 且对端在 peers 表才算「有委派方」。
async fn route_for(
    channels: &SessionChannels,
    bridge: &crate::bridge::Bridge,
    report_to: &tokio::sync::Mutex<Option<serde_json::Value>>,
) -> Option<crate::bridge::Route> {
    if channels.interactive {
        return None;
    }
    let target = report_to.lock().await.clone();
    bridge.route(target.as_ref())
}

/// 直推确认请求到委派方裁决会话（携带本会话最近一次 task id）。
async fn push_confirm(
    bridge: &crate::bridge::Bridge,
    route: &crate::bridge::Route,
    current_task: &tokio::sync::Mutex<Option<TaskId>>,
    request_id: &str,
    kind: &PendingKind,
) {
    let Some(task_id) = current_task.lock().await.clone() else {
        eprintln!("[onion-server] 确认请求未推送：会话无在飞 task");
        return;
    };
    bridge.push_confirm(route, task_id.as_str(), request_id, kind);
}

/// 会话循环：审批 / plan-review / 问询 / turn 完成 / live 事件 → 会话帧扇出。
///
/// `interactive=false`（A2A 会话）：工具执行实例内自动放行；`plan-review` /
/// `ask-user` 若有 `reportTo` 且对端在 peers 表，则登记待回填并直推委派方裁决，
/// 否则保持原 fail-closed（plan KeepPlanning / 自动答复）。
/// `interactive=true`（REST 会话）把请求挂到待回填表，等 REST 端点回填。
pub(crate) fn spawn_session_loops(
    channels: Arc<SessionChannels>,
    bridge: Arc<crate::bridge::Bridge>,
    report_to: Arc<tokio::sync::Mutex<Option<serde_json::Value>>>,
    current_task: Arc<tokio::sync::Mutex<Option<TaskId>>>,
    mut live_rx: broadcast::Receiver<LiveEvent>,
    mut approval_rx: mpsc::UnboundedReceiver<ApprovalRequest>,
    mut plan_review_rx: mpsc::UnboundedReceiver<onion::plan::service::PlanReviewRequest>,
    mut question_rx: mpsc::UnboundedReceiver<onion::ask_user::service::AskUserRequest>,
    mut done_rx: mpsc::UnboundedReceiver<TurnReport>,
    handle: Arc<SessionHandle>,
) {
    // 审批请求。
    {
        let channels = channels.clone();
        tokio::spawn(async move {
            while let Some(request) = approval_rx.recv().await {
                if !channels.interactive {
                    // 工具执行在实例内自动放行（范围收窄：跨实例只推人机交互项）。
                    eprintln!(
                        "[onion-server] ⏸ 待审批 {} — 非交互会话，实例内自动放行",
                        request.name
                    );
                    let _ = request.reply.send(onion::approval::ApprovalDecision::AllowedOnce);
                    continue;
                }
                let (tx, rx) = oneshot::channel();
                let kind = PendingKind::Approval {
                    tool: request.name.clone(),
                    input: request.input.clone(),
                    reason: request.reason.clone(),
                };
                let request_id = channels.push(kind, ReplySender::Approval(tx));
                channels.notice(SessionNotice::ApprovalRequested {
                    request_id,
                    tool: request.name.clone(),
                    input: request.input.clone(),
                    reason: request.reason.clone(),
                });
                let reply = request.reply;
                tokio::spawn(async move {
                    if let Ok(decision) = rx.await {
                        let _ = reply.send(decision);
                    }
                });
            }
        });
    }
    // plan-review 请求。
    {
        let channels = channels.clone();
        let bridge = bridge.clone();
        let report_to = report_to.clone();
        let current_task = current_task.clone();
        tokio::spawn(async move {
            while let Some(review) = plan_review_rx.recv().await {
                let route = route_for(&channels, &bridge, &report_to).await;
                if !channels.interactive && route.is_none() {
                    eprintln!(
                        "[onion-server] ⏸ 待审批 exit_plan_mode — 非交互会话无委派方，保持 plan 模式"
                    );
                    let _ = review.reply.send(onion::plan::service::PlanVerdict::KeepPlanning);
                    continue;
                }
                let (tx, rx) = oneshot::channel();
                let kind = PendingKind::PlanReview {
                    plan: review.plan.clone(),
                };
                let request_id = channels.push(kind.clone(), ReplySender::PlanReview(tx));
                channels.notice(SessionNotice::PlanReviewRequested {
                    request_id: request_id.clone(),
                    plan: review.plan.clone(),
                });
                if let Some(route) = route {
                    push_confirm(&bridge, &route, &current_task, &request_id, &kind).await;
                }
                let reply = review.reply;
                tokio::spawn(async move {
                    if let Ok(verdict) = rx.await {
                        let _ = reply.send(verdict);
                    }
                });
            }
        });
    }
    // ask_user 问询请求。
    {
        let channels = channels.clone();
        tokio::spawn(async move {
            while let Some(request) = question_rx.recv().await {
                let route = route_for(&channels, &bridge, &report_to).await;
                if !channels.interactive && route.is_none() {
                    eprintln!(
                        "[onion-server] ⏸ 待人工问询 {} — 非交互会话无委派方，自动答复",
                        request.call_id
                    );
                    let answer = onion::ask_user::types::AskUserAnswer {
                        answers: request
                            .questions
                            .iter()
                            .map(|question| onion::ask_user::types::AskUserAnswerItem {
                                id: question.id.clone(),
                                selected: Vec::new(),
                                custom: Some(
                                    "本部署无人工问询通道，请基于现有信息继续或停止并说明阻塞点。"
                                        .to_string(),
                                ),
                            })
                            .collect(),
                    };
                    let _ = request.reply.send(answer);
                    continue;
                }
                let (tx, rx) = oneshot::channel();
                let kind = PendingKind::Question {
                    call_id: request.call_id.clone(),
                    questions: request.questions.clone(),
                };
                let request_id = channels.push(kind.clone(), ReplySender::Question(tx));
                channels.notice(SessionNotice::QuestionRequested {
                    request_id: request_id.clone(),
                    call_id: request.call_id.clone(),
                    questions: request.questions.clone(),
                });
                if let Some(route) = route {
                    push_confirm(&bridge, &route, &current_task, &request_id, &kind).await;
                }
                let reply = request.reply;
                let call_id = request.call_id.clone();
                let questions = request.questions.clone();
                let handle = handle.clone();
                tokio::spawn(async move {
                    let Ok(answer) = rx.await else { return };
                    if reply.send(answer.clone()).is_ok() {
                        return;
                    }
                    // timed 前台等待已逾限（工具侧 receiver 已 drop）：迟到答复转为
                    // `AnswerToPending` user 消息注入 inbox。
                    let message =
                        onion::ask_user::answer_to_pending_message(&call_id, &questions, &answer);
                    if let Err(error) = handle.runtime.inbox().steer(message) {
                        eprintln!("[onion-server] 迟到答复注入失败：{error}");
                        return;
                    }
                    // 会话可能已空闲（timed 逾限那一轮已结束）：唤醒 driver 开轮
                    // 消费 next-step 分区。
                    spawn_turn(&handle);
                });
            }
        });
    }
    // turn 完成通知。
    {
        let channels = channels.clone();
        tokio::spawn(async move {
            while let Some(report) = done_rx.recv().await {
                let reason = report.reason_label();
                eprintln!(
                    "[onion-server] [turn] t{} · {} steps · {reason}",
                    report.turn, report.steps
                );
                channels.notice(SessionNotice::TurnReport {
                    turn: report.turn,
                    steps: report.steps,
                    reason,
                    usage: report.usage,
                });
            }
        });
    }
    // live 事件转发（不持有 SessionHandle，避免会话删除后泄漏）。
    tokio::spawn(async move {
        loop {
            match live_rx.recv().await {
                Ok(LiveEvent::Durable(event)) => channels.notice(SessionNotice::Durable {
                    ts: onion::session::epoch_millis(),
                    event,
                }),
                Ok(event) => channels.notice(SessionNotice::Live { event }),
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    eprintln!("[onion-server] notice 订阅滞后，跳过 {skipped} 个事件");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

/// 写入容器 ↔ 工作区映射（`<sessions_dir>/cwd`）。
///
/// 会话目录名由工作区路径归一化得到（有损），而会话历史要按工作区分组展示，
/// 因此在会话创建时把绝对路径写入容器；同容器重复创建幂等覆盖，写入失败不阻塞创建。
pub(crate) fn write_workspace_marker(sessions_dir: &Path, cwd: &Path) {
    let _ = std::fs::create_dir_all(sessions_dir)
        .and_then(|()| std::fs::write(sessions_dir.join("cwd"), cwd.to_string_lossy().as_bytes()));
}

/// 读取容器 ↔ 工作区映射（`<sessions_dir>/cwd`）；缺失或空白返回 `None`。
pub(crate) fn read_workspace_marker(sessions_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(sessions_dir.join("cwd")).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

/// 落盘容器 → 权限根（纯函数，便于单测）。
///
/// 容器名是 `normalize_cwd(root)` 的有损转义（分隔符/冒号/空白统一变 `-`），
/// 无法反解，故冷启动以创建期写入的 `cwd` 标记为准。标记缺失、内容非绝对路径
/// 或目录已不存在时回落兜底根（`cd` 仍受该根约束，不会越界）。
fn container_root(container: &Path, default_dir: &Path, default_root: &Path) -> PathBuf {
    if container == default_dir {
        return default_root.to_path_buf();
    }
    read_workspace_marker(container)
        .filter(|path| path.is_absolute() && path.is_dir())
        .unwrap_or_else(|| default_root.to_path_buf())
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
