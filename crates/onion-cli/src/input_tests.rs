//! `input` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证 NDJSON 输入解析的三种行形态与容错。

use super::parse_ndjson;

#[test]
fn parses_user_content_lines() {
    let raw = "{\"type\":\"user\",\"content\":\"first\"}\n{\"type\":\"user\",\"content\":\"second\"}\n";
    assert_eq!(
        parse_ndjson(raw).expect("parse"),
        vec!["first".to_string(), "second".to_string()]
    );
}

#[test]
fn parses_anthropic_message_shell() {
    let raw = "{\"type\":\"user\",\"message\":{\"content\":\"wrapped\"}}";
    assert_eq!(parse_ndjson(raw).expect("parse"), vec!["wrapped".to_string()]);
}

#[test]
fn skips_blank_and_non_user_lines() {
    let raw = "\n{\"type\":\"assistant\",\"content\":\"ignored\"}\n\n{\"type\":\"user\",\"content\":\"kept\"}\n";
    assert_eq!(parse_ndjson(raw).expect("parse"), vec!["kept".to_string()]);
}

#[test]
fn bare_text_lines_become_messages() {
    let raw = "plain one\nplain two";
    assert_eq!(
        parse_ndjson(raw).expect("parse"),
        vec!["plain one".to_string(), "plain two".to_string()]
    );
}

#[test]
fn empty_content_is_skipped() {
    let raw = "{\"type\":\"user\",\"content\":\"   \"}";
    assert!(parse_ndjson(raw).expect("parse").is_empty());
}

#[test]
fn missing_content_field_is_rejected() {
    let raw = "{\"type\":\"user\"}";
    let error = parse_ndjson(raw).expect_err("missing content rejected");
    assert!(error.contains("content"), "error: {error}");
}
