//! `persistent` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用真实 bash 子进程验证 cwd / env 跨调用持久、退出码回读、输出有界与超时重启。
//! 无可用 bash 的环境（如未装 Git Bash 的 Windows）跳过而非失败。

use std::time::Duration;

use super::PersistentShell;
use crate::shell_exec::ShellDialect;

/// 构造持久 shell；bash 不可用时返回 None（测试跳过）。
fn shell() -> Option<PersistentShell> {
    ShellDialect::Bash.resolve_program().ok()?;
    Some(PersistentShell::new(ShellDialect::Bash))
}

#[tokio::test]
async fn cwd_persists_across_calls() {
    let Some(shell) = shell() else { return };
    let first = shell
        .run("cd /tmp && pwd", Some(Duration::from_secs(20)), None)
        .await
        .expect("first command runs");
    assert_eq!(first.exit_code, 0);
    assert!(first.output.contains("/tmp"), "output: {}", first.output);
    // 第二次调用不 cd，cwd 应仍是 /tmp（oneshot 语义下会回到初始目录）。
    let second = shell
        .run("pwd", Some(Duration::from_secs(20)), None)
        .await
        .expect("second command runs");
    assert_eq!(second.exit_code, 0);
    assert!(second.output.contains("/tmp"), "output: {}", second.output);
    assert!(second.cwd.contains("/tmp"), "cwd: {}", second.cwd);
}

#[tokio::test]
async fn env_persists_across_calls() {
    let Some(shell) = shell() else { return };
    let first = shell
        .run("export ONION_PERSIST=yes", Some(Duration::from_secs(20)), None)
        .await
        .expect("export runs");
    assert_eq!(first.exit_code, 0);
    let second = shell
        .run("echo $ONION_PERSIST", Some(Duration::from_secs(20)), None)
        .await
        .expect("echo runs");
    assert_eq!(second.output.trim(), "yes");
}

#[tokio::test]
async fn exit_code_is_reported() {
    let Some(shell) = shell() else { return };
    // `exit` 终止 shell 本身：要么回读退出码 3，要么读循环报「意外退出」——
    // 两者都是可接受的确定性结果（不得 panic / 挂起）。
    match shell
        .run("exit 3", Some(Duration::from_secs(20)), None)
        .await
    {
        Ok(outcome) => assert_eq!(outcome.exit_code, 3),
        Err(error) => assert!(error.contains("exited unexpectedly"), "error: {error}"),
    }
    // shell 已死：下次调用自动重启。
    let next = shell
        .run("echo back", Some(Duration::from_secs(20)), None)
        .await
        .expect("restart runs");
    assert_eq!(next.output.trim(), "back");
}

#[tokio::test]
async fn failing_command_reports_nonzero_without_killing_shell() {
    let Some(shell) = shell() else { return };
    let failed = shell
        .run("false", Some(Duration::from_secs(20)), None)
        .await
        .expect("false runs");
    assert_eq!(failed.exit_code, 1);
    // shell 仍存活：后续命令照常执行。
    let next = shell
        .run("echo alive", Some(Duration::from_secs(20)), None)
        .await
        .expect("next runs");
    assert_eq!(next.exit_code, 0);
    assert_eq!(next.output.trim(), "alive");
}

#[tokio::test]
async fn output_is_bounded_and_counts_dropped_bytes() {
    let Some(shell) = shell() else { return };
    let shell = shell.with_max_output_bytes(64);
    let outcome = shell
        .run(
            "for i in $(seq 1 200); do echo line-$i; done",
            Some(Duration::from_secs(20)),
            None,
        )
        .await
        .expect("loop runs");
    assert_eq!(outcome.exit_code, 0);
    assert!(outcome.dropped_bytes > 0, "expected dropped bytes");
    assert!(outcome.output.len() <= 128, "output len: {}", outcome.output.len());
    // 保留的是尾部（最新行）。
    assert!(outcome.output.contains("line-200"), "output: {}", outcome.output);
}

#[tokio::test]
async fn timeout_kills_shell_and_next_call_restarts() {
    let Some(shell) = shell() else { return };
    let timed_out = shell
        .run("sleep 10", Some(Duration::from_millis(300)), None)
        .await
        .expect("timeout returns outcome");
    assert!(timed_out.timed_out);
    assert_eq!(timed_out.exit_code, -1);
    // 超时后 shell 已丢弃：下次调用自动重启并正常执行。
    let next = shell
        .run("echo restarted", Some(Duration::from_secs(20)), None)
        .await
        .expect("restart runs");
    assert_eq!(next.exit_code, 0);
    assert_eq!(next.output.trim(), "restarted");
}

#[tokio::test]
async fn stderr_is_captured() {
    let Some(shell) = shell() else { return };
    let outcome = shell
        .run("echo oops 1>&2", Some(Duration::from_secs(20)), None)
        .await
        .expect("stderr command runs");
    assert_eq!(outcome.exit_code, 0);
    assert!(outcome.output.contains("oops"), "output: {}", outcome.output);
}

#[tokio::test]
async fn reset_discards_state() {
    let Some(shell) = shell() else { return };
    let _ = shell
        .run("export ONION_RESET=1", Some(Duration::from_secs(20)), None)
        .await
        .expect("export runs");
    shell.reset().await;
    let after = shell
        .run("echo \"[$ONION_RESET]\"", Some(Duration::from_secs(20)), None)
        .await
        .expect("after reset runs");
    assert_eq!(after.output.trim(), "[]");
}
