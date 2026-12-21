//! Codex 方言钩子桥：把 codex 风格 `hooks.json` 命令钩子挂到 onion Listener 边界。
//!
//! 与 [`crate::hooks_claude`] 的方言差异（本桥自持，共享协议见 `hooks/`）：
//! - **matcher 恒为 regex**（无 Claude 的「纯字面 pipe」精确匹配分支）；
//! - **stdin payload 不加 trailing newline**（Codex 不加，CC 加）；
//! - **env 变量前缀 `CODEX_`**（`CODEX_PROJECT_DIR` / `CODEX_PLUGIN_ROOT`），
//!   命令替换 token 亦为 `${CODEX_PROJECT_DIR}` / `${CODEX_PLUGIN_ROOT}`；
//! - **决策只认顶层 `decision`**（`approve` / `block`），不解析
//!   `hookSpecificOutput.permissionDecision`（Codex 无该通道）。
//!
//! 事件面与 CC 桥一致（同一批 durable / live 事件点），因此复用
//! [`crate::hooks::config::CLAUDE_EVENTS`] 的事件名表——两方言的事件名相同，
//! 差异只在 matcher 解释与 payload/env 形态。

use std::sync::Arc;

use futures_util::FutureExt;
use tokio_util::sync::CancellationToken;

use crate::hooks::config::{parse_claude_code_config, ClaudeCodeHookConfig, SkippedHook, SubstitutionVars};
use crate::hooks::matcher::select_hook_groups;
use crate::hooks::merge::merge_hook_outputs;
use crate::hooks::runner::{run_hook, RunHookOptions, DEFAULT_HOOK_TIMEOUT_MS};
use crate::hooks::types::{CommandHook, HookDialect, MatcherMode, MergedHookOutcome};
use crate::listener::{ClaimedInput, Listener, ListenerCtx, PreStepDecision, ToolAdmission};
use crate::reminders::{escape_reminder_body, system_reminder};
use crate::session::{LiveEvent, SessionEvent, SessionLog};
use crate::types::{AgentMessage, MessageSource, ToolCall, ToolResult};
use crate::waterfall::{BoxFuture, Next};

/// Codex 方言桥：与 CC 桥同构，差异在 matcher 模式 / payload 尾换行 / env 前缀。
pub struct CodexHooksListener {
    config: ClaudeCodeHookConfig,
    skipped: Vec<SkippedHook>,
    session: Arc<SessionLog>,
    cancel: CancellationToken,
    default_timeout_ms: u64,
}

impl CodexHooksListener {
    /// 从 `hooks.json` 的解析 JSON 构造桥。
    ///
    /// 复用 CC 的配置解析器（事件名与组结构相同），但 matcher 校验按
    /// [`MatcherMode::Codex`]（恒 regex）——因此 `read_file|list_dir` 这类
    /// CC 字面 pipe 在 Codex 下按 regex 解释（`|` 是 alternation，语义等价）。
    pub fn from_json(
        raw: &serde_json::Value,
        vars: &SubstitutionVars,
        session: Arc<SessionLog>,
    ) -> Result<Self, String> {
        let parsed = parse_claude_code_config(raw, vars)?;
        Ok(Self {
            config: parsed.config,
            skipped: parsed.skipped,
            session,
            cancel: CancellationToken::new(),
            default_timeout_ms: DEFAULT_HOOK_TIMEOUT_MS,
        })
    }

