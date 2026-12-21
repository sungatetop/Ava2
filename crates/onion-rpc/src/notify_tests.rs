//! `notify` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use serde_json::json;

use super::*;
use crate::method;

#[test]
fn session_event_carries_session_and_event() {
    let notification = session_event("s1", "durable", &json!({ "type": "turn/end" }));
    assert_eq!(notification.method, method::notification::SESSION_EVENT);
    let params = notification.params.expect("params");
    assert_eq!(params["session_id"], "s1");
    assert_eq!(params["kind"], "durable");
    assert_eq!(params["event"]["type"], "turn/end");
}

#[test]
fn inputs_cancelled_carries_request_ids_and_reason() {
    let ids = vec!["req-1".to_string(), "req-2".to_string()];
    let notification = inputs_cancelled("s1", &ids, "interrupted");
    assert_eq!(notification.method, method::notification::INPUTS_CANCELLED);
    let params = notification.params.expect("params");
    assert_eq!(params["session_id"], "s1");
    assert_eq!(params["request_ids"], json!(["req-1", "req-2"]));
    assert_eq!(params["reason"], "interrupted");
}

#[test]
fn session_snapshot_carries_events() {
    let notification = session_snapshot("s1", &json!([{ "type": "turn/start" }]));
    assert_eq!(notification.method, method::notification::SESSION_SNAPSHOT);
    let params = notification.params.expect("params");
    assert_eq!(params["session_id"], "s1");
    assert_eq!(params["events"][0]["type"], "turn/start");
}

#[test]
fn session_turn_report_and_closed_use_distinct_methods() {
    let report = session_turn_report("s1", 2, 5, "completed", &json!({ "input_tokens": 10 }));
    let closed = session_closed("s1", "deleted");
    assert_eq!(report.method, method::notification::SESSION_TURN_REPORT);
    assert_eq!(closed.method, method::notification::SESSION_CLOSED);
    let report_params = report.params.expect("params");
    assert_eq!(report_params["turn"], 2);
    assert_eq!(report_params["steps"], 5);
    assert_eq!(report_params["reason"], "completed");
    assert_eq!(report_params["usage"]["input_tokens"], 10);
    let closed_params = closed.params.expect("params");
    assert_eq!(closed_params["reason"], "deleted");
}

#[test]
fn session_status_carries_busy_and_turn() {
    let notification = session_status("s1", true, 3);
    let params = notification.params.expect("params");
    assert_eq!(params["busy"], true);
    assert_eq!(params["turn"], 3);
}

#[test]
fn subagent_started_carries_identity() {
    let notification = subagent_started("r1", "a1", "worker", 2, "s1");
    let params = notification.params.expect("params");
    assert_eq!(params["run_id"], "r1");
    assert_eq!(params["agent_id"], "a1");
    assert_eq!(params["depth"], 2);
    assert_eq!(params["parent_session_id"], "s1");
}

#[test]
fn subagent_finished_omits_absent_message() {
    let notification = subagent_finished("r1", "a1", "completed", None);
    let params = notification.params.expect("params");
    assert_eq!(params["stop_reason"], "completed");
    assert!(
        params.get("last_assistant_message").is_none(),
        "absent message must be omitted"
    );
}

#[test]
fn subagent_finished_includes_message_when_present() {
    let notification = subagent_finished("r1", "a1", "completed", Some("done"));
    let params = notification.params.expect("params");
    assert_eq!(params["last_assistant_message"], "done");
}

#[test]
fn approval_requested_carries_tool_and_input() {
    let notification = approval_requested("s1", "req1", "bash", &json!({ "command": "ls" }));
    assert_eq!(notification.method, method::notification::APPROVAL_REQUESTED);
    let params = notification.params.expect("params");
    assert_eq!(params["request_id"], "req1");
    assert_eq!(params["tool"], "bash");
    assert_eq!(params["input"]["command"], "ls");
}

#[test]
fn plan_review_and_question_use_distinct_methods() {
    let plan = plan_review_requested("s1", "r1", "# plan");
    let question = question_requested("s1", "r2", &json!([]));
    assert_eq!(plan.method, method::notification::PLAN_REVIEW_REQUESTED);
    assert_eq!(question.method, method::notification::QUESTION_REQUESTED);
    assert_ne!(plan.method, question.method);
}
