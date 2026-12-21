//! onion-sdk-server：**兼容 shim**（deprecated）。
//!
//! 统一入口已收敛到 `onion-cli --stdio sdk`（同一份装配 + 同一份协议层）。
//! 本二进制仅做进程转发：定位同目录的 `onion-cli`，以 `--stdio sdk` 启动，
//! 继承 stdin/stdout/stderr，退出码透传。下个大版本删除。
//!
//! 环境变量 `ONION_SDK_SESSION_ID` 映射为 `--resume <id>`（保持旧行为）。

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn main() {
    let cli = match sibling_binary("onion-cli") {
        Some(path) => path,
        None => {
            eprintln!(
                "error: 未找到同目录的 onion-cli（onion-sdk-server 已降级为兼容 shim，\
                 请改用 `onion-cli --stdio sdk`）"
            );
            std::process::exit(2);
        }
    };
    let mut command = Command::new(&cli);
    command.arg("--stdio").arg("sdk");
    if let Ok(session_id) = std::env::var("ONION_SDK_SESSION_ID") {
        if !session_id.trim().is_empty() {
            command.arg("--resume").arg(session_id.trim());
        }
    }
    command
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("error: 启动 {} 失败: {error}", cli.display());
            std::process::exit(1);
        }
    }
}

/// 定位与当前可执行文件同目录的目标二进制（Windows 带 `.exe`）。
fn sibling_binary(name: &str) -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let dir = current.parent()?;
    let candidate = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    candidate.is_file().then_some(candidate)
}