    /// 取消句柄（宿主 dispose 时 abort 在飞 detached 钩子）。
    pub fn cancel_handle(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// 对 `event` 点的全部命中钩子串行运行，合并后返回（审计事件对同 CC 桥）。
    async fn run_point(&self, point: &str, query: &str, payload: serde_json::Value) -> MergedHookOutcome {
        let Some(groups) = self.config.get(point) else {
            return MergedHookOutcome::default();
        };
        // Codex 方言：matcher 恒 regex。
        let matched = select_hook_groups(Some(groups), query, MatcherMode::Codex);
        if matched.is_empty() {
            return MergedHookOutcome::default();
        }
        let mut outputs = Vec::new();
        let mut handler_id = 0usize;
        for group in &matched {
            let matcher = group.matcher.clone();
            for hook in &group.hooks {
                handler_id += 1;
                let hid = format!("{point}:{handler_id}");
                self.session.append(SessionEvent::HookInvoked {
                    point: point.to_string(),
                    handler_id: hid.clone(),
                    matcher: matcher.clone(),
                });
                let result = run_hook(
                    hook,
                    RunHookOptions {
                        payload: payload.clone(),
                        env: self.env_for(hook, point),
                        cwd: None,
                        cancel: self.cancel.clone(),
                        // Codex 不给 stdin 追加尾换行。
                        trailing_newline: false,
                        default_timeout_ms: self.default_timeout_ms,
                        expected_event_name: Some(point.to_string()),
                    },
                )
                .await;
                self.session.append(SessionEvent::HookResult {
                    point: point.to_string(),
                    handler_id: hid,
                    decision: decision_label(&result.output),
                    exit_code: result.output.exit_code,
                    stderr_summary: summarize(&result.output.stderr),
                    duration_ms: result.duration_ms,
                });
                outputs.push(result.output);
            }
        }
        merge_hook_outputs(&outputs)
    }

    /// Codex 方言 env：`CODEX_*` 前缀（与 CC 的 `CLAUDE_*` 区分）。
    fn env_for(&self, _hook: &CommandHook, _point: &str) -> Vec<(String, String)> {
        vec![(
            "ONION_HOOK_DIALECT".to_string(),
            dialect_name(HookDialect::Codex).to_string(),
        )]
    }
}

/// 决策 → 审计标签（Codex 只认顶层 decision，故无 stop 分支）。
fn decision_label(output: &crate::hooks::types::HookOutput) -> String {
    match output.decision {
        Some(crate::hooks::types::HookDecision::Deny | crate::hooks::types::HookDecision::Block) => {
            "deny".to_string()
        }
        Some(crate::hooks::types::HookDecision::Ask) => "ask".to_string(),
        Some(crate::hooks::types::HookDecision::Approve | crate::hooks::types::HookDecision::Allow) => {
            "allow".to_string()
        }
        None => "pass".to_string(),
    }
}

fn dialect_name(dialect: HookDialect) -> &'static str {
    match dialect {
        HookDialect::ClaudeCode => "claude-code",
        HookDialect::Codex => "codex",
    }
}

/// stderr 摘要（带截断上限）。
fn summarize(stderr: &str) -> Option<String> {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut s = trimmed.to_string();
    if s.chars().count() > 500 {
        s = s.chars().take(500).collect::<String>();
        s.push('…');
    }
    Some(s)
}

impl Listener for CodexHooksListener {
    fn on_event(&self, _ctx: &ListenerCtx, event: &LiveEvent) {
        if let LiveEvent::Durable(SessionEvent::SessionStarted { .. }) = event {
            for skipped in &self.skipped {
                tracing::warn!(
                    event = %skipped.event,
                    hook_type = %skipped.hook_type,
                    "skipped non-command hook (codex, faithful-but-degraded)"
                );
            }
        }
        if let LiveEvent::Durable(SessionEvent::SessionEnd { reason }) = event {
            let this = self.clone_inner();
            let reason = reason.clone();
            tokio::spawn(async move {
                let _ = this
                    .run_point(
                        "SessionEnd",
                        &reason,
                        serde_json::json!({
                            "session_id": this.session.session_id(),
                            "reason": reason,
                        }),
                    )
                    .await;
            });
        }
        if let LiveEvent::StateChanged { from, to } = event {
            let this = self.clone_inner();
            let message = format!("{from} → {to}");
            tokio::spawn(async move {
                let _ = this
                    .run_point(
                        "Notification",
                        &message,
                        serde_json::json!({ "message": message, "title": "onion" }),
                    )
                    .await;
            });
        }
        if let LiveEvent::Durable(
            SessionEvent::WorkingDir { cwd } | SessionEvent::WorktreeChange { path: cwd },
        ) = event
        {
            let this = self.clone_inner();
            let cwd = cwd.clone();
            tokio::spawn(async move {
                let _ = this
                    .run_point(
                        "CwdChanged",
                        &cwd,
                        serde_json::json!({ "session_id": this.session.session_id(), "cwd": cwd }),
                    )
                    .await;
            });
        }
        if let LiveEvent::Durable(SessionEvent::WorkspaceChanged { added, removed, changed }) = event
        {
            let this = self.clone_inner();
            let added = added.clone();
            let removed = removed.clone();
            let changed = changed.clone();
            let query = changed
                .first()
                .or_else(|| added.first())
                .or_else(|| removed.first())
                .cloned()
                .unwrap_or_default();
            tokio::spawn(async move {
                let _ = this
                    .run_point(
                        "FileChanged",
                        &query,
                        serde_json::json!({
                            "session_id": this.session.session_id(),
                            "added": added,
                            "removed": removed,
                            "changed": changed,
                        }),
                    )
                    .await;
            });
        }
    }

