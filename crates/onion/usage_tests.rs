//! `usage` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{summarize, UsageSummary};
use crate::session::SessionEvent;
use crate::types::{AgentMessage, Role, Usage};

fn assistant(input: u64, output: u64) -> SessionEvent {
    SessionEvent::AssistantMessage {
        turn: 1,
        step: 1,
        message: AgentMessage {
            role: Role::Assistant,
            blocks: Vec::new(),
            source: None,
        },
        usage: Usage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
    }
}

#[test]
fn empty_log_yields_zero_summary() {
    assert_eq!(summarize(&[]), UsageSummary::default());
}

#[test]
fn counts_turns_and_steps_separately() {
    let events = vec![
        SessionEvent::TurnStart { turn: 1 },
        assistant(100, 10),
        assistant(120, 20),
        SessionEvent::TurnStart { turn: 2 },
        assistant(150, 30),
    ];
    let summary = summarize(&events);
    assert_eq!(summary.turns, 2);
    assert_eq!(summary.steps, 3);
    assert_eq!(summary.input_tokens, 370);
    assert_eq!(summary.output_tokens, 60);
    assert_eq!(summary.total_tokens(), 430);
}

#[test]
fn last_input_tokens_tracks_latest_request() {
    let events = vec![assistant(100, 10), assistant(250, 20)];
    let summary = summarize(&events);
    // 上下文占用取最后一次请求的输入侧，而非累计值。
    assert_eq!(summary.last_input_tokens, 250);
    assert_eq!(summary.input_tokens, 350);
}

#[test]
fn compaction_usage_is_not_counted() {
    let events = vec![
        assistant(100, 10),
        SessionEvent::CompactionSummary {
            turn: 1,
            compaction_id: "c1".into(),
            summary: "摘要".into(),
            shadowed_count: 3,
            shadowed_tokens: 900,
            usage: Usage {
                input_tokens: 5000,
                output_tokens: 500,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            },
        },
    ];
    let summary = summarize(&events);
    // 压缩事务自身开销不计入会话用量。
    assert_eq!(summary.steps, 1);
    assert_eq!(summary.input_tokens, 100);
    assert_eq!(summary.output_tokens, 10);
}

#[test]
fn context_ratio_requires_window() {
    let summary = UsageSummary {
        last_input_tokens: 1000,
        ..UsageSummary::default()
    };
    assert_eq!(summary.context_ratio(0), None);
    assert_eq!(summary.context_ratio(4000), Some(0.25));
}

#[test]
fn render_omits_cache_line_when_unused() {
    let summary = UsageSummary {
        turns: 1,
        steps: 2,
        input_tokens: 100,
        output_tokens: 20,
        last_input_tokens: 60,
        ..UsageSummary::default()
    };
    let text = summary.render(0);
    assert!(text.contains("轮次 1 · 请求 2 次"), "{text}");
    assert!(text.contains("输入 100 · 输出 20 · 合计 120"), "{text}");
    assert!(!text.contains("缓存"), "{text}");
    assert!(text.contains("未配置预算"), "{text}");
}

#[test]
fn render_includes_cache_and_ratio_when_available() {
    let summary = UsageSummary {
        turns: 1,
        steps: 1,
        input_tokens: 100,
        output_tokens: 20,
        cache_read_tokens: 80,
        cache_write_tokens: 5,
        last_input_tokens: 100,
    };
    let text = summary.render(1000);
    assert!(text.contains("缓存 读 80 · 写 5"), "{text}");
    assert!(text.contains("上下文 100 / 1000（10.0%）"), "{text}");
}
