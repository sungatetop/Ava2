//! `cli` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证运行参数解析、模式互斥、子命令分层与退出码常量。

use clap::Parser;

use super::{exit_code, Cli, Command, ConfigAction, StdioMode};

fn parse(args: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("onion-cli").chain(args.iter().copied()))
        .expect("args parse")
}

/// 只关心运行参数时用：断言无子命令并取出 `RunArgs`。
fn run(args: &[&str]) -> super::RunArgs {
    let cli = parse(args);
    assert!(cli.command.is_none(), "unexpected subcommand: {args:?}");
    cli.run
}

#[test]
fn default_mode_is_repl() {
    let cli = parse(&[]);
    assert!(cli.command.is_none());
    assert!(!cli.run.print);
    assert!(cli.run.stdio.is_none());
    assert!(cli.run.connect.is_none());
    assert!(cli.run.prompt.is_none());
}

#[test]
fn prompt_is_captured_positionally() {
    assert_eq!(run(&["列出当前目录文件"]).prompt.as_deref(), Some("列出当前目录文件"));
}

#[test]
fn print_mode_with_json_and_timeout() {
    let cli = run(&["-p", "--json", "--timeout", "30", "run the tests"]);
    assert!(cli.print);
    assert!(cli.json);
    assert_eq!(cli.timeout, Some(30));
    assert_eq!(cli.prompt.as_deref(), Some("run the tests"));
}

#[test]
fn stdio_mode_parses_sdk_and_acp() {
    assert_eq!(run(&["--stdio", "sdk"]).stdio, Some(StdioMode::Sdk));
    assert_eq!(run(&["--stdio", "acp"]).stdio, Some(StdioMode::Acp));
}

#[test]
fn print_and_stdio_conflict() {
    let error = Cli::try_parse_from(["onion-cli", "-p", "--stdio", "sdk"])
        .expect_err("print and stdio must conflict");
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
}

#[test]
fn json_requires_print() {
    let error = Cli::try_parse_from(["onion-cli", "--json"])
        .expect_err("--json requires --print");
    assert_eq!(error.kind(), clap::error::ErrorKind::MissingRequiredArgument);
}

#[test]
fn output_and_timeout_require_print() {
    assert!(Cli::try_parse_from(["onion-cli", "--output", "x.txt"]).is_err());
    assert!(Cli::try_parse_from(["onion-cli", "--timeout", "5"]).is_err());
}

#[test]
fn common_options_parse() {
    let cli = run(&[
        "--resume", "s1", "--agent", "work", "--model", "m1", "--permission",
        "workspace-write", "--cwd", "/tmp",
    ]);
    assert_eq!(cli.resume.as_deref(), Some("s1"));
    assert_eq!(cli.agent.as_deref(), Some("work"));
    assert_eq!(cli.model.as_deref(), Some("m1"));
    assert_eq!(cli.permission.as_deref(), Some("workspace-write"));
    assert_eq!(cli.cwd.as_deref(), Some("/tmp"));
}

#[test]
fn approval_policy_and_add_dir_parse() {
    let cli = run(&[
        "-p", "--approval-policy", "never", "--add-dir", "/tmp", "--add-dir", "/var/tmp", "hi",
    ]);
    assert_eq!(cli.approval_policy.as_deref(), Some("never"));
    assert_eq!(cli.add_dir, vec!["/tmp".to_string(), "/var/tmp".to_string()]);
    // 缺省：策略沿用预设，无额外可写根。
    let cli = run(&["-p", "hi"]);
    assert!(cli.approval_policy.is_none());
    assert!(cli.add_dir.is_empty());
}

#[test]
fn image_flag_accumulates_in_order() {
    let cli = run(&["-p", "-i", "a.png", "--image", "b.jpg", "描述这两张图"]);
    assert_eq!(cli.image, vec!["a.png".to_string(), "b.jpg".to_string()]);
    // 缺省：无附件（走纯文本快路径）。
    assert!(run(&["-p", "hi"]).image.is_empty());
}

#[test]
fn config_subcommand_parses_three_actions() {
    let cli = parse(&["config", "dump"]);
    assert!(matches!(
        cli.command,
        Some(Command::Config(super::ConfigArgs { action: ConfigAction::Dump }))
    ));
    assert!(matches!(
        parse(&["config", "schema"]).command,
        Some(Command::Config(super::ConfigArgs { action: ConfigAction::Schema }))
    ));
    assert!(matches!(
        parse(&["config", "default"]).command,
        Some(Command::Config(super::ConfigArgs { action: ConfigAction::Default }))
    ));
    // 子命令必填档位：缺失即用法错误。
    assert!(Cli::try_parse_from(["onion-cli", "config"]).is_err());
    assert!(Cli::try_parse_from(["onion-cli", "config", "unknown"]).is_err());
}

#[test]
fn subcommand_keeps_run_overrides_for_config() {
    // 子命令与运行参数共存：`config dump` 反映顶层 `--model` 覆盖。
    let cli = parse(&["--model", "dump-model", "config", "dump"]);
    assert_eq!(cli.run.model.as_deref(), Some("dump-model"));
    assert!(cli.command.is_some());
}

#[test]
fn resume_flags_parse_and_conflict() {
    // `--resume <id>` 与 `--continue` 互斥（两种恢复目标来源冲突）。
    let error = Cli::try_parse_from(["onion-cli", "--resume", "s1", "--continue"])
        .expect_err("resume and continue must conflict");
    assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);

    // `--resume` 无值：值为空串（选择器哨兵），不是缺参错误。
    assert_eq!(run(&["--resume"]).resume.as_deref(), Some(""));
    // `-c` 短选项等价 `--continue`。
    let cli = run(&["-c"]);
    assert!(cli.continue_session);
    assert!(!cli.fork_session);
    assert!(run(&["--resume", "s1", "--fork-session"]).fork_session);
}

#[test]
fn exit_codes_are_distinct() {
    let codes = [
        exit_code::SUCCESS,
        exit_code::TURN_FAILED,
        exit_code::BAD_ARGS,
        exit_code::TIMEOUT,
        exit_code::APPROVAL_REJECTED,
        exit_code::LIMIT_EXCEEDED,
    ];
    let mut sorted = codes.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), codes.len(), "exit codes must be distinct");
    assert_eq!(exit_code::SUCCESS, 0);
}

#[test]
fn structured_output_flags_parse() {
    let cli = run(&[
        "-p",
        "--output-schema",
        "schema.json",
        "--max-turns",
        "5",
        "--input-format",
        "stream-json",
        "hi",
    ]);
    assert_eq!(cli.output_schema.as_deref(), Some("schema.json"));
    assert_eq!(cli.max_turns, Some(5));
    assert_eq!(cli.input_format, Some(super::InputFormat::StreamJson));
    // 缺省：不约束输出、无预算、纯文本输入。
    let cli = run(&["-p", "hi"]);
    assert!(cli.output_schema.is_none());
    assert!(cli.max_turns.is_none());
    assert!(cli.input_format.is_none());
}

#[test]
fn structured_output_flags_require_print() {
    // 三者都只在无头一次性执行下有意义（REPL / RPC 由协议层承载）。
    assert!(Cli::try_parse_from(["onion-cli", "--output-schema", "{}"]).is_err());
    assert!(Cli::try_parse_from(["onion-cli", "--max-turns", "3"]).is_err());
    assert!(Cli::try_parse_from(["onion-cli", "--input-format", "text"]).is_err());
}
