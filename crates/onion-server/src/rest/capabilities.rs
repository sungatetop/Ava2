//! 能力枚举与资料库读面：health / meta / config / models / agents / tools /
//! skills / mcp / schedules / memory。
//!
//! 服务级端点（health / meta / config / models / agents）无会话依赖；会话级
//! 端点（tools / skills / mcp / schedules）需 `?session=<id>` 定位 live 会话的
//! 装配状态。

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::Json;

use crate::rest::dto::{
    AgentInfo, ConfigInfo, HealthInfo, McpListResponse, McpProbeResponse, McpReconcileResponse,
    McpResyncResponse, MemoryFileInfo, MemoryListResponse, MetaInfo, ModelsInfo, PeersResponse,
    ScheduleListResponse, SkillListResponse, ToolListResponse,
};
use crate::rest::error::ApiError;
use crate::rest::require_session;
use crate::router::RouterState;

// ---------------- 运维与元信息 ----------------

/// `GET /v1/health`（进程存活 + 版本 + 运行时长）。
pub(crate) async fn health(State(state): State<RouterState>) -> Json<HealthInfo> {
    Json(crate::rpc_ops::capabilities::health(&state))
}

/// `GET /v1/meta`（工作区与会话落盘位置 + 能力清单 + 实例身份）。
pub(crate) async fn meta(State(state): State<RouterState>) -> Json<MetaInfo> {
    Json(crate::rpc_ops::capabilities::meta(
        &state,
        crate::rpc_ops::capabilities::REST_PROTOCOL,
    ))
}

/// `GET /v1/peers`：对端实例表（`ONION_A2A_PEERS`，未配置返回空表）。
pub(crate) async fn peers(State(state): State<RouterState>) -> Json<PeersResponse> {
    Json(crate::rpc_ops::capabilities::peers(&state))
}

/// `GET /v1/config`（脱敏：不含密钥）。
pub(crate) async fn config(State(state): State<RouterState>) -> Json<ConfigInfo> {
    Json(crate::rpc_ops::capabilities::config(&state))
}

/// `GET /v1/models`（供应商目录；`apiKey` 不外泄）。
pub(crate) async fn models(State(state): State<RouterState>) -> Json<ModelsInfo> {
    Json(crate::rpc_ops::capabilities::models(&state))
}

// ---------------- 能力枚举 ----------------

