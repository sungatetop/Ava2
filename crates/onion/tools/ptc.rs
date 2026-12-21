//! `ptc` 工具：一次调用内以声明式程序编排多个工具（programmatic tool calling）。
//!
//! 与脚本式 PTC 的差异（诚实降级，与 `workflow` 同口径）：脚本式 PTC 让模型写一段
//! TS 程序在沙箱 JS 运行时里 `await` 工具；onion 不引入 JS 运行时，改收**声明式
//! JSON 程序**——`steps` 声明工具名 + 入参 + 依赖，执行器按依赖波次并发派发，
//! 结果以 `{{steps.<id>.text}}` 供后续步骤引用。
//!
//! 安全边界（fail-closed）：
//! - 内层调用走同一 [`ToolRegistry`]，因此 Agent 工具面与 deferred 门禁照常生效；
//! - 内层工具的风险等级必须落在 `ReadOnly` / `WorkspaceWrite`——`Escalating` 工具
//!   （shell / terminal / 写越界等）**拒绝**，必须由模型直接调用，让审批 gate 看到
//!   每一次升级（PTC 不得成为绕过审批的批量通道）；
//! - `sandbox_permissions` 只接受收紧（`read-only` / `workspace-write`），
//!   `danger-full-access` 拒绝并提示走直接调用 + 审批；
//! - 禁止内层调用 `ptc` 自身（防递归放大）。

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::{ToolPort, ToolRegistry};
use crate::approval::ToolRisk;
use crate::types::{ContentBlock, ToolCall, ToolDefinition};
use crate::waterfall::BoxFuture;

/// 单次程序允许的最大步骤数（防单次调用放大成无界批量）。
pub const MAX_STEPS: usize = 32;
/// 单步超时上限（内层工具自身的 `timeout_override` 仍可更宽）。
pub const MAX_STEP_TIMEOUT: Duration = Duration::from_secs(300);

/// 一个程序步骤。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtcStep {
    pub id: String,
    pub tool: String,
    pub input: Value,
    /// 依赖的前序步骤 id（须在声明序中更早出现）。
    pub depends_on: Vec<String>,
    /// 单步超时（毫秒；缺省用 [`MAX_STEP_TIMEOUT`]）。
    pub timeout_ms: Option<u64>,
    /// 沙箱权限收紧（`read-only` / `workspace-write`）；升级值被拒绝。
    pub sandbox_permissions: Option<String>,
}

/// 声明式 PTC 程序。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtcProgram {
    pub steps: Vec<PtcStep>,
}

impl PtcProgram {
    /// 解析并校验程序（错误串直接回给模型，含步骤定位）。
    pub fn parse(value: &Value) -> Result<Self, String> {
        let steps_value = value
            .get("steps")
            .and_then(Value::as_array)
            .ok_or_else(|| "program: `steps` must be a non-empty array".to_string())?;
        if steps_value.is_empty() {
            return Err("program: `steps` must be a non-empty array".to_string());
        }
        if steps_value.len() > MAX_STEPS {
            return Err(format!(
                "program: at most {MAX_STEPS} steps per call (got {})",
                steps_value.len()
            ));
        }
        let mut steps: Vec<PtcStep> = Vec::with_capacity(steps_value.len());
        for (index, step_value) in steps_value.iter().enumerate() {
            let step = Self::parse_step(step_value, index)?;
            if steps.iter().any(|existing| existing.id == step.id) {
                return Err(format!("program: duplicate step id `{}`", step.id));
            }
            // 依赖必须指向更早声明的步骤（声明序即拓扑序，避免环检测）。
            for dep in &step.depends_on {
                if !steps.iter().any(|existing| &existing.id == dep) {
                    return Err(format!(
                        "program.steps[{index}]: `depends_on` references `{dep}` which is not an \
                         earlier step"
                    ));
                }
            }
            steps.push(step);
        }
        Ok(Self { steps })
    }

