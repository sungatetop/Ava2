//! `mcp` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证配置文件定位、upsert/remove 往返与 CLI 输入到配置的映射。
//! 全部落在临时目录，不触碰真实 `ONION_HOME` / 工作区。

use clap::Parser;
use onion::mcp_resources::{discover_servers, load_servers, McpServerConfig};

use super::{build_server, candidate_paths, config_path, read_entries, remove, upsert};
use crate::cli::{Cli, Command, ConfigScope, McpAction, McpAddArgs};

/// 独立临时目录（按测试名区分，结束清理）。
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "onion_cli_mcp_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn parse_add(args: &[&str]) -> McpAddArgs {
    let cli = Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse");
    match cli.command {
        Some(Command::Mcp(super::super::cli::McpArgs { action: McpAction::Add(add) })) => add,
        _ => panic!("expected mcp add"),
    }
}

#[test]
fn config_path_follows_scope() {
    let tmp = TempDir::new("path");
    assert_eq!(
        config_path(ConfigScope::Workspace, tmp.path(), tmp.path()),
        tmp.path().join(".onion").join("mcp.json")
    );
    let home = tmp.path().join("home");
    assert_eq!(
        config_path(ConfigScope::Global, tmp.path(), &home),
        home.join("mcp.json")
    );
}

#[test]
fn candidate_paths_match_discovery_order() {
    let tmp = TempDir::new("candidates");
    let root = tmp.path().join("ws");
    let home = tmp.path().join("home");
    let explicit = tmp.path().join("explicit.json");
    let paths = candidate_paths(&root, &home, Some(&explicit));
    assert_eq!(
        paths,
        vec![
            home.join("mcp.json"),
            root.join(".onion").join("mcp.json"),
            explicit,
        ]
    );
}

#[test]
fn build_server_maps_stdio_and_http() {
    let stdio = build_server(&parse_add(&[
        "mcp", "add", "mem", "--command", "npx", "--arg", "-y", "--env", "TOKEN=abc",
    ]))
    .expect("stdio server");
    assert_eq!(stdio.server_name(), "mem");
    assert_eq!(stdio.transport_kind(), "stdio");
    match stdio {
        McpServerConfig::Stdio { command, args, env, tool_call_timeout_ms, .. } => {
            assert_eq!(command, "npx");
            assert_eq!(args, vec!["-y".to_string()]);
            assert_eq!(env.get("TOKEN"), Some(&"abc".to_string()));
            assert_eq!(tool_call_timeout_ms, 60_000);
        }
        _ => panic!("expected stdio"),
    }

    let http = build_server(&parse_add(&[
        "mcp", "add", "remote", "--url", "http://127.0.0.1:9000/mcp", "--header",
        "Authorization: Bearer x", "--timeout-ms", "1500",
    ]))
    .expect("http server");
    match http {
        McpServerConfig::StreamableHttp { url, headers, tool_call_timeout_ms, .. } => {
            assert_eq!(url, "http://127.0.0.1:9000/mcp");
            assert_eq!(headers.get("Authorization"), Some(&"Bearer x".to_string()));
            assert_eq!(tool_call_timeout_ms, 1500);
        }
        _ => panic!("expected streamable-http"),
    }
}

#[test]
fn build_server_requires_exactly_one_transport() {
    let missing = build_server(&parse_add(&["mcp", "add", "x"])).expect_err("no transport");
    assert!(missing.contains("--command"), "error: {missing}");
    // `--command` 与 `--url` 冲突由 clap 拦截（不进 build_server）。
    assert!(
        Cli::try_parse_from(["onion-cli", "mcp", "add", "x", "--command", "a", "--url", "u"])
            .is_err()
    );
}

