//! `session_archive` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用临时目录验证压缩归档、透明回放与版本迁移；不触碰真实数据目录。

use std::path::PathBuf;

use super::{
    archive_if_large, compress_bytes, compressed_log_path, decompress_bytes, is_compressed,
    migrate_dir, plain_log_path, read_log,
};
use crate::paths::SESSION_LOG_VERSION;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "onion_archive_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn compress_roundtrip_preserves_bytes() {
    let raw = b"{\"ts\":1,\"event\":{\"type\":\"session/started\"}}\n".repeat(100);
    let compressed = compress_bytes(&raw).expect("compress");
    assert!(compressed.len() < raw.len(), "compression must shrink");
    let restored = decompress_bytes(&compressed).expect("decompress");
    assert_eq!(restored, raw);
}

#[test]
fn small_log_is_not_archived() {
    let dir = temp_dir("small");
    std::fs::write(plain_log_path(&dir), b"tiny\n").expect("write log");
    let archived = archive_if_large(&dir, 1024).expect("archive check");
    assert!(!archived);
    assert!(!is_compressed(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn large_log_is_archived_and_readable() {
    let dir = temp_dir("large");
    let raw = b"{\"ts\":1,\"event\":{\"type\":\"turn/end\"}}\n".repeat(500);
    std::fs::write(plain_log_path(&dir), &raw).expect("write log");
    let archived = archive_if_large(&dir, 1024).expect("archive");
    assert!(archived, "large log must be archived");
    assert!(is_compressed(&dir), "compressed file must exist");
    assert!(!plain_log_path(&dir).exists(), "plain file must be removed");
    // 回放透明：read_log 自动解压。
    let restored = read_log(&dir).expect("read log");
    assert_eq!(restored, raw);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn archive_is_idempotent() {
    let dir = temp_dir("idempotent");
    let raw = b"line\n".repeat(500);
    std::fs::write(plain_log_path(&dir), &raw).expect("write log");
    assert!(archive_if_large(&dir, 1024).expect("first archive"));
    // 第二次：已压缩，直接返回 false。
    assert!(!archive_if_large(&dir, 1024).expect("second archive"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn zero_threshold_disables_archiving() {
    let dir = temp_dir("disabled");
    std::fs::write(plain_log_path(&dir), b"line\n".repeat(500)).expect("write log");
    assert!(!archive_if_large(&dir, 0).expect("archive check"));
    assert!(!is_compressed(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_log_reports_not_found_when_absent() {
    let dir = temp_dir("absent");
    let error = read_log(&dir).expect_err("missing log");
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_renames_old_version_file() {
    let dir = temp_dir("migrate");
    let old = dir.join("session.v0.jsonl");
    std::fs::write(&old, b"old\n").expect("write old");
    let migrated = migrate_dir(&dir).expect("migrate");
    assert_eq!(migrated, 1);
    assert!(plain_log_path(&dir).exists(), "current version file must exist");
    assert!(!old.exists(), "old file must be renamed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_skips_when_target_exists() {
    let dir = temp_dir("migrate_skip");
    let old = dir.join("session.v0.jsonl");
    std::fs::write(&old, b"old\n").expect("write old");
    std::fs::write(plain_log_path(&dir), b"current\n").expect("write current");
    let migrated = migrate_dir(&dir).expect("migrate");
    assert_eq!(migrated, 0, "must not overwrite existing target");
    assert!(old.exists(), "old file preserved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_ignores_current_version_and_unrelated_files() {
    let dir = temp_dir("migrate_ignore");
    std::fs::write(plain_log_path(&dir), b"current\n").expect("write current");
    std::fs::write(dir.join("notes.txt"), b"x\n").expect("write notes");
    std::fs::write(dir.join("session.v1.bak"), b"x\n").expect("write bak");
    let migrated = migrate_dir(&dir).expect("migrate");
    assert_eq!(migrated, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn compressed_path_uses_current_version() {
    let dir = PathBuf::from("/tmp/session");
    let path = compressed_log_path(&dir);
    assert!(
        path.to_string_lossy()
            .contains(&format!("session.v{SESSION_LOG_VERSION}.jsonl.zst")),
        "path: {}",
        path.display()
    );
}
