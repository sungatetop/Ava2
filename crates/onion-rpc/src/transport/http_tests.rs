//! `transport::http` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 覆盖 SSE 帧解析（真实网络往返由集成冒烟覆盖）。

use super::parse_sse_frame;

#[test]
fn parses_single_data_line() {
    let frame = "event: session.event\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"session.event\",\"params\":{\"session_id\":\"s1\"}}\n\n";
    let notification = parse_sse_frame(frame).expect("notification");
    assert_eq!(notification.method, "session.event");
    assert_eq!(notification.params.expect("params")["session_id"], "s1");
}

#[test]
fn joins_multiline_data() {
    let frame = "data: {\"jsonrpc\":\"2.0\",\ndata: \"method\":\"session.status\"}\n\n";
    let notification = parse_sse_frame(frame).expect("notification");
    assert_eq!(notification.method, "session.status");
}

#[test]
fn ignores_comment_and_event_lines() {
    let frame = ": keep-alive\nevent: ping\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"health\"}\n\n";
    let notification = parse_sse_frame(frame).expect("notification");
    assert_eq!(notification.method, "health");
}

#[test]
fn returns_none_without_data() {
    assert!(parse_sse_frame("event: ping\n\n").is_none());
}

#[test]
fn returns_none_for_malformed_json() {
    assert!(parse_sse_frame("data: not-json\n\n").is_none());
}

#[test]
fn tolerates_crlf_line_endings() {
    let frame = "data: {\"jsonrpc\":\"2.0\",\"method\":\"session.event\"}\r\n\r\n";
    let notification = parse_sse_frame(frame).expect("notification");
    assert_eq!(notification.method, "session.event");
}
