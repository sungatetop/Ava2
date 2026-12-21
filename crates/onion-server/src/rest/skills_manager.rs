//! skills-manager REST 薄适配（`/v1/skills-manager`）。
//!
//! 业务实现在 [`crate::rpc_ops::skills`]（与 RPC 面共用），本模块只做
//! 「HTTP 语义 ↔ 类型化调用」转换（query 参数 / JSON body）。

use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::Json;

use crate::rest::capabilities::session_param;
use crate::rest::error::ApiError;
use crate::router::RouterState;

pub(crate) use crate::rpc_ops::skills::{SetSkillManagerRequest, SkillManagerInfo};

/// `GET /v1/skills-manager?session=<id>`：当前禁用清单。
pub(crate) async fn get_skill_manager(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<SkillManagerInfo>, ApiError> {
    let session = session_param(&state, &query).await?;
    Ok(Json(
        crate::rpc_ops::skills::get_skill_manager(&state, &session.id).await?,
    ))
}

/// `PUT /v1/skills-manager?session=<id>`：全量替换禁用清单。
pub(crate) async fn put_skill_manager(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
    Json(request): Json<SetSkillManagerRequest>,
) -> Result<Json<SkillManagerInfo>, ApiError> {
    let session = session_param(&state, &query).await?;
    Ok(Json(
        crate::rpc_ops::skills::put_skill_manager(&state, &session.id, request).await?,
    ))
}
