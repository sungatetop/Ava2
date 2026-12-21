//! 模型 / 供应商写面 REST 薄适配（`/v1/models*`、`/v1/providers*`）。
//!
//! 业务实现在 [`crate::rpc_ops::models`]（与 RPC 面共用），本模块只做
//! 「HTTP 语义 ↔ 类型化调用」转换（路径参数 / JSON body / 响应体）。

use axum::extract::{Path, State};
use axum::Json;

use crate::rest::error::ApiError;
use crate::router::RouterState;

pub(crate) use crate::rpc_ops::models::{
    AddModelRequest, AddProviderRequest, TestModelRequest, TestModelResult,
};

/// `POST /v1/models`：新增（或替换同 id）模型。
pub(crate) async fn add_model(
    State(state): State<RouterState>,
    Json(body): Json<AddModelRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::models::add_model(&state, body)?))
}

/// `DELETE /v1/models/{provider}/{model}`：移除模型。默认模型不可删（先切换）。
pub(crate) async fn remove_model(
    State(state): State<RouterState>,
    Path((provider, model)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::models::remove_model(
        &state, &provider, &model,
    )?))
}

/// `PUT /v1/models/default` 请求体。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetDefaultRequest {
    pub model: String,
}

/// `PUT /v1/models/default`：设置默认模型。
pub(crate) async fn set_default(
    State(state): State<RouterState>,
    Json(body): Json<SetDefaultRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::models::set_default(&state, &body.model)?))
}

/// `POST /v1/providers`。
pub(crate) async fn add_provider(
    State(state): State<RouterState>,
    Json(body): Json<AddProviderRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::models::add_provider(&state, body)?))
}

/// `DELETE /v1/providers/{id}`：移除供应商；组内仍有模型时 409（先清空模型）。
pub(crate) async fn remove_provider(
    State(state): State<RouterState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    Ok(Json(crate::rpc_ops::models::remove_provider(&state, &id)?))
}

/// `POST /v1/models/test`。
pub(crate) async fn test_model(
    State(state): State<RouterState>,
    Json(body): Json<TestModelRequest>,
) -> Result<Json<TestModelResult>, ApiError> {
    Ok(Json(crate::rpc_ops::models::test_model(&state, body).await?))
}
