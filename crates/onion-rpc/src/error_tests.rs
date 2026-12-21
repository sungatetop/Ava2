//! `error` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use serde_json::json;

use super::{codes, RpcError};

#[test]
fn standard_codes_match_jsonrpc_spec() {
    assert_eq!(codes::PARSE_ERROR, -32700);
    assert_eq!(codes::INVALID_REQUEST, -32600);
    assert_eq!(codes::METHOD_NOT_FOUND, -32601);
    assert_eq!(codes::INVALID_PARAMS, -32602);
    assert_eq!(codes::INTERNAL_ERROR, -32603);
}

#[test]
fn business_codes_are_distinct_from_standard() {
    let business = [
        codes::BUSINESS_ERROR,
        codes::SESSION_NOT_FOUND,
        codes::APPROVAL_REJECTED,
        codes::TURN_TIMEOUT,
        codes::SHUTTING_DOWN,
    ];
    for code in business {
        assert!(code <= -32000 && code > -32600, "business code out of range: {code}");
    }
    // 业务码互不重复。
    let mut sorted = business.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), business.len(), "business codes must be unique");
}

#[test]
fn method_not_found_carries_method_name() {
    let error = RpcError::method_not_found("session/nope");
    assert_eq!(error.code, codes::METHOD_NOT_FOUND);
    assert!(error.message.contains("session/nope"));
}

#[test]
fn with_data_attaches_payload() {
    let error = RpcError::business("conflict").with_data(json!({ "session_id": "s1" }));
    assert_eq!(error.data.as_ref().expect("data")["session_id"], "s1");
}

#[test]
fn error_serializes_without_data_when_absent() {
    let error = RpcError::internal("boom");
    let value = serde_json::to_value(&error).expect("serialize");
    assert_eq!(value["code"], -32603);
    assert!(value.get("data").is_none(), "data must be omitted when absent");
}

#[test]
fn display_includes_code_and_message() {
    let error = RpcError::session_not_found("abc");
    let text = error.to_string();
    assert!(text.contains("-32001"), "text: {text}");
    assert!(text.contains("abc"), "text: {text}");
}
