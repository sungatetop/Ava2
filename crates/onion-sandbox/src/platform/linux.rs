//! Linux 沙箱执行器：bubblewrap 命名空间隔离。
//!
//! 强制机制：`bwrap` 以 user/pid/ipc/net 命名空间 + 只读根 + 工作区 bind 挂载执行
//! 命令。越界写在 OS 层被拒（只读挂载），输出呈现 access denied 特征时标记
//! `sandbox_denied`，由 onion 侧联动升级审批。
//!
//! 与 ava-linux-sandbox 的差异（诚实降级）：本实现以 bwrap 为唯一强制层，
//! **不叠加 Landlock**（ava 侧为纵深防御第二层）。bwrap 缺失时明确报错而非静默
//! 透传——confinement 不可用即拒绝执行（fail-closed）。
//!
//! 参数构建见 [`super::policy::bwrap_args`]（纯函数，跨平台可测）。

use std::path::Path;

use super::policy::{bwrap_args, looks_like_access_denied, PLATFORM_READ_ROOTS};
use crate::{SandboxExecRequest, SandboxExecResult, SandboxMode};

/// 在 bwrap 内执行请求。
pub fn run_sandboxed(request: &SandboxExecRequest) -> Result<SandboxExecResult, String> {
    // danger-full-access：无隔离，直接执行（与 Windows 侧同语义）。
    if request.mode == SandboxMode::DangerFullAccess {
        return execute_plain(request);
    }
    // bwrap 预检：缺失即 fail-closed（不静默透传）。
    if which("bwrap").is_none() {
        return Err(
            "onion-sandbox: bwrap not found on PATH — Linux sandbox requires bubblewrap \
             (install `bubblewrap`); refusing to run without confinement"
                .to_string(),
        );
    }
    let read_roots = existing_read_roots();
    let args = bwrap_args(request, &read_roots);
    let output = std::process::Command::new("bwrap")
        .args(&args)
        .current_dir(&request.cwd)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("failed to start bwrap: {error}"))?;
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

/// 在 PATH 中查找可执行文件（不引入 which crate）。
fn which(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// 本机存在的只读根（bwrap 对不存在的挂载源直接报错）。
fn existing_read_roots() -> Vec<&'static str> {
    PLATFORM_READ_ROOTS
        .into_iter()
        .filter(|root| Path::new(root).exists())
        .collect()
}
