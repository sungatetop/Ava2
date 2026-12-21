//! Shell 补全生成（`onion-cli completion <shell>`）。
//!
//! 只做一件事：把 `clap` 命令树渲染成目标 shell 的补全脚本打印到 stdout，
//! 由调用方重定向到对应位置（如 `onion-cli completion bash > /etc/bash_completion.d/onion`）。
//! 不写任何文件、不探测用户环境——避免在用户机器上留下副作用。

use clap::CommandFactory;

use crate::cli::{exit_code, Cli, CompletionArgs};

/// 可执行文件名（补全脚本里注册的命令名）。
pub const BIN_NAME: &str = "onion";

/// 生成并打印补全脚本，返回退出码。
pub fn run(args: &CompletionArgs) -> i32 {
    let mut command = Cli::command();
    let shell = args.shell.to_complete();
    clap_complete::generate(shell, &mut command, BIN_NAME, &mut std::io::stdout());
    exit_code::SUCCESS
}

#[cfg(test)]
#[path = "completion_tests.rs"]
mod tests;
