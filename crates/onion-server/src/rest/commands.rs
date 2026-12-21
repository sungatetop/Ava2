//! 斜杠命令执行端点（`POST /v1/sessions/{id}/commands`）。
//!
//! 薄适配：业务实现在 [`crate::rpc_ops::commands`]（与 RPC 面共用）。

use axum::extract::{Path, State};
use axum::Json;

use crate::rest::dto::{CommandResultInfo, RunCommandRequest};
use crate::rest::error::ApiError;
use crate::router::RouterState;

/// 执行一条斜杠命令。
pub(crate) async fn run(
    State(state): State<RouterState>,
    Path(id): Path<String>,
    Json(body): Json<RunCommandRequest>,
) -> Result<Json<CommandResultInfo>, ApiError> {
    Ok(Json(
        crate::rpc_ops::commands::run(&state, &id, body).await?,
    ))
}
