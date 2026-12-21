//! `listeners` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）：
//! ApprovalGate 审批流 + EnvInjector 环境基线注入 + TimeContext 每轮时间帧。

use std::sync::{Arc, RwLock};

use serde_json::json;
use tokio::sync::mpsc;

use super::{ApprovalConfig, ApprovalGate, ApprovalRequest, EnvInjector, TimeContext, ToolRisk};
use crate::approval::{PresetSpec, SandboxLevel};
use crate::inbox::Inbox;
use crate::listener::{ClaimSource, ClaimedInput, Listener, ListenerCtx, PreStepDecision, ToolAdmission};
use crate::session::{LiveEvent, SessionEvent, SessionLog};
use crate::session_cwd::SessionCwd;
use crate::types::ToolCall;
use crate::waterfall::{BoxFuture, Next, fold};

fn ctx() -> ListenerCtx {
    let session = Arc::new(SessionLog::in_memory());
    // 审批必须发生在打开的轮次内（gate 对轮次外请求 fail-closed），测试统一
    // 以 TurnStart 打开轮次；需要轮次外语义的测试自行重开裸 session。
    session.append(SessionEvent::TurnStart { turn: 1 });
    let bus = session.bus().clone();
    ListenerCtx { inbox: Arc::new(Inbox::new(bus)), session, state: "test".to_string() }
}

fn call(name: &str) -> ToolCall {
    ToolCall { id: "c1".to_string(), name: name.to_string(), input: json!({ "path": "a.txt" }) }
}

/// 内层直通处理器：无论输入如何都放行（验证 gate 决策本身）。
fn pass_through() -> Next<ToolCall, ToolAdmission> {
    Box::new(|call| Box::pin(async move { ToolAdmission::Allow { call } }) as BoxFuture<ToolAdmission>)
}

/// 构造 gate + 请求接收端（Phase E-2 起需外部传入发送端）：
/// 沙箱 read-only——`write_file`(WorkspaceWrite) 升级审批，`echo`(ReadOnly) 直通。
fn gate_with_requests() -> (ApprovalGate, mpsc::UnboundedReceiver<ApprovalRequest>) {
    let mut preset = PresetSpec::workspace_write();
    preset.sandbox = SandboxLevel::ReadOnly;
    let config = Arc::new(RwLock::new(ApprovalConfig { preset, reviewer: None }));
    let classify: Arc<dyn Fn(&ToolCall) -> ToolRisk + Send + Sync> = Arc::new(|call: &ToolCall| {
        if call.name == "write_file" { ToolRisk::WorkspaceWrite } else { ToolRisk::ReadOnly }
    });
    let (tx, rx) = mpsc::unbounded_channel();
    (ApprovalGate::new(config, classify, tx), rx)
}

#[tokio::test]
async fn approval_passes_through_when_not_in_policy() {
    let (gate, mut requests) = gate_with_requests();
    let decision = gate.tool(ctx(), call("echo"), pass_through()).await;
    assert!(matches!(decision, ToolAdmission::Allow { .. }));
    assert!(requests.try_recv().is_err(), "no approval request expected");
}

