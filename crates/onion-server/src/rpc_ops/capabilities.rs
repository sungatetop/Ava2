//! 能力枚举读面：agents / tools / skills / mcp-servers / schedules / memory。
//!
//! 会话级读面（tools / skills / mcp-servers / schedules）需 `session_id` 定位
//! live 会话的装配状态；agents / memory 的 `session_id` 可选（缺省按工作区加载）。
//!
//! 另含与能力枚举同一入口的**服务级投影**（health / meta / peers / config /
//! models）：无会话依赖，REST 与 RPC 两面返回同一 DTO，避免两侧字段各自演化。
//!
//! 本模块承载类型化业务，REST 面（`crate::rest::capabilities`）与 RPC 面
//! （`super::ServerOps::capabilities`）共用同一份实现，两侧只做传输语义转换。

use std::collections::HashSet;
use std::sync::PoisonError;

use crate::rest::dto::{
    AgentInfo, CommandSpecInfo, ConfigInfo, HealthInfo, McpListResponse, McpServerInfo,
    McpServerStateInfo, MemoryFileInfo, MemoryInfo, MemoryListResponse, MetaInfo, ModelInfo,
    ModelsInfo, PeersResponse, ProviderInfo, ScheduleListResponse, SkillInfo, SkillListResponse,
    ToolInfo, ToolListResponse,
};
use crate::rest::error::ApiError;
use crate::rest::require_session;
use crate::router::RouterState;

use onion::memory::{MemoryPaths, MemoryStore};
use onion::tools::ToolRegistry;

/// Agent 目录：`session_id` 给定时用会话装配期的目录，否则按当前工作区加载。
pub(crate) async fn agents(
    state: &RouterState,
    session_id: Option<&str>,
) -> Result<Vec<AgentInfo>, ApiError> {
    let catalog = match session_id {
        Some(id) => require_session(state, id).await?.handle.agent_catalog.clone(),
        None => {
            let path = state.config.agents_dir.as_ref().map(|dir| dir.join("agents.yml"));
            onion::preset::AgentCatalog::merged(path.as_deref())
                .map_err(|error| ApiError::internal(error.to_string()))?
        }
    };
    Ok(catalog
        .ids()
        .iter()
        .filter_map(|id| catalog.get(id))
        .map(|agent| AgentInfo {
            id: agent.id.clone(),
            name: agent.name.clone(),
            tools: agent.tools.clone(),
        })
        .collect())
}

/// 当前 Agent 工具面的工具清单 + 风险等级。
pub(crate) async fn tools(state: &RouterState, session_id: &str) -> Result<ToolListResponse, ApiError> {
    let session = require_session(state, session_id).await?;
    let registry: &ToolRegistry = &session.handle.tools_handle;
    let risks = registry.risk_map();
    let agent_tools = registry.state().agent_tools();
    let tools = registry
        .definitions()
        .into_iter()
        .map(|definition| ToolInfo {
            risk: risk_label(risks.get(&definition.name)),
            in_agent: agent_tools.contains(&definition.name),
            name: definition.name,
            description: definition.description,
        })
        .collect();
    Ok(ToolListResponse { tools })
}

/// 会话工作区的技能目录（**含禁用技能**，仅 `enabled` 标记状态——管理界面
/// 需要看到全部）。
pub(crate) async fn skills(
    state: &RouterState,
    session_id: &str,
) -> Result<SkillListResponse, ApiError> {
    let session = require_session(state, session_id).await?;
    let working_dir = session.handle.session_cwd.current().as_ref().clone();
    let summaries = session
        .handle
        .skill_registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .list_all(Some(&working_dir));
    // 禁用集与 registry 同一契约来源（fail-open 读清单文件）。
    let disabled = disabled_names_for(&working_dir);
    let skills = summaries
        .iter()
        .map(|summary| SkillInfo::from_summary(summary, !disabled.contains(&summary.name)))
        .collect();
    Ok(SkillListResponse { skills })
}

