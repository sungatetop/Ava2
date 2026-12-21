//! 无头执行（`--print`）：跑完一轮打印结果并退出。
//!
//! 流程：装配（`FrontDoor::Headless`）→ 投递 prompt → 订阅事件 →
//! 等 `TurnEnd`（或超时）→ 打印结果 / NDJSON → 退出。
//!
//! 输出契约见 [`crate::output`]：`text` / `json` / `stream-json` 三档，
//! 诊断信息一律走 stderr（stdout 保持纯净）。

use std::sync::Arc;
use std::time::Duration;

use onion::config::Config;
use onion::session::{LiveEvent, SessionEvent};
use onion_runtime::assemble::{assemble_session, AssemblyOptions, FrontDoor};

use crate::cli::{exit_code, RunArgs};
use crate::output::{self, TurnOutcome};

/// 无头执行入口：返回进程退出码。
pub async fn run(cli: &RunArgs) -> i32 {
    let input = match crate::input::resolve(cli) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    // `--output-schema`：非法 JSON / 非对象直接 BAD_ARGS（不静默降级为自由文本）。
    if let Err(error) = resolve_output_schema(cli) {
        eprintln!("error: {error}");
        return exit_code::BAD_ARGS;
    }
    // `--max-turns 0` 会在首步即拒绝，属参数错误而非运行期限额。
    if cli.max_turns == Some(0) {
        eprintln!("error: --max-turns 必须 ≥ 1");
        return exit_code::BAD_ARGS;
    }
    let root = match resolve_root(cli) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    // `--image`：先于会话装配装载（路径非法直接 BAD_ARGS 退出，不浪费装配与请求）。
    let images = match onion::sandbox::Sandbox::new(root.clone())
        .read_images(&cli.image)
        .await
    {
        Ok(images) => images,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };
    let config = build_config(cli);
    // 恢复目标解析（`--continue` / `--resume[=ID]` / `--fork-session` 归一）；
    // 无头模式不提供交互式选择器。
    let resume = match crate::resume::resolve(cli, &root, false) {
        Ok(resume) => resume,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::BAD_ARGS;
        }
    };

    // 装配（Headless：不挂 EchoObserver，stdout 留给结果 / NDJSON）。
    let assembled = match assemble_session(
        AssemblyOptions::new(&root, &config, FrontDoor::Headless)
            .with_resume(resume.as_deref()),
    ) {
        Ok(assembled) => assembled,
        Err(error) => {
            eprintln!("error: 装配失败: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    // 装配说明走 stderr（stdout 纯净）。
    for note in &assembled.notes {
        eprintln!("{note}");
    }

    let runtime = assembled.runtime.clone();
    // step 预算：宿主侧 listener（内核不内建预算），装配后动态注册。
    let budget = cli.max_turns.map(|max| Arc::new(crate::budget::StepBudget::new(max)));
    if let Some(budget) = &budget {
        runtime.add_listener(budget.clone());
    }
    // 事件订阅：在投递 prompt 之前订阅，避免漏掉首轮事件。
    let mut events = runtime.session().bus().subscribe();

    let session_id = runtime.session().session_id().to_string();
    // 首帧（仅 stream-json）：交出可回传 `--resume` 的 thread_id。
    if output::streams_events(cli) {
        println!("{}", output::init_line(&session_id, &config.model));
    }

    let timeout = cli.timeout.map(Duration::from_secs);
    let outcome = drive_inputs(&runtime, &mut events, cli, &input, images, timeout, budget.as_deref()).await;

    // 收尾：优雅结束会话（写 SessionEnd）。
    let _ = runtime.end("headless done").await;

    output::emit_terminal(cli, &session_id, &outcome);
    match outcome {
        TurnOutcome::Completed { text, .. } => {
            // `json` / `stream-json` 已由终态行携带结果文本，避免重复打印。
            if output::format(cli) == crate::cli::OutputFormat::Text {
                output::emit_result(cli, &text);
            }
            exit_code::SUCCESS
        }
        TurnOutcome::Failed { reason } => {
            eprintln!("error: 轮次失败: {reason}");
            exit_code::TURN_FAILED
        }
        TurnOutcome::ApprovalRejected { reason } => {
            eprintln!("error: 审批被拒绝: {reason}");
            exit_code::APPROVAL_REJECTED
        }
        TurnOutcome::LimitExceeded { reason } => {
            eprintln!("error: 超出 step 预算: {reason}");
            exit_code::LIMIT_EXCEEDED
        }
        TurnOutcome::TimedOut => {
            eprintln!("error: 轮次超时");
            exit_code::TIMEOUT
        }
        TurnOutcome::Interrupted => {
            eprintln!("error: 已被 SIGINT 中断");
            exit_code::INTERRUPTED
        }
    }
}

/// 按输入源逐条投递并驱动轮次，返回**最后一条**消息的终态。
///
/// `text` 输入只有一条消息（单轮）；`stream-json` 输入按序串行驱动多轮，
/// 任一轮非 `Completed` 即停止（后续消息不再投递，避免在失败态上继续叠加）。
async fn drive_inputs(
    runtime: &Arc<onion::runtime::Runtime>,
    events: &mut tokio::sync::broadcast::Receiver<LiveEvent>,
    cli: &RunArgs,
    input: &crate::input::TaskInput,
    images: Vec<onion::types::ContentBlock>,
    timeout: Option<Duration>,
    budget: Option<&crate::budget::StepBudget>,
) -> TurnOutcome {
    let messages: Vec<String> = match input {
        crate::input::TaskInput::Single(text) => vec![text.clone()],
        crate::input::TaskInput::Stream(messages) => messages.clone(),
    };
    let mut outcome = TurnOutcome::Failed {
        reason: "no turn started (prompt was not consumed)".to_string(),
    };
    for (index, text) in messages.into_iter().enumerate() {
        // 图片只随首条消息（多轮输入下重复附图会污染后续上下文）。
        let attached = if index == 0 { images.clone() } else { Vec::new() };
        if let Err(error) = runtime
            .inbox()
            .followup(onion::types::AgentMessage::user_with_images(text, attached))
        {
            return TurnOutcome::Failed {
                reason: format!("投递消息失败: {error}"),
            };
        }
        outcome = drive_turn(runtime, events, cli, timeout, budget).await;
        if !matches!(outcome, TurnOutcome::Completed { .. }) {
            break;
        }
    }
    outcome
}

/// 驱动一轮：`runtime.run(Vec::new())` 消费 inbox 排队消息。
///
/// 与 REPL 的 `spawn_turn` 同源语义（空输入 + inbox 排队 → 开轮），但只跑一轮：
/// 无头模式不续轮（`has_next_turn` 的排队消息留给下次调用）。
///
/// 结果文本从**会话快照**取（轮次结束后读 durable 事件），而非并发收集事件——
/// 事件广播是异步的，与轮次完成竞速会漏掉末尾的 `AssistantMessage`。
async fn drive_turn(
    runtime: &Arc<onion::runtime::Runtime>,
    events: &mut tokio::sync::broadcast::Receiver<LiveEvent>,
    cli: &RunArgs,
    timeout: Option<Duration>,
    budget: Option<&crate::budget::StepBudget>,
) -> TurnOutcome {
    // `stream-json`：并发把事件投影为 NDJSON（纯观测，不影响结果）。
    let ndjson = async {
        if !output::streams_events(cli) {
            // 非流式格式：不消费事件（避免与快照读取竞争）。
            std::future::pending::<()>().await;
        }
        loop {
            match events.recv().await {
                Ok(LiveEvent::Durable(event)) => output::emit_event(cli, &event),
                Ok(LiveEvent::AssistantStream(chunk)) => output::emit_stream(cli, &chunk),
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    };
    let drive = async { runtime.run(Vec::new()).await };
    // SIGINT：显式中断收场（对齐 dsh 的 130），而非依赖平台默认退出码。
    let sigint = async {
        crate::interrupt::wait().await;
        TurnOutcome::Interrupted
    };
    tokio::pin!(ndjson);
    tokio::pin!(drive);
    tokio::pin!(sigint);

    // 单次 select：事件投影 / 轮次驱动 / 中断三路竞速。
    // `Err(outcome)` = 非轮次终态（中断），由调用方收尾。
    let once = async {
        tokio::select! {
            report = &mut drive => Ok(report),
            _ = &mut ndjson => Ok(runtime.run(Vec::new()).await),
            outcome = &mut sigint => Err(outcome),
        }
    };
    let report = match timeout {
        Some(limit) => match tokio::time::timeout(limit, once).await {
            Ok(Ok(report)) => report,
            Ok(Err(outcome)) => {
                runtime.cancel_handle().cancel();
                return outcome;
            }
            Err(_) => return TurnOutcome::TimedOut,
        },
        None => match once.await {
            Ok(report) => report,
            Err(outcome) => {
                runtime.cancel_handle().cancel();
                return outcome;
            }
        },
    };

    // 结果文本：从会话快照取最后一条非空 assistant 文本（轮次已落定）。
    let last_text = final_assistant_text(runtime);

    match report {
        Ok(Some(report)) => match report.reason {
            onion::kernel::TurnEndReason::Completed => TurnOutcome::Completed {
                text: last_text,
                steps: report.steps,
                usage: report.usage,
            },
            onion::kernel::TurnEndReason::Rejected(reason) => {
                // 内核的 `Rejected` 是通用拒绝通道（审批 / hooks / 宿主预算共用）；
                // 预算耗尽由 listener 标记区分，映射为独立终态与退出码。
                if budget.is_some_and(crate::budget::StepBudget::exhausted) {
                    TurnOutcome::LimitExceeded { reason }
                } else {
                    TurnOutcome::ApprovalRejected { reason }
                }
            }
            onion::kernel::TurnEndReason::Cancelled => TurnOutcome::Failed {
                reason: "cancelled".to_string(),
            },
            onion::kernel::TurnEndReason::MaxTokens => TurnOutcome::Failed {
                reason: "max tokens reached".to_string(),
            },
        },
        // 无轮可开（inbox 空）：视为失败（prompt 未消费）。
        Ok(None) => TurnOutcome::Failed {
            reason: "no turn started (prompt was not consumed)".to_string(),
        },
        Err(error) => TurnOutcome::Failed {
            reason: error.to_string(),
        },
    }
}

/// 从会话快照取最后一条非空 assistant 文本。
fn final_assistant_text(runtime: &Arc<onion::runtime::Runtime>) -> String {
    runtime
        .session()
        .snapshot()
        .iter()
        .rev()
        .find_map(|event| match event {
            SessionEvent::AssistantMessage { message, .. } => {
                let text = message.text_content();
                (!text.trim().is_empty()).then_some(text)
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// 解析工作目录（`--cwd` 优先，否则当前目录）。
pub(crate) fn resolve_root(cli: &RunArgs) -> Result<std::path::PathBuf, String> {
    match &cli.cwd {
        Some(dir) => {
            let path = std::path::PathBuf::from(dir);
            if !path.is_dir() {
                return Err(format!("--cwd 不是目录: {dir}"));
            }
            Ok(path)
        }
        None => std::env::current_dir().map_err(|error| format!("无法解析当前目录: {error}")),
    }
}

/// 解析任务输入（对齐 dsh 的 `[task...]` / `-` 约定）：
/// - 有 PROMPT 用 PROMPT；
/// - PROMPT 为 `-` 或缺失时读 stdin（管道输入），TTY 下无输入报用法错误。
pub(crate) fn resolve_prompt(cli: &RunArgs) -> Result<String, String> {
    use std::io::IsTerminal;

    match cli.prompt.as_deref() {
        Some("-") => read_stdin_prompt(),
        Some(prompt) => Ok(prompt.to_string()),
        None if std::io::stdin().is_terminal() => {
            Err("--print 需要 PROMPT 参数（或用 - / 管道从 stdin 读入）".to_string())
        }
        None => read_stdin_prompt(),
    }
}

/// 读 stdin 全文作为任务输入（空输入视为参数错误）。
fn read_stdin_prompt() -> Result<String, String> {
    use std::io::Read;

    let mut buffer = String::new();
    std::io::stdin()
        .read_to_string(&mut buffer)
        .map_err(|error| format!("读取 stdin 失败: {error}"))?;
    let trimmed = buffer.trim();
    if trimmed.is_empty() {
        return Err("stdin 为空，未提供任务输入".to_string());
    }
    Ok(trimmed.to_string())
}

/// 校验 `--permission` / `--approval-policy` 取值（拼错不做静默回退，否则会悄悄
/// 放宽权限）。
pub(crate) fn validate_permission(cli: &RunArgs) -> Result<(), String> {
    match cli.permission.as_deref() {
        Some(preset) if !onion::approval::ApprovalConfig::is_known(preset) => Err(format!(
            "--permission 取值非法: {preset}（可选 {}）",
            onion::approval::ApprovalConfig::PRESET_NAMES.join(" | ")
        )),
        _ => Ok(()),
    }?;
    if let Some(policy) = cli.approval_policy.as_deref() {
        if onion::approval::ApprovalPolicy::parse(policy).is_none() {
            return Err(format!(
                "--approval-policy 取值非法: {policy}（可选 ask | never）"
            ));
        }
    }
    Ok(())
}

/// 解析 `--add-dir`：物理绝对路径、去重；非目录直接报错（不静默忽略）。
pub(crate) fn resolve_add_dirs(cli: &RunArgs) -> Result<Vec<std::path::PathBuf>, String> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    for raw in &cli.add_dir {
        let path = std::path::PathBuf::from(raw);
        if !path.is_absolute() {
            return Err(format!("--add-dir 需要绝对路径: {raw}"));
        }
        if !path.is_dir() {
            return Err(format!("--add-dir 不是目录: {raw}"));
        }
        let canonical = path.canonicalize().map_err(|error| format!("--add-dir 无法解析 {raw}: {error}"))?;
        if !dirs.contains(&canonical) {
            dirs.push(canonical);
        }
    }
    Ok(dirs)
}

/// 解析 `--output-schema`：文件路径或内联 JSON，归一为 `response_format` 对象。
///
/// 两种输入形态：
/// - 完整 `response_format`（`type` 为 `text` / `json_object` / `json_schema`）→ 原样透传；
/// - 裸 JSON Schema（`type` 是 `object` / `array` 等 schema 关键字，或无 `type`）→
///   包成 `{"type":"json_schema","json_schema":{"name":"output","strict":true,
///   "schema":<原样>}}`。
///
/// 非法 JSON / 非对象一律报错（不静默降级为自由文本，否则调用方以为已约束）。
pub(crate) fn resolve_output_schema(cli: &RunArgs) -> Result<Option<serde_json::Value>, String> {
    /// `response_format.type` 的合法取值（其余 `type` 属 JSON Schema 关键字）。
    const RESPONSE_FORMAT_KINDS: [&str; 3] = ["text", "json_object", "json_schema"];

    let Some(raw) = cli.output_schema.as_deref() else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(raw) {
        Ok(text) => text,
        // 不是可读文件 → 当作内联 JSON。
        Err(_) => raw.to_string(),
    };
    let value: serde_json::Value = serde_json::from_str(text.trim())
        .map_err(|error| format!("--output-schema 不是合法 JSON: {error}"))?;
    if !value.is_object() {
        return Err("--output-schema 必须是 JSON 对象".to_string());
    }
    let is_response_format = value
        .get("type")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|kind| RESPONSE_FORMAT_KINDS.contains(&kind));
    if is_response_format {
        return Ok(Some(value));
    }
    Ok(Some(serde_json::json!({
        "type": "json_schema",
        "json_schema": {
            "name": "output",
            "strict": true,
            "schema": value,
        },
    })))
}

/// 解析工具名清单参数（`--allowed-tools` / `--disallowed-tools`）：
/// 每个取值按逗号与空白切分（对齐 Claude Code 的逗号或空格分隔），去空、去重保序。
pub(crate) fn resolve_tool_names(raw: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for item in raw {
        for name in item.split([',', ' ', '\t', '\n']) {
            let name = name.trim();
            if name.is_empty() || names.iter().any(|existing| existing == name) {
                continue;
            }
            names.push(name.to_string());
        }
    }
    names
}

/// 解析追加系统提示词：内联文本优先，否则读 `--append-system-prompt-file`
/// （文件不可读直接报错，不静默忽略——否则调用方以为已生效）。
pub(crate) fn resolve_append_system_prompt(cli: &RunArgs) -> Result<Option<String>, String> {
    if let Some(text) = cli.append_system_prompt.as_deref() {
        return Ok(Some(text.to_string()));
    }
    let Some(path) = cli.append_system_prompt_file.as_deref() else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("--append-system-prompt-file 读取失败 {path}: {error}"))?;
    Ok(Some(text))
}

/// 构造运行配置：环境变量为基线，CLI 参数覆盖。
pub(crate) fn build_config(cli: &RunArgs) -> Config {
    let mut config = Config::from_env();
    if let Some(agent) = &cli.agent {
        config.agent_preset = agent.clone();
    }
    if let Some(model) = &cli.model {
        config.model = model.clone();
    }
    if let Some(preset) = &cli.permission {
        config.approval_preset = preset.clone();
    }
    if let Some(policy) = cli.approval_policy.as_deref() {
        config.approval_policy = onion::approval::ApprovalPolicy::parse(policy);
    }
    // `--add-dir` 已在入口校验；此处再解析一次保持装配自洽（失败则忽略，
    // 因为非法路径不会走到这里——入口处已 BAD_ARGS 退出）。
    if let Ok(dirs) = resolve_add_dirs(cli) {
        config.extra_writable_dirs = dirs;
    }
    // `--output-schema` 同样在入口校验；此处解析失败即忽略（不会走到）。
    if let Ok(Some(schema)) = resolve_output_schema(cli) {
        config.output_schema = Some(schema);
    }
    // 工具面收窄：白名单为空 = 不收窄（与「没给这个旗标」等价）。
    let allowed = resolve_tool_names(&cli.allowed_tools);
    if !allowed.is_empty() {
        config.allowed_tools = Some(allowed);
    }
    config.disallowed_tools = resolve_tool_names(&cli.disallowed_tools);
    // 系统提示词注入：`--system-prompt` 替换 persona 前缀（部署基线），
    // `--append-system-prompt(-file)` 追加在系统提示词末尾。
    if let Some(prompt) = &cli.system_prompt {
        config.persona_prefix = prompt.clone();
    }
    // 入口已校验文件可读；此处失败即忽略（不会走到）。
    if let Ok(prompt) = resolve_append_system_prompt(cli) {
        config.append_system_prompt = prompt;
    }
    config
}

#[cfg(test)]
#[path = "headless_tests.rs"]
mod tests;
