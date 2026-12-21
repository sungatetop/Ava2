//! 方法分派抽象 + 引擎分派实现。
//!
//! [`Dispatcher`] 是传输层唯一依赖的接口：传输只负责「帧 ↔ 调用」映射，
//! 方法语义全在分派实现里。生产实现 [`EngineDispatcher`] 持有会话操作端口，
//! 把方法名映射为引擎调用；测试可注入假实现。
//!
//! 异步方法返回 [`BoxFuture`]（`Pin<Box<dyn Future + Send>>`）而非 RPITIT：
//! 这两个 trait 需要 `dyn` 兼容（传输层持有 `Arc<dyn Dispatcher>`），
//! RPITIT 不满足 dyn 兼容。

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::error::RpcError;
use crate::method;

/// 装箱的 Send future（dyn 兼容的异步返回类型）。
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// 方法分派器：把 `(method, params)` 映射为结果或错误。
///
/// 实现方负责参数校验与业务调用；传输层不感知方法语义。
pub trait Dispatcher: Send + Sync {
    /// 分派一次请求。
    fn dispatch(&self, method: &str, params: Value) -> BoxFuture<Result<Value, RpcError>>;
}

/// 会话操作端口：协议层不直接依赖具体会话类型，由应用层实现。
///
/// 每个方法对应一个 RPC 方法；未覆写的方法返回 `method_not_found`。
pub trait SessionOps: Send + Sync {
    /// 创建会话。
    fn create(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::CREATE)) })
    }
    /// 列出会话。
    fn list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::LIST)) })
    }
    /// 投递消息。
    fn prompt(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::PROMPT)) })
    }
    /// 等待空闲。
    fn wait(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::WAIT)) })
    }
    /// 读会话详情（`session/get`）。
    fn get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::GET)) })
    }
    /// 删除会话（`session/delete`）。
    fn delete(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::DELETE)) })
    }
    /// 读事件快照（`session/messages`）。
    fn messages(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::MESSAGES)) })
    }
    /// 中断轮次（`session/interrupt`）。
    fn interrupt(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::INTERRUPT)) })
    }
    /// 分叉会话（`session/fork`）。
    fn fork(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::FORK)) })
    }
    /// 恢复磁盘会话（`session/resume`）。
    fn resume(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::RESUME)) })
    }
    /// 待回填输入列表（`session/pending`）。
    fn pending(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::PENDING)) })
    }
    /// 读 todo 状态（`session/todos`）。
    fn todos(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::TODOS)) })
    }
    /// 读交付物（`session/deliverables`）。
    fn deliverables(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::DELIVERABLES)) })
    }
    /// 执行斜杠命令（`session/commands/run`）。
    fn commands_run(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::COMMANDS_RUN)) })
    }
    /// 健康检查（`health`）。默认返回进程级 `{ status: "ok" }`；应用层可覆写为
    /// 更完整的投影（版本 / 运行时长 / 当前模型），与自身 REST 面共用同一 DTO。
    fn health(&self) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Ok(json!({ "status": "ok" })) })
    }
    /// 能力枚举与服务级投影：`agents` / `tools` / `skills` / `mcp-servers` /
    /// `schedules` / `memory`（能力读面）与 `meta` / `peers` / `config` /
    /// `models`（无会话依赖的服务级投影）。
    fn capabilities(&self, _kind: &str, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found("capabilities")) })
    }
    /// 请求上下文压缩。
    fn compact(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::session::COMPACT)) })
    }
    /// 读当前 Agent。
    fn agent_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::AGENT_GET)) })
    }
    /// 切 Agent。
    fn agent_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::AGENT_SET)) })
    }
    /// 读工作目录。
    fn cwd_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::CWD_GET)) })
    }
    /// 设工作目录。
    fn cwd_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::CWD_SET)) })
    }
    /// 审批回填。
    fn approval_reply(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::input::APPROVAL_REPLY)) })
    }
    /// 计划评审回填。
    fn plan_review_reply(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::input::PLAN_REVIEW_REPLY)) })
    }
    /// 问询回填。
    fn question_reply(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::input::QUESTION_REPLY)) })
    }
    /// 切模型（`session/model/set`）。
    fn model_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::MODEL_SET)) })
    }
    /// 切审批预设（`session/approval/set`）。
    fn approval_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::APPROVAL_SET)) })
    }
    /// 读目标（`session/goal/get`）。
    fn goal_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::GOAL_GET)) })
    }
    /// 设目标（`session/goal/set`）。
    fn goal_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::GOAL_SET)) })
    }
    /// 目标动作（`session/goal/action`）。
    fn goal_action(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::GOAL_ACTION)) })
    }
    /// 读计划（`session/plan/get`）。
    fn plan_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::PLAN_GET)) })
    }
    /// 设计划（`session/plan/set`）。
    fn plan_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::control::PLAN_SET)) })
    }
    /// A2A 任务列表（`session/tasks`）。
    fn tasks(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::jobs::TASKS)) })
    }
    /// A2A 任务详情（`session/task`）。
    fn task(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::jobs::TASK)) })
    }
    /// 取消 A2A 任务（`session/task/cancel`）。
    fn task_cancel(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::jobs::TASK_CANCEL)) })
    }
    /// 后台任务列表（`session/jobs`）。
    fn jobs_list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::jobs::LIST)) })
    }
    /// 后台任务详情（`session/job`）。
    fn job_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::jobs::GET)) })
    }
    /// 终止后台任务（`session/job/kill`）。
    fn job_kill(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::jobs::KILL)) })
    }
    /// 新增（或替换同 id）模型（`models/add`）。
    fn model_add(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::models::ADD)) })
    }
    /// 移除模型（`models/remove`）。
    fn model_remove(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::models::REMOVE)) })
    }
    /// 设置默认模型（`models/default/set`）。
    fn model_default_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::models::DEFAULT_SET)) })
    }
    /// 模型连接测试（`models/test`）。
    fn model_test(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::models::TEST)) })
    }
    /// 新增（或替换同 id）供应商（`providers/add`）。
    fn provider_add(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::providers::ADD)) })
    }
    /// 移除供应商（`providers/remove`）。
    fn provider_remove(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::providers::REMOVE)) })
    }
    /// 列全部定时任务（`schedules/list`）。
    fn schedules_list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::schedules::LIST)) })
    }
    /// 创建定时任务（`schedules/create`）。
    fn schedules_create(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::schedules::CREATE)) })
    }
    /// 启停 / 编辑定时任务（`schedules/update`）。
    fn schedules_update(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::schedules::UPDATE)) })
    }
    /// 删除定时任务（`schedules/delete`）。
    fn schedules_delete(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::schedules::DELETE)) })
    }
    /// 立即执行定时任务（`schedules/run`）。
    fn schedules_run(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::schedules::RUN)) })
    }
    /// 读技能禁用清单（`skills/manager/get`）。
    fn skills_manager_get(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::skills::MANAGER_GET)) })
    }
    /// 全量替换技能禁用清单（`skills/manager/set`）。
    fn skills_manager_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::skills::MANAGER_SET)) })
    }
    /// 技能广场安装（`skills/hub/install`）。
    fn skills_hub_install(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::skills::HUB_INSTALL)) })
    }
    /// 已安装 App 清单（`apps/list`）。
    fn apps_list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::apps::LIST)) })
    }
    /// 从本地目录安装 App（`apps/install`）。
    fn apps_install(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::apps::INSTALL)) })
    }
    /// 卸载 App（`apps/uninstall`）。
    fn apps_uninstall(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::apps::UNINSTALL)) })
    }
    /// App 启停（`apps/enabled/set`）。
    fn apps_enabled_set(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::apps::ENABLED_SET)) })
    }
    /// 目录枚举（`fs/dirs`）。
    fn fs_dirs(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::fs::DIRS)) })
    }
    /// 工作区文件读取（`fs/read`）。
    fn fs_read(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Err(RpcError::method_not_found(method::fs::READ)) })
    }
    /// 优雅退出（宿主据此结束会话并停止传输）。
    fn shutdown(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async { Ok(json!({ "ok": true })) })
    }
    /// `initialize` 结果的附加字段（如单会话宿主的 `session_id`）。
    ///
    /// 返回对象时与标准字段合并；返回 `Null` 表示无附加字段。
    fn initialize_extra(&self) -> Value {
        Value::Null
    }
}