/// 当前工作区生效的禁用名集合（skills-manager 清单；fail-open 空集）。
pub(crate) fn disabled_names_for(working_dir: &std::path::Path) -> HashSet<String> {
    onion::skill::disable::manager_file_path(Some(working_dir))
        .map(|path| onion::skill::disable::read_disabled_names(&path))
        .unwrap_or_default()
}

/// 运行期 MCP server 与其桥接工具/状态。
///
/// 配置取自 bridge 的运行期快照（而非装配期 `handle.mcp_servers`），使 reconcile
/// 后的增删在状态视图上立即可见。
pub(crate) async fn mcp_servers(
    state: &RouterState,
    session_id: &str,
) -> Result<McpListResponse, ApiError> {
    let session = require_session(state, session_id).await?;
    let servers = session
        .handle
        .mcp_bridge
        .configs()
        .into_iter()
        .map(|server| {
            let name = server.server_name().to_string();
            // bridge 由同一份配置构造，view 必然存在；缺省 pending 仅作防御。
            let (state, tools) = match session.handle.mcp_bridge.view(&name) {
                Some(view) => (McpServerStateInfo::from_state(&view.state), view.tools),
                None => (
                    McpServerStateInfo {
                        kind: "pending".to_string(),
                        tool_count: None,
                        error: None,
                    },
                    Vec::new(),
                ),
            };
            match server {
                onion::mcp_resources::McpServerConfig::Stdio { command, args, .. } => McpServerInfo {
                    name,
                    transport: "stdio",
                    command: Some(command),
                    args: Some(args),
                    url: None,
                    state,
                    tools,
                },
                onion::mcp_resources::McpServerConfig::StreamableHttp { url, .. } => McpServerInfo {
                    name,
                    transport: "streamable-http",
                    command: None,
                    args: None,
                    url: Some(url),
                    state,
                    tools,
                },
            }
        })
        .collect();
    Ok(McpListResponse { servers })
}

/// 会话绑定的 active 提醒。
pub(crate) async fn schedules(
    state: &RouterState,
    session_id: &str,
) -> Result<ScheduleListResponse, ApiError> {
    let session = require_session(state, session_id).await?;
    let schedules = session.handle.schedule_service.list_views(&session.id);
    Ok(ScheduleListResponse { schedules })
}

/// 记忆索引（`session_id` 给定时用该会话的权限根，否则兜底工作目录）。
pub(crate) async fn memory_list(
    state: &RouterState,
    session_id: Option<&str>,
) -> Result<MemoryListResponse, ApiError> {
    let store = memory_store(state, session_id).await?;
    let headers = store.list().map_err(|error| ApiError::internal(error.to_string()))?;
    let memories = headers
        .into_iter()
        .map(|header| MemoryInfo {
            filename: header.filename,
            description: header.description,
            memory_type: header.memory_type.map(|kind| kind.as_str().to_string()),
            mtime_ms: header.mtime_ms,
        })
        .collect();
    Ok(MemoryListResponse { memories })
}

/// 读取单条记忆全文（`session_id` 同上）。
pub(crate) async fn memory_get(
    state: &RouterState,
    session_id: Option<&str>,
    file: &str,
) -> Result<MemoryFileInfo, ApiError> {
    let store = memory_store(state, session_id).await?;
    let memory = store
        .load(file)
        .map_err(|error| ApiError::internal(error.to_string()))?
        .ok_or_else(|| ApiError::not_found("memory_not_found", format!("memory `{file}` not found")))?;
    Ok(MemoryFileInfo {
        filename: memory.filename,
        name: memory.name,
        description: memory.description,
        memory_type: memory.memory_type.map(|kind| kind.as_str().to_string()),
        body: memory.body,
    })
}

/// 记忆存储：`session_id` 指向 live 会话时用其权限根，否则用兜底工作目录
/// （与引擎记忆工具同一解析路径）。
async fn memory_store(
    state: &RouterState,
    session_id: Option<&str>,
) -> Result<MemoryStore, ApiError> {
    let root = match session_id {
        Some(id) => require_session(state, id).await?.root.clone(),
        None => state.registry.workspace_root().clone(),
    };
    Ok(MemoryStore::new(MemoryPaths::resolve(&root)))
}

