//! `headless` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证配置覆盖、工作目录解析与结果输出；真实轮次由集成冒烟覆盖。

use clap::Parser;

use super::{build_config, resolve_prompt, resolve_root, validate_permission};
use crate::cli::{Cli, RunArgs};
use crate::output::emit_result;

fn parse(args: &[&str]) -> RunArgs {
    Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse")
        .run
}

#[test]
fn cli_overrides_config_fields() {
    let cli = parse(&[
        "-p", "--agent", "work", "--model", "m1", "--permission", "read-only", "hi",
    ]);
    let config = build_config(&cli);
    assert_eq!(config.agent_preset, "work");
    assert_eq!(config.model, "m1");
    assert_eq!(config.approval_preset, "read-only");
}

#[test]
fn absent_cli_options_keep_env_config() {
    let cli = parse(&["-p", "hi"]);
    let baseline = onion::config::Config::from_env();
    let config = build_config(&cli);
    assert_eq!(config.agent_preset, baseline.agent_preset);
    assert_eq!(config.model, baseline.model);
    assert_eq!(config.approval_preset, baseline.approval_preset);
}

#[test]
fn resolve_root_uses_cwd_option() {
    let dir = std::env::temp_dir();
    let cli = parse(&["-p", "--cwd", &dir.to_string_lossy(), "hi"]);
    let root = resolve_root(&cli).expect("resolve root");
    assert_eq!(root, dir);
}

#[test]
fn resolve_root_rejects_missing_dir() {
    let cli = parse(&["-p", "--cwd", "/definitely/not/a/real/dir", "hi"]);
    let error = resolve_root(&cli).expect_err("missing dir rejected");
    assert!(error.contains("不是目录"), "error: {error}");
}

#[test]
fn validate_permission_accepts_known_presets() {
    for preset in onion::approval::ApprovalConfig::PRESET_NAMES {
        let cli = parse(&["-p", "--permission", preset, "hi"]);
        assert!(validate_permission(&cli).is_ok(), "preset: {preset}");
    }
    // 未给出时也通过（沿用环境基线）。
    assert!(validate_permission(&parse(&["-p", "hi"])).is_ok());
}

#[test]
fn validate_permission_rejects_unknown_preset() {
    let cli = parse(&["-p", "--permission", "read_only", "hi"]);
    let error = validate_permission(&cli).expect_err("unknown preset rejected");
    assert!(error.contains("read_only"), "error: {error}");
    assert!(error.contains("read-only"), "error: {error}");
}

#[test]
fn resolve_prompt_uses_positional_arg() {
    let cli = parse(&["-p", "hello world"]);
    assert_eq!(resolve_prompt(&cli).expect("prompt"), "hello world");
}

#[test]
fn approval_policy_overrides_preset_axis() {
    let cli = parse(&["-p", "--permission", "read-only", "--approval-policy", "never", "hi"]);
    assert!(validate_permission(&cli).is_ok());
    let config = build_config(&cli);
    assert_eq!(config.approval_preset, "read-only");
    assert_eq!(
        config.approval_policy,
        Some(onion::approval::ApprovalPolicy::Never)
    );
    // 沙箱与审批两轴正交：只读沙箱 + 从不裁决可同时表达。
    let approval = onion::approval::ApprovalConfig::for_preset(&config.approval_preset)
        .with_policy(config.approval_policy);
    assert_eq!(approval.preset.sandbox, onion::approval::SandboxLevel::ReadOnly);
    assert_eq!(approval.preset.approval, onion::approval::ApprovalPolicy::Never);
}

#[test]
fn validate_approval_policy_rejects_unknown_value() {
    let cli = parse(&["-p", "--approval-policy", "always", "hi"]);
    let error = validate_permission(&cli).expect_err("unknown policy rejected");
    assert!(error.contains("always"), "error: {error}");
    assert!(error.contains("ask | never"), "error: {error}");
}

#[test]
fn resolve_add_dirs_rejects_relative_and_missing() {
    let cli = parse(&["-p", "--add-dir", "relative/dir", "hi"]);
    let error = super::resolve_add_dirs(&cli).expect_err("relative rejected");
    assert!(error.contains("绝对路径"), "error: {error}");

    let missing = std::env::temp_dir().join(format!("onion_missing_dir_{}", std::process::id()));
    let missing = missing.to_string_lossy().to_string();
    let cli = parse(&["-p", "--add-dir", &missing, "hi"]);
    let error = super::resolve_add_dirs(&cli).expect_err("missing rejected");
    assert!(error.contains("不是目录"), "error: {error}");
}

#[test]
fn resolve_add_dirs_canonicalizes_and_dedups() {
    let dir = std::env::temp_dir();
    let raw = dir.to_string_lossy().to_string();
    let cli = parse(&["-p", "--add-dir", &raw, "--add-dir", &raw, "hi"]);
    let dirs = super::resolve_add_dirs(&cli).expect("resolve add dirs");
    assert_eq!(dirs.len(), 1, "重复目录须去重: {dirs:?}");
    assert!(dirs[0].is_absolute());
}

#[test]
fn output_schema_wraps_bare_schema() {
    let cli = parse(&[
        "-p",
        "--output-schema",
        r#"{"type":"object","properties":{"answer":{"type":"string"}}}"#,
        "hi",
    ]);
    let schema = super::resolve_output_schema(&cli)
        .expect("schema")
        .expect("some");
    // 裸 schema 缺 `type` 之外的 response_format 语义 → 包成 json_schema。
    assert_eq!(schema["type"], "json_schema");
    assert_eq!(schema["json_schema"]["strict"], true);
    assert_eq!(schema["json_schema"]["schema"]["type"], "object");
}

