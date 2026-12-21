//! MCP server 运维（`onion-cli mcp list|get|add|remove`）。
//!
//! **复用内核同一套读写口径**：读走 [`onion::mcp_resources::discover_servers`]
//! （全局 → 工作区 → 显式路径，同名后者覆盖），解析走
//! [`onion::mcp_resources::parse_servers`]，投影回写走
//! [`McpServerConfig::to_value`]——不在这里另写第二份配置解析器，避免
//! CLI 与运行时对同一文件的理解漂移。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use onion::mcp_resources::{discover_servers, load_servers, McpServerConfig};
use serde_json::{json, Map, Value};

use crate::cli::{exit_code, ConfigScope, McpAction};

/// 配置容器 key（[`parse_servers`] 的同口径）。
const SERVERS_KEY: &str = "servers";

/// `mcp` 子命令入口。
pub fn run(action: &McpAction, root: &Path, data_home: &Path, explicit: Option<&Path>) -> i32 {
    match action {
        McpAction::List(args) => list(args.json, root, data_home, explicit),
        McpAction::Get(args) => get(&args.name, args.json, root, data_home, explicit),
        McpAction::Add(args) => add(args, root, data_home),
        McpAction::Remove(args) => remove(&args.name, root, data_home, explicit),
    }
}

/// 目标配置文件（写入作用域 → 路径；与 [`discover_servers`] 的候选路径同源）。
pub(crate) fn config_path(scope: ConfigScope, root: &Path, data_home: &Path) -> PathBuf {
    match scope {
        ConfigScope::Workspace => root.join(".onion").join("mcp.json"),
        ConfigScope::Global => data_home.join("mcp.json"),
    }
}

fn list(json_out: bool, root: &Path, data_home: &Path, explicit: Option<&Path>) -> i32 {
    let (servers, notes) = discover_servers(root, data_home, explicit);
    for note in &notes {
        eprintln!("{note}");
    }
    if json_out {
        let values: Vec<Value> = servers.iter().map(McpServerConfig::to_value).collect();
        println!("{}", json!({ SERVERS_KEY: values }));
        return exit_code::SUCCESS;
    }
    if servers.is_empty() {
        println!("（未发现 MCP server 配置）");
        return exit_code::SUCCESS;
    }
    for server in &servers {
        println!("{}\t{}", server.server_name(), server.transport_kind());
    }
    exit_code::SUCCESS
}

fn get(
    name: &str,
    json_out: bool,
    root: &Path,
    data_home: &Path,
    explicit: Option<&Path>,
) -> i32 {
    let (servers, _) = discover_servers(root, data_home, explicit);
    let Some(server) = servers.iter().find(|server| server.server_name() == name) else {
        eprintln!("error: 未找到 MCP server \"{name}\"");
        return exit_code::BAD_ARGS;
    };
    let value = server.to_value();
    if json_out {
        println!("{value}");
    } else {
        match serde_json::to_string_pretty(&value) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("error: 序列化失败: {error}");
                return exit_code::TURN_FAILED;
            }
        }
    }
    exit_code::SUCCESS
}