    fn parse_step(value: &Value, index: usize) -> Result<PtcStep, String> {
        let at = format!("program.steps[{index}]");
        if !value.is_object() {
            return Err(format!("{at}: must be an object"));
        }
        let id = required_string(value, "id", &at)?;
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!(
                "{at}: `id` may only contain letters, digits, underscores and hyphens"
            ));
        }
        let tool = required_string(value, "tool", &at)?;
        if tool == "ptc" {
            return Err(format!("{at}: `ptc` cannot call itself"));
        }
        let input = match value.get("input") {
            None | Some(Value::Null) => json!({}),
            Some(input @ Value::Object(_)) => input.clone(),
            Some(_) => return Err(format!("{at}: `input` must be an object")),
        };
        let depends_on = match value.get("depends_on") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| format!("{at}: `depends_on` must be an array of step ids"))
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err(format!("{at}: `depends_on` must be an array of step ids")),
        };
        let timeout_ms = match value.get("timeoutMs") {
            None | Some(Value::Null) => None,
            Some(raw) => Some(
                raw.as_u64()
                    .ok_or_else(|| format!("{at}: `timeoutMs` must be a positive integer"))?,
            ),
        };
        let sandbox_permissions = match value.get("sandbox_permissions") {
            None | Some(Value::Null) => None,
            Some(raw) => {
                let text = raw
                    .as_str()
                    .ok_or_else(|| format!("{at}: `sandbox_permissions` must be a string"))?;
                match text {
                    "read-only" | "workspace-write" => Some(text.to_string()),
                    "danger-full-access" => {
                        return Err(format!(
                            "{at}: `sandbox_permissions: danger-full-access` is not allowed inside \
                             a ptc program — call the tool directly so the approval gate can \
                             review the escalation"
                        ))
                    }
                    other => {
                        return Err(format!(
                            "{at}: unknown `sandbox_permissions` `{other}` (allowed: read-only, \
                             workspace-write)"
                        ))
                    }
                }
            }
        };
        Ok(PtcStep { id, tool, input, depends_on, timeout_ms, sandbox_permissions })
    }
}

/// 必填非空字符串（去空白后）。
fn required_string(value: &Value, key: &str, at: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{at}: `{key}` must be a non-empty string"))
}

/// 单步执行结果（供后续步骤引用与最终渲染）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutcome {
    pub is_error: bool,
    pub text: String,
}

/// `ptc` 工具：一次调用内按依赖波次编排多个工具。
pub struct PtcTool {
    registry: ToolRegistry,
}

impl PtcTool {
    pub fn new(registry: ToolRegistry) -> Self {
        Self { registry }
    }

    /// 按依赖波次执行程序：每波并发派发全部就绪步骤，结果累积进 `done`。
    async fn run_program(
        &self,
        program: &PtcProgram,
        cancel: &CancellationToken,
    ) -> Result<BTreeMap<String, StepOutcome>, String> {
        let mut done: BTreeMap<String, StepOutcome> = BTreeMap::new();
        let mut remaining: Vec<&PtcStep> = program.steps.iter().collect();
        while !remaining.is_empty() {
            let ready: Vec<&PtcStep> = remaining
                .iter()
                .filter(|step| step.depends_on.iter().all(|dep| done.contains_key(dep)))
                .copied()
                .collect();
            if ready.is_empty() {
                // 校验已保证依赖指向更早步骤，此处不可达；保留 fail-closed 兜底。
                return Err("program: dependency cycle detected".to_string());
            }
            // 替换上下文快照（并发波内只读，波末统一合并）。
            let snapshot = done.clone();
            let futures = ready.iter().map(|step| {
                let snapshot = snapshot.clone();
                async move {
                    let input = substitute(&step.input, &snapshot)?;
                    let call = ToolCall {
                        id: format!("ptc-{}", step.id),
                        name: step.tool.clone(),
                        input,
                    };
                    let timeout = step
                        .timeout_ms
                        .map(Duration::from_millis)
                        .unwrap_or(MAX_STEP_TIMEOUT)
                        .min(MAX_STEP_TIMEOUT);
                    let result = self.registry.execute(&call, cancel, timeout).await;
                    Ok::<(String, StepOutcome), String>((
                        step.id.clone(),
                        StepOutcome {
                            is_error: result.is_error,
                            text: result.text_content(),
                        },
                    ))
                }
            });
            let outcomes = futures_util::future::join_all(futures).await;
            for outcome in outcomes {
                let (id, step_outcome) = outcome?;
                done.insert(id, step_outcome);
            }
            let finished: Vec<String> = ready.iter().map(|step| step.id.clone()).collect();
            remaining.retain(|step| !finished.contains(&step.id));
        }
        Ok(done)
    }
}

