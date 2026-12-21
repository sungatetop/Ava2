//! `onion-jobs` crate 单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use std::sync::Arc;

use super::registry::output_tail;
use super::*;

fn spec(id: &str, owner: &str) -> JobSpec {
    JobSpec {
        id: JobId(id.to_string()),
        owner: SessionId(owner.to_string()),
        kind: JobKind::Shell,
        command: format!("echo {id}"),
    }
}

#[test]
fn settle_is_first_wins() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::new());
    assert!(registry.settle("j1", JobOutcome::Exited { code: 0 }));
    // 二次 settle 不覆盖已落地事实。
    assert!(!registry.settle("j1", JobOutcome::Exited { code: 1 }));
    assert_eq!(
        registry.get("j1").map(|view| view.status),
        Some(JobStatus::Settled(JobOutcome::Exited { code: 0 }))
    );
}

#[test]
fn kill_then_settle_keeps_killed() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::new());
    assert_eq!(registry.kill("j1"), KillResult::Requested);
    // kill 已落地 Killed，后续真实退出结果不覆盖。
    assert!(!registry.settle("j1", JobOutcome::Exited { code: 0 }));
    assert_eq!(
        registry.get("j1").map(|view| view.status),
        Some(JobStatus::Settled(JobOutcome::Killed))
    );
}

#[test]
fn kill_reports_terminal_states() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::new());
    registry.settle("j1", JobOutcome::Exited { code: 0 });
    assert_eq!(registry.kill("j1"), KillResult::AlreadySettled);
    assert_eq!(registry.kill("missing"), KillResult::NotFound);
}

#[test]
fn list_is_owner_scoped_and_sorted() {
    let registry = JobRegistry::new();
    registry.register(spec("j2", "s1"), OutputRing::new());
    registry.register(spec("j1", "s1"), OutputRing::new());
    registry.register(spec("j3", "s2"), OutputRing::new());
    let ids: Vec<String> = registry
        .list(&SessionId("s1".to_string()))
        .into_iter()
        .map(|view| view.spec.id.0)
        .collect();
    assert_eq!(ids, vec!["j1".to_string(), "j2".to_string()]);
}

#[test]
fn cleanup_owner_removes_only_own_jobs() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::new());
    registry.register(spec("j2", "s1"), OutputRing::new());
    registry.register(spec("j3", "s2"), OutputRing::new());
    assert_eq!(registry.cleanup_owner(&SessionId("s1".to_string())), 2);
    assert!(registry.get("j1").is_none());
    assert!(registry.get("j3").is_some());
}

#[test]
fn output_ring_is_bounded_and_marks_truncation() {
    let mut ring = OutputRing::with_capacity(2);
    ring.push("a\nb\nc\n");
    assert_eq!(ring.tail(10), "b\nc");
    assert!(ring.truncated());
    // 缺口标记：丢弃 1 行（a）。
    assert_eq!(ring.dropped(), 1);
}

#[test]
fn read_output_with_gap_reports_dropped_lines() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::with_capacity(2));
    registry.push_output("j1", "a\nb\nc\n");
    let (tail, gap) = registry
        .read_output_with_gap("j1", 10)
        .unwrap_or_else(|| panic!("job must exist"));
    assert_eq!(tail, "b\nc");
    assert_eq!(gap, 1, "one line dropped before the window");
    // 未截断时缺口为 0。
    registry.push_output("j1", "d\n");
    let (_, gap) = registry.read_output_with_gap("j1", 10).unwrap_or_default();
    assert_eq!(gap, 2, "dropped count is monotonic");
}

#[test]
fn outcome_success_only_on_zero_exit() {
    assert!(JobOutcome::Exited { code: 0 }.is_success());
    assert!(!JobOutcome::Exited { code: 1 }.is_success());
    assert!(!JobOutcome::Killed.is_success());
    assert!(!JobOutcome::Failed { error: "x".to_string() }.is_success());
}

