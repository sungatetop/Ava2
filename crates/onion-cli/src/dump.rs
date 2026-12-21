//! 配置导出（`onion-cli config dump|schema|default`）。
//!
//! 对齐 dsh 的三件导出入口（`apps/cli/src/dump-config.ts`），**不含** profile /
//! patch 机制：onion 的配置来源是「环境变量基线 + CLI 覆盖」，没有 profile 层。
//! - `config dump`：打印当前生效配置（顶层运行参数覆盖已应用），密钥脱敏；
//! - `config schema`：打印配置项契约（key / 环境变量 / 类型）；
//! - `config default`：打印环境基线（不含运行参数覆盖）。
//!
//! 三者的条目集合同源（[`entries`]），不维护第二份清单。

use onion::config::Config;
use serde_json::{json, Map, Value};

use crate::cli::{exit_code, ConfigAction, RunArgs};

/// `config` 子命令入口：打印对应档位并返回退出码。
pub fn run(action: &ConfigAction, run_args: &RunArgs) -> i32 {
    let payload = match action {
        ConfigAction::Dump => config_json(&crate::headless::build_config(run_args)),
        ConfigAction::Schema => schema_json(),
        ConfigAction::Default => config_json(&Config::from_env()),
    };
    match serde_json::to_string_pretty(&payload) {
        Ok(text) => {
            println!("{text}");
            exit_code::SUCCESS
        }
        Err(error) => {
            eprintln!("error: 配置导出失败: {error}");
            exit_code::TURN_FAILED
        }
    }
}

/// 当前生效配置投影（密钥脱敏）。
pub fn config_json(config: &Config) -> Value {
    let mut object = Map::new();
    for (key, _, value) in entries(config) {
        object.insert(key.to_string(), value);
    }
    Value::Object(object)
}

/// 配置项契约：条目集合与 [`config_json`] 同源，类型由实际取值推断。
pub fn schema_json() -> Value {
    let entries = entries(&Config::from_env());
    let items: Vec<Value> = entries
        .iter()
        .map(|(key, env, value)| {
            json!({
                "key": key,
                "env": env,
                "type": type_name(value),
            })
        })
        .collect();
    json!({ "items": items })
}