/// `GET /v1/agents`：`?session=` 优先用 live 会话目录，否则按当前工作区加载。
pub(crate) async fn agents(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Vec<AgentInfo>>, ApiError> {
    let agents =
        crate::rpc_ops::capabilities::agents(&state, query.get("session").map(String::as_str)).await?;
    Ok(Json(agents))
}

/// `GET /v1/tools?session=<id>`：当前 Agent 工具面的工具清单 + 风险等级。
pub(crate) async fn tools(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<ToolListResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    let response = crate::rpc_ops::capabilities::tools(&state, &session.id).await?;
    Ok(Json(response))
}

/// `GET /v1/skills?session=<id>`：会话工作区的技能目录（**含禁用技能**，仅
/// `enabled` 标记状态——管理界面需要看到全部）。
pub(crate) async fn skills(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<SkillListResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    let response = crate::rpc_ops::capabilities::skills(&state, &session.id).await?;
    Ok(Json(response))
}

/// `GET /v1/mcp/servers?session=<id>`：运行期 MCP server 与其桥接工具/状态。
pub(crate) async fn mcp_servers(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<McpListResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    let response = crate::rpc_ops::capabilities::mcp_servers(&state, &session.id).await?;
    Ok(Json(response))
}

/// `POST /v1/mcp/servers/{name}/probe?session=<id>`：独立一次性连接探活
/// （纯诊断，不改运行期状态），失败按 `connect` / `list` 阶段归因。
pub(crate) async fn mcp_probe(
    State(state): State<RouterState>,
    Path(name): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<McpProbeResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    let config = session
        .handle
        .mcp_bridge
        .configs()
        .into_iter()
        .find(|server| server.server_name() == name)
        .ok_or_else(|| mcp_server_not_found(&name))?;
    let result = tokio::task::spawn_blocking(move || onion::mcp_resources::probe(&config))
        .await
        .map_err(|error| ApiError::internal(format!("probe join failed: {error}")))?;
    Ok(Json(McpProbeResponse {
        ok: result.ok,
        stage: result.stage.as_ref().map(onion::mcp_resources::McpProbeStage::as_str),
        message: result.message,
        duration_ms: result.duration_ms,
        tool_names: result.tool_names,
    }))
}

/// `POST /v1/mcp/servers/{name}/resync?session=<id>`：重拉 `tools/list` 原子换装
/// （发现失败保持现网不动），同时承担 restart 语义——无实例可重建，
/// 重发现即等效重生。
pub(crate) async fn mcp_resync(
    State(state): State<RouterState>,
    Path(name): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<McpResyncResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    if !session
        .handle
        .mcp_bridge
        .configs()
        .iter()
        .any(|server| server.server_name() == name)
    {
        return Err(mcp_server_not_found(&name));
    }
    let bridge = session.handle.mcp_bridge.clone();
    let registry = session.handle.tools_handle.clone();
    let server = name.clone();
    let (removed, added) = tokio::task::spawn_blocking(move || bridge.resync(&server, &registry))
        .await
        .map_err(|error| ApiError::internal(format!("resync join failed: {error}")))?
        .map_err(ApiError::internal)?;
    Ok(Json(McpResyncResponse { server: name, removed, added }))
}

/// `POST /v1/mcp/reconcile?session=<id>`：重跑配置发现并把运行期实例集收敛到
/// 期望配置集（新增挂载 / 变更重建 / 消失卸载 / 未变保持）。
///
/// onion 无 cordis 配置变更事件源，故由管理面显式触发；发现输入与装配期同源
/// （`data_home/mcp.json` → `<workspace>/.onion/mcp.json` → `ONION_MCP_SERVERS`）。
pub(crate) async fn mcp_reconcile(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<McpReconcileResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    let root = session.handle.session_cwd.root().to_path_buf();
    let explicit = std::env::var_os("ONION_MCP_SERVERS").map(std::path::PathBuf::from);
    let (desired, notes) = onion::mcp_resources::discover_servers(
        root.as_path(),
        &onion::paths::data_home(),
        explicit.as_deref(),
    );
    let bridge = session.handle.mcp_bridge.clone();
    let registry = session.handle.tools_handle.clone();
    let resources = session.handle.mcp_resources.clone();
    let report = tokio::task::spawn_blocking(move || {
        bridge.reconcile(desired, &registry, &resources)
    })
    .await
    .map_err(|error| ApiError::internal(format!("reconcile join failed: {error}")))?;
    let mut all_notes = notes;
    all_notes.extend(report.notes);
    Ok(Json(McpReconcileResponse {
        added: report.added,
        rebuilt: report.rebuilt,
        removed: report.removed,
        unchanged: report.unchanged,
        notes: all_notes,
    }))
}

/// MCP server 未配置（probe / resync 共用 404）。
fn mcp_server_not_found(name: &str) -> ApiError {
    ApiError::not_found("mcp_server_not_found", format!("unknown MCP server `{name}`"))
}

/// `GET /v1/schedules?session=<id>`：会话绑定的 active 提醒。
pub(crate) async fn schedules(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<ScheduleListResponse>, ApiError> {
    let session = session_param(&state, &query).await?;
    let response = crate::rpc_ops::capabilities::schedules(&state, &session.id).await?;
    Ok(Json(response))
}

// ---------------- 记忆资料库 ----------------

/// `GET /v1/memory`：记忆索引（`?session=` 时用该会话的权限根，否则兜底工作目录）。
pub(crate) async fn memory_list(
    State(state): State<RouterState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<MemoryListResponse>, ApiError> {
    let response =
        crate::rpc_ops::capabilities::memory_list(&state, query.get("session").map(String::as_str))
            .await?;
    Ok(Json(response))
}

/// `GET /v1/memory/{file}`：读取单条记忆全文（`?session=` 同上）。
pub(crate) async fn memory_get(
    State(state): State<RouterState>,
    Path(file): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<MemoryFileInfo>, ApiError> {
    let response = crate::rpc_ops::capabilities::memory_get(
        &state,
        query.get("session").map(String::as_str),
        &file,
    )
    .await?;
    Ok(Json(response))
}

// ---------------- 内部助手 ----------------

/// 取 `?session=` 指向的 live 会话（缺失 / 不存在均为 400/404）。
pub(crate) async fn session_param(
    state: &RouterState,
    query: &HashMap<String, String>,
) -> Result<std::sync::Arc<crate::session::ServerSession>, ApiError> {
    let id = query.get("session").ok_or_else(|| {
        ApiError::bad_request(
            "session_required",
            "query parameter `session` is required for this endpoint",
        )
    })?;
    require_session(state, id).await
}
