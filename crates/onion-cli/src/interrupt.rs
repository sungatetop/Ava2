//! 中断信号等待：把 POSIX 的 SIGINT（Ctrl+C）与 Windows 的 Ctrl+Break 统一为
//! 一次「显式中断」（退出码 130），不再依赖平台默认处置（默认会直接杀进程、
//! 丢失会话收尾与在飞轮次的取消）。
//!
//! 为什么 Windows 也要监听 Ctrl+Break：`CTRL_C_EVENT` 只能投递到整个控制台，
//! 无法定向到进程组；`CTRL_BREAK_EVENT` 可以，是自动化 / CI / 服务场景里
//! 唯一可靠的中断通道。两个通道任一触发都算中断。

/// 等待一次中断信号（Ctrl+C 或 Windows Ctrl+Break）。
pub async fn wait() {
    #[cfg(windows)]
    {
        match tokio::signal::windows::ctrl_break() {
            Ok(mut ctrl_break) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = ctrl_break.recv() => {}
                }
            }
            // 注册失败（极少数受限控制台）：退回仅 Ctrl+C，不因此报错退出。
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
