//! `SessionOps` 实现：把 RPC 方法映射到会话业务调用。
//!
//! 这是 L2 协议层与 L3 应用层的接缝：`onion-rpc` 定义方法表与分派抽象，
//! 本模块提供「方法 → 会话操作」的具体实现（持有 `RouterState`）。
//!
//! 业务实现按域拆到子模块（`sessions` / `control` / `inputs` / `commands`），
//! REST 面（`crate::rest::*`）与 RPC 面共用同一份实现，两侧只做传输语义转换。

pub(crate) mod capabilities;
pub(crate) mod commands;
pub(crate) mod control;
pub(crate) mod inputs;
pub(crate) mod models;
pub(crate) mod schedules;
pub(crate) mod sessions;
pub(crate) mod skills;

use std::sync::Arc;

use serde_json::{json, Value};

use onion_rpc::dispatch::{BoxFuture, EngineDispatcher, SessionOps};
use onion_rpc::error::RpcError;

use crate::rest::dto::{
    ApprovalReply, CreateSessionRequest, ForkRequest, GoalActionRequest, PlanReviewReply,
    PostMessageRequest, QuestionReply, RunCommandRequest, SetAgentRequest, SetApprovalRequest,
    SetGoalRequest, SetModelRequest, SetPlanRequest,
};
use crate::rest::error::ApiError;
use crate::router::RouterState;

/// 构造分派器（每次请求构造，持有 `RouterState` 的克隆）。
pub(crate) fn dispatcher(state: RouterState) -> EngineDispatcher {
    EngineDispatcher::new(Arc::new(ServerOps { state }))
}

/// `ApiError` → `RpcError`：按 HTTP 状态映射到协议错误码，保留原始 code 供客户端判别。
///
/// 404 只在 `kind == "session_not_found"` 时映射为 `SESSION_NOT_FOUND`；
/// 其余 404（模型 / 供应商 / 记忆文件等）归为 `BUSINESS_ERROR`，避免客户端
/// 把「模型不存在」误判成「会话不存在」。415（文件过大 / 不可预览）同属业务拒绝。
pub(crate) fn to_rpc(error: ApiError) -> RpcError {
    let (status, code, message) = error.into_parts();
    let rpc_code = match status.as_u16() {
        400 => onion_rpc::error::codes::INVALID_PARAMS,
        404 if code == "session_not_found" => onion_rpc::error::codes::SESSION_NOT_FOUND,
        404 | 415 => onion_rpc::error::codes::BUSINESS_ERROR,
        409 => onion_rpc::error::codes::CONFLICT,
        _ => onion_rpc::error::codes::INTERNAL_ERROR,
    };
    RpcError::new(rpc_code, message).with_data(json!({ "kind": code }))
}

/// 从参数取必填字符串。
fn required_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params(format!("`{key}` is required")))
}

/// 从参数取可选字符串。
fn optional_str(params: &Value, key: &str) -> Option<String> {
    params.get(key).and_then(Value::as_str).map(str::to_string)
}

/// 反序列化参数为 DTO（缺省字段按 DTO 默认值）。
fn parse<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    serde_json::from_value(params).map_err(|error| RpcError::invalid_params(error.to_string()))
}

/// 服务端会话操作实现。
struct ServerOps {
    state: RouterState,
}