#[test]
fn upsert_writes_and_updates_in_place() {
    let tmp = TempDir::new("upsert");
    let path = tmp.path().join(".onion").join("mcp.json");

    upsert(&path, stdio_server("mem", "npx")).expect("first upsert");
    upsert(&path, stdio_server("other", "node")).expect("second upsert");
    upsert(&path, stdio_server("mem", "npx-updated")).expect("update upsert");

    let servers = load_servers(&path).expect("load servers");
    assert_eq!(servers.len(), 2, "同名覆盖不新增条目");
    assert_eq!(servers[0].server_name(), "mem", "覆盖保留原位置");
    match &servers[0] {
        McpServerConfig::Stdio { command, .. } => assert_eq!(command, "npx-updated"),
        _ => panic!("expected stdio"),
    }
    assert_eq!(servers[1].server_name(), "other");
}

#[test]
fn written_config_is_rediscovered_by_runtime() {
    // 写盘结果必须被内核 `discover_servers` 看到：CLI 与运行时同一文件同一口径。
    let tmp = TempDir::new("discover");
    let root = tmp.path().join("ws");
    let home = tmp.path().join("home");
    let path = config_path(ConfigScope::Workspace, &root, &home);
    upsert(&path, stdio_server("mem", "npx")).expect("upsert");

    let (servers, notes) = discover_servers(&root, &home, None);
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].server_name(), "mem");
    assert!(notes.is_empty(), "notes: {notes:?}");
}

#[test]
fn workspace_overrides_global_on_same_name() {
    let tmp = TempDir::new("override");
    let root = tmp.path().join("ws");
    let home = tmp.path().join("home");
    upsert(&config_path(ConfigScope::Global, &root, &home), stdio_server("mem", "global-cmd"))
        .expect("global upsert");
    upsert(&config_path(ConfigScope::Workspace, &root, &home), stdio_server("mem", "ws-cmd"))
        .expect("workspace upsert");

    let (servers, _) = discover_servers(&root, &home, None);
    assert_eq!(servers.len(), 1);
    match &servers[0] {
        McpServerConfig::Stdio { command, .. } => assert_eq!(command, "ws-cmd"),
        _ => panic!("expected stdio"),
    }
}

#[test]
fn remove_deletes_only_matching_entries() {
    let tmp = TempDir::new("remove");
    let root = tmp.path().join("ws");
    let home = tmp.path().join("home");
    let global = config_path(ConfigScope::Global, &root, &home);
    let workspace = config_path(ConfigScope::Workspace, &root, &home);
    upsert(&global, stdio_server("mem", "global-cmd")).expect("global upsert");
    upsert(&global, stdio_server("keep", "keep-cmd")).expect("keep upsert");
    upsert(&workspace, stdio_server("mem", "ws-cmd")).expect("ws upsert");

    assert_eq!(remove("mem", &root, &home, None), crate::cli::exit_code::SUCCESS);
    let global_entries = read_entries(&global).expect("global entries");
    let names: Vec<&str> = global_entries
        .iter()
        .filter_map(|entry| entry.get("serverName").and_then(|value| value.as_str()))
        .collect();
    assert_eq!(names, vec!["keep"], "只删同名条目，其余保留");
    assert!(read_entries(&workspace).expect("ws entries").is_empty());
    // 已不存在时按用法错误收场（不静默成功）。
    assert_eq!(remove("mem", &root, &home, None), crate::cli::exit_code::BAD_ARGS);
}

#[test]
fn read_entries_rejects_invalid_config() {
    let tmp = TempDir::new("invalid");
    let path = tmp.path().join("mcp.json");
    std::fs::write(&path, "not json").expect("write");
    assert!(read_entries(&path).is_err());
    // 文件缺失视为空配置（自动发现正常态）。
    assert!(read_entries(&tmp.path().join("absent.json")).expect("absent").is_empty());
}

fn stdio_server(name: &str, command: &str) -> McpServerConfig {
    McpServerConfig::Stdio {
        server_name: name.to_string(),
        command: command.to_string(),
        args: Vec::new(),
        env: std::collections::HashMap::new(),
        cwd: None,
        tool_call_timeout_ms: 60_000,
    }
}
