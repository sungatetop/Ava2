//! 会话生命周期与消息端点（`/v1/sessions*`）。
//!
//! 薄适配：业务实现在 [`crate::rpc_ops::sessions`]（与 RPC 面共用），
//! 本模块只做「HTTP 语义 ↔ 类型化调用」转换（状态码 / 查询参数 / 路径参数）。

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;

use crate::rest::dto::{
    CancelAck, CompactAck, CreateSessionRequest, ForkRequest, ForkResponse, MessageAck,
    PostMessageRequest, SessionInfo, SessionListResponse, TodoResponse,
};
use crate::rest::error::ApiError;
use crate::router::RouterState;

/// `GET /v1/sessions`：进程内 live 会话与磁盘会话合并（`?live=true` 仅 live）。
pub(crate) async fn list(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<SessionListResponse>, ApiError> {
    let live_only = query
        .get("live")
        .is_some_and(|value| value.as_str() == "true");
    let cwd = query.get("cwd").map(String::as_str);
    Ok(Json(
        crate::rpc_ops::sessions::list(&state, live_only, cwd).await?,
    ))
}

/// `POST /v1/sessions`：显式创建（缺省 `interactive=true`）。
pub(crate) async fn create(
    State(state): State<RouterState>,
    Json(request): Json<CreateSessionRequest>,
) -> Result<(StatusCode, Json<SessionInfo>), ApiError> {
    let info = crate::rpc_ops::sessions::create(&state, request).await?;
    Ok((StatusCode::CREATED, Json(info)))
}

/// `GET /v1/sessions/{id}`。
pub(crate) async fn get(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<SessionInfo>, ApiError> {
    Ok(Json(crate::rpc_ops::sessions::get(&state, &id).await?))
}

/// `DELETE /v1/sessions/{id}`。
pub(crate) async fn remove(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    crate::rpc_ops::sessions::remove(&state, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/sessions/{id}/fork`。
pub(crate) async fn fork(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(request): Json<ForkRequest>,
) -> Result<(StatusCode, Json<ForkResponse>), ApiError> {
    let response = crate::rpc_ops::sessions::fork(&state, &id, request).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

/// `GET /v1/sessions/{id}/messages`：durable 事件全量（回放重建依据）。
pub(crate) async fn messages(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<onion::session::SessionEvent>>, ApiError> {
    Ok(Json(crate::rpc_ops::sessions::messages(&state, &id).await?))
}

/// `POST /v1/sessions/{id}/messages`：缺省 `202` 异步，`wait=true` 同步等轮次结束。
pub(crate) async fn post_message(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(request): Json<PostMessageRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let (ack, waited): (MessageAck, bool) =
        crate::rpc_ops::sessions::post_message(&state, &id, request).await?;
    let status = if waited {
        StatusCode::OK
    } else {
        StatusCode::ACCEPTED
    };
    Ok((status, Json(ack)))
}

/// `POST /v1/sessions/{id}/interrupt`：取消在飞轮次。
pub(crate) async fn interrupt(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<CancelAck>, ApiError> {
    Ok(Json(crate::rpc_ops::sessions::interrupt(&state, &id).await?))
}

/// `POST /v1/sessions/{id}/compact`：投递压缩信号；空闲时立即直驱压缩事务。
pub(crate) async fn compact(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<(StatusCode, Json<CompactAck>), ApiError> {
    let ack = crate::rpc_ops::sessions::compact(&state, &id).await?;
    Ok((StatusCode::ACCEPTED, Json(ack)))
}

/// `GET /v1/sessions/{id}/todos`：最近一次 `todo/write` 快照。
pub(crate) async fn todos(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<TodoResponse>, ApiError> {
    Ok(Json(crate::rpc_ops::sessions::todos(&state, &id).await?))
}
