//! 方法名常量（单一权威）。
//!
//! 命名约定：`namespace/verb` 或 `namespace/subject/verb`，全小写连字符分隔。
//! 方法名以常量暴露，改名只改一处；`initialize` 返回能力位供客户端探测。

/// 会话生命周期。
pub mod session {
    /// 创建会话。参数 `{ cwd?, agent?, model? }` → `{ session_id }`。
    pub const CREATE: &str = "session/create";
    /// 列出会话。参数 `{ cwd? }` → `{ sessions: [...] }`。
    pub const LIST: &str = "session/list";
    /// 读取会话元信息。参数 `{ session_id }`。
    pub const GET: &str = "session/get";
    /// 删除会话。参数 `{ session_id }`。
    pub const DELETE: &str = "session/delete";
    /// 投递用户消息（入队回执）。参数 `{ session_id, text, partition? }` → `{ message_id }`。
    pub const PROMPT: &str = "session/prompt";
    /// 读取会话消息历史。参数 `{ session_id, limit? }`。
    pub const MESSAGES: &str = "session/messages";
    /// 中断在飞轮次。参数 `{ session_id }`。
    pub const INTERRUPT: &str = "session/interrupt";
    /// 请求上下文压缩。参数 `{ session_id }`。
    pub const COMPACT: &str = "session/compact";
    /// 分叉会话。参数 `{ session_id, at_seq? }` → `{ session_id }`。
    pub const FORK: &str = "session/fork";
    /// 等待轮次空闲。参数 `{ session_id, timeout_ms? }` → `{ idle }`。
    pub const WAIT: &str = "session/wait";
    /// 恢复既有会话。参数 `{ session_id }`。
    pub const RESUME: &str = "session/resume";
    /// 读取待人工输入项。参数 `{ session_id }`。
    pub const PENDING: &str = "session/pending";
    /// 读取 todo 清单。参数 `{ session_id }`。
    pub const TODOS: &str = "session/todos";
    /// 读取交付物清单。参数 `{ session_id }`。
    pub const DELIVERABLES: &str = "session/deliverables";
    /// 执行斜杠命令。参数 `{ session_id, command }`。
    pub const COMMANDS_RUN: &str = "session/commands/run";
}

/// 会话控制面。
pub mod control {
    /// 读当前 Agent。参数 `{ session_id }`。
    pub const AGENT_GET: &str = "session/agent/get";
    /// 切 Agent。参数 `{ session_id, agent }`。
    pub const AGENT_SET: &str = "session/agent/set";
    /// 切模型。参数 `{ session_id, model }`。
    pub const MODEL_SET: &str = "session/model/set";
    /// 切审批预设。参数 `{ session_id, preset }`。
    pub const APPROVAL_SET: &str = "session/approval/set";
    /// 读目标。参数 `{ session_id }`。
    pub const GOAL_GET: &str = "session/goal/get";
    /// 设目标。参数 `{ session_id, objective }`。
    pub const GOAL_SET: &str = "session/goal/set";
    /// 目标动作（pause / resume / complete / clear）。参数 `{ session_id, action }`。
    pub const GOAL_ACTION: &str = "session/goal/action";
    /// 读计划模式。参数 `{ session_id }`。
    pub const PLAN_GET: &str = "session/plan/get";
    /// 设计划模式。参数 `{ session_id, active }`。
    pub const PLAN_SET: &str = "session/plan/set";
    /// 读工作目录。参数 `{ session_id }`。
    pub const CWD_GET: &str = "session/working-directory/get";
    /// 设工作目录。参数 `{ session_id, cwd }`。
    pub const CWD_SET: &str = "session/working-directory/set";
}

/// 任务 / 后台作业。
pub mod jobs {
    /// 列任务。参数 `{ session_id }`。
    pub const TASKS: &str = "session/tasks";
    /// 读任务。参数 `{ session_id, task_id }`。
    pub const TASK: &str = "session/task";
    /// 取消任务。参数 `{ session_id, task_id }`。
    pub const TASK_CANCEL: &str = "session/task/cancel";
    /// 列后台作业。参数 `{ session_id }`。
    pub const LIST: &str = "session/jobs";
    /// 读后台作业。参数 `{ session_id, job_id }`。
    pub const GET: &str = "session/job";
    /// 终止后台作业。参数 `{ session_id, job_id }`。
    pub const KILL: &str = "session/job/kill";
}

