//! `stdio` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 覆盖参数提取与诊断文本截断；协议往返由 `onion-rpc` 传输测试与集成冒烟覆盖。

use serde_json::json;

use super::{param_str, truncate};

#[test]
fn param_str_reads_string_field() {
    let params = json!({ "message": "hi", "count": 3 });
    assert_eq!(param_str(&params, "message"), Some("hi"));
}

#[test]
fn param_str_ignores_non_string_and_missing() {
    let params = json!({ "count": 3 });
    assert_eq!(param_str(&params, "count"), None);
    assert_eq!(param_str(&params, "absent"), None);
}

#[test]
fn truncate_keeps_short_text() {
    assert_eq!(truncate("short", 80), "short");
}

#[test]
fn truncate_appends_ellipsis_when_over_limit() {
    assert_eq!(truncate("abcdef", 3), "abc…");
}

#[test]
fn truncate_counts_chars_not_bytes() {
    // 多字节字符按字符计数，不按字节截断（避免切坏 UTF-8）。
    assert_eq!(truncate("中文测试", 2), "中文…");
}
