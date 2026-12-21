//! `background` 模块单元测试：后台任务 spawn→输出环→settle→kill（经真实进程）。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use onion_jobs::{JobOutcome, JobRegistry, JobStatus, SessionId};
use tokio::time::sleep;

use super::background::BackgroundExecutor;
use super::ShellDialect;
use crate::inbox::Inbox;
use crate::session::EventBus;

/// 探测可用的 shell 方言（复用运行时 `resolve_program`：Windows 排除 WSL 启动器、
/// pwsh 回落 powershell）。探不到返回 None（跳过断言）。
fn probe_dialect() -> Option<ShellDialect> {
    [ShellDialect::Bash, ShellDialect::Pwsh]
        .into_iter()
        .find(|dialect| dialect.resolve_program().is_ok())
}

/// 方言适切命令：bash 用 printf / sleep，pwsh 用 Write-Output / Start-Sleep。
fn echo_cmd(dialect: ShellDialect, text: &str) -> String {
    match dialect {
        ShellDialect::Bash => format!("printf '{text}\\n'"),
        ShellDialect::Pwsh => format!("Write-Output {text}"),
    }
}

/// 方言适切「长跑」命令：bash 用 sleep，pwsh 用 Start-Sleep。
fn sleep_cmd(dialect: ShellDialect, secs: u64) -> String {
    match dialect {
        ShellDialect::Bash => format!("sleep {secs}"),
        ShellDialect::Pwsh => format!("Start-Sleep -Seconds {secs}"),
    }
}

/// 轮询等待任务落地终态（最长 `timeout`）。
async fn wait_settled(registry: &JobRegistry, id: &str, timeout: Duration) -> JobStatus {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(view) = registry.get(id) {
            if !view.status.is_running() {
                return view.status;
            }
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("job {id} did not settle within {timeout:?}");
        }
        sleep(Duration::from_millis(20)).await;
    }
}

/// 未接线 inbox 时完成通知静默跳过，进程照常落地。
#[tokio::test]
async fn background_spawn_settles_with_exit_code() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let id = executor
        .spawn(dialect, &echo_cmd(dialect, "bg-hello"), None, SessionId("s1".to_string()))
        .expect("spawn failed");
    let status = wait_settled(&registry, &id.0, Duration::from_secs(10)).await;
    assert_eq!(status, JobStatus::Settled(JobOutcome::Exited { code: 0 }));
    // 输出进入输出环。
    let output = registry.read_output(&id.0, 100).unwrap_or_default();
    assert!(output.contains("bg-hello"), "unexpected output: {output}");
}

/// kill 在飞任务：first-wins 落地 Killed，且取消句柄终止进程。
#[tokio::test]
async fn background_kill_marks_killed() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let id = executor
        .spawn(dialect, &sleep_cmd(dialect, 30), None, SessionId("s1".to_string()))
        .expect("spawn failed");
    // 稍等进程真正起来再 kill。
    sleep(Duration::from_millis(100)).await;
    let result = executor.kill(&id.0);
    assert_eq!(result, onion_jobs::KillResult::Requested);
    let status = wait_settled(&registry, &id.0, Duration::from_secs(10)).await;
    assert_eq!(status, JobStatus::Settled(JobOutcome::Killed));
    // 再次 kill：已落地，不覆盖。
    assert_eq!(executor.kill(&id.0), onion_jobs::KillResult::AlreadySettled);
    // 不存在的任务。
    assert_eq!(executor.kill("job-nonexistent"), onion_jobs::KillResult::NotFound);
}

/// owner 隔离：不同会话只看到自己的任务。
#[tokio::test]
async fn background_list_is_owner_scoped() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let id_a = executor
        .spawn(dialect, &echo_cmd(dialect, "a"), None, SessionId("sA".to_string()))
        .expect("spawn a failed");
    let id_b = executor
        .spawn(dialect, &echo_cmd(dialect, "b"), None, SessionId("sB".to_string()))
        .expect("spawn b failed");
    let _ = wait_settled(&registry, &id_a.0, Duration::from_secs(10)).await;
    let _ = wait_settled(&registry, &id_b.0, Duration::from_secs(10)).await;
    let list_a = registry.list(&SessionId("sA".to_string()));
    assert_eq!(list_a.len(), 1);
    assert_eq!(list_a[0].spec.id, id_a);
    let list_b = registry.list(&SessionId("sB".to_string()));
    assert_eq!(list_b.len(), 1);
    assert_eq!(list_b[0].spec.id, id_b);
    // cleanup_owner 只清本会话。
    assert_eq!(registry.cleanup_owner(&SessionId("sA".to_string())), 1);
    assert_eq!(registry.list(&SessionId("sB".to_string())).len(), 1);
}

/// 会话空闲时，完成通知经 followup 注入 **next-turn** 并触发唤醒（独立成轮）。
///
/// 对齐 dsh `tool-jobs` 的 `deliverSettlement`：`delivery === 'wakeup' &&
/// owner.status === 'idle'` → `owner.followup(message)`。
#[tokio::test]
async fn background_idle_notifies_into_next_turn_and_wakes() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let inbox = Arc::new(Inbox::new(EventBus::new()));
    executor.wire_inbox(inbox.clone());
    executor.set_idle(Arc::new(|| true));
    // 唤醒回调计数：空闲时通知入队后必须驱动会话开新轮。
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = woken.clone();
    executor.set_wake(Arc::new(move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }));
    let id = executor
        .spawn(dialect, &echo_cmd(dialect, "notify-me"), Some(PathBuf::from(".")), SessionId("s1".to_string()))
        .expect("spawn failed");
    let _ = wait_settled(&registry, &id.0, Duration::from_secs(10)).await;
    for _ in 0..20 {
        assert!(inbox.drain_next_step().is_empty(), "空闲时通知不应进入 next-step");
        let messages = inbox.claim_open();
        if !messages.is_empty() {
            let text = messages.iter().map(crate::types::AgentMessage::text_content).collect::<Vec<_>>().join("\n");
            assert!(text.contains(&id.0), "unexpected notify: {text}");
            assert!(
                woken.load(std::sync::atomic::Ordering::Relaxed) >= 1,
                "空闲时完成通知入队后应触发唤醒回调"
            );
            return;
        }
        sleep(Duration::from_millis(20)).await;
    }
    panic!("completion notification not injected within timeout");
}

