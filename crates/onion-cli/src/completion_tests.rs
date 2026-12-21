//! `completion` 模块单元测试。

use crate::cli::{Cli, CompletionShell};
use clap::CommandFactory;

#[test]
fn shell_maps_to_clap_complete_variants() {
    assert_eq!(CompletionShell::Bash.to_complete(), clap_complete::Shell::Bash);
    assert_eq!(CompletionShell::Zsh.to_complete(), clap_complete::Shell::Zsh);
    assert_eq!(CompletionShell::Fish.to_complete(), clap_complete::Shell::Fish);
    assert_eq!(
        CompletionShell::Powershell.to_complete(),
        clap_complete::Shell::PowerShell
    );
    assert_eq!(CompletionShell::Elvish.to_complete(), clap_complete::Shell::Elvish);
}

#[test]
fn generated_script_mentions_bin_name_and_subcommands() {
    // 冒烟：生成 PowerShell 脚本并断言包含注册命令名与运维子命令，
    // 保证补全覆盖到新增子命令（不落盘，只渲染到内存）。
    let mut command = Cli::command();
    let mut buffer: Vec<u8> = Vec::new();
    clap_complete::generate(
        CompletionShell::Powershell.to_complete(),
        &mut command,
        super::BIN_NAME,
        &mut buffer,
    );
    let script = String::from_utf8(buffer).expect("补全脚本应为 UTF-8");
    assert!(script.contains(super::BIN_NAME), "缺少命令名");
    assert!(script.contains("doctor"), "缺少 doctor 子命令");
    assert!(script.contains("completion"), "缺少 completion 子命令");
}

#[test]
fn command_tree_declares_completion_and_doctor() {
    let command = Cli::command();
    let names: Vec<String> = command
        .get_subcommands()
        .map(|sub| sub.get_name().to_string())
        .collect();
    for expected in ["config", "mcp", "skills", "completion", "doctor"] {
        assert!(names.iter().any(|name| name == expected), "缺少子命令 {expected}: {names:?}");
    }
}
