//! 平台分发的沙箱执行器。
//!
//! - Windows：受限 token + 路径 ACL + Job Object（`windows` 子模块）；
//! - Linux：bubblewrap 命名空间隔离（`linux` 子模块）；
//! - macOS：Seatbelt `sandbox-exec` profile（`macos` 子模块）。
//!
//! 三平台均 fail-closed：强制层不可用（bwrap / sandbox-exec 缺失）时返回错误，
//! 绝不静默透传原 argv。跨平台策略合成（bwrap 参数 / Seatbelt profile / 拒绝特征
//! 识别）收敛在 `policy` 子模块，纯函数、可在任意平台做快照测试。

#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
mod macos;

mod policy;

use crate::{SandboxExecRequest, SandboxExecResult};

/// 在 OS 沙箱内执行请求。失败返回错误描述（非沙箱拒绝）。
pub fn run_sandboxed(request: &SandboxExecRequest) -> Result<SandboxExecResult, String> {
    #[cfg(windows)]
    {
        windows::run_sandboxed(request)
    }
    #[cfg(target_os = "linux")]
    {
        linux::run_sandboxed(request)
    }
    #[cfg(target_os = "macos")]
    {
        macos::run_sandboxed(request)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = request;
        Err(
            "onion-sandbox: OS sandbox not implemented on this platform (supported: Windows, \
             Linux, macOS)"
                .to_string(),
        )
    }
}