// ---------------- 服务级投影（无会话依赖） ----------------

/// REST 面的协议标识（`meta.protocol`）。
pub(crate) const REST_PROTOCOL: &str = "onion-rest/v1";

/// RPC 面的协议标识（`meta.protocol`）。
pub(crate) const RPC_PROTOCOL: &str = "onion-rpc/v1";

/// 进程健康（版本 + 运行时长 + 当前模型）。
pub(crate) fn health(state: &RouterState) -> HealthInfo {
    HealthInfo {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        uptime_ms: onion::session::epoch_millis().saturating_sub(state.started_at_ms),
        model: state.config.model.clone(),
    }
}

/// 服务元信息：工作区、会话落盘位置、能力清单、实例身份、斜杠命令目录。
///
/// `protocol` 由调用面给定（REST / RPC 各自标识），其余字段两面完全一致。
pub(crate) fn meta(state: &RouterState, protocol: &'static str) -> MetaInfo {
    MetaInfo {
        protocol,
        version: env!("CARGO_PKG_VERSION"),
        workspace: state.registry.workspace_root().display().to_string(),
        sessions_dir: state.registry.default_sessions_dir().display().to_string(),
        interactive_default: true,
        features: vec![
            "a2a",
            "sse",
            "ws",
            "approvals",
            "plan",
            "ask_user",
            "jobs",
            "memory",
            "schedules",
            "mcp",
        ],
        instance_id: state.instance_id.clone(),
        commands: command_catalog(),
    }
}

/// 斜杠命令目录（`onion::command::COMMANDS` 的线上投影；前端菜单与帮助同一来源）。
fn command_catalog() -> Vec<CommandSpecInfo> {
    onion::command::COMMANDS
        .iter()
        .map(|spec| CommandSpecInfo {
            name: spec.name,
            aliases: spec.aliases,
            usage: spec.usage,
            summary: spec.summary,
            scope: spec.scope.label(),
        })
        .collect()
}

/// 对端实例表（`ONION_A2A_PEERS`，未配置返回空表）。
pub(crate) fn peers(state: &RouterState) -> PeersResponse {
    PeersResponse { peers: state.peers.as_ref().clone() }
}

/// 运行配置（脱敏：不含密钥）。
pub(crate) fn config(state: &RouterState) -> ConfigInfo {
    ConfigInfo {
        model: state.config.model.clone(),
        base_url: state.config.base_url.clone(),
        max_tokens: state.config.max_tokens,
        approval_preset: state.config.approval_preset.clone(),
        agent_preset: state.config.agent_preset.clone(),
    }
}

/// 供应商 / 模型目录（`apiKey` 不外泄）。
pub(crate) fn models(state: &RouterState) -> ModelsInfo {
    let catalog = onion::provider_catalog::ProviderCatalog::load(
        &onion::paths::data_home(),
        &state.config.model,
    );
    let providers = catalog
        .providers
        .into_iter()
        .map(|provider| ProviderInfo {
            id: provider.id,
            name: provider.name,
            base_url: provider.base_url,
            models: provider
                .models
                .into_iter()
                .map(|model| ModelInfo {
                    id: model.id,
                    name: model.name,
                    description: model.description,
                })
                .collect(),
        })
        .collect();
    ModelsInfo { default_model: catalog.default_model, providers }
}

/// 工具风险等级 → 稳定标签。
fn risk_label(risk: Option<&onion::approval::ToolRisk>) -> &'static str {
    match risk {
        Some(onion::approval::ToolRisk::ReadOnly) => "read_only",
        Some(onion::approval::ToolRisk::WorkspaceWrite) => "workspace_write",
        Some(onion::approval::ToolRisk::Escalating) => "escalating",
        None => "unknown",
    }
}
