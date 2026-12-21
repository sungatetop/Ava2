//! 宿主侧 step 预算（`--max-turns`）。
//!
//! 内核**不内建** step 预算（防失控责任在宿主/策略侧，见 `onion::config` 注释），
//! 因此预算以 listener 形态挂在宿主：`pre_step` 边界按本步序号判定，超限即
//! `PreStepDecision::Reject`（领取的消息保持移除，轮次以 `Rejected` 收场）。
//!
//! 拒绝理由与「审批被拒」共用内核的 `Rejected` 通道，宿主靠 [`StepBudget::exhausted`]
//! 区分二者，映射为独立终态与退出码，不做字符串匹配。

use std::sync::atomic::{AtomicBool, Ordering};

use onion::listener::{ClaimedInput, Listener, ListenerCtx, PreStepDecision};
use onion::waterfall::{BoxFuture, Next};

/// 每轮 step 上限 listener。
pub(crate) struct StepBudget {
    max_steps: u32,
    exhausted: AtomicBool,
}

impl StepBudget {
    /// `max_steps` 须 ≥ 1（0 会在首步即拒绝，属参数错误，由 CLI 层拦截）。
    pub(crate) fn new(max_steps: u32) -> Self {
        Self {
            max_steps,
            exhausted: AtomicBool::new(false),
        }
    }

    /// 是否已因预算耗尽拒绝过某一步（宿主据此映射 `limit_exceeded` 终态）。
    pub(crate) fn exhausted(&self) -> bool {
        self.exhausted.load(Ordering::SeqCst)
    }
}

impl Listener for StepBudget {
    fn pre_step(
        &self,
        _ctx: ListenerCtx,
        input: ClaimedInput,
        next: Next<ClaimedInput, PreStepDecision>,
    ) -> BoxFuture<PreStepDecision> {
        // `input.step` 是轮内 1-based 步序号，无需自维护计数器。
        if input.step > self.max_steps {
            self.exhausted.store(true, Ordering::SeqCst);
            let reason = format!(
                "step budget exhausted: step {} exceeds --max-turns {}",
                input.step, self.max_steps
            );
            return Box::pin(async move { PreStepDecision::Reject { reason } });
        }
        next(input)
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
