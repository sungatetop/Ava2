//! 跨平台沙箱策略合成（纯函数，无 OS 依赖）。
//!
//! 把 [`SandboxExecRequest`] 合成为各平台强制层的参数/profile 字符串：
//! - Linux：bubblewrap 参数（[`bwrap_args`]）；
//! - macOS：Seatbelt profile（[`seatbelt_profile`]）。
//!
//! 纯函数化让参数布局可在任意平台做快照测试（真实执行仍按平台分发）。

use crate::{SandboxExecRequest, SandboxMode};

/// Linux 平台默认只读根（存在才挂载）。
pub const PLATFORM_READ_ROOTS: [&str; 8] = [
    "/bin", "/sbin", "/usr", "/etc", "/lib", "/lib64", "/nix/store", "/run/current-system/sw",
];

/// 访问拒绝输出标记（小写匹配；三平台同口径）。受限 token / 只读挂载下越界写会由
/// OS 以 access denied / UnauthorizedAccessException 形态回给子进程，文案随 shell
/// 与系统语言不同。
pub const ACCESS_DENIED_MARKERS: &[&str] = &[
    "access is denied",
    "access denied",
    // .NET / PowerShell 越界写标准文案：`Access to the path '...' is denied.`
    "is denied",
    "permission denied",
    "read-only file system",
    "operation not permitted",
    "unauthorizedaccessexception",
    "拒绝访问",
    "访问被拒绝",
    "权限不足",
];

/// 输出是否呈现「访问被拒绝」特征（区分沙箱拦截与命令自身失败）。
///
/// 先按原文匹配；未命中再「去掉全部空白」重比一次：PowerShell 会按控制台宽度把长
/// 错误标识折行（实测 `UnauthorizedAcc` + 换行 + 空格 + `essException`），直接子串
/// 匹配会漏判真正的越界拒绝。
pub fn looks_like_access_denied(output: &str) -> bool {
    let lowered = output.to_lowercase();
    if ACCESS_DENIED_MARKERS.iter().any(|marker| lowered.contains(marker)) {
        return true;
    }
    let compact: String = lowered.chars().filter(|c| !c.is_whitespace()).collect();
    ACCESS_DENIED_MARKERS.iter().any(|marker| {
        let marker: String = marker.chars().filter(|c| !c.is_whitespace()).collect();
        compact.contains(&marker)
    })
}

/// 构建 bwrap 参数（纯函数，跨平台可测）。
///
/// 布局：命名空间隔离 → 只读平台根 → `/tmp` tmpfs → 工作区 bind → `--chdir` →
/// 目标命令。`read-only` 模式下工作区以 `--ro-bind` 挂载（写被 OS 拒绝）。
/// `read_roots` 由调用方按「本机存在」过滤后传入（bwrap 对不存在的挂载源直接报错）。
pub fn bwrap_args(request: &SandboxExecRequest, read_roots: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--new-session".into(),
        "--die-with-parent".into(),
        "--unshare-user".into(),
        "--unshare-pid".into(),
        "--unshare-ipc".into(),
        "--unshare-net".into(),
        "--dev".into(),
        "/dev".into(),
    ];
    for root in read_roots {
        args.push("--ro-bind".into());
        args.push((*root).into());
        args.push((*root).into());
    }
    // `/tmp` 独立 tmpfs（不暴露宿主临时目录）。
    args.push("--tmpfs".into());
    args.push("/tmp".into());
    let cwd = request.cwd.to_string_lossy().into_owned();
    match request.mode {
        SandboxMode::WorkspaceWrite => {
            args.push("--bind".into());
            args.push(cwd.clone());
            args.push(cwd.clone());
        }
        SandboxMode::ReadOnly => {
            args.push("--ro-bind".into());
            args.push(cwd.clone());
            args.push(cwd.clone());
        }
        // danger-full-access 不走本路径（`run_sandboxed` 直接透传）。
        SandboxMode::DangerFullAccess => {}
    }
    args.push("--chdir".into());
    args.push(cwd);
    args.extend(request.command.iter().cloned());
    args
}

/// 合成 Seatbelt profile（纯字符串，跨平台可测）。
///
/// 规则顺序（Seatbelt 后声明优先级高）：
/// 1. 基线 `(version 1)(allow default)`；
/// 2. `read-only`：`(deny file-write*)` 全局禁写；
/// 3. `workspace-write`：全局禁写 + 对 `cwd` 放行 `file-write*`；
/// 4. `danger-full-access`：不注入任何 deny（调用方也不走本路径）；
/// 5. 网络：非 full-access 一律 `(deny network*)`（与 Linux `--unshare-net` 对齐）。
pub fn seatbelt_profile(request: &SandboxExecRequest) -> String {
    use std::fmt::Write as _;
    let mut out = String::from("(version 1)(allow default)");
    match request.mode {
        SandboxMode::ReadOnly => {
            let _ = writeln!(out, "(deny file-write*)");
        }
        SandboxMode::WorkspaceWrite => {
            let _ = writeln!(out, "(deny file-write*)");
            let _ = writeln!(
                out,
                "(allow file-write* (subpath \"{}\"))",
                request.cwd.display()
            );
        }
        SandboxMode::DangerFullAccess => {}
    }
    if request.mode != SandboxMode::DangerFullAccess {
        let _ = writeln!(out, "(deny network*)");
    }
    out
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