#[test]
fn settle_with_event_snapshots_job_identity_and_outcome() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::new());
    let event = registry
        .settle_with_event("j1", JobOutcome::Exited { code: 3 })
        .unwrap_or_else(|| panic!("first settle must produce an event"));
    assert_eq!(
        event,
        SettledEvent {
            id: JobId("j1".to_string()),
            owner: SessionId("s1".to_string()),
            command: "echo j1".to_string(),
            outcome: JobOutcome::Exited { code: 3 },
            awaited: false,
            output_tail: None,
        }
    );
    // first-wins：二次 settle 不再产出事件。
    assert!(registry.settle_with_event("j1", JobOutcome::Killed).is_none());
    // 不存在的任务同样返回 None。
    assert!(registry.settle_with_event("missing", JobOutcome::Killed).is_none());
}

#[test]
fn settle_marks_awaited_while_waiter_is_registered() {
    let registry = Arc::new(JobRegistry::new());
    registry.register(spec("j1", "s1"), OutputRing::new());
    // 无 waiter：awaited = false。
    let guard = registry.begin_wait("j1");
    let event = registry
        .settle_with_event("j1", JobOutcome::Exited { code: 0 })
        .unwrap_or_else(|| panic!("first settle must produce an event"));
    assert!(event.awaited, "waiter 在场时 settle 必须标 awaited");
    // 守卫 drop 不 panic（对已终态任务递减为空操作）。
    drop(guard);
}

#[test]
fn wait_guard_drop_releases_registration() {
    let registry = Arc::new(JobRegistry::new());
    registry.register(spec("j1", "s1"), OutputRing::new());
    drop(registry.begin_wait("j1"));
    // 守卫已注销：settle 不再视为被等待。
    let event = registry
        .settle_with_event("j1", JobOutcome::Exited { code: 0 })
        .unwrap_or_else(|| panic!("first settle must produce an event"));
    assert!(!event.awaited, "守卫 drop 后不应再标 awaited");
}

#[test]
fn settle_carries_output_tail_preview() {
    let registry = JobRegistry::new();
    registry.register(spec("j1", "s1"), OutputRing::new());
    registry.push_output("j1", "line1\nline2\n");
    let event = registry
        .settle_with_event("j1", JobOutcome::Exited { code: 0 })
        .unwrap_or_else(|| panic!("first settle must produce an event"));
    assert_eq!(event.output_tail, Some("line1\nline2".to_string()));
    // 无输出任务：None（不产出空预览段）。
    registry.register(spec("j2", "s1"), OutputRing::new());
    let event = registry
        .settle_with_event("j2", JobOutcome::Exited { code: 0 })
        .unwrap_or_else(|| panic!("first settle must produce an event"));
    assert_eq!(event.output_tail, None);
}

#[test]
fn output_tail_truncates_at_char_boundary() {
    // 短输出原样返回（去尾部换行）。
    assert_eq!(output_tail("abc\n\n"), Some("abc".to_string()));
    assert_eq!(output_tail("\n"), None);
    // 超限：保留尾部 OUTPUT_TAIL_LIMIT 字节并加 `…` 前缀。
    let long = "a".repeat(OUTPUT_TAIL_LIMIT + 100);
    let tail = output_tail(&long).unwrap_or_else(|| panic!("non-empty input must yield a tail"));
    assert!(tail.starts_with('…'), "截断应带省略号前缀");
    assert_eq!(tail.chars().count(), OUTPUT_TAIL_LIMIT + 1);
    // 多字节字符不被切断（截断起点对齐 char 边界，不产生乱码替换符）。
    let cjk = "测".repeat(OUTPUT_TAIL_LIMIT);
    let tail = output_tail(&cjk).unwrap_or_else(|| panic!("non-empty input must yield a tail"));
    assert!(tail.starts_with('…'), "截断应带省略号前缀");
    assert!(!tail.contains('\u{fffd}'), "截断点不得落在多字节字符中间: {tail}");
    assert!(tail[3..].chars().all(|c| c == '测'), "截断后应全为完整汉字");
}