#[tokio::test]
async fn approval_grants_on_approve_reply() {
    let (gate, mut requests) = gate_with_requests();
    let handle = tokio::spawn(gate.tool(ctx(), call("write_file"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("approval request expected"));
    assert_eq!(request.name, "write_file");
    request.reply.send(super::ApprovalDecision::AllowedOnce).unwrap_or_else(|_| panic!("reply send failed"));
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    assert!(matches!(decision, ToolAdmission::Allow { .. }));
}

#[tokio::test]
async fn approval_denies_on_deny_reply() {
    let (gate, mut requests) = gate_with_requests();
    let handle = tokio::spawn(gate.tool(ctx(), call("write_file"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("approval request expected"));
    request.reply.send(super::ApprovalDecision::Rejected).unwrap_or_else(|_| panic!("reply send failed"));
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    match decision {
        ToolAdmission::Deny { reason, .. } => assert_eq!(reason, "rejected by operator"),
        ToolAdmission::Allow { .. } => panic!("deny reply must not allow"),
    }
}

#[tokio::test]
async fn approval_fails_closed_when_reply_dropped() {
    let (gate, mut requests) = gate_with_requests();
    let handle = tokio::spawn(gate.tool(ctx(), call("write_file"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("approval request expected"));
    drop(request); // reply sender 随请求一起丢弃（如会话退出前 main 侧清理）
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    match decision {
        ToolAdmission::Deny { reason, .. } => assert_eq!(reason, "approval cancelled (fail-closed)"),
        ToolAdmission::Allow { .. } => panic!("dropped reply must fail closed"),
    }
}

#[tokio::test]
async fn approval_denies_when_request_channel_closed() {
    let (gate, requests) = gate_with_requests();
    drop(requests); // main 侧接收端先行关闭
    let decision = gate.tool(ctx(), call("write_file"), pass_through()).await;
    match decision {
        ToolAdmission::Deny { reason, .. } => assert_eq!(reason, "approval channel closed"),
        ToolAdmission::Allow { .. } => panic!("closed channel must fail closed"),
    }
}

// ========== 阶段 1：会话级授权（approved-for-session） ==========

fn ctx_of(session: &Arc<SessionLog>) -> ListenerCtx {
    // 审批必须发生在打开的轮次内（gate 对轮次外请求 fail-closed），测试统一
    // 以 TurnStart 打开轮次（幂等：同一 session 多次进入仍是一个打开轮次）。
    session.append(SessionEvent::TurnStart { turn: 1 });
    ListenerCtx {
        inbox: Arc::new(Inbox::new(session.bus().clone())),
        session: session.clone(),
        state: "test".to_string(),
    }
}

/// shell 场景 gate：沙箱 read-only + 全部 `Escalating`，使 `bash` 必须走人工审批。
fn shell_gate() -> (ApprovalGate, mpsc::UnboundedReceiver<ApprovalRequest>) {
    let mut preset = PresetSpec::workspace_write();
    preset.sandbox = SandboxLevel::ReadOnly;
    let config = Arc::new(RwLock::new(ApprovalConfig { preset, reviewer: None }));
    let classify: Arc<dyn Fn(&ToolCall) -> ToolRisk + Send + Sync> = Arc::new(|_: &ToolCall| ToolRisk::Escalating);
    let (tx, rx) = mpsc::unbounded_channel();
    (ApprovalGate::new(config, classify, tx), rx)
}

fn shell_call(command: &str) -> ToolCall {
    ToolCall { id: "c1".to_string(), name: "bash".to_string(), input: json!({ "command": command }) }
}

fn reply(request: ApprovalRequest, decision: super::ApprovalDecision) {
    request.reply.send(decision).unwrap_or_else(|_| panic!("reply send failed"));
}

/// 「本会话允许」按命令首词生效：同族命令直通，其它命令仍逐次审批，且审计标记
/// `operator-session`。
#[tokio::test]
async fn allowed_for_session_covers_same_command_family() {
    let session = Arc::new(SessionLog::in_memory());
    let (gate, mut requests) = shell_gate();
    let handle = tokio::spawn(gate.tool(ctx_of(&session), shell_call("sleep 0.5"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("approval request expected"));
    reply(request, super::ApprovalDecision::AllowedForSession);
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    assert!(matches!(decision, ToolAdmission::Allow { .. }));

    // 同族命令（同上首词）：直通，不再产生审批请求。
    let decision = gate.tool(ctx_of(&session), shell_call("sleep 1"), pass_through()).await;
    assert!(matches!(decision, ToolAdmission::Allow { .. }));
    assert!(requests.try_recv().is_err(), "same command family must not ask again");

    // 不同命令：仍需审批。
    let handle = tokio::spawn(gate.tool(ctx_of(&session), shell_call("mkdir build"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("other command must ask again"));
    reply(request, super::ApprovalDecision::Rejected);
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    assert!(matches!(decision, ToolAdmission::Deny { .. }));

    let via: Vec<String> = session
        .snapshot()
        .iter()
        .filter_map(|event| match event {
            crate::session::SessionEvent::ApprovalAudited { via, .. } => Some(via.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(via, vec!["operator-session".to_string(), "operator-session".to_string(), "operator".to_string()]);
}

/// 破坏性命令即使收到 `allowed-for-session` 也只放行本次（不落会话授权）。
#[tokio::test]
async fn allowed_for_session_never_covers_destructive_commands() {
    let (gate, mut requests) = shell_gate();
    let handle = tokio::spawn(gate.tool(ctx(), shell_call("rm -rf build"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("approval request expected"));
    reply(request, super::ApprovalDecision::AllowedForSession);
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    assert!(matches!(decision, ToolAdmission::Allow { .. }));

    let handle = tokio::spawn(gate.tool(ctx(), shell_call("rm -rf dist"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("destructive command must ask again"));
    reply(request, super::ApprovalDecision::Rejected);
    let decision = handle.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    assert!(matches!(decision, ToolAdmission::Deny { .. }));
}

/// 在飞去重：同键并发调用共享一次人工裁决（只弹一张卡）。
#[tokio::test(flavor = "current_thread")]
async fn concurrent_same_key_requests_share_one_decision() {
    let (gate, mut requests) = shell_gate();
    let gate = Arc::new(gate);

    let first = tokio::spawn(gate.tool(ctx(), shell_call("sleep 0.5"), pass_through()));
    let request = requests.recv().await.unwrap_or_else(|| panic!("approval request expected"));
    let second = tokio::spawn(gate.tool(ctx(), shell_call("sleep 0.5"), pass_through()));
    tokio::task::yield_now().await; // 让第二调用注册为跟随者
    reply(request, super::ApprovalDecision::AllowedOnce);

    let first = first.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    let second = second.await.unwrap_or_else(|error| panic!("task panicked: {error}"));
    assert!(matches!(first, ToolAdmission::Allow { .. }));
    assert!(matches!(second, ToolAdmission::Allow { .. }));
    assert!(requests.try_recv().is_err(), "in-flight dedupe must reuse one decision");
}

/// EnvInjector 注入的 environment cwd 必须来自会话 [`SessionCwd`]，而非宿主
/// 进程 cwd——多会话部署（onion-server）下进程 cwd 是装配目录，注入它曾让
/// 模型自报失真的工作目录（用户侧表现为「工作区切换未生效」）。
#[test]
fn env_injector_reports_session_cwd_not_process_cwd() {
    let root = std::env::temp_dir().join(format!("onion_env_injector_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)
        .unwrap_or_else(|error| panic!("create temp root failed: {error}"));
    let ctx = ctx();
    let injector = EnvInjector::with_session_cwd(Arc::new(SessionCwd::new(root.clone())));
    injector.on_event(
        &ctx,
        &LiveEvent::Durable(SessionEvent::SessionStarted {
            session_id: "s1".to_string(),
            model: "test-model".to_string(),
        }),
    );
    let injected = ctx.inbox.drain_next_step();
    assert_eq!(injected.len(), 1, "SessionStarted must inject exactly one baseline");
    let text = match &injected[0].blocks[0] {
        crate::types::ContentBlock::Text { text } => text.clone(),
        other => panic!("injected baseline must be text, got {other:?}"),
    };
    let session_cwd_text = root.display().to_string();
    assert!(
        text.contains(&session_cwd_text),
        "baseline cwd must be the session cwd ({session_cwd_text}), got: {text}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 构造一条工具结果事件（`is_error` 控制成败）。
fn tool_result_event(name: &str, is_error: bool) -> LiveEvent {
    LiveEvent::Durable(SessionEvent::ToolResult {
        turn: 1,
        step: 1,
        result: crate::types::ToolResult {
            tool_call_id: "c1".to_string(),
            name: name.to_string(),
            is_error,
            content: Vec::new(),
        },
    })
}

/// RetryNudger 只在连续失败达到阈值时提醒一次：首次失败不打扰，
/// 第 3 次命中 [3,5,8] 阶梯，第 4 次不再重复（去重）。
#[test]
fn retry_nudger_reminds_only_at_repeat_thresholds() {
    let ctx = ctx();
    let nudger = super::RetryNudger::new();
    // 前两次失败：不提醒。
    nudger.on_event(&ctx, &tool_result_event("read", true));
    nudger.on_event(&ctx, &tool_result_event("read", true));
    assert!(ctx.inbox.drain_next_step().is_empty(), "streak 1-2 must stay silent");
    // 第 3 次：命中阈值，提醒一次。
    nudger.on_event(&ctx, &tool_result_event("read", true));
    let nudged = ctx.inbox.drain_next_step();
    assert_eq!(nudged.len(), 1, "streak 3 must nudge exactly once");
    assert!(nudged[0].text_content().contains("连续失败 3 次"));
    // 第 4 次：不在阈值表内，不重复提醒。
    nudger.on_event(&ctx, &tool_result_event("read", true));
    assert!(ctx.inbox.drain_next_step().is_empty(), "streak 4 must not repeat");
    // 第 5 次：命中下一档阈值。
    nudger.on_event(&ctx, &tool_result_event("read", true));
    assert_eq!(ctx.inbox.drain_next_step().len(), 1, "streak 5 must nudge again");
}

/// 成功或换工具即重置连续计数（避免跨工具误判为同一重复序列）。
#[test]
fn retry_nudger_resets_streak_on_success_or_tool_switch() {
    let ctx = ctx();
    let nudger = super::RetryNudger::new();
    nudger.on_event(&ctx, &tool_result_event("read", true));
    nudger.on_event(&ctx, &tool_result_event("read", true));
    // 成功重置：再失败两次仍只有 streak 2，不提醒。
    nudger.on_event(&ctx, &tool_result_event("read", false));
    nudger.on_event(&ctx, &tool_result_event("read", true));
    nudger.on_event(&ctx, &tool_result_event("read", true));
    assert!(ctx.inbox.drain_next_step().is_empty(), "success must reset streak");
    // 换工具重置：read 再失败一次（streak 3 会提醒，先清空），随后切到 grep
    // 从 streak 1 起算，不提醒。
    nudger.on_event(&ctx, &tool_result_event("read", true));
    let _ = ctx.inbox.drain_next_step();
    nudger.on_event(&ctx, &tool_result_event("grep", true));
    assert!(ctx.inbox.drain_next_step().is_empty(), "tool switch must reset streak");
}

fn claim(source: ClaimSource) -> ClaimedInput {
    ClaimedInput { turn: 1, step: 0, source, messages: Vec::new(), starts_request_series: true }
}

/// 单 listener 走 pre_step 瀑布到 terminal（把批次原样转成 Enter）。
async fn run_time_context(input: ClaimedInput) -> PreStepDecision {
    let listeners: Vec<Arc<dyn Listener>> = vec![Arc::new(TimeContext)];
    fold(
        &listeners,
        ctx(),
        input,
        |input: ClaimedInput| {
            Box::pin(async move {
                PreStepDecision::Enter {
                    messages: input.messages,
                    starts_request_series: input.starts_request_series,
                }
            }) as BoxFuture<PreStepDecision>
        },
        |listener, ctx, req, next| listener.pre_step(ctx, req, next),
    )
    .await
}

#[tokio::test]
async fn time_context_appends_time_frame_on_turn_open() {
    let PreStepDecision::Enter { messages, .. } = run_time_context(claim(ClaimSource::TurnOpen)).await
    else {
        panic!("开轮必须开 step");
    };
    assert_eq!(messages.len(), 1, "开轮只追加一条 <time/>");
    let message = &messages[0];
    assert_eq!(
        message.source,
        Some(crate::types::MessageSource::RuntimeContext),
        "时间帧必须标记为 runtime-context，不冒充真实用户输入"
    );
    let text = message.text_content();
    assert!(text.starts_with("<time "), "时间帧格式：{text}");
    assert!(text.ends_with("\"/>"), "时间帧自闭合");
    assert!(text.contains("local=\""), "须带本地时间：{text}");
    assert!(text.contains("iso=\""), "须带 RFC3339：{text}");
}

#[tokio::test]
async fn time_context_skips_next_step_claims() {
    let PreStepDecision::Enter { messages, .. } = run_time_context(claim(ClaimSource::NextStep)).await
    else {
        panic!("续跑 step 必须照常进入");
    };
    assert!(messages.is_empty(), "工具续跑 step 不重复注入时间");
}

#[test]
fn time_frame_renders_epoch_local_and_iso() {
    use chrono::TimeZone;
    let now = chrono::Local
        .timestamp_millis_opt(1_700_000_000_000)
        .single()
        .expect("合法毫秒时间戳");
    let message = super::time_context_message(now);
    let text = message.text_content();
    assert!(text.contains("epoch_ms=\"1700000000000\""), "epoch 需与工具时间戳同基准：{text}");
    assert!(text.contains(" iso=\""), "iso 属性存在：{text}");
    assert!(text.contains("local=\""), "local 属性存在：{text}");
}