    /// UserPromptSubmit → pre_step：deny → Reject。
    fn pre_step(
        &self,
        _ctx: ListenerCtx,
        input: ClaimedInput,
        next: Next<ClaimedInput, PreStepDecision>,
    ) -> BoxFuture<PreStepDecision> {
        let this = self.clone_inner();
        async move {
            let query = input
                .messages
                .iter()
                .map(AgentMessage::text_content)
                .collect::<Vec<_>>()
                .join("\n");
            let outcome = this
                .run_point(
                    "UserPromptSubmit",
                    &query,
                    serde_json::json!({ "prompt": query }),
                )
                .await;
            if matches!(
                outcome.decision,
                crate::hooks::types::MergedDecision::Deny | crate::hooks::types::MergedDecision::Ask
            ) {
                let reason = outcome
                    .reason
                    .unwrap_or_else(|| "blocked by UserPromptSubmit hook".to_string());
                return PreStepDecision::Reject { reason };
            }
            // Enter：additionalContext 注入为本步前置 user 输入（同 CC 桥）。
            let mut messages = input.messages;
            if !outcome.additional_context.is_empty() {
                let joined = outcome.additional_context.join("\n\n");
                messages.insert(0, hook_context_message(&joined));
            }
            drop(next);
            PreStepDecision::Enter {
                messages,
                starts_request_series: input.starts_request_series,
            }
        }
        .boxed()
    }

    /// PreToolUse → tool：deny → Deny。
    fn tool(
        &self,
        _ctx: ListenerCtx,
        call: ToolCall,
        next: Next<ToolCall, ToolAdmission>,
    ) -> BoxFuture<ToolAdmission> {
        let this = self.clone_inner();
        async move {
            let outcome = this
                .run_point(
                    "PreToolUse",
                    &call.name,
                    serde_json::json!({
                        "tool_name": call.name,
                        "tool_input": call.input,
                    }),
                )
                .await;
            if matches!(
                outcome.decision,
                crate::hooks::types::MergedDecision::Deny | crate::hooks::types::MergedDecision::Ask
            ) {
                let reason = outcome
                    .reason
                    .unwrap_or_else(|| "denied by PreToolUse hook".to_string());
                return ToolAdmission::Deny { call, reason };
            }
            drop(next);
            ToolAdmission::Allow { call }
        }
        .boxed()
    }

    /// PostToolUse → tool_post：block + feedback + additionalContext 注入下一次 step。
    fn tool_post(&self, ctx: ListenerCtx, call: &ToolCall, result: &ToolResult) -> BoxFuture<()> {
        let this = self.clone_inner();
        let call = call.clone();
        let result_text = result.text_content();
        async move {
            let outcome = this
                .run_point(
                    "PostToolUse",
                    &call.name,
                    serde_json::json!({
                        "tool_name": call.name,
                        "tool_input": call.input,
                        "tool_response": result_text,
                    }),
                )
                .await;
            if matches!(
                outcome.decision,
                crate::hooks::types::MergedDecision::Deny | crate::hooks::types::MergedDecision::Ask
            ) {
                let mut text = vec![];
                if let Some(reason) = &outcome.reason {
                    text.push(hook_context_message(&format!("[hook feedback]\n{reason}")));
                }
                for ctx_str in &outcome.additional_context {
                    text.push(hook_context_message(ctx_str));
                }
                if !text.is_empty() {
                    let _ = ctx.inbox.steer(join_hook_context_messages(&text));
                }
            }
        }
        .boxed()
    }

    /// Stop → turn_stopping：deny → steer 强制继续。
    fn turn_stopping(&self, ctx: ListenerCtx) -> BoxFuture<()> {
        let this = self.clone_inner();
        async move {
            let outcome = this
                .run_point("Stop", "", serde_json::json!({ "stop_hook_active": true }))
                .await;
            if matches!(
                outcome.decision,
                crate::hooks::types::MergedDecision::Deny | crate::hooks::types::MergedDecision::Ask
            ) {
                let reason = outcome
                    .reason
                    .unwrap_or_else(|| "steered by Stop hook".to_string());
                let _ = ctx
                    .inbox
                    .steer(hook_context_message(&format!("[hook: continue]\n{reason}")));
            }
        }
        .boxed()
    }
}

/// hook additionalContext → reminder 帧注入（source=HooksContext）。
fn hook_context_message(ctx: &str) -> AgentMessage {
    AgentMessage {
        role: crate::types::Role::User,
        blocks: vec![crate::types::ContentBlock::Text {
            text: system_reminder(&escape_reminder_body(ctx)),
        }],
        source: Some(MessageSource::HooksContext),
    }
}

/// 多条 hook context 消息合并为一条 steer。
fn join_hook_context_messages(messages: &[AgentMessage]) -> AgentMessage {
    let text = messages
        .iter()
        .map(AgentMessage::text_content)
        .collect::<Vec<_>>()
        .join("\n\n");
    AgentMessage::user(text)
}

impl CodexHooksListener {
    /// 克隆内部共享句柄（detached spawn 用）。
    fn clone_inner(&self) -> Arc<Self> {
        Arc::new(Self {
            config: self.config.clone(),
            skipped: self.skipped.clone(),
            session: self.session.clone(),
            cancel: self.cancel.clone(),
            default_timeout_ms: self.default_timeout_ms,
        })
    }
}

#[cfg(test)]
#[path = "hooks_codex_tests.rs"]
mod tests;
