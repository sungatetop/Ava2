//! `method` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{notification, ALL_REQUEST_METHODS};

#[test]
fn all_request_methods_are_unique() {
    let mut sorted = ALL_REQUEST_METHODS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        ALL_REQUEST_METHODS.len(),
        "duplicate method names in ALL_REQUEST_METHODS"
    );
}

#[test]
fn method_names_use_namespace_slash_convention() {
    for method in ALL_REQUEST_METHODS {
        assert!(
            method.contains('/') || *method == "initialize" || *method == "shutdown"
                || *method == "meta" || *method == "health" || *method == "peers"
                || *method == "config",
            "method `{method}` must be namespaced (namespace/verb)"
        );
        assert!(
            method.chars().all(|c| c.is_ascii_lowercase() || c == '/' || c == '-' || c == '_'),
            "method `{method}` must be lowercase with / - _ only"
        );
    }
}

#[test]
fn lifecycle_methods_are_present() {
    assert!(ALL_REQUEST_METHODS.contains(&super::lifecycle::INITIALIZE));
    assert!(ALL_REQUEST_METHODS.contains(&super::lifecycle::SHUTDOWN));
}

#[test]
fn core_session_methods_are_present() {
    for method in [
        super::session::CREATE,
        super::session::PROMPT,
        super::session::WAIT,
        super::session::INTERRUPT,
        super::session::COMPACT,
    ] {
        assert!(ALL_REQUEST_METHODS.contains(&method), "missing method: {method}");
    }
}

#[test]
fn notification_names_are_dotted() {
    for name in [
        notification::SESSION_EVENT,
        notification::SESSION_STATUS,
        notification::SUBAGENT_STARTED,
        notification::SUBAGENT_FINISHED,
        notification::APPROVAL_REQUESTED,
        notification::PLAN_REVIEW_REQUESTED,
        notification::QUESTION_REQUESTED,
    ] {
        assert!(name.contains('.'), "notification `{name}` must be dotted");
    }
}

#[test]
fn request_and_notification_namespaces_do_not_collide() {
    // 请求用 `/`，通知用 `.`——两套命名空间不重叠，客户端可无歧义判别。
    for method in ALL_REQUEST_METHODS {
        assert!(!method.contains('.'), "request `{method}` must not use dots");
    }
}
