//! `history` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::*;
use std::path::PathBuf;

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("onion_history_{name}_{}.jsonl", std::process::id()))
}

#[test]
fn push_skips_blank_and_adjacent_duplicates() {
    let mut history = History::new(DEFAULT_CAP);
    history.push("a");
    history.push("  ");
    history.push("a");
    history.push("  b  ");
    assert_eq!(
        history.entries().iter().cloned().collect::<Vec<_>>(),
        vec!["a".to_string(), "b".to_string()]
    );
}

#[test]
fn push_evicts_oldest_beyond_cap() {
    let mut history = History::new(2);
    for line in ["1", "2", "3"] {
        history.push(line);
    }
    assert_eq!(
        history.entries().iter().cloned().collect::<Vec<_>>(),
        vec!["2".to_string(), "3".to_string()]
    );
}

#[test]
fn search_rev_walks_backwards_and_is_case_insensitive() {
    let mut history = History::new(DEFAULT_CAP);
    for line in ["cargo build", "cargo test", "git status"] {
        history.push(line);
    }
    // 空查询命中最近一条。
    assert_eq!(history.search_rev("", None), Some(2));
    // 大小写不敏感，命中最近的 "cargo test"。
    assert_eq!(history.search_rev("CARGO", None), Some(1));
    // 继续向前：命中 "cargo build"。
    assert_eq!(history.search_rev("cargo", Some(1)), Some(0));
    // 无命中。
    assert_eq!(history.search_rev("zzz", None), None);
}

#[test]
fn append_then_load_roundtrips_multiline_entries() {
    let path = temp_path("roundtrip");
    let _ = fs::remove_file(&path);
    History::append(&path, "第一行\n第二行").expect("append");
    History::append(&path, "single").expect("append");

    let loaded = History::load(&path, DEFAULT_CAP);
    assert_eq!(
        loaded.entries().iter().cloned().collect::<Vec<_>>(),
        vec!["第一行\n第二行".to_string(), "single".to_string()]
    );
    let _ = fs::remove_file(&path);
}

#[test]
fn load_missing_file_is_empty_and_broken_lines_are_skipped() {
    let path = temp_path("broken");
    let _ = fs::remove_file(&path);
    fs::write(&path, "not-json\n\"ok\"\n").expect("write");
    let loaded = History::load(&path, DEFAULT_CAP);
    assert_eq!(loaded.entries().iter().cloned().collect::<Vec<_>>(), vec!["ok".to_string()]);
    let _ = fs::remove_file(&path);

    assert!(History::load(&temp_path("absent"), DEFAULT_CAP).is_empty());
}