/// 人工输入回填。
pub mod input {
    /// 审批回填。参数 `{ session_id, request_id, decision }`。
    pub const APPROVAL_REPLY: &str = "approval/reply";
    /// 计划评审回填。参数 `{ session_id, request_id, verdict }`。
    pub const PLAN_REVIEW_REPLY: &str = "plan/review/reply";
    /// 问询回填。参数 `{ session_id, request_id, answers }`。
    pub const QUESTION_REPLY: &str = "question/reply";
}

/// 能力枚举 / 配置 / 资源。
pub mod capability {
    /// 列 Agent 预设。
    pub const AGENTS: &str = "capabilities/agents";
    /// 列工具。
    pub const TOOLS: &str = "capabilities/tools";
    /// 列技能。
    pub const SKILLS: &str = "capabilities/skills";
    /// 列 MCP server。
    pub const MCP_SERVERS: &str = "capabilities/mcp-servers";
    /// 列定时任务。
    pub const SCHEDULES: &str = "capabilities/schedules";
    /// 列记忆文件。
    pub const MEMORY: &str = "capabilities/memory";
    /// 服务元信息。
    pub const META: &str = "meta";
    /// 健康检查。
    pub const HEALTH: &str = "health";
    /// 对等实例表。
    pub const PEERS: &str = "peers";
    /// 运行配置。
    pub const CONFIG: &str = "config";
    /// 供应商 / 模型目录。
    pub const MODELS: &str = "capabilities/models";
}

/// 模型 / 供应商写面（L3 宿主能力：写 `providers.json`）。
pub mod models {
    /// 新增（或替换同 id）模型。
    pub const ADD: &str = "models/add";
    /// 移除模型。
    pub const REMOVE: &str = "models/remove";
    /// 设置默认模型。
    pub const DEFAULT_SET: &str = "models/default/set";
    /// 连接测试。
    pub const TEST: &str = "models/test";
}

/// 供应商写面。
pub mod providers {
    /// 新增（或替换同 id）供应商。
    pub const ADD: &str = "providers/add";
    /// 移除供应商。
    pub const REMOVE: &str = "providers/remove";
}

/// 定时任务管理（全局任务面，L3 宿主能力）。
pub mod schedules {
    /// 列全部任务。
    pub const LIST: &str = "schedules/list";
    /// 创建任务。
    pub const CREATE: &str = "schedules/create";
    /// 启停 / 编辑任务。
    pub const UPDATE: &str = "schedules/update";
    /// 删除任务。
    pub const DELETE: &str = "schedules/delete";
    /// 立即执行任务。
    pub const RUN: &str = "schedules/run";
}

/// 技能管理（禁用清单 + 技能广场安装）。
pub mod skills {
    /// 读禁用清单。
    pub const MANAGER_GET: &str = "skills/manager/get";
    /// 全量替换禁用清单。
    pub const MANAGER_SET: &str = "skills/manager/set";
    /// 技能广场安装。
    pub const HUB_INSTALL: &str = "skills/hub/install";
}

/// App 仓库（安装 / 卸载 / 启停；静态产物仍走 REST）。
pub mod apps {
    /// 已安装 App 清单。
    pub const LIST: &str = "apps/list";
    /// 从本地目录安装。
    pub const INSTALL: &str = "apps/install";
    /// 卸载。
    pub const UNINSTALL: &str = "apps/uninstall";
    /// 启停。
    pub const ENABLED_SET: &str = "apps/enabled/set";
}

/// 文件系统只读面（L3 宿主能力：工作区选择器 / 文件浏览器）。
pub mod fs {
    /// 枚举目录。参数 `{ path?, files? }` → `{ path, parent, entries, files, roots }`。
    ///
    /// `path` 缺省回落用户主目录；`files` 为真时同时返回常规文件。
    pub const DIRS: &str = "fs/dirs";

    /// 读取工作区文件。参数 `{ path, session_id? }` →
    /// `{ path, mime, size, encoding, text? , data? }`。
    ///
    /// `encoding = "utf8"` 时内容在 `text`；`encoding = "base64"`（图片 / Office 二进制）
    /// 时内容在 `data`（标准 base64，客户端自行解码）。超 2 MiB 返回业务错误。
    pub const READ: &str = "fs/read";
}

