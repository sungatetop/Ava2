//! `policy` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! `bwrap_args` / `seatbelt_profile` 为纯函数，可在任意平台验证参数布局。

use std::path::PathBuf;

use super::{bwrap_args, looks_like_access_denied, seatbelt_profile};
use crate::{SandboxExecRequest, SandboxMode};

fn request(mode: SandboxMode) -> SandboxExecRequest {
    SandboxExecRequest {
        mode,
        program: "bash".to_string(),
        cwd: PathBuf::from("/work"),
        command: vec!["-c".to_string(), "echo hi".to_string()],
    }
}

// —— bwrap 参数 ——

#[test]
fn workspace_write_binds_cwd_read_write() {
    let args = bwrap_args(&request(SandboxMode::WorkspaceWrite), &["/usr"]);
    let joined = args.join(" ");
    assert!(joined.contains("--unshare-net"), "args: {joined}");
    assert!(joined.contains("--ro-bind /usr /usr"), "args: {joined}");
    assert!(joined.contains("--bind /work /work"), "args: {joined}");
    assert!(joined.contains("--chdir /work"), "args: {joined}");
    // 命令在末尾原样透传。
    assert_eq!(args[args.len() - 2..], ["-c".to_string(), "echo hi".to_string()]);
}

#[test]
fn read_only_binds_cwd_read_only() {
    let args = bwrap_args(&request(SandboxMode::ReadOnly), &[]);
    let joined = args.join(" ");
    assert!(joined.contains("--ro-bind /work /work"), "args: {joined}");
    assert!(!joined.contains("--bind /work /work"), "args: {joined}");
}

#[test]
fn tmpfs_is_mounted_for_tmp() {
    let args = bwrap_args(&request(SandboxMode::WorkspaceWrite), &[]);
    let joined = args.join(" ");
    assert!(joined.contains("--tmpfs /tmp"), "args: {joined}");
}

#[test]
fn danger_full_access_adds_no_bind() {
    let args = bwrap_args(&request(SandboxMode::DangerFullAccess), &[]);
    let joined = args.join(" ");
    assert!(!joined.contains("--bind"), "args: {joined}");
    assert!(!joined.contains("--ro-bind"), "args: {joined}");
}

// —— Seatbelt profile ——

#[test]
fn seatbelt_read_only_denies_all_writes() {
    let profile = seatbelt_profile(&request(SandboxMode::ReadOnly));
    assert!(profile.starts_with("(version 1)(allow default)"), "profile: {profile}");
    assert!(profile.contains("(deny file-write*)"), "profile: {profile}");
    assert!(!profile.contains("(allow file-write*"), "profile: {profile}");
    assert!(profile.contains("(deny network*)"), "profile: {profile}");
}

#[test]
fn seatbelt_workspace_write_allows_cwd_only() {
    let profile = seatbelt_profile(&request(SandboxMode::WorkspaceWrite));
    assert!(profile.contains("(deny file-write*)"), "profile: {profile}");
    assert!(
        profile.contains("(allow file-write* (subpath \"/work\"))"),
        "profile: {profile}"
    );
}

#[test]
fn seatbelt_danger_full_access_injects_no_deny() {
    let profile = seatbelt_profile(&request(SandboxMode::DangerFullAccess));
    assert_eq!(profile, "(version 1)(allow default)");
}

// —— 拒绝特征识别 ——

#[test]
fn detects_permission_denied() {
    assert!(looks_like_access_denied("bash: /work/x: Permission denied"));
    assert!(looks_like_access_denied("Read-only file system"));
    assert!(looks_like_access_denied("bash: /work/x: Operation not permitted"));
    assert!(!looks_like_access_denied("test result: FAILED. 1 failed"));
    assert!(!looks_like_access_denied(""));
}

#[test]
fn detects_line_wrapped_exception_name() {
    // PowerShell 按控制台宽度折行，长标识被换行 + 空格切开。
    let output = "    + CategoryInfo          : PermissionDenied: (C:\\ws\\t3:String) [New-Item], UnauthorizedAcc\r\n    essException\r\n";
    assert!(looks_like_access_denied(output));
}