impl SessionOps for ServerOps {
    /// 与 REST `GET /v1/health` 同一投影（版本 / 运行时长 / 模型）。
    fn health(&self) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            Ok(serde_json::to_value(capabilities::health(&state)).unwrap_or(Value::Null))
        })
    }

    fn create(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let request = CreateSessionRequest {
                id: optional_str(&params, "session_id"),
                agent: optional_str(&params, "agent"),
                interactive: params.get("interactive").and_then(Value::as_bool),
                cwd: optional_str(&params, "cwd"),
            };
            let info = sessions::create(&state, request).await.map_err(to_rpc)?;
            // 与 REST `POST /v1/sessions` 同一投影（完整 `SessionInfo`），
            // 另附 `session_id` 别名供 `onion-cli --connect` 等既有客户端读取。
            let mut value = serde_json::to_value(&info).unwrap_or(Value::Null);
            if let Some(object) = value.as_object_mut() {
                object.insert("session_id".to_string(), json!(info.id));
            }
            Ok(value)
        })
    }

    fn list(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let live_only = params.get("live").and_then(Value::as_bool).unwrap_or(false);
            let cwd = optional_str(&params, "cwd");
            let response = sessions::list(&state, live_only, cwd.as_deref())
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let info = sessions::get(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn delete(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            sessions::remove(&state, id).await.map_err(to_rpc)?;
            Ok(json!({ "deleted": true }))
        })
    }

    fn prompt(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            // `parts` 优先（支持附件）；缺省时按 `text` 包一条文本块。
            let parts = match params.get("parts") {
                Some(parts) if !parts.is_null() => {
                    serde_json::from_value::<Vec<crate::rest::dto::ContentPart>>(parts.clone())
                        .map_err(|error| RpcError::invalid_params(error.to_string()))?
                }
                _ => vec![crate::rest::dto::ContentPart::Text {
                    text: required_str(&params, "text")?.to_string(),
                }],
            };
            let request = PostMessageRequest {
                parts,
                wait: params.get("wait").and_then(Value::as_bool),
                task_id: optional_str(&params, "task_id"),
            };
            let (ack, waited) = sessions::post_message(&state, &id, request)
                .await
                .map_err(to_rpc)?;
            Ok(json!({
                "message_id": ack.task_id,
                "task_id": ack.task_id,
                "completed": waited,
            }))
        })
    }

    fn wait(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let timeout_ms = params.get("timeout_ms").and_then(Value::as_u64);
            let session = crate::rest::require_session(&state, &id)
                .await
                .map_err(to_rpc)?;
            let deadline = timeout_ms
                .map(|ms| tokio::time::Instant::now() + std::time::Duration::from_millis(ms));
            loop {
                if !session.handle.gate.is_busy() {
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

    fn messages(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let events = sessions::messages(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(events).unwrap_or(Value::Null))
        })
    }

    fn interrupt(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let ack = sessions::interrupt(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(ack).unwrap_or(Value::Null))
        })
    }

    fn compact(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let ack = sessions::compact(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(ack).unwrap_or(Value::Null))
        })
    }

    fn fork(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: ForkRequest = parse(params)?;
            let response = sessions::fork(&state, &id, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn resume(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let info = sessions::get(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn pending(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let response = inputs::pending(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn todos(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let response = sessions::todos(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn deliverables(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let response = sessions::deliverables(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn commands_run(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: RunCommandRequest = parse(params)?;
            let result = commands::run(&state, &id, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(result).unwrap_or(Value::Null))
        })
    }

    fn agent_get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let view = control::agent(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(view).unwrap_or(Value::Null))
        })
    }

    fn agent_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: SetAgentRequest = parse(params)?;
            let view = control::set_agent(&state, &id, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(view).unwrap_or(Value::Null))
        })
    }

    fn model_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: SetModelRequest = parse(params)?;
            let info = control::set_model(&state, &id, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn approval_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: SetApprovalRequest = parse(params)?;
            let info = control::set_approval(&state, &id, request)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn goal_get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let goal = control::goal(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(goal).unwrap_or(Value::Null))
        })
    }

    fn goal_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: SetGoalRequest = parse(params)?;
            let goal = control::set_goal(&state, &id, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(goal).unwrap_or(Value::Null))
        })
    }

    fn goal_action(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: GoalActionRequest = parse(params)?;
            let goal = control::goal_action(&state, &id, request)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(goal).unwrap_or(Value::Null))
        })
    }

    fn plan_get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let plan = control::plan(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(plan).unwrap_or(Value::Null))
        })
    }

    fn plan_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: SetPlanRequest = parse(params)?;
            let plan = control::set_plan(&state, &id, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(plan).unwrap_or(Value::Null))
        })
    }

    fn cwd_get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let session = crate::rest::require_session(&state, id)
                .await
                .map_err(to_rpc)?;
            Ok(json!({
                "cwd": session.handle.session_cwd.current().display().to_string(),
                "root": session.handle.session_cwd.root().display().to_string(),
            }))
        })
    }

    fn cwd_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let cwd = required_str(&params, "cwd")?.to_string();
            let session = crate::rest::require_session(&state, &id)
                .await
                .map_err(to_rpc)?;
            session
                .handle
                .session_cwd
                .set(std::path::PathBuf::from(&cwd))
                .map_err(RpcError::invalid_params)?;
            Ok(json!({
                "cwd": session.handle.session_cwd.current().display().to_string(),
            }))
        })
    }

    fn approval_reply(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request_id = required_str(&params, "request_id")?.to_string();
            let body: ApprovalReply = parse(params)?;
            let ack = inputs::approval(&state, &id, &request_id, body)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(ack).unwrap_or(Value::Null))
        })
    }

    fn plan_review_reply(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request_id = required_str(&params, "request_id")?.to_string();
            let body: PlanReviewReply = parse(params)?;
            let ack = inputs::plan_review(&state, &id, &request_id, body)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(ack).unwrap_or(Value::Null))
        })
    }

    fn question_reply(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request_id = required_str(&params, "request_id")?.to_string();
            let body: QuestionReply = parse(params)?;
            let ack = inputs::question(&state, &id, &request_id, body)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(ack).unwrap_or(Value::Null))
        })
    }

    fn tasks(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let response = control::tasks(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn task(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let task_id = required_str(&params, "task_id")?;
            let info = control::task(&state, id, task_id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn task_cancel(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let task_id = required_str(&params, "task_id")?;
            let info = control::cancel_task(&state, id, task_id)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn jobs_list(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let response = control::jobs(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn job_get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let job_id = required_str(&params, "job_id")?;
            let limit = params
                .get("limit")
                .and_then(Value::as_u64)
                .map(|value| value as usize);
            let detail = control::job(&state, id, job_id, limit)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(detail).unwrap_or(Value::Null))
        })
    }

    fn job_kill(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let job_id = required_str(&params, "job_id")?;
            let ack = control::kill_job(&state, id, job_id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(ack).unwrap_or(Value::Null))
        })
    }

    fn capabilities(&self, kind: &str, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        let kind = kind.to_string();
        Box::pin(async move {
            let value = match kind.as_str() {
                "agents" => {
                    let session_id = optional_str(&params, "session_id");
                    let agents = capabilities::agents(&state, session_id.as_deref())
                        .await
                        .map_err(to_rpc)?;
                    serde_json::to_value(agents).unwrap_or(Value::Null)
                }
                "tools" => {
                    let id = required_str(&params, "session_id")?;
                    let response = capabilities::tools(&state, id).await.map_err(to_rpc)?;
                    serde_json::to_value(response).unwrap_or(Value::Null)
                }
                "skills" => {
                    let id = required_str(&params, "session_id")?;
                    let response = capabilities::skills(&state, id).await.map_err(to_rpc)?;
                    serde_json::to_value(response).unwrap_or(Value::Null)
                }
                "mcp-servers" => {
                    let id = required_str(&params, "session_id")?;
                    let response = capabilities::mcp_servers(&state, id).await.map_err(to_rpc)?;
                    serde_json::to_value(response).unwrap_or(Value::Null)
                }
                "schedules" => {
                    let id = required_str(&params, "session_id")?;
                    let response = capabilities::schedules(&state, id).await.map_err(to_rpc)?;
                    serde_json::to_value(response).unwrap_or(Value::Null)
                }
                // `file` 给定读单条全文，否则列索引（对齐 REST `GET /v1/memory[/{file}]`）。
                "memory" => {
                    let session_id = optional_str(&params, "session_id");
                    match optional_str(&params, "file") {
                        Some(file) => {
                            let memory =
                                capabilities::memory_get(&state, session_id.as_deref(), &file)
                                    .await
                                    .map_err(to_rpc)?;
                            serde_json::to_value(memory).unwrap_or(Value::Null)
                        }
                        None => {
                            let list = capabilities::memory_list(&state, session_id.as_deref())
                                .await
                                .map_err(to_rpc)?;
                            serde_json::to_value(list).unwrap_or(Value::Null)
                        }
                    }
                }
                // 服务级投影（无会话依赖）：与 REST 面返回同一 DTO，仅 `meta.protocol`
                // 按面区分。
                "meta" => serde_json::to_value(capabilities::meta(
                    &state,
                    capabilities::RPC_PROTOCOL,
                ))
                .unwrap_or(Value::Null),
                "peers" => serde_json::to_value(capabilities::peers(&state)).unwrap_or(Value::Null),
                "config" => {
                    serde_json::to_value(capabilities::config(&state)).unwrap_or(Value::Null)
                }
                "models" => {
                    serde_json::to_value(capabilities::models(&state)).unwrap_or(Value::Null)
                }
                other => {
                    return Err(RpcError::method_not_found(&format!(
                        "capabilities/{other}"
                    )))
                }
            };
            Ok(value)
        })
    }

    fn model_add(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let request: crate::rpc_ops::models::AddModelRequest = parse(params)?;
            models::add_model(&state, request).map_err(to_rpc)
        })
    }

    fn model_remove(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let provider = required_str(&params, "provider")?;
            let model = required_str(&params, "model")?;
            models::remove_model(&state, provider, model).map_err(to_rpc)
        })
    }

    fn model_default_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let model = required_str(&params, "model")?;
            models::set_default(&state, model).map_err(to_rpc)
        })
    }

    fn model_test(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let request: crate::rpc_ops::models::TestModelRequest = parse(params)?;
            let result = models::test_model(&state, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(result).unwrap_or(Value::Null))
        })
    }

    fn provider_add(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let request: crate::rpc_ops::models::AddProviderRequest = parse(params)?;
            models::add_provider(&state, request).map_err(to_rpc)
        })
    }

    fn provider_remove(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "id")?;
            models::remove_provider(&state, id).map_err(to_rpc)
        })
    }

    fn schedules_list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move { Ok(schedules::list_tasks(&state)) })
    }

    fn schedules_create(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let request: crate::rpc_ops::schedules::CreateTaskRequest = parse(params)?;
            let task = schedules::create_task(&state, request).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(task).unwrap_or(Value::Null))
        })
    }

    fn schedules_update(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "id")?.to_string();
            let request: crate::rpc_ops::schedules::UpdateTaskRequest = parse(params)?;
            let task = schedules::update_task(&state, &id, request).map_err(to_rpc)?;
            Ok(serde_json::to_value(task).unwrap_or(Value::Null))
        })
    }

    fn schedules_delete(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "id")?;
            schedules::delete_task(&state, id).map_err(to_rpc)
        })
    }

    fn schedules_run(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "id")?;
            schedules::run_task(&state, id).await.map_err(to_rpc)
        })
    }

    fn skills_manager_get(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let info = skills::get_skill_manager(&state, id).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn skills_manager_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?.to_string();
            let request: crate::rpc_ops::skills::SetSkillManagerRequest = parse(params)?;
            let info = skills::put_skill_manager(&state, &id, request)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        })
    }

    fn skills_hub_install(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "session_id")?;
            let slug = required_str(&params, "slug")?;
            skills::install_skill_hub(&state, id, slug).await.map_err(to_rpc)
        })
    }

    fn apps_list(&self, _params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let response = crate::rest::apps::list_installed(&state).await.map_err(to_rpc)?;
            Ok(serde_json::to_value(response).unwrap_or(Value::Null))
        })
    }

    fn apps_install(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let path = required_str(&params, "path")?;
            let overwrite = params.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
            let entry = crate::rest::apps::install_from_dir(&state, path, overwrite)
                .await
                .map_err(to_rpc)?;
            Ok(serde_json::to_value(entry).unwrap_or(Value::Null))
        })
    }

    fn apps_uninstall(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "id")?;
            crate::rest::apps::uninstall_app(&state, id).await.map_err(to_rpc)?;
            Ok(json!({ "removed": true }))
        })
    }

    fn apps_enabled_set(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let id = required_str(&params, "id")?.to_string();
            let enabled = params
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| RpcError::invalid_params("`enabled` is required"))?;
            crate::rest::apps::set_app_enabled(&state, &id, enabled)
                .await
                .map_err(to_rpc)?;
            Ok(json!({ "id": id, "enabled": enabled }))
        })
    }
    fn fs_read(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let state = self.state.clone();
        Box::pin(async move {
            let path = required_str(&params, "path")?.to_string();
            let session = optional_str(&params, "session_id");
            let payload = crate::rest::files::load(&state, &path, session.as_deref())
                .await
                .map_err(to_rpc)?;
            let size = payload.bytes.len();
            let mut value = json!({ "path": payload.path, "mime": payload.mime, "size": size });
            let binary = payload.mime.starts_with("image/")
                || payload.mime.starts_with("application/vnd.openxmlformats-officedocument");
            if binary {
                use base64::Engine as _;
                value["encoding"] = json!("base64");
                value["data"] = json!(base64::engine::general_purpose::STANDARD.encode(&payload.bytes));
            } else {
                match String::from_utf8(payload.bytes) {
                    Ok(text) => {
                        value["encoding"] = json!("utf8");
                        value["text"] = json!(text);
                    }
                    Err(_) => {
                        return Err(to_rpc(ApiError::unsupported_media_type(
                            "file_not_previewable",
                            format!("file `{path}` is not UTF-8 text or a supported image"),
                        )));
                    }
                }
            }
            Ok(value)
        })
    }

    fn fs_dirs(&self, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        Box::pin(async move {
            let path = optional_str(&params, "path");
            let files = params
                .get("files")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let listing = crate::rest::fsdirs::list_dirs(path.as_deref(), files).map_err(to_rpc)?;
            Ok(serde_json::to_value(listing).unwrap_or(Value::Null))
        })
    }
}

#[cfg(test)]
#[path = "rpc_ops_tests.rs"]
mod tests;