/// 生命周期。
pub mod lifecycle {
    /// 握手：返回 `{ serverInfo, protocolVersion, capabilities }`。
    pub const INITIALIZE: &str = "initialize";
    /// 优雅退出。
    pub const SHUTDOWN: &str = "shutdown";
}

/// 通知方法名（服务端 → 客户端）。
pub mod notification {
    /// 会话事件（durable + live 全量）。参数 `{ session_id, event, kind }`。
    ///
    /// `kind` 为 `"durable"` 或 `"live"`，供客户端区分落盘事件与流式事件。
    pub const SESSION_EVENT: &str = "session.event";
    /// 会话快照（订阅握手首帧，durable 事件全量）。参数 `{ session_id, events }`。
    pub const SESSION_SNAPSHOT: &str = "session.snapshot";
    /// 轮次收束摘要。参数 `{ session_id, turn, steps, reason }`。
    pub const SESSION_TURN_REPORT: &str = "session.turn_report";
    /// 会话关闭。参数 `{ session_id, reason }`。
    pub const SESSION_CLOSED: &str = "session.closed";
    /// 会话状态。参数 `{ session_id, busy, turn }`。
    pub const SESSION_STATUS: &str = "session.status";
    /// 子代理开始。
    pub const SUBAGENT_STARTED: &str = "subagent.started";
    /// 子代理结束。
    pub const SUBAGENT_FINISHED: &str = "subagent.finished";
    /// 审批请求（客户端据此回填）。
    pub const APPROVAL_REQUESTED: &str = "approval.requested";
    /// 计划评审请求。
    pub const PLAN_REVIEW_REQUESTED: &str = "plan.review.requested";
    /// 问询请求。
    pub const QUESTION_REQUESTED: &str = "question.requested";
    /// 待回填输入被批量撤回（会话中断 / 关闭）。
    pub const INPUTS_CANCELLED: &str = "inputs.cancelled";
}

/// 全部请求方法名（供方法表完整性测试与 `initialize` 能力位枚举）。
pub const ALL_REQUEST_METHODS: &[&str] = &[
    session::CREATE,
    session::LIST,
    session::GET,
    session::DELETE,
    session::PROMPT,
    session::MESSAGES,
    session::INTERRUPT,
    session::COMPACT,
    session::FORK,
    session::WAIT,
    session::RESUME,
    session::PENDING,
    session::TODOS,
    session::DELIVERABLES,
    session::COMMANDS_RUN,
    control::AGENT_GET,
    control::AGENT_SET,
    control::MODEL_SET,
    control::APPROVAL_SET,
    control::GOAL_GET,
    control::GOAL_SET,
    control::GOAL_ACTION,
    control::PLAN_GET,
    control::PLAN_SET,
    control::CWD_GET,
    control::CWD_SET,
    jobs::TASKS,
    jobs::TASK,
    jobs::TASK_CANCEL,
    jobs::LIST,
    jobs::GET,
    jobs::KILL,
    input::APPROVAL_REPLY,
    input::PLAN_REVIEW_REPLY,
    input::QUESTION_REPLY,
    capability::AGENTS,
    capability::TOOLS,
    capability::SKILLS,
    capability::MCP_SERVERS,
    capability::SCHEDULES,
    capability::MEMORY,
    capability::META,
    capability::HEALTH,
    capability::PEERS,
    capability::CONFIG,
    capability::MODELS,
    models::ADD,
    models::REMOVE,
    models::DEFAULT_SET,
    models::TEST,
    providers::ADD,
    providers::REMOVE,
    schedules::LIST,
    schedules::CREATE,
    schedules::UPDATE,
    schedules::DELETE,
    schedules::RUN,
    skills::MANAGER_GET,
    skills::MANAGER_SET,
    skills::HUB_INSTALL,
    apps::LIST,
    apps::INSTALL,
    apps::UNINSTALL,
    apps::ENABLED_SET,
    fs::DIRS,
    fs::READ,
    lifecycle::INITIALIZE,
    lifecycle::SHUTDOWN,
];

#[cfg(test)]
#[path = "method_tests.rs"]
mod tests;