/// 服务身份（`initialize` 结果）。
#[derive(Clone, Debug)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

impl Default for ServerInfo {
    fn default() -> Self {
        Self {
            name: "onion".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

/// 引擎分派器：持有会话操作端口，把方法名映射为引擎调用。
pub struct EngineDispatcher {
    ops: Arc<dyn SessionOps>,
    server_info: ServerInfo,
}

impl EngineDispatcher {
    /// 构造分派器。
    pub fn new(ops: Arc<dyn SessionOps>) -> Self {
        Self {
            ops,
            server_info: ServerInfo::default(),
        }
    }

    /// 覆盖服务身份。
    pub fn with_server_info(mut self, info: ServerInfo) -> Self {
        self.server_info = info;
        self
    }

    /// `initialize` 结果：服务身份 + 协议版本 + 能力位（方法名全集）。
    fn initialize_result(&self) -> Value {
        let mut result = json!({
            "serverInfo": {
                "name": self.server_info.name,
                "version": self.server_info.version,
            },
            "protocolVersion": "2.0",
            "capabilities": {
                "methods": method::ALL_REQUEST_METHODS,
                "notifications": [
                    method::notification::SESSION_EVENT,
                    method::notification::SESSION_STATUS,
                    method::notification::SUBAGENT_STARTED,
                    method::notification::SUBAGENT_FINISHED,
                    method::notification::APPROVAL_REQUESTED,
                    method::notification::PLAN_REVIEW_REQUESTED,
                    method::notification::QUESTION_REQUESTED,
                ],
            },
        });
        // 宿主附加字段（如单会话宿主的 `session_id`）合并进顶层。
        if let (Some(extra), Some(object)) = (self.ops.initialize_extra().as_object(), result.as_object_mut()) {
            for (key, value) in extra {
                object.insert(key.clone(), value.clone());
            }
        }
        result
    }
}

impl Dispatcher for EngineDispatcher {
    fn dispatch(&self, method_name: &str, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        match method_name {
            method::lifecycle::INITIALIZE => {
                let result = self.initialize_result();
                Box::pin(async move { Ok(result) })
            }
            method::lifecycle::SHUTDOWN => self.ops.shutdown(params),
            method::session::CREATE => self.ops.create(params),
            method::session::LIST => self.ops.list(params),
            method::session::PROMPT => self.ops.prompt(params),
            method::session::WAIT => self.ops.wait(params),
            method::session::GET => self.ops.get(params),
            method::session::DELETE => self.ops.delete(params),
            method::session::MESSAGES => self.ops.messages(params),
            method::session::INTERRUPT => self.ops.interrupt(params),
            method::session::FORK => self.ops.fork(params),
            method::session::RESUME => self.ops.resume(params),
            method::session::PENDING => self.ops.pending(params),
            method::session::TODOS => self.ops.todos(params),
            method::session::DELIVERABLES => self.ops.deliverables(params),
            method::session::COMMANDS_RUN => self.ops.commands_run(params),
            method::session::COMPACT => self.ops.compact(params),
            method::control::AGENT_GET => self.ops.agent_get(params),
            method::control::AGENT_SET => self.ops.agent_set(params),
            method::control::CWD_GET => self.ops.cwd_get(params),
            method::control::CWD_SET => self.ops.cwd_set(params),
            method::control::MODEL_SET => self.ops.model_set(params),
            method::control::APPROVAL_SET => self.ops.approval_set(params),
            method::control::GOAL_GET => self.ops.goal_get(params),
            method::control::GOAL_SET => self.ops.goal_set(params),
            method::control::GOAL_ACTION => self.ops.goal_action(params),
            method::control::PLAN_GET => self.ops.plan_get(params),
            method::control::PLAN_SET => self.ops.plan_set(params),
            method::input::APPROVAL_REPLY => self.ops.approval_reply(params),
            method::input::PLAN_REVIEW_REPLY => self.ops.plan_review_reply(params),
            method::input::QUESTION_REPLY => self.ops.question_reply(params),
            method::jobs::TASKS => self.ops.tasks(params),
            method::jobs::TASK => self.ops.task(params),
            method::jobs::TASK_CANCEL => self.ops.task_cancel(params),
            method::jobs::LIST => self.ops.jobs_list(params),
            method::jobs::GET => self.ops.job_get(params),
            method::jobs::KILL => self.ops.job_kill(params),
            method::capability::AGENTS => self.ops.capabilities("agents", params),
            method::capability::TOOLS => self.ops.capabilities("tools", params),
            method::capability::SKILLS => self.ops.capabilities("skills", params),
            method::capability::MCP_SERVERS => self.ops.capabilities("mcp-servers", params),
            method::capability::SCHEDULES => self.ops.capabilities("schedules", params),
            method::capability::MEMORY => self.ops.capabilities("memory", params),
            method::capability::META => self.ops.capabilities("meta", params),
            method::capability::HEALTH => self.ops.health(),
            method::capability::PEERS => self.ops.capabilities("peers", params),
            method::capability::CONFIG => self.ops.capabilities("config", params),
            method::capability::MODELS => self.ops.capabilities("models", params),
            method::models::ADD => self.ops.model_add(params),
            method::models::REMOVE => self.ops.model_remove(params),
            method::models::DEFAULT_SET => self.ops.model_default_set(params),
            method::models::TEST => self.ops.model_test(params),
            method::providers::ADD => self.ops.provider_add(params),
            method::providers::REMOVE => self.ops.provider_remove(params),
            method::schedules::LIST => self.ops.schedules_list(params),
            method::schedules::CREATE => self.ops.schedules_create(params),
            method::schedules::UPDATE => self.ops.schedules_update(params),
            method::schedules::DELETE => self.ops.schedules_delete(params),
            method::schedules::RUN => self.ops.schedules_run(params),
            method::skills::MANAGER_GET => self.ops.skills_manager_get(params),
            method::skills::MANAGER_SET => self.ops.skills_manager_set(params),
            method::skills::HUB_INSTALL => self.ops.skills_hub_install(params),
            method::apps::LIST => self.ops.apps_list(params),
            method::apps::INSTALL => self.ops.apps_install(params),
            method::apps::UNINSTALL => self.ops.apps_uninstall(params),
            method::apps::ENABLED_SET => self.ops.apps_enabled_set(params),
            method::fs::DIRS => self.ops.fs_dirs(params),
            method::fs::READ => self.ops.fs_read(params),
            other => {
                let error = RpcError::method_not_found(other);
                Box::pin(async move { Err(error) })
            }
        }
    }
}

#[cfg(test)]
#[path = "dispatch_tests.rs"]
mod tests;
