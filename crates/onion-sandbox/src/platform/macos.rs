//! macOS 沙箱执行器：Seatbelt（`sandbox-exec`）profile 隔离。
//!
//! 强制机制：`sandbox-exec -f <profile> -- <program> <args>`。profile 由
//! [`super::policy::seatbelt_profile`] 从沙箱模式纯字符串合成。
//!
//! 与 ava-macos-sandbox 的差异（诚实降级）：本实现以 `sandbox-exec` 为唯一强制层，
//! 不叠加额外 entitlement 校验。`sandbox-exec` 缺失时明确报错而非静默透传
//! （fail-closed）。

use std::path::Path;

use super::policy::{looks_like_access_denied, seatbelt_profile};
use crate::{SandboxExecRequest, SandboxExecResult, SandboxMode};

/// 在 Seatbelt 内执行请求。
pub fn run_sandboxed(request: &SandboxExecRequest) -> Result<SandboxExecResult, String> {
    if request.mode == SandboxMode::DangerFullAccess {
        return execute_plain(request);
    }
    // sandbox-exec 预检：缺失即 fail-closed。
    if !Path::new("/usr/bin/sandbox-exec").exists() {
        return Err(
            "onion-sandbox: /usr/bin/sandbox-exec not found — macOS sandbox requires Seatbelt; \
             refusing to run without confinement"
                .to_string(),
        );
    }
    let profile = seatbelt_profile(request);
    let output = std::process::Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile)
        .arg("--")
        .arg(&request.program)
        .args(&request.command)
        .current_dir(&request.cwd)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("failed to start sandbox-exec: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let combined = format!("{stdout}{stderr}");
    if looks_like_access_denied(&combined) {
        return Ok(SandboxExecResult::denied(stdout, stderr));
    }
    Ok(SandboxExecResult::ok(
        output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    ))
}

/// 无隔离执行（danger-full-access）。
fn execute_plain(request: &SandboxExecRequest) -> Result<SandboxExecResult, String> {
    let output = std::process::Command::new(&request.program)
        .args(&request.command)
        .current_dir(&request.cwd)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("failed to start {}: {error}", request.program))?;
    Ok(SandboxExecResult::ok(
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}
