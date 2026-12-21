//! 人工输入通道端点：待回填列表 + 审批 / plan 裁决 / 问询三类回填。
//!
//! 薄适配：业务实现在 [`crate::rpc_ops::inputs`]（与 RPC 面共用）。

use axum::extract::{Path, State};
use axum::Json;

use crate::rest::dto::{
    ApprovalReply, PendingListResponse, PlanReviewReply, QuestionReply, ReplyAck,
};
use crate::rest::error::ApiError;
use crate::router::RouterState;

/// `GET /v1/sessions/{id}/pending`：待审批 / 待 plan 裁决 / 待问询列表。
pub(crate) async fn pending(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<PendingListResponse>, ApiError> {
    Ok(Json(crate::rpc_ops::inputs::pending(&state, &id).await?))
}

/// `POST /v1/sessions/{id}/approvals/{requestId}`：`approve` / `approve_for_session` /
/// `deny` / `cancel`。
pub(crate) async fn approval(
    State(state): State<RouterState>,
    Path((id, request_id)): Path<(String, String)>,
    Json(body): Json<ApprovalReply>,
) -> Result<Json<ReplyAck>, ApiError> {
    Ok(Json(
        crate::rpc_ops::inputs::approval(&state, &id, &request_id, body).await?,
    ))
}

/// `POST /v1/sessions/{id}/plan-reviews/{requestId}`：`approve` / `keep_planning` / `dismissed`。
pub(crate) async fn plan_review(
    State(state): State<RouterState>,
    Path((id, request_id)): Path<(String, String)>,
    Json(body): Json<PlanReviewReply>,
) -> Result<Json<ReplyAck>, ApiError> {
    Ok(Json(
        crate::rpc_ops::inputs::plan_review(&state, &id, &request_id, body).await?,
    ))
}

/// `POST /v1/sessions/{id}/questions/{requestId}`：ask_user 答复。
pub(crate) async fn question(
    State(state): State<RouterState>,
    Path((id, request_id)): Path<(String, String)>,
    Json(body): Json<QuestionReply>,
) -> Result<Json<ReplyAck>, ApiError> {
    Ok(Json(
        crate::rpc_ops::inputs::question(&state, &id, &request_id, body).await?,
    ))
}
