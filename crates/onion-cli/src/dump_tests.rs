//! `dump` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证三类导出：条目同源、密钥脱敏、子命令档位分流。

use clap::Parser;
use serde_json::Value;

use super::{config_json, schema_json};
use crate::cli::{Cli, Command, ConfigAction};

fn parse(args: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse")
}

#[test]
fn config_subcommand_actions_are_distinct() {
    let action = |args: &[&str]| match parse(args).command {
        Some(Command::Config(config)) => config.action,
        Some(_) => panic!("unexpected subcommand: {args:?}"),
        None => panic!("missing config subcommand"),
    };
    assert!(matches!(action(&["config", "dump"]), ConfigAction::Dump));
    assert!(matches!(action(&["config", "schema"]), ConfigAction::Schema));
    assert!(matches!(action(&["config", "default"]), ConfigAction::Default));
}

#[test]
fn config_json_redacts_secrets() {
    let config = onion::config::Config::from_env();
    let dumped = config_json(&config);
    assert_eq!(dumped["api_key"], Value::String("***redacted***".to_string()));
    assert_eq!(
        dumped["web_search_api_key"],
        Value::String(String::new()),
        "未配置的密钥保持空串，便于区分未配置与已配置"
    );
    // 非密钥字段原样导出。
    assert_eq!(dumped["model"], Value::String(config.model));
    assert_eq!(dumped["approval_preset"], Value::String(config.approval_preset));
}

#[test]
fn schema_shares_entry_set_with_config() {
    let dumped = config_json(&onion::config::Config::from_env());
    let schema = schema_json();
    let keys = |value: &Value| -> Vec<String> {
        match value {
            Value::Object(map) => map.keys().cloned().collect(),
            _ => Vec::new(),
        }
    };
    let schema_keys: Vec<String> = schema["items"]
        .as_array()
        .expect("items array")
        .iter()
        .map(|item| item["key"].as_str().expect("key").to_string())
        .collect();
    let mut exported = keys(&dumped);
    let mut declared = schema_keys;
    exported.sort();
    declared.sort();
    assert_eq!(declared, exported, "schema 与导出条目须同源");
}

#[test]
fn run_overrides_reach_dumped_config() {
    // `config dump` 反映顶层运行参数覆盖：--model / --permission / --approval-policy。
    let cli = parse(&[
        "--model", "dump-model", "--permission", "read-only", "--approval-policy", "never",
        "config", "dump",
    ]);
    let config = crate::headless::build_config(&cli.run);
    let dumped = config_json(&config);
    assert_eq!(dumped["model"], Value::String("dump-model".to_string()));
    assert_eq!(dumped["approval_preset"], Value::String("read-only".to_string()));
    assert_eq!(dumped["approval_policy"], Value::String("never".to_string()));
}
