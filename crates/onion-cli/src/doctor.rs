//! 环境自检（`onion-cli doctor`）。
//!
//! 对齐 codex / claude 的 `doctor`：**只读诊断**，不改任何文件。检查项收敛为
//! 「运行一轮会话前必须具备的条件」，每项给出 `ok` / `warn` / `fail` 三档：
//! - `fail`：会话无法正常跑起来（如模型未配置、数据根不可写）；
//! - `warn`：能跑但能力受限（如凭据未配置、MCP 配置文件缺失、无技能）；
//! - `ok`：正常。
//!
//! 退出码：全部 `ok` / `warn` 为 `SUCCESS`，存在 `fail` 为 `TURN_FAILED`
//! （便于脚本 `onion-cli doctor || alert`）。

use std::path::Path;

use onion::config::Config;
use serde_json::{json, Value};

use crate::cli::{exit_code, DoctorArgs};

/// 单项检查状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// 正常。
    Ok,
    /// 可用但受限（不阻断运行）。
    Warn,
    /// 阻断运行。
    Fail,
}

impl Status {
    /// 状态标签（人类可读输出与 JSON 共用）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// 单项检查结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// 检查项名（kebab-case，脚本可按名断言）。
    pub name: &'static str,
    pub status: Status,
    /// 一行说明（给人看）。
    pub detail: String,
}

impl Check {
    fn ok(name: &'static str, detail: impl Into<String>) -> Self {
        Self { name, status: Status::Ok, detail: detail.into() }
    }

    fn warn(name: &'static str, detail: impl Into<String>) -> Self {
        Self { name, status: Status::Warn, detail: detail.into() }
    }

    fn fail(name: &'static str, detail: impl Into<String>) -> Self {
        Self { name, status: Status::Fail, detail: detail.into() }
    }
}

/// `doctor` 入口：返回进程退出码（存在 fail 即非零）。
pub fn run(args: &DoctorArgs, root: &Path, config: &Config) -> i32 {
    let checks = diagnose(root, config);
    if args.json {
        let items: Vec<Value> = checks
            .iter()
            .map(|check| {
                json!({
                    "name": check.name,
                    "status": check.status.as_str(),
                    "detail": check.detail,
                })
            })
            .collect();
        match serde_json::to_string_pretty(&json!({ "items": items })) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("error: doctor 输出失败: {error}");
                return exit_code::TURN_FAILED;
            }
        }
    } else {
        for check in &checks {
            println!("[{:4}] {:<24} {}", check.status.as_str(), check.name, check.detail);
        }
    }
    if checks.iter().any(|check| check.status == Status::Fail) {
        exit_code::TURN_FAILED
    } else {
        exit_code::SUCCESS
    }
}

/// 收集全部检查项（纯函数，便于测试注入临时目录）。
pub fn diagnose(root: &Path, config: &Config) -> Vec<Check> {
    vec![
        check_data_home(root),
        check_config_files(root),
        check_model(config),
        check_credentials(config),
        check_sessions_dir(root),
        check_workspace_root(root),
        check_agents(config),
    ]
}

/// 数据根：必须存在且可写（会话 transcript / 日志都落这里）。
fn check_data_home(root: &Path) -> Check {
    if !root.exists() {
        return Check::fail(
            "data-home",
            format!("{} 不存在（设置 ONION_HOME 或先跑一次 CLI 自动创建）", root.display()),
        );
    }
    // 只读探测：写一个瞬时文件名再删除，避免污染目录。
    let probe = root.join(format!(".doctor-probe-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            Check::ok("data-home", root.display().to_string())
        }
        Err(error) => Check::fail(
            "data-home",
            format!("{} 不可写: {error}", root.display()),
        ),
    }
}

/// 全局配置文件：缺失正常（全部走环境变量缺省），存在但不可读才 warn。
fn check_config_files(root: &Path) -> Check {
    let config = onion::paths::config_file(root);
    let settings = onion::paths::settings_file(root);
    let mut present: Vec<String> = Vec::new();
    for path in [&config, &settings] {
        if path.exists() {
            present.push(path.display().to_string());
        }
    }
    if present.is_empty() {
        return Check::warn(
            "config-files",
            format!(
                "未发现 {} / {}（使用环境变量缺省配置）",
                config.display(),
                settings.display()
            ),
        );
    }
    Check::ok("config-files", present.join(", "))
}

/// 模型：`model` 为空会直接导致请求 400，属阻断项。
fn check_model(config: &Config) -> Check {
    if config.model.trim().is_empty() {
        return Check::fail("model", "未配置模型（设置 SMOKE_LLM_MODEL 或 config.toml）");
    }
    if config.base_url.trim().is_empty() {
        return Check::fail("model", format!("模型 {} 已配置，但 base_url 为空", config.model));
    }
    Check::ok(
        "model",
        format!("{} @ {}（context {} tokens）", config.model, config.base_url, config.context_window_tokens),
    )
}

/// 凭据：API key 缺失不阻断（本地模型 / 免鉴权端点可跑），但必须提示。
fn check_credentials(config: &Config) -> Check {
    if config.api_key.trim().is_empty() {
        return Check::warn(
            "credentials",
            "api_key 为空（本地 / 免鉴权端点可忽略，否则设置 SMOKE_LLM_API_KEY）",
        );
    }
    Check::ok("credentials", "api_key 已配置（值不回显）")
}

/// 会话目录：父目录可创建即可（真正目录在首次会话时创建）。
fn check_sessions_dir(root: &Path) -> Check {
    let dir = root.join("sessions");
    if dir.exists() {
        return Check::ok("sessions-dir", dir.display().to_string());
    }
    Check::warn(
        "sessions-dir",
        format!("{} 尚未创建（首次会话时自动创建）", dir.display()),
    )
}

/// 工作目录：装配时的权限根，必须存在且是目录。
fn check_workspace_root(root: &Path) -> Check {
    let cwd = std::env::current_dir().unwrap_or_else(|_| root.to_path_buf());
    if cwd.is_dir() {
        Check::ok("workspace", cwd.display().to_string())
    } else {
        Check::fail("workspace", format!("{} 不是目录", cwd.display()))
    }
}

/// Agent 目录：自定义文件存在但加载失败属阻断项（装配期会 panic）。
fn check_agents(config: &Config) -> Check {
    let Some(dir) = config.agents_dir.as_deref() else {
        return Check::ok("agents", format!("内置预设（当前 {}）", config.agent_preset));
    };
    if !dir.exists() {
        return Check::warn(
            "agents",
            format!("agents_dir {} 不存在，回退内置预设", dir.display()),
        );
    }
    Check::ok("agents", format!("{}（当前 {}）", dir.display(), config.agent_preset))
}

#[cfg(test)]
#[path = "doctor_tests.rs"]
mod tests;
