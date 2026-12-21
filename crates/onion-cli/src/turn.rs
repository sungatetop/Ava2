//! 轮次驱动（REPL 与 stdio server 共用）。
//!
//! 常驻 kick 语义：以空轮启动，由 kernel 内部 `claim_open()` / `drain_next_step()`
//! 消费 inbox 排队消息；轮边界处理 next-turn / next-step / goal 自动续轮。
//!
//! 差异仅在诊断输出通道：REPL 走 stdout，stdio server 必须走 stderr
//! （stdout 只承载协议帧）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use onion::goal::driver::GoalRoundDriver;
use onion::kernel::TurnReport;
use onion::plan::service::PlanMode;
use onion::runtime::Runtime;
use tokio::sync::mpsc;

/// 诊断输出通道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reporter {
    /// 行终端（REPL）：stdout。
    Stdout,
    /// stdio 协议 server：stderr（stdout 纯净）。
    Stderr,
}

impl Reporter {
    /// 输出一行诊断信息。
    fn say(self, message: &str) {
        match self {
            Self::Stdout => println!("{message}"),
            Self::Stderr => eprintln!("{message}"),
        }
    }
}

/// 启动常驻 kick 驱动（`kick()` → `while(turn())` 循环）。
pub(crate) fn spawn_turn(
    runtime: Arc<Runtime>,
    done: mpsc::UnboundedSender<TurnReport>,
    busy: Arc<AtomicBool>,
    goal_driver: Arc<GoalRoundDriver>,
    plan_mode: Arc<PlanMode>,
    reporter: Reporter,
) {
    busy.store(true, Ordering::SeqCst);
    tokio::spawn(async move {
        loop {
            // Ok(None) = 无轮可开（空输入且无排队消息，正常空转）；
            // Err = 状态机拒绝开轮（如恢复会话投影异常），必须给用户可见反馈，
            // 否则 spawn 静默死亡、busy 悬挂为 true。
            let report = match runtime.run(Vec::new()).await {
                Ok(Some(report)) => report,
                Ok(None) => break,
                Err(error) => {
                    reporter.say(&format!("（turn 启动失败：{error}）"));
                    break;
                }
            };
            // D2：轮因 max-tokens 结束（模型未收敛）→ disarm goal，停止自动续轮。
            if matches!(report.reason, onion::kernel::TurnEndReason::MaxTokens)
                && goal_driver.disarm()
            {
                reporter.say("（goal 因 max-tokens 结束已 disarm，停止自动续轮）");
            }
            // 每轮边界：消费 open-turn 内挂起的 plan 模式切换（pre-step 追加）。
            plan_mode.flush_pending();
            let turn = report.turn;
            if done.send(report).is_err() {
                break;
            }
            if runtime.inbox().has_next_turn() {
                reporter.say(&format!("（next-turn 有排队消息，开新一轮 t{}）", turn + 1));
                continue;
            }
            // 空闲唤醒自续：Stopping 窗口后到达的 steer 残留在 next-step。
            if runtime.inbox().has_next_step() && runtime.inbox().take_wakeup() {
                reporter.say(&format!("（next-step 有引导消息，开新一轮 t{}）", turn + 1));
                continue;
            }
            // goal 自动续轮：目标 active + armed + 无排队人类消息。
            if goal_driver.should_continue() {
                if let Some(continuation) = goal_driver.continuation_input() {
                    reporter.say(&format!("（goal 自动续轮，开新一轮 t{}）", turn + 1));
                    goal_driver.service_enter();
                    // CAS 预留 round（attempt 身份 = 烘焙进消息的轮号）。
                    if goal_driver.record_round(continuation.round).is_err() {
                        goal_driver.service_exit();
                        break;
                    }
                    if runtime.inbox().followup(continuation.message).is_err() {
                        goal_driver.service_exit();
                        break;
                    }
                    continue;
                }
            }
            break;
        }
        goal_driver.service_exit();
        // 收尾兜底：收敛瞬间若 inbox 仍有排队消息，再 kick，
        // 防「队列有 pending 但无人开轮」的唤醒丢失。
        if runtime.inbox().has_pending() {
            busy.store(false, Ordering::SeqCst);
            spawn_turn(runtime, done, busy, goal_driver, plan_mode, reporter);
            return;
        }
        busy.store(false, Ordering::SeqCst);
    });
}