/// 单一事实来源：配置项清单（key / 环境变量 / 生效取值）。
///
/// 密钥类（`api_key` / `web_search_api_key` / `a2a_token`）一律脱敏，
/// 导出结果可安全贴进 issue。
fn entries(config: &Config) -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("model", "SMOKE_LLM_MODEL", json!(config.model)),
        ("base_url", "SMOKE_LLM_BASE_URL", json!(config.base_url)),
        ("api_key", "SMOKE_LLM_API_KEY", json!(redact(&config.api_key))),
        ("max_tokens", "SMOKE_LLM_MAX_TOKENS", json!(config.max_tokens)),
        ("temperature", "—", json!(config.temperature)),
        ("max_retries", "—", json!(config.max_retries)),
        ("tool_timeout_ms", "—", json!(config.tool_timeout.as_millis())),
        ("max_parallel_tools", "ONION_MAX_PARALLEL_TOOLS", json!(config.max_parallel_tools)),
        ("include_identity", "—", json!(config.include_identity)),
        ("include_runtime_context", "—", json!(config.include_runtime_context)),
        ("persona_prefix", "—", json!(config.persona_prefix)),
        ("persona_suffix", "—", json!(config.persona_suffix)),
        ("tool_order", "—", json!(config.tool_order)),
        ("context_window_tokens", "SMOKE_LLM_CONTEXT_WINDOW", json!(config.context_window_tokens)),
        ("compact_threshold_ratio", "SMOKE_COMPACT_THRESHOLD_RATIO", json!(config.compact_threshold_ratio)),
        ("compact_retain_ratio", "SMOKE_COMPACT_RETAIN_RATIO", json!(config.compact_retain_ratio)),
        ("compact_max_retries", "SMOKE_COMPACT_MAX_RETRIES", json!(config.compact_max_retries)),
        ("reserved_completion_tokens", "SMOKE_LLM_RESERVED_COMPLETION", json!(config.reserved_completion_tokens)),
        ("compact_headroom_tokens", "SMOKE_COMPACT_HEADROOM_TOKENS", json!(config.compact_headroom_tokens)),
        ("compact_model_policy_count", "—", json!(config.compact_model_policies.len())),
        ("workspace_enabled", "ONION_WORKSPACE_ENABLED", json!(config.workspace_enabled)),
        ("workspace_max_bytes", "ONION_WORKSPACE_MAX_BYTES", json!(config.workspace_max_bytes)),
        ("approval_preset", "ONION_PRESET", json!(config.approval_preset)),
        ("approval_policy", "ONION_APPROVAL_POLICY", json!(config.approval_policy.map(onion::approval::ApprovalPolicy::as_str))),
        ("extra_writable_dirs", "--add-dir", json!(paths(&config.extra_writable_dirs))),
        ("allow_parallel_in_progress", "ONION_ALLOW_PARALLEL_IN_PROGRESS", json!(config.allow_parallel_in_progress)),
        ("web_search_base_url", "ONION_WEB_SEARCH_BASE_URL", json!(config.web_search_base_url)),
        ("web_search_provider", "ONION_WEB_SEARCH_PROVIDER", json!(config.web_search_provider)),
        ("web_search_api_key", "ONION_WEB_SEARCH_API_KEY", json!(redact(&config.web_search_api_key))),
        ("web_search_model", "ONION_WEB_SEARCH_MODEL", json!(config.web_search_model)),
        ("web_search_max_results", "ONION_WEB_SEARCH_MAX_RESULTS", json!(config.web_search_max_results)),
        ("web_search_max_queries", "ONION_WEB_SEARCH_MAX_QUERIES", json!(config.web_search_max_queries)),
        ("web_fetch_max_output_chars", "ONION_WEB_FETCH_MAX_OUTPUT_CHARS", json!(config.web_fetch_max_output_chars)),
        ("session_query_max_results", "ONION_SESSION_QUERY_MAX_RESULTS", json!(config.session_query_max_results)),
        ("present_max_files", "ONION_PRESENT_MAX_FILES", json!(config.present_max_files)),
        ("terminal_enable_background", "ONION_TERMINAL_ENABLE_BACKGROUND", json!(config.terminal_enable_background)),
        ("terminal_max_result_chars", "ONION_TERMINAL_MAX_RESULT_CHARS", json!(config.terminal_max_result_chars)),
        ("sandbox_executable", "ONION_SANDBOX_EXE", json!(config.sandbox_executable.as_ref().map(|path| path.display().to_string()))),
        ("mcp_servers_config", "ONION_MCP_SERVERS", json!(config.mcp_servers_config.as_ref().map(|path| path.display().to_string()))),
        ("workspace_deps_source", "ONION_WORKSPACE_DEPS_SOURCE", json!(config.workspace_deps_source.as_ref().map(|path| path.display().to_string()))),
        ("agent_preset", "ONION_AGENT_PRESET", json!(config.agent_preset)),
        ("agents_dir", "ONION_AGENTS_DIR", json!(config.agents_dir.as_ref().map(|path| path.display().to_string()))),
        ("subagent_model_selection_count", "ONION_SUBAGENT_MODEL_SELECTION", json!(config.subagent_model_selection.as_ref().map_or(0, Vec::len))),
        ("agent_team_enabled", "ONION_AGENT_TEAM", json!(config.agent_team.is_some())),
        ("a2a_token", "ONION_A2A_TOKEN", json!(config.a2a_token.as_deref().map(redact))),
        ("prompt_cache_key", "ONION_PROMPT_CACHE_KEY", json!(config.prompt_cache_key)),
        ("time_context", "ONION_TIME_CONTEXT", json!(config.time_context)),
        ("allowed_tools", "--allowed-tools", json!(config.allowed_tools)),
        ("disallowed_tools", "--disallowed-tools", json!(config.disallowed_tools)),
        ("append_system_prompt", "--append-system-prompt", json!(config.append_system_prompt)),
    ]
}

/// 密钥脱敏：空值保持空串（便于区分「未配置」与「已配置」）。
fn redact(secret: &str) -> String {
    if secret.is_empty() { String::new() } else { "***redacted***".to_string() }
}

fn paths(paths: &[std::path::PathBuf]) -> Vec<String> {
    paths.iter().map(|path| path.display().to_string()).collect()
}

/// JSON 取值的类型名（schema 用）。
fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
#[path = "dump_tests.rs"]
mod tests;
