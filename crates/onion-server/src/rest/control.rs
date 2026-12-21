//! 会话控制面端点：agent / goal / plan / tasks / jobs。
//!
//! 薄适配：业务实现在 [`crate::rpc_ops::control`]（与 RPC 面共用），
//! 本模块只做「HTTP 语义 ↔ 类型化调用」转换。

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;

use crate::rest::dto::{
    AgentView, GoalActionRequest, GoalInfo, JobDetail, JobKillAck, JobListResponse, PlanInfo,
    SessionInfo, SetAgentRequest, SetApprovalRequest, SetGoalRequest, SetModelRequest,
    SetPlanRequest, TaskInfo, TaskListResponse,
};
use crate::rest::error::ApiError;
use crate::router::RouterState;

/// `GET /v1/sessions/{id}/agent`。
pub(crate) async fn agent(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<AgentView>, ApiError> {
    Ok(Json(crate::rpc_ops::control::agent(&state, &id).await?))
}

/// `PUT /v1/sessions/{id}/agent`：切换预设并重设工具面白名单。
pub(crate) async fn set_agent(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<SetAgentRequest>,
) -> Result<Json<AgentView>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::set_agent(&state, &id, body).await?,
    ))
}

/// `PUT /v1/sessions/{id}/model`：运行期切换模型目标（下一请求生效）。
pub(crate) async fn set_model(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<SetModelRequest>,
) -> Result<Json<SessionInfo>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::set_model(&state, &id, body).await?,
    ))
}

/// `PUT /v1/sessions/{id}/approval`：运行期切换审批预设（下一工具调用生效）。
pub(crate) async fn set_approval(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<SetApprovalRequest>,
) -> Result<Json<SessionInfo>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::set_approval(&state, &id, body).await?,
    ))
}

/// `GET /v1/sessions/{id}/goal`。
pub(crate) async fn goal(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<Option<GoalInfo>>, ApiError> {
    Ok(Json(crate::rpc_ops::control::goal(&state, &id).await?))
}

/// `PUT /v1/sessions/{id}/goal`：无 `revision` 创建，有 `revision` 编辑。
pub(crate) async fn set_goal(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<SetGoalRequest>,
) -> Result<Json<Option<GoalInfo>>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::set_goal(&state, &id, body).await?,
    ))
}

/// `POST /v1/sessions/{id}/goal/actions`。
pub(crate) async fn goal_action(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<GoalActionRequest>,
) -> Result<Json<Option<GoalInfo>>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::goal_action(&state, &id, body).await?,
    ))
}

/// `GET /v1/sessions/{id}/plan`。
pub(crate) async fn plan(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<PlanInfo>, ApiError> {
    Ok(Json(crate::rpc_ops::control::plan(&state, &id).await?))
}

/// `POST /v1/sessions/{id}/plan`：空闲时立即生效，在飞轮次下挂起到 step 边界。
pub(crate) async fn set_plan(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<SetPlanRequest>,
) -> Result<Json<PlanInfo>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::set_plan(&state, &id, body).await?,
    ))
}

/// `GET /v1/sessions/{id}/tasks`。
pub(crate) async fn tasks(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<TaskListResponse>, ApiError> {
    Ok(Json(crate::rpc_ops::control::tasks(&state, &id).await?))
}

/// `GET /v1/sessions/{id}/tasks/{taskId}`。
pub(crate) async fn task(
    State(state): State<RouterState>,
    Path((id, task_id)): Path<(String, String)>,
) -> Result<Json<TaskInfo>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::task(&state, &id, &task_id).await?,
    ))
}

/// `POST /v1/sessions/{id}/tasks/{taskId}/cancel`。
pub(crate) async fn cancel_task(
    State(state): State<RouterState>,
    Path((id, task_id)): Path<(String, String)>,
) -> Result<Json<TaskInfo>, ApiError> {
    Ok(Json(
        crate::rpc_ops::control::cancel_task(&state, &id, &task_id).await?,
    ))
}

/// `GET /v1/sessions/{id}/jobs`。
pub(crate) async fn jobs(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<JobListResponse>, ApiError> {
    Ok(Json(crate::rpc_ops::control::jobs(&state, &id).await?))
}

/// `GET /v1/sessions/{id}/jobs/{jobId}`：详情 + 输出尾部（`?limit=`）。
pub(crate) async fn job(
    State(state): State<RouterState>,
    Path((id, job_id)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<JobDetail>, ApiError> {
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok());
    Ok(Json(
        crate::rpc_ops::control::job(&state, &id, &job_id, limit).await?,
    ))
}

/// `POST /v1/sessions/{id}/jobs/{jobId}/kill`。
pub(crate) async fn kill_job(
    State(state): State<RouterState>,
    Path((id, job_id)): Path<(String, String)>,
) -> Result<(StatusCode, Json<JobKillAck>), ApiError> {
    let ack = crate::rpc_ops::control::kill_job(&state, &id, &job_id).await?;
    Ok((StatusCode::OK, Json(ack)))
}
