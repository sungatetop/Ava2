//! 会话用量聚合（`/usage` 的单一数据源）。
//!
//! 对齐主流 CLI 的做法：`/usage` 是**本地只读视图**，不发起任何模型请求，
//! 也不落新事件——数据全部来自 durable 日志里已有的
//! [`SessionEvent::AssistantMessage`] 的 `usage` 块。
//!
//! 聚合放在内核而非各宿主：CLI / TUI / 边车读同一份日志必须得到同一组数字，
//! 否则三端展示会漂移。宿主只负责把 [`UsageSummary`] 渲染成自己的样式。

use crate::session::SessionEvent;
use crate::types::Usage;

/// 会话用量汇总。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UsageSummary {
    /// 已开始的轮次数（`TurnStart` 计数）。
    pub turns: u32,
    /// 已完成的模型请求数（`AssistantMessage` 计数，即 step 数）。
    pub steps: u32,
    /// 输入 token 累计。
    pub input_tokens: u64,
    /// 输出 token 累计。
    pub output_tokens: u64,
    /// 缓存命中读取 token 累计。
    pub cache_read_tokens: u64,
    /// 缓存写入 token 累计。
    pub cache_write_tokens: u64,
    /// 最近一次请求的输入 token（上下文占用的近似值）。
    pub last_input_tokens: u64,
}

impl UsageSummary {
    /// 输入 + 输出累计（缓存读写不重复计入：它们已包含在输入侧口径内）。
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }

    /// 上下文占用比例（`last_input_tokens / window`）。
    ///
    /// `window` 为 0（未配置上下文预算）时返回 `None`，由宿主决定不展示占比。
    pub fn context_ratio(&self, window: u64) -> Option<f64> {
        (window > 0).then(|| self.last_input_tokens as f64 / window as f64)
    }

    /// 渲染为多行文本（各宿主共用同一份措辞，避免三端说法不一致）。
    pub fn render(&self, window: u64) -> String {
        let mut lines = vec![
            format!("轮次 {} · 请求 {} 次", self.turns, self.steps),
            format!(
                "输入 {} · 输出 {} · 合计 {}",
                self.input_tokens,
                self.output_tokens,
                self.total_tokens()
            ),
        ];
        if self.cache_read_tokens > 0 || self.cache_write_tokens > 0 {
            lines.push(format!(
                "缓存 读 {} · 写 {}",
                self.cache_read_tokens, self.cache_write_tokens
            ));
        }
        match self.context_ratio(window) {
            Some(ratio) => lines.push(format!(
                "上下文 {} / {}（{:.1}%）",
                self.last_input_tokens,
                window,
                ratio * 100.0
            )),
            None => lines.push(format!("上下文 {}（未配置预算）", self.last_input_tokens)),
        }
        lines.join("\n")
    }
}

/// 从 durable 事件序列聚合用量。
///
/// 只消费两类事件：`TurnStart`（轮次计数）与 `AssistantMessage`（token 与
/// step 计数）。压缩摘要自带的 `usage` 不计入——它是压缩事务自身的开销，
/// 混进会话用量会让「本轮花了多少」失真。
pub fn summarize(events: &[SessionEvent]) -> UsageSummary {
    let mut summary = UsageSummary::default();
    for event in events {
        match event {
            SessionEvent::TurnStart { .. } => summary.turns += 1,
            SessionEvent::AssistantMessage { usage, .. } => {
                summary.steps += 1;
                accumulate(&mut summary, usage);
            }
            _ => {}
        }
    }
    summary
}

/// 累加一次请求的 usage（`last_input_tokens` 取最后一次，即当前上下文规模）。
fn accumulate(summary: &mut UsageSummary, usage: &Usage) {
    summary.input_tokens += usage.input_tokens;
    summary.output_tokens += usage.output_tokens;
    summary.cache_read_tokens += usage.cache_read_tokens;
    summary.cache_write_tokens += usage.cache_write_tokens;
    summary.last_input_tokens = usage.input_tokens;
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
