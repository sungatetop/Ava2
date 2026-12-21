//! 技能管理：工作区禁用清单读写 + 技能广场安装。
//!
//! - 禁用清单落 `<projectRoot>/.onion/skills-manager.json`：读 fail-open，
//!   写全量替换（非法名 400、去重排序、tmp + rename 原子写）；
//! - 技能广场安装：下载 zip → 安全解包 → SKILL.md 校验 → 注册表 refresh。
//!
//! 本模块承载类型化业务，REST 面（`crate::rest::skills_manager` /
//! `crate::rest::skill_hub`）与 RPC 面（`super::ServerOps`）共用同一份实现。

use serde::{Deserialize, Serialize};

use crate::rest::error::ApiError;
use crate::router::RouterState;

use onion::skill::disable::{read_disabled_names, write_disabled_names};

/// 禁用名单（排序稳定输出）+ 落盘文件绝对路径。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkillManagerInfo {
    pub disabled: Vec<String>,
    pub file: String,
}

/// 全量替换入参。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetSkillManagerRequest {
    pub disabled: Vec<String>,
}

/// 读当前禁用清单（缺文件 / 非法 JSON fail-open 为空集）。
pub(crate) async fn get_skill_manager(
    state: &RouterState,
    session_id: &str,
) -> Result<SkillManagerInfo, ApiError> {
    let session = crate::rest::require_session(state, session_id).await?;
    let working_dir = session.handle.session_cwd.current().as_ref().clone();
    Ok(skill_manager_info(&working_dir))
}

/// 全量替换禁用清单：校验（非法名 400）→ 去重排序 → 原子写落盘 → 回读。
pub(crate) async fn put_skill_manager(
    state: &RouterState,
    session_id: &str,
    request: SetSkillManagerRequest,
) -> Result<SkillManagerInfo, ApiError> {
    let session = crate::rest::require_session(state, session_id).await?;
    if let Some(name) = request.disabled.iter().find(|name| !onion::skill::is_skill_name(name)) {
        return Err(ApiError::bad_request(
            "invalid_skill_name",
            format!("\"{name}\" is not a valid kebab-case skill name"),
        ));
    }
    let working_dir = session.handle.session_cwd.current().as_ref().clone();
    let path = write_disabled_names(&working_dir, &request.disabled)
        .map_err(|error| ApiError::internal(format!("write skills-manager.json failed: {error}")))?;
    let mut disabled: Vec<String> = read_disabled_names(&path).into_iter().collect();
    disabled.sort();
    Ok(SkillManagerInfo { disabled, file: path.display().to_string() })
}

/// 按 cwd 组装出参（名单排序稳定输出）。
fn skill_manager_info(working_dir: &std::path::Path) -> SkillManagerInfo {
    let mut disabled = super::capabilities::disabled_names_for(working_dir)
        .into_iter()
        .collect::<Vec<String>>();
    disabled.sort();
    let file = onion::skill::disable::manager_file_path(Some(working_dir))
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    SkillManagerInfo { disabled, file }
}

/// 技能广场安装：`session` 已定位，`slug` 为技能广场标识。
pub(crate) async fn install_skill_hub(
    state: &RouterState,
    session_id: &str,
    slug: &str,
) -> Result<serde_json::Value, ApiError> {
    let session = crate::rest::require_session(state, session_id).await?;
    let response = crate::rest::skill_hub::install_into(&session, slug).await?;
    Ok(serde_json::to_value(response).unwrap_or(serde_json::Value::Null))
}
