//! 定时任务管理 REST 薄适配（`/v1/tasks*`）。
//!
//! 业务实现在 [`crate::rpc_ops::schedules`]（与 RPC 面共用），本模块只做
//! 「HTTP 语义 ↔ 类型化调用」转换（路径参数 / JSON body / 状态码）。

use axum::extract::{Path, State};
use axum::Json;

use crate::rest::error::ApiError;
use crate::router::RouterState;

pub(crate) use crate::rpc_ops::schedules::{
    CreateTaskRequest, FrequencySpec, TaskDto, UpdateTaskRequest,
};

/// `GET /v1/tasks`：全部任务（跨会话聚合，按下次触发时间升序）。
pub(crate) async fn list_tasks(
    State(state): State<RouterState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::schedules::list_tasks(&state)))
}

/// `POST /v1/tasks`：创建任务。
pub(crate) async fn create_task(
    State(state): State<RouterState>,
    Json(body): Json<CreateTaskRequest>,
) -> Result<Json<TaskDto>, ApiError> {
    Ok(Json(crate::rpc_ops::schedules::create_task(&state, body).await?))
}

/// `PATCH /v1/tasks/{id}`：启停与编辑（标题 / 指令 / 频率）。
pub(crate) async fn update_task(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateTaskRequest>,
) -> Result<Json<TaskDto>, ApiError> {
    Ok(Json(crate::rpc_ops::schedules::update_task(&state, &id, body)?))
}

/// `DELETE /v1/tasks/{id}`。
pub(crate) async fn delete_task(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::schedules::delete_task(&state, &id)?))
}

/// `POST /v1/tasks/{id}/run`：立即执行。
pub(crate) async fn run_task(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::schedules::run_task(&state, &id).await?))
}
