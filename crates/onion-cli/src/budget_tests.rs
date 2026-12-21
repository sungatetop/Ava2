//! `budget` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证 step 预算在 pre_step 边界的放行 / 拒绝与耗尽标记。

use std::sync::Arc;

use onion::inbox::Inbox;
use onion::listener::{ClaimSource, ClaimedInput, Listener, ListenerCtx, PreStepDecision};
use onion::session::SessionLog;
use onion::types::AgentMessage;
use onion::waterfall::Next;

use super::StepBudget;

fn ctx() -> ListenerCtx {
    let session = Arc::new(SessionLog::in_memory());
    let bus = session.bus().clone();
    ListenerCtx {
        inbox: Arc::new(Inbox::new(bus)),
        session,
        state: "test".to_string(),
    }
}

fn claimed(step: u32) -> ClaimedInput {
    ClaimedInput {
        turn: 1,
        step,
        source: ClaimSource::NextStep,
        messages: vec![AgentMessage::user("hi")],
        starts_request_series: false,
    }
}

/// 内层直通：放行并回显消息条数。
fn passthrough() -> Next<ClaimedInput, PreStepDecision> {
    Box::new(|input: ClaimedInput| {
        Box::pin(async move {
            PreStepDecision::Enter {
                messages: input.messages,
                starts_request_series: input.starts_request_series,
            }
        })
    })
}

#[tokio::test]
async fn allows_steps_within_budget() {
    let budget = StepBudget::new(3);
    for step in 1..=3 {
        let decision = budget.pre_step(ctx(), claimed(step), passthrough()).await;
        assert!(
            matches!(decision, PreStepDecision::Enter { .. }),
            "step {step} 应放行"
        );
    }
    assert!(!budget.exhausted(), "未超限不应标记耗尽");
}

#[tokio::test]
async fn rejects_step_beyond_budget_and_marks_exhausted() {
    let budget = StepBudget::new(2);
    let decision = budget.pre_step(ctx(), claimed(3), passthrough()).await;
    match decision {
        PreStepDecision::Reject { reason } => {
            assert!(reason.contains("--max-turns 2"), "reason: {reason}");
        }
        PreStepDecision::Enter { .. } => panic!("超限必须拒绝"),
    }
    assert!(budget.exhausted(), "超限须标记耗尽");
}

#[tokio::test]
async fn first_step_allowed_with_budget_one() {
    let budget = StepBudget::new(1);
    let decision = budget.pre_step(ctx(), claimed(1), passthrough()).await;
    assert!(matches!(decision, PreStepDecision::Enter { .. }));
    assert!(!budget.exhausted());
}