impl ToolPort for PtcTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "ptc".to_string(),
            description: "Run several tool calls in one shot as a declarative program. Each step \
                names a tool plus its input; steps with no unmet `depends_on` run concurrently. \
                Reference an earlier step's output in a later step's input with \
                `{{steps.<id>.text}}`. Only non-escalating tools (read-only / workspace-write) may \
                run inside a program — call escalating tools (shell, terminal, out-of-workspace \
                writes) directly so the approval gate can review them. Use this to chain \
                read/grep/glob and similar lookups without a round trip per call."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "program": {
                        "type": "object",
                        "description": "The program to run.",
                        "properties": {
                            "steps": {
                                "type": "array",
                                "description": "Steps in declaration order (dependencies must point to earlier steps).",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "id": { "type": "string", "description": "Unique step id (letters, digits, `_`, `-`)." },
                                        "tool": { "type": "string", "description": "Tool name to call." },
                                        "input": { "type": "object", "description": "Tool input object; strings may reference `{{steps.<id>.text}}`." },
                                        "depends_on": { "type": "array", "items": { "type": "string" }, "description": "Step ids that must finish first." },
                                        "timeoutMs": { "type": "number", "description": "Per-step timeout in milliseconds (capped at 300000)." },
                                        "sandbox_permissions": { "type": "string", "enum": ["read-only", "workspace-write"], "description": "Optional tightening of the sandbox level for this step." }
                                    },
                                    "required": ["id", "tool"]
                                }
                            }
                        },
                        "required": ["steps"]
                    }
                },
                "required": ["program"]
            }),
        }
    }

    fn risk(&self) -> ToolRisk {
        // 内层调用受风险白名单约束（Escalating 拒绝），故整体按工作区写。
        ToolRisk::WorkspaceWrite
    }

    fn execute(
        &self,
        call: ToolCall,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Vec<ContentBlock>, String>> {
        let program_value = call.input.get("program").cloned().unwrap_or(Value::Null);
        let registry = self.registry.clone();
        Box::pin(async move {
            let program = PtcProgram::parse(&program_value)?;
            // 预检：内层工具必须存在且非升级档（fail-closed，先于任何执行）。
            for step in &program.steps {
                let risk = registry.classify(&ToolCall {
                    id: format!("ptc-{}", step.id),
                    name: step.tool.clone(),
                    input: step.input.clone(),
                });
                if risk == ToolRisk::Escalating {
                    return Err(format!(
                        "step `{}`: tool `{}` is escalating and cannot run inside a ptc program — \
                         call it directly so the approval gate can review it",
                        step.id, step.tool
                    ));
                }
            }
            let tool = PtcTool { registry };
            let outcomes = tool.run_program(&program, &cancel).await?;
            Ok(vec![ContentBlock::Text {
                text: render(&program, &outcomes),
            }])
        })
    }
}

/// 递归替换字符串值中的 `{{steps.<id>.text}}`（未知引用报错，fail-closed）。
fn substitute(value: &Value, done: &BTreeMap<String, StepOutcome>) -> Result<Value, String> {
    match value {
        Value::String(text) => Ok(Value::String(substitute_text(text, done)?)),
        Value::Array(items) => items
            .iter()
            .map(|item| substitute(item, done))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (key, item) in map {
                out.insert(key.clone(), substitute(item, done)?);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
    }
}

/// 替换一段文本中的全部 `{{steps.<id>.text}}` 占位符。
fn substitute_text(text: &str, done: &BTreeMap<String, StepOutcome>) -> Result<String, String> {
    let mut rendered = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        rendered.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err("unterminated template expression (`{{` without `}}`)".to_string());
        };
        let expression = after[..end].trim();
        let step_id = expression
            .strip_prefix("steps.")
            .and_then(|tail| tail.strip_suffix(".text"))
            .ok_or_else(|| {
                format!(
                    "unknown template expression `{{{{{expression}}}}}` (only `{{{{steps.<id>.text}}}}` is supported)"
                )
            })?;
        let outcome = done.get(step_id).ok_or_else(|| {
            format!(
                "template expression `{{{{{expression}}}}}` refers to step `{step_id}` that has not \
                 finished yet (declare it in `depends_on`)"
            )
        })?;
        rendered.push_str(&outcome.text);
        rest = &after[end + 2..];
    }
    rendered.push_str(rest);
    Ok(rendered)
}

/// 最终结果：每步一行摘要 + 失败步骤的正文（成功步骤正文已进入后续引用）。
fn render(program: &PtcProgram, outcomes: &BTreeMap<String, StepOutcome>) -> String {
    let mut lines = Vec::with_capacity(program.steps.len() + 1);
    let failed = outcomes.values().filter(|outcome| outcome.is_error).count();
    lines.push(format!(
        "ptc: {} steps, {} failed",
        program.steps.len(),
        failed
    ));
    for step in &program.steps {
        let Some(outcome) = outcomes.get(&step.id) else {
            continue;
        };
        let status = if outcome.is_error { "error" } else { "ok" };
        lines.push(format!(
            "- {} ({}): {} [{} chars]",
            step.id,
            step.tool,
            status,
            outcome.text.chars().count()
        ));
        if outcome.is_error {
            lines.push(format!("  {}", outcome.text.trim()));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "ptc_tests.rs"]
mod tests;