fn add(args: &crate::cli::McpAddArgs, root: &Path, data_home: &Path) -> i32 {
    let server = match build_server(args) {
        Ok(server) => server,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let path = config_path(args.scope, root, data_home);
    match upsert(&path, server) {
        Ok(()) => {
            println!("已写入 {}: {}", path.display(), args.name);
            exit_code::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            exit_code::TURN_FAILED
        }
    }
}

/// 按 CLI 输入构造 server 配置（`--command`(stdio) / `--url`(http) 二选一）。
fn build_server(args: &crate::cli::McpAddArgs) -> Result<McpServerConfig, String> {
    let timeout_ms = args.timeout_ms.unwrap_or(60_000);
    match (&args.command, &args.url) {
        (Some(command), None) => Ok(McpServerConfig::Stdio {
            server_name: args.name.clone(),
            command: command.clone(),
            args: args.args.clone(),
            env: parse_pairs(&args.env, '=')?,
            cwd: None,
            tool_call_timeout_ms: timeout_ms,
        }),
        (None, Some(url)) => Ok(McpServerConfig::StreamableHttp {
            server_name: args.name.clone(),
            url: url.clone(),
            headers: parse_pairs(&args.header, ':')?,
            tool_call_timeout_ms: timeout_ms,
        }),
        (Some(_), Some(_)) => Err("--command 与 --url 只能给一个".to_string()),
        (None, None) => Err("需要 --command（stdio）或 --url（streamable-http）".to_string()),
    }
}

/// 解析 `K=V` / `K: V` 形式的重複参数。
fn parse_pairs(values: &[String], separator: char) -> Result<HashMap<String, String>, String> {
    let mut pairs = HashMap::new();
    for raw in values {
        let Some((key, value)) = raw.split_once(separator) else {
            return Err(format!("无法解析 \"{raw}\"：需为 `键{separator}值` 形式"));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("无法解析 \"{raw}\"：键为空"));
        }
        pairs.insert(key.to_string(), value.trim().to_string());
    }
    Ok(pairs)
}

/// 写入单个 server：同文件同名覆盖（原地替换位置），其余条目原样保留。
fn upsert(path: &Path, server: McpServerConfig) -> Result<(), String> {
    let mut entries = read_entries(path)?;
    let name = server.server_name().to_string();
    let value = server.to_value();
    match entries
        .iter()
        .position(|entry| entry.get("serverName").and_then(Value::as_str) == Some(name.as_str()))
    {
        Some(index) => entries[index] = value,
        None => entries.push(value),
    }
    write_entries(path, entries)
}

/// 删除单个 server：只在真正含该条目的文件里删，返回被改动的文件列表。
fn remove(name: &str, root: &Path, data_home: &Path, explicit: Option<&Path>) -> i32 {
    let mut touched = Vec::new();
    for path in candidate_paths(root, data_home, explicit) {
        if !path.exists() {
            continue;
        }
        let mut entries = match read_entries(&path) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("error: {error}");
                return exit_code::TURN_FAILED;
            }
        };
        let before = entries.len();
        entries.retain(|entry| {
            entry.get("serverName").and_then(Value::as_str) != Some(name)
        });
        if entries.len() == before {
            continue;
        }
        if let Err(error) = write_entries(&path, entries) {
            eprintln!("error: {error}");
            return exit_code::TURN_FAILED;
        }
        touched.push(path);
    }
    if touched.is_empty() {
        eprintln!("error: 未在任何配置文件中找到 MCP server \"{name}\"");
        return exit_code::BAD_ARGS;
    }
    for path in touched {
        println!("已从 {} 移除 {}", path.display(), name);
    }
    exit_code::SUCCESS
}

/// 全部候选配置文件（与 [`discover_servers`] 同序同集）。
fn candidate_paths(root: &Path, data_home: &Path, explicit: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = vec![data_home.join("mcp.json"), root.join(".onion").join("mcp.json")];
    if let Some(explicit) = explicit {
        paths.push(explicit.to_path_buf());
    }
    paths.dedup();
    paths
}

/// 读文件的 `servers` 数组（文件缺失 → 空数组；其余字段原样保留由 [`write_entries`] 承担）。
fn read_entries(path: &Path) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    // 复用内核解析器校验格式，避免 CLI 接受运行时拒绝的配置。
    load_servers(path)?;
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读取 {} 失败: {error}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("解析 {} 失败: {error}", path.display()))?;
    Ok(value
        .get(SERVERS_KEY)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// tmp + rename 原子写回（`{"servers": [...]}`，目录缺省创建）。
fn write_entries(path: &Path, entries: Vec<Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("创建 {} 失败: {error}", parent.display()))?;
    }
    let mut object = Map::new();
    object.insert(SERVERS_KEY.to_string(), Value::Array(entries));
    let body = serde_json::to_string_pretty(&Value::Object(object))
        .map_err(|error| format!("序列化失败: {error}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{body}\n"))
        .map_err(|error| format!("写入 {} 失败: {error}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|error| format!("落盘 {} 失败: {error}", path.display()))
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