/// 会话运行中时，完成通知经 inject 进入 **next-step**，且不唤醒、不开新轮。
///
/// 对齐 dsh `tool-jobs`：忙 owner 走 `owner.inject(message)`——通知等候在
/// next-step，由当前轮的下一个 step 边界领取，不为它另起一轮。
#[tokio::test]
async fn background_busy_injects_into_next_step_without_waking() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let inbox = Arc::new(Inbox::new(EventBus::new()));
    executor.wire_inbox(inbox.clone());
    executor.set_idle(Arc::new(|| false));
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = woken.clone();
    executor.set_wake(Arc::new(move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }));
    let id = executor
        .spawn(dialect, &echo_cmd(dialect, "busy-notify"), Some(PathBuf::from(".")), SessionId("s1".to_string()))
        .expect("spawn failed");
    let _ = wait_settled(&registry, &id.0, Duration::from_secs(10)).await;
    for _ in 0..20 {
        assert!(inbox.claim_open().is_empty(), "运行中通知不应进入 next-turn（不另起一轮）");
        let messages = inbox.drain_next_step();
        if !messages.is_empty() {
            let text = messages.iter().map(crate::types::AgentMessage::text_content).collect::<Vec<_>>().join("\n");
            assert!(text.contains(&id.0), "unexpected notify: {text}");
            assert_eq!(
                woken.load(std::sync::atomic::Ordering::Relaxed),
                0,
                "运行中通知不应唤醒会话"
            );
            return;
        }
        sleep(Duration::from_millis(20)).await;
    }
    panic!("completion notification not injected within timeout");
}

/// 前台已收集（`awaited`）的终态不再发完成通知：同一结果不能送两次。
///
/// 对齐 Ava `background_notify` 的 `event.awaited` 抑制位。
#[tokio::test]
async fn background_awaited_settlement_suppresses_notification() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let inbox = Arc::new(Inbox::new(EventBus::new()));
    executor.wire_inbox(inbox.clone());
    executor.set_idle(Arc::new(|| true));
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = woken.clone();
    executor.set_wake(Arc::new(move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }));
    // 长跑任务：保证 waiter 能在 settle 之前登记成功。
    let id = executor
        .spawn(dialect, &sleep_cmd(dialect, 1), Some(PathBuf::from(".")), SessionId("s1".to_string()))
        .expect("spawn failed");
    let _waiter = registry.begin_wait(&id.0);
    let _ = wait_settled(&registry, &id.0, Duration::from_secs(10)).await;
    // 终态已随前台收集交付：既不入 next-turn，也不入 next-step，也不唤醒。
    sleep(Duration::from_millis(200)).await;
    assert!(inbox.claim_open().is_empty(), "awaited 终态不应再入 next-turn");
    assert!(inbox.drain_next_step().is_empty(), "awaited 终态不应再入 next-step");
    assert_eq!(woken.load(std::sync::atomic::Ordering::Relaxed), 0, "awaited 终态不应唤醒会话");
}

/// 完成通知必须以 `<system-reminder><task-notification>` 双层标签包裹
/// （对齐 Ava / dsh / Trae）：裸文本会被模型误读为用户新指令。
#[tokio::test]
async fn background_notification_is_tag_wrapped() {
    let Some(dialect) = probe_dialect() else { return };
    let registry = Arc::new(JobRegistry::new());
    let executor = BackgroundExecutor::new(registry.clone());
    let inbox = Arc::new(Inbox::new(EventBus::new()));
    executor.wire_inbox(inbox.clone());
    executor.set_idle(Arc::new(|| true));
    let id = executor
        .spawn(dialect, &echo_cmd(dialect, "wrapped"), Some(PathBuf::from(".")), SessionId("s1".to_string()))
        .expect("spawn failed");
    let _ = wait_settled(&registry, &id.0, Duration::from_secs(10)).await;
    for _ in 0..20 {
        let messages = inbox.claim_open();
        if let Some(message) = messages.first() {
            let text = message.text_content();
            assert!(text.starts_with("<system-reminder>\n"), "缺少外层 reminder 帧: {text}");
            assert!(text.ends_with("</system-reminder>"), "缺少外层 reminder 收尾: {text}");
            assert!(text.contains("<task-notification>"), "缺少任务通知标签: {text}");
            assert!(text.contains("</task-notification>"), "任务通知标签未闭合: {text}");
            // 退出码 0 → 成功完成（状态词与结果严格一致，对齐 Ava）。
            assert!(text.contains("成功完成"), "退出码 0 应为成功完成: {text}");
            // 输出尾部预览：模型多数情况下无需再调 job_output。
            assert!(text.contains("输出尾部："), "缺少输出尾部预览: {text}");
            let preview = text
                .split("输出尾部：")
                .nth(1)
                .unwrap_or_else(|| panic!("no preview section: {text}"));
            assert!(preview.contains("wrapped"), "预览应含实际输出: {text}");
            return;
        }
        sleep(Duration::from_millis(20)).await;
    }
    panic!("completion notification not injected within timeout");
}
