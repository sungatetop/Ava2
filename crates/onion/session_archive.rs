//! 会话日志归档：超阈值日志压缩为 `.jsonl.zst`，并支持格式版本迁移。
//!
//! 两个能力（#11 收尾）：
//!
//! 1. **压缩归档**（[`archive_if_large`]）：日志超过阈值时压成
//!    `<session_dir>/session.v<N>.jsonl.zst` 并删除原文件。回放侧
//!    （[`read_log`]）优先读 `.zst`，缺失才读明文——压缩对上层透明。
//! 2. **格式迁移**（[`migrate_dir`]）：把旧版本文件名（`session.v0.jsonl` 等）
//!    重命名为当前版本（`session.v1.jsonl`）。迁移是幂等的：目标已存在则跳过，
//!    旧文件保留（不删除，避免迁移失败丢数据）。
//!
//! 阈值由 `ONION_SESSION_ARCHIVE_BYTES` 控制（缺省 8 MiB，0 = 关闭压缩）。

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::paths::{SESSION_LOG_PREFIX, SESSION_LOG_VERSION};

/// 缺省归档阈值（字节，8 MiB）。
pub const DEFAULT_ARCHIVE_THRESHOLD_BYTES: u64 = 8 * 1024 * 1024;

/// 压缩文件后缀。
pub const COMPRESSED_SUFFIX: &str = ".zst";

/// 从环境变量解析归档阈值（`ONION_SESSION_ARCHIVE_BYTES`，缺省 8 MiB）。
pub fn archive_threshold_from_env() -> u64 {
    std::env::var("ONION_SESSION_ARCHIVE_BYTES")
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_ARCHIVE_THRESHOLD_BYTES)
}

/// 当前版本的明文日志路径。
pub fn plain_log_path(session_dir: &Path) -> PathBuf {
    session_dir.join(format!("{SESSION_LOG_PREFIX}{SESSION_LOG_VERSION}.jsonl"))
}

/// 当前版本的压缩日志路径。
pub fn compressed_log_path(session_dir: &Path) -> PathBuf {
    session_dir.join(format!(
        "{SESSION_LOG_PREFIX}{SESSION_LOG_VERSION}.jsonl{COMPRESSED_SUFFIX}"
    ))
}

/// 读取会话日志内容：优先压缩文件，其次明文；都不存在返回 `NotFound`。
pub fn read_log(session_dir: &Path) -> std::io::Result<Vec<u8>> {
    let compressed = compressed_log_path(session_dir);
    if compressed.is_file() {
        return decompress_file(&compressed);
    }
    std::fs::read(plain_log_path(session_dir))
}

/// 日志是否已压缩。
pub fn is_compressed(session_dir: &Path) -> bool {
    compressed_log_path(session_dir).is_file()
}

/// 超过阈值则压缩归档（幂等：已压缩直接返回 `Ok(false)`）。
///
/// 返回是否本次执行了压缩。压缩失败时保留原文件并返回错误（不丢数据）。
pub fn archive_if_large(session_dir: &Path, threshold_bytes: u64) -> std::io::Result<bool> {
    if threshold_bytes == 0 || is_compressed(session_dir) {
        return Ok(false);
    }
    let plain = plain_log_path(session_dir);
    let Ok(meta) = std::fs::metadata(&plain) else {
        return Ok(false);
    };
    if meta.len() < threshold_bytes {
        return Ok(false);
    }
    let raw = std::fs::read(&plain)?;
    let compressed = compress_bytes(&raw)?;
    // 先写临时文件再 rename：避免半写文件被回放读到。
    let target = compressed_log_path(session_dir);
    let temp = target.with_extension("zst.tmp");
    std::fs::write(&temp, &compressed)?;
    std::fs::rename(&temp, &target)?;
    // 压缩文件就位后才删原文件。
    std::fs::remove_file(&plain)?;
    Ok(true)
}

/// 把旧版本日志文件迁移到当前版本（幂等）。
///
/// 扫描 `session.v<N>.jsonl`（N != 当前版本），重命名为当前版本；目标已存在则
/// 跳过（保留旧文件，不覆盖）。返回迁移的文件数。
pub fn migrate_dir(session_dir: &Path) -> std::io::Result<usize> {
    let target = plain_log_path(session_dir);
    let Ok(entries) = std::fs::read_dir(session_dir) else {
        return Ok(0);
    };
    let mut migrated = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(version) = parse_version(&name) else {
            continue;
        };
        if version == SESSION_LOG_VERSION {
            continue;
        }
        // 目标已存在（含压缩形态）：不覆盖，保留旧文件。
        if target.exists() || compressed_log_path(session_dir).exists() {
            continue;
        }
        std::fs::rename(entry.path(), &target)?;
        migrated += 1;
    }
    Ok(migrated)
}

/// 从文件名解析版本号（`session.v<N>.jsonl` / `session.v<N>.jsonl.zst`）。
fn parse_version(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(SESSION_LOG_PREFIX)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    // 版本号后必须紧跟 `.jsonl`（防 `session.v1.bak` 之类误判）。
    let tail = &rest[digits.len()..];
    if !tail.starts_with(".jsonl") {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// zstd 压缩字节。
pub fn compress_bytes(raw: &[u8]) -> std::io::Result<Vec<u8>> {
    zstd::stream::encode_all(raw, 3).map_err(std::io::Error::other)
}

/// zstd 解压字节。
pub fn decompress_bytes(compressed: &[u8]) -> std::io::Result<Vec<u8>> {
    zstd::stream::decode_all(compressed).map_err(std::io::Error::other)
}

/// 解压文件到内存。
fn decompress_file(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let mut compressed = Vec::new();
    file.read_to_end(&mut compressed)?;
    decompress_bytes(&compressed)
}

/// 流式压缩写入（供未来增量归档使用；当前归档走一次性 [`compress_bytes`]）。
pub fn compress_to_writer<W: Write>(raw: &[u8], writer: W) -> std::io::Result<()> {
    let mut encoder = zstd::stream::write::Encoder::new(writer, 3).map_err(std::io::Error::other)?;
    encoder.write_all(raw)?;
    encoder.finish().map_err(std::io::Error::other)?;
    Ok(())
}

#[cfg(test)]
#[path = "session_archive_tests.rs"]
mod tests;