#[test]
fn output_schema_passes_through_full_response_format() {
    let cli = parse(&[
        "-p",
        "--output-schema",
        r#"{"type":"json_object"}"#,
        "hi",
    ]);
    let schema = super::resolve_output_schema(&cli)
        .expect("schema")
        .expect("some");
    assert_eq!(schema, serde_json::json!({ "type": "json_object" }));
}

#[test]
fn output_schema_reads_file() {
    let path = std::env::temp_dir().join(format!(
        "onion_schema_{}.json",
        std::process::id()
    ));
    std::fs::write(&path, r#"{"type":"object"}"#).expect("write schema");
    let cli = parse(&["-p", "--output-schema", &path.to_string_lossy(), "hi"]);
    let schema = super::resolve_output_schema(&cli)
        .expect("schema")
        .expect("some");
    assert_eq!(schema["json_schema"]["schema"]["type"], "object");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn output_schema_rejects_invalid_json() {
    let cli = parse(&["-p", "--output-schema", "{not json", "hi"]);
    let error = super::resolve_output_schema(&cli).expect_err("invalid json rejected");
    assert!(error.contains("合法 JSON"), "error: {error}");
}

#[test]
fn output_schema_absent_means_no_constraint() {
    let cli = parse(&["-p", "hi"]);
    assert!(super::resolve_output_schema(&cli).expect("none").is_none());
    assert!(build_config(&cli).output_schema.is_none());
}

#[test]
fn build_config_applies_output_schema() {
    let cli = parse(&["-p", "--output-schema", r#"{"type":"json_object"}"#, "hi"]);
    let config = build_config(&cli);
    assert_eq!(
        config.output_schema,
        Some(serde_json::json!({ "type": "json_object" }))
    );
}

#[test]
fn resolve_tool_names_splits_comma_and_space() {
    // 对齐 Claude Code：逗号或空白分隔；重复项去重保序。
    let raw = vec!["read,grep".to_string(), "glob read".to_string(), "grep".to_string()];
    assert_eq!(
        super::resolve_tool_names(&raw),
        vec!["read".to_string(), "grep".to_string(), "glob".to_string()]
    );
}

#[test]
fn resolve_tool_names_ignores_empty_items() {
    assert!(super::resolve_tool_names(&[]).is_empty());
    assert!(super::resolve_tool_names(&[" , ".to_string()]).is_empty());
}

#[test]
fn build_config_applies_tool_allow_deny_lists() {
    let cli = parse(&[
        "-p",
        "--allowed-tools",
        "read,grep",
        "--disallowed-tools",
        "grep",
        "hi",
    ]);
    let config = build_config(&cli);
    assert_eq!(config.allowed_tools, Some(vec!["read".to_string(), "grep".to_string()]));
    assert_eq!(config.disallowed_tools, vec!["grep".to_string()]);
}

#[test]
fn build_config_without_tool_flags_keeps_agent_surface() {
    let cli = parse(&["-p", "hi"]);
    let config = build_config(&cli);
    assert!(config.allowed_tools.is_none());
    assert!(config.disallowed_tools.is_empty());
}

#[test]
fn build_config_applies_system_prompt_override() {
    let cli = parse(&["-p", "--system-prompt", "you are a reviewer", "hi"]);
    assert_eq!(build_config(&cli).persona_prefix, "you are a reviewer");
}

#[test]
fn build_config_applies_inline_append_system_prompt() {
    let cli = parse(&["-p", "--append-system-prompt", "be terse", "hi"]);
    assert_eq!(
        build_config(&cli).append_system_prompt,
        Some("be terse".to_string())
    );
}

#[test]
fn build_config_reads_append_system_prompt_file() {
    let path = std::env::temp_dir().join(format!(
        "onion_append_prompt_{}.txt",
        std::process::id()
    ));
    std::fs::write(&path, "from file").expect("write prompt file");
    let cli = parse(&[
        "-p",
        "--append-system-prompt-file",
        &path.to_string_lossy(),
        "hi",
    ]);
    assert_eq!(
        build_config(&cli).append_system_prompt,
        Some("from file".to_string())
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn append_system_prompt_file_rejects_unreadable_path() {
    let missing = std::env::temp_dir().join(format!(
        "onion_missing_prompt_{}.txt",
        std::process::id()
    ));
    let cli = parse(&[
        "-p",
        "--append-system-prompt-file",
        &missing.to_string_lossy(),
        "hi",
    ]);
    let error = super::resolve_append_system_prompt(&cli).expect_err("missing file rejected");
    assert!(error.contains("读取失败"), "error: {error}");
}

#[test]
fn append_system_prompt_inline_wins_over_file() {
    // clap `conflicts_with` 已在参数层拦截两者同给；此处验证解析优先级。
    let cli = parse(&["-p", "--append-system-prompt", "inline", "hi"]);
    assert_eq!(
        super::resolve_append_system_prompt(&cli).expect("resolved"),
        Some("inline".to_string())
    );
}

#[test]
fn emit_result_writes_output_file() {    let path = std::env::temp_dir().join(format!(
        "onion_headless_out_{}.txt",
        std::process::id()
    ));
    let cli = parse(&["-p", "--output", &path.to_string_lossy(), "hi"]);
    emit_result(&cli, "result text");
    let written = std::fs::read_to_string(&path).expect("output file");
    assert_eq!(written, "result text");
    let _ = std::fs::remove_file(&path);
}
