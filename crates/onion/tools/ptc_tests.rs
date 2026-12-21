//! `ptc` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用桩工具验证依赖波次、模板替换、升级档拒绝与递归防护；不依赖真实 LLM。

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::{PtcProgram, PtcTool};
use crate::approval::ToolRisk;
use crate::tools::{ToolPort, ToolRegistry};
use crate::types::{ContentBlock, ToolCall, ToolDefinition};
use crate::waterfall::BoxFuture;

const TIMEOUT: Duration = Duration::from_secs(5);

/// 回显工具：把 `input.echo` 原样作为结果文本返回。
struct EchoTool {
    name: &'static str,
    risk: ToolRisk,
}

impl ToolPort for EchoTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name.to_string(),
            description: format!("{} echo tool", self.name),
            parameters: json!({ "type": "object", "properties": { "echo": { "type": "string" } } }),
        }
    }

    fn execute(
        &self,
        call: ToolCall,
        _cancel: CancellationToken,
    ) -> BoxFuture<Result<Vec<ContentBlock>, String>> {
        let text = call
            .input
            .get("echo")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Box::pin(async move { Ok(vec![ContentBlock::Text { text }]) })
    }

    fn risk(&self) -> ToolRisk {
        self.risk
    }
}

/// 构造注册表：`echo`（只读）+ `writer`（工作区写）+ `shell`（升级档）。
fn registry() -> ToolRegistry {
    let registry = ToolRegistry::new();
    registry.register(Arc::new(EchoTool { name: "echo", risk: ToolRisk::ReadOnly }));
    registry.register(Arc::new(EchoTool { name: "writer", risk: ToolRisk::WorkspaceWrite }));
    registry.register(Arc::new(EchoTool { name: "shell", risk: ToolRisk::Escalating }));
    registry.allow_all_registered();
    registry
}

/// 程序体（`PtcProgram::parse` 的入参）。
fn program(steps: Value) -> Value {
    json!({ "steps": steps })
}

/// 工具调用入参（外层 `program` 包裹）。
fn call_input(steps: Value) -> Value {
    json!({ "program": program(steps) })
}

fn call(input: Value) -> ToolCall {
    ToolCall { id: "c1".into(), name: "ptc".into(), input }
}

async fn run(tool: &PtcTool, input: Value) -> Result<String, String> {
    let result = tool
        .execute(call(input), CancellationToken::new())
        .await?;
    Ok(result
        .iter()
        .find_map(|block| match block {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default())
}

// —— 程序解析 ——

#[test]
fn parse_rejects_empty_steps() {
    assert!(PtcProgram::parse(&program(json!([]))).is_err());
}

#[test]
fn parse_rejects_self_recursion() {
    let error = PtcProgram::parse(&program(json!([
        { "id": "a", "tool": "ptc" }
    ])))
    .expect_err("self call rejected");
    assert!(error.contains("cannot call itself"), "error: {error}");
}

#[test]
fn parse_rejects_danger_full_access() {
    let error = PtcProgram::parse(&program(json!([
        { "id": "a", "tool": "echo", "sandbox_permissions": "danger-full-access" }
    ])))
    .expect_err("escalation rejected");
    assert!(error.contains("danger-full-access"), "error: {error}");
}

#[test]
fn parse_rejects_forward_dependency() {
    let error = PtcProgram::parse(&program(json!([
        { "id": "a", "tool": "echo", "depends_on": ["b"] },
        { "id": "b", "tool": "echo" }
    ])))
    .expect_err("forward dependency rejected");
    assert!(error.contains("not an earlier step"), "error: {error}");
}

#[test]
fn parse_rejects_duplicate_ids() {
    let error = PtcProgram::parse(&program(json!([
        { "id": "a", "tool": "echo" },
        { "id": "a", "tool": "echo" }
    ])))
    .expect_err("duplicate rejected");
    assert!(error.contains("duplicate step id"), "error: {error}");
}

#[test]
fn parse_rejects_too_many_steps() {
    let steps: Vec<Value> = (0..super::MAX_STEPS + 1)
        .map(|index| json!({ "id": format!("s{index}"), "tool": "echo" }))
        .collect();
    let error = PtcProgram::parse(&program(Value::Array(steps))).expect_err("too many rejected");
    assert!(error.contains("at most"), "error: {error}");
}

// —— 执行 ——

#[tokio::test]
async fn runs_independent_steps_and_renders_summary() {
    let tool = PtcTool::new(registry());
    let text = run(
        &tool,
        call_input(json!([
            { "id": "a", "tool": "echo", "input": { "echo": "one" } },
            { "id": "b", "tool": "echo", "input": { "echo": "two" } }
        ])),
    )
    .await
    .expect("program runs");
    assert!(text.contains("2 steps, 0 failed"), "text: {text}");
    assert!(text.contains("- a (echo): ok"), "text: {text}");
    assert!(text.contains("- b (echo): ok"), "text: {text}");
}

#[tokio::test]
async fn later_step_references_earlier_output() {
    let tool = PtcTool::new(registry());
    let text = run(
        &tool,
        call_input(json!([
            { "id": "first", "tool": "echo", "input": { "echo": "hello" } },
            { "id": "second", "tool": "echo", "input": { "echo": "got {{steps.first.text}}" }, "depends_on": ["first"] }
        ])),
    )
    .await
    .expect("program runs");
    assert!(text.contains("2 steps, 0 failed"), "text: {text}");
}

#[tokio::test]
async fn unresolved_reference_fails_closed() {
    let tool = PtcTool::new(registry());
    let error = run(
        &tool,
        call_input(json!([
            { "id": "a", "tool": "echo", "input": { "echo": "{{steps.missing.text}}" } }
        ])),
    )
    .await
    .expect_err("unresolved reference rejected");
    assert!(error.contains("has not finished yet"), "error: {error}");
}

#[tokio::test]
async fn escalating_tool_is_rejected_before_execution() {
    let tool = PtcTool::new(registry());
    let error = run(
        &tool,
        call_input(json!([
            { "id": "a", "tool": "shell", "input": { "echo": "rm -rf /" } }
        ])),
    )
    .await
    .expect_err("escalating rejected");
    assert!(error.contains("escalating"), "error: {error}");
    assert!(error.contains("approval gate"), "error: {error}");
}

#[tokio::test]
async fn workspace_write_tool_is_allowed() {
    let tool = PtcTool::new(registry());
    let text = run(
        &tool,
        call_input(json!([
            { "id": "a", "tool": "writer", "input": { "echo": "written" } }
        ])),
    )
    .await
    .expect("workspace write allowed");
    assert!(text.contains("1 steps, 0 failed"), "text: {text}");
}

#[tokio::test]
async fn unknown_tool_reports_step_error() {
    let tool = PtcTool::new(registry());
    let text = run(
        &tool,
        call_input(json!([
            { "id": "a", "tool": "nope", "input": {} }
        ])),
    )
    .await
    .expect("program completes");
    assert!(text.contains("1 steps, 1 failed"), "text: {text}");
    assert!(text.contains("unknown tool"), "text: {text}");
}
