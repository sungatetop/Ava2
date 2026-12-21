//! onion CLI 入口：交互式 REPL / 无头执行（`--print`）/ RPC server（`--stdio`）。
//!
//! 会话装配经 `onion-runtime` 共享单元（所有入口同源，不漂移）。
//!
//! 交互命令（单一目录 `onion::command`，与 TUI / 边车命令表同源；别名与中文
//! 拼写由目录统一归一）：
//! - 普通文本：闲时直达开轮，忙时 followup 排队（一条排队消息 = 一轮）
//! - host 业务命令：`/compact` `/goal` `/plan` `/permission` `/feedback`
//! - 客户端命令：`/steer` `/inject` `/followup` `/agent` `/model`
//!   `/approve` `/deny` `/answer` `/new` `/resume` `/exit`
//! - REPL 不提供的客户端命令（`/provider` `/status`）由 TUI / Web 承担，输入即回执

mod acp;
mod budget;
mod cli;
mod completion;
mod connect;
mod doctor;
mod dump;
mod headless;
mod input;
mod interrupt;
mod mcp;
mod output;
mod resume;
mod review;
mod skills;
mod stdio;
mod turn;

use clap::Parser;
use cli::{Cli, Command};
use onion_runtime::assemble::{build_approval_config, assemble_runtime, FrontDoor};
use onion::ask_user::types::{AskUserAnswer, AskUserAnswerItem, AskUserQuestion};
use onion::goal::driver::GoalRoundDriver;
use onion::goal::service::GoalService;
use onion::inbox::Inbox;
use onion::listeners::ApprovalRequest;
use onion::runtime::Runtime;
use onion::types::{AgentMessage, ContentBlock, MessageSource, Role};
use std::io::IsTerminal;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

/// 会话切换目标（内层循环 break 后由外层消费）。
enum Switch {
    New,
    Resume(String),
}

/// REPL 未提供的前端专属命令（交互表单 / 状态面板只在 TUI / Web 提供）。
///
/// 这不是第二份命令目录：命令名、别名、用法仍以 `onion::command` 为唯一来源，
/// 这里只标注「本宿主未实现」，避免横幅谎报能力、也避免输入后静默投给模型。
const REPL_UNSUPPORTED: [&str; 2] = ["provider", "status"];

/// 在飞 ask_user 问询的宿主侧状态：一次性答复句柄 + 待答问题 + 已答项 +
/// timed 元数据（call_id / timeout）+ 注入锚点（迟到答复转为 user 消息注入）。
struct PendingAskUser {
    reply: oneshot::Sender<AskUserAnswer>,
    questions: Vec<AskUserQuestion>,
    answered: Vec<AskUserAnswerItem>,
    /// 发起该调用的 tool call id（timed 迟到回答按 AnswerToPending 注入）。
    call_id: String,
    /// 前台等待秒数（`Some(-1)` = timed 无限；`Some(n)` = timed n 秒）。
    timeout: Option<i64>,
    /// 迟到答复注入锚点（timed 超时后，oneshot 已 drop，答复改为 user 消息注入）。
    inbox: Arc<Inbox>,
}

/// 运维子命令分发：返回进程退出码。
///
/// 工作目录与数据根沿用与运行模式同一套解析（`--cwd` / `ONION_HOME`），
/// 保证「CLI 看到的配置」与「运行时装配看到的配置」是同一份。
async fn run_command(command: &Command, run_args: &cli::RunArgs) -> i32 {
    let root = match headless::resolve_root(run_args) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("error: {error}");
            return cli::exit_code::BAD_ARGS;
        }
    };
    let data_home = onion::paths::data_home();
    match command {
        Command::Config(args) => dump::run(&args.action, run_args),
        Command::Mcp(args) => mcp::run(&args.action, &root, &data_home, None),
        Command::Skills(args) => skills::run(&args.action, &root),
        Command::Completion(args) => completion::run(args),
        Command::Doctor(args) => {
            let config = headless::build_config(run_args);
            doctor::run(args, &data_home, &config)
        }
        Command::Review(args) => review::run(args, &root).await,
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let cli = Cli::parse();
    // 运维子命令：只做该动作并退出，不启动任何运行模式。
    if let Some(command) = &cli.command {
        std::process::exit(run_command(command, &cli.run).await);
    }
    let cli = cli.run;
    // 权限预设入口校验：拼错的档位不做静默回退（否则 `read-only` 之类会
    // 悄悄变成 workspace-write，属降级提权）。
    if let Err(error) = headless::validate_permission(&cli) {
        eprintln!("error: {error}");
        std::process::exit(cli::exit_code::BAD_ARGS);
    }
    // `--add-dir`：非绝对路径 / 非目录直接报错（不静默忽略，避免可写边界与预期不符）。
    if let Err(error) = headless::resolve_add_dirs(&cli) {
        eprintln!("error: {error}");
        std::process::exit(cli::exit_code::BAD_ARGS);
    }
    // `--append-system-prompt-file`：文件不可读直接报错（不静默忽略）。
    if let Err(error) = headless::resolve_append_system_prompt(&cli) {
        eprintln!("error: {error}");
        std::process::exit(cli::exit_code::BAD_ARGS);
    }
    // 无头模式：跑完一轮打印结果并退出（不进入 REPL）。
    if cli.print {
        std::process::exit(headless::run(&cli).await);
    }
    // RPC server 模式：stdin/stdout NDJSON JSON-RPC（复用统一装配与协议层）。
    if let Some(mode) = cli.stdio {
        std::process::exit(stdio::run(&cli, mode).await);
    }
    // RPC client 模式：连远端 server 干活（与 --print 共享输出/退出码约定）。
    if cli.connect.is_some() {
        std::process::exit(connect::run(&cli).await);
    }

    // 交互模式同样消费 CLI 参数（此前 REPL 只用 `Config::from_env()`，
    // `--model` / `--agent` / `--permission` / `--cwd` / `PROMPT` 全部静默失效）。
    let config = headless::build_config(&cli);
    let root = match headless::resolve_root(&cli) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(cli::exit_code::BAD_ARGS);
        }
    };
    println!("onion demo — model={} base={}", config.model, config.base_url);
    // 命令清单与解析共用单一目录 `onion::command`（不再手写第二份列表）。
    println!("命令（单一目录 onion::command）：");
    for spec in onion::command::COMMANDS
        .iter()
        .filter(|spec| !REPL_UNSUPPORTED.contains(&spec.name))
    {
        println!("  {:<22}{}", spec.usage, spec.summary);
    }
    println!("  其它：{} 由 TUI / Web 端提供", REPL_UNSUPPORTED.join(" / "));
    // 会话目录经 paths 模块解析（ONION_HOME → ~/.onion，按项目 cwd 隔离），
    // 不落工作空间——布局为 `<root>/sessions/<normalized-cwd>/<id>/session.vN.jsonl`。
    let log_dir = onion::paths::sessions_dir(&onion::paths::data_home(), &root);

    // stdin 转发进 async 通道（进程级：会话切换不重建读取线程）。
    //
    // 人工输入（stdin 是终端）追加进内核历史 `history.jsonl`，与 TUI 共享同一份
    // 记录——REPL 不做行编辑（那是 TUI 的职责：多行 / Tab 补全 / Ctrl+R 搜索），
    // 但历史资产跨前端通用，在 TUI 里可检索到 REPL 敲过的内容。
    let history_path = onion::paths::history_file(&onion::paths::data_home());
    let record_history = std::io::stdin().is_terminal();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        loop {
            let mut line = String::new();
            match stdin.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    // Windows 管道/重定向输入可能携带 UTF-8 BOM（U+FEFF），
                    // 剥离后再识别斜杠命令，避免 "/mode" 被误判为普通消息。
                    let line = line.trim_start_matches('\u{FEFF}').trim().to_string();
                    if line.is_empty() {
                        continue;
                    }
                    if record_history {
                        let _ = onion::history::History::append(&history_path, &line);
                    }
                    if tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    // 外层会话循环：/new 或 /resume 切换会话 = 整体重建装配
    //（先收尾当前会话，再经完整启动路径恢复目标会话）。
    // 恢复目标解析（`--continue` / `--resume[=ID]` / `--fork-session` 归一）；
    // REPL 是交互式前端，`--resume` 无值时提供选择器。
    let mut next_session: Option<String> = match resume::resolve(&cli, &root, true) {
        Ok(resume) => resume, // None = 新会话
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(cli::exit_code::BAD_ARGS);
        }
    };
    // 位置参数 PROMPT：仅首个会话作为首条消息投递（切换会话不再重复）。
    // REPL 只处理显式 `-`（读 stdin）；隐式读 stdin 会吞掉管道输入的命令行，
    // 故非 TTY 且无 PROMPT 时 REPL 仍按「无首条消息」启动。
    let mut first_prompt = match cli.prompt.as_deref() {
        Some("-") => headless::resolve_prompt(&cli).ok(),
        Some(prompt) => Some(prompt.to_string()),
        None => None,
    };
    // `--image`：随首条消息投递的图片块（仅首个会话；路径非法直接退出，
    // 不静默丢弃附件——否则模型看到的输入与用户意图不符）。
    let mut first_images = match onion::sandbox::Sandbox::new(root.clone())
        .read_images(&cli.image)
        .await
    {
        Ok(images) => Some(images),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(cli::exit_code::BAD_ARGS);
        }
    };
    'sessions: loop {
        let mut a = assemble_runtime(&root, &config, next_session.as_deref(), FrontDoor::Cli)?;
        for note in &a.notes {
            println!("{note}");
        }
        println!(
            "会话：{}（/resume 列出历史，/resume <id> 恢复）",
            a.runtime.session().session_id()
        );
        // 首条消息落 inbox（空闲时由下面的 kick 分支开轮）；仅首个会话生效，
        // 切换会话不重复投递 prompt 与附件。
        let images = first_images.take().unwrap_or_default();
        if let Some(prompt) = first_prompt.take() {
            let _ = a
                .runtime
                .inbox()
                .followup(AgentMessage::user_with_images(prompt, images));
        } else if !images.is_empty() {
            let _ = a
                .runtime
                .inbox()
                .followup(AgentMessage::user_with_images(String::new(), images));
        }
        // 在飞审批的一次性答复句柄：同一时刻至多一个（内核串行保证）；
        // 会话退出前 drop → 等待端 recv Err → fail-closed 拒绝。
        let mut pending_approval: Option<oneshot::Sender<onion::approval::ApprovalDecision>> = None;
        // 在飞 plan-review 的一次性答复句柄（与工具审批共用 /approve /deny 通道）。
        let mut pending_plan_review: Option<oneshot::Sender<onion::plan::service::PlanVerdict>> = None;
        // 在飞 ask_user 问询状态（宿主 /answer 回填；timed 迟到答复转注入 inbox）。
        let mut pending_ask_user: Option<PendingAskUser> = None;
        // 会话切换目标：内层循环的两个 break 点（/new、/resume <id>）必然赋值。
        let switch: Switch;

        // 常驻 kick 的唤醒通知源：绑定一次避免 select 内临时值生命周期问题
        //（notified() 借用 inbox，需跨 select 分支存活）。
        let inbox = a.runtime.inbox();

        loop {
        tokio::select! {
            line = rx.recv() => {
                let Some(line) = line else {
                    // stdin EOF：等待在飞轮次与排队消息消化完再优雅退出，
                    // 避免 runtime drop 杀掉在飞 turn（压缩窗口不丢失）；
                    // 挂起审批按拒绝处理（fail-closed），解除审批等待。
                    drop(pending_approval.take());
                    drop(pending_plan_review.take());
                    drop(pending_ask_user.take());
                    while a.busy.load(Ordering::SeqCst) {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                    if let Some(cancel) = &a.hook_cancel {
                        cancel.cancel();
                    }
                    let _ = a.runtime.end("stdin eof").await;
                    break 'sessions;
                };
                // 单一命令目录（`onion::command`）：别名 / 中文拼写归一为规范名
                // 与规范参数串，后续分支只认规范写法；解析不到则原样按消息处理。
                let line = match onion::command::parse(&line) {
                    Some(invocation) if invocation.args.is_empty() => {
                        format!("/{}", invocation.spec.name)
                    }
                    Some(invocation) => {
                        format!("/{} {}", invocation.spec.name, invocation.args)
                    }
                    None => line,
                };
                // 行首 `!`：本地直通命令，只回显结果、不进模型上下文、不开轮
                //（对齐 Claude Code 的 `!` 语义；与 TUI 共用内核 `input_prefix`）。
                if let Some(bang) = onion::input_prefix::Bang::parse(&line) {
                    let cwd = a.session_cwd.current();
                    match onion::input_prefix::run_bang(
                        &a.shell_executor,
                        onion::shell_exec::ShellDialect::native(),
                        &bang,
                        Some(cwd.as_path()),
                        None,
                        onion::CancellationToken::new(),
                    )
                    .await
                    {
                        Ok(outcome) => {
                            println!("$ {}", outcome.command);
                            print!("{}", outcome.output);
                            if !outcome.output.ends_with('\n') {
                                println!();
                            }
                            if !outcome.is_success() {
                                println!("{}", outcome.status_line());
                            }
                        }
                        Err(error) => println!("（命令启动失败：{error}）"),
                    }
                    continue;
                }
                if line == "/exit" || line == "exit" {
                    drop(pending_approval.take());
                    drop(pending_plan_review.take());
                    drop(pending_ask_user.take());
                    if let Some(cancel) = &a.hook_cancel {
                        cancel.cancel();
                    }
                    let _ = a.runtime.end("user exit").await;
                    break 'sessions;
                }
                if line == "/new" {
                    if a.busy.load(Ordering::SeqCst) {
                        println!("（轮进行中，暂不能切换会话；/exit 可退出）");
                        continue;
                    }
                    if a.subagent_runtime.inflight() > 0 {
                        println!("（有 subagent 在飞，暂不能切换会话）");
                        continue;
                    }
                    // 挂起审批随会话丢弃 → 等待端 recv Err → fail-closed。
                    drop(pending_approval.take());
                    drop(pending_plan_review.take());
                    drop(pending_ask_user.take());
                    let _ = a.runtime.end("switch new").await;
                    switch = Switch::New;
                    break;
                }
                if line == "/resume" || line.starts_with("/resume ") {
                    if let Some(id) = line.strip_prefix("/resume ").map(str::trim).filter(|s| !s.is_empty()) {
                        // 预检：非当前会话 + 日志文件存在（不静默新建替代会话）
                        // + 无在飞轮次/子代理。
                        if id == a.runtime.session().session_id() {
                            println!("（{id} 已是当前会话）");
                            continue;
                        }
                        if !onion::paths::session_log_file(&onion::paths::session_dir(
                            &log_dir,
                            id,
                        ))
                        .exists()
                        {
                            println!("（会话不存在：{id}）");
                            continue;
                        }
                        if a.busy.load(Ordering::SeqCst) || a.subagent_runtime.inflight() > 0 {
                            println!("（轮进行中或有 subagent 在飞，暂不能切换会话）");
                            continue;
                        }
                        drop(pending_approval.take());
                        drop(pending_plan_review.take());
                        drop(pending_ask_user.take());
                        let _ = a.runtime.end("switch resume").await;
                        switch = Switch::Resume(id.to_string());
                        break;
                    }
                    // 无参 /resume：列出历史会话（最近活动倒序）。
                    let summaries = onion::session::list_sessions(&log_dir);
                    if summaries.is_empty() {
                        println!("（暂无历史会话）");
                        continue;
                    }
                    println!("历史会话（最近优先）· /resume <id> 恢复：");
                    for s in summaries {
                        println!("  {} · {} 事件 · goal={} · {}", s.id, s.events, s.goal_phase, s.title);
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("/agent ") {
                    let id = rest.trim();
                    let Some(agent) = a.agent_catalog.get(id).cloned() else {
                        println!("（未知 Agent {id}，可选：{}）", a.agent_catalog.ids().join(" | "));
                        continue;
                    };
                    a.tools_handle.state().set_agent(agent.tools);
                    a.active_agent = id.to_string();
                    if let Some(bridge) = &a.hooks_bridge {
                        bridge.emit_config_change("agent", id).await;
                    }
                    println!("（已切换 Agent → {id}：执行侧立即生效，装配侧下一轮生效）");
                    continue;
                }
                if line == "/agent" {
                    println!(
                        "（当前 Agent：{}；可选：{}）",
                        a.active_agent,
                        a.agent_catalog.ids().join(" | ")
                    );
                    continue;
                }
                if line == "/permission" {
                    let current = a.approval_config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let name = current.preset.name.clone();
                    drop(current);
                    println!(
                        "（当前审批预设：{}；可选：{}）",
                        name,
                        onion::approval::ApprovalConfig::PRESET_NAMES.join(" | ")
                    );
                    continue;
                }
                if let Some(rest) = line.strip_prefix("/permission ") {
                    let preset_name = rest.trim();
                    if !onion::approval::ApprovalConfig::PRESET_NAMES.contains(&preset_name) {
                        println!(
                            "（未知预设 {preset_name}，可选：{}）",
                            onion::approval::ApprovalConfig::PRESET_NAMES.join(" | ")
                        );
                        continue;
                    }
                    let mut guard = a.approval_config.write().unwrap_or_else(std::sync::PoisonError::into_inner);
                    // 切换预设只改沙箱档位；`--approval-policy` 是独立轴，切换后仍生效。
                    *guard = build_approval_config(preset_name, &a.reviewer_llm, &a.reviewer_model)
                        .with_policy(config.approval_policy);
                    drop(guard);
                    println!("（已切换审批预设 → {preset_name}：沙箱允许集与审批策略即时生效）");
                    continue;
                }
                if line == "/feedback" || line.starts_with("/feedback ") {
                    // log-only：只记一条反馈事件，不触发模型工作（与边车 `/feedback` 同语义）。
                    let text = line.strip_prefix("/feedback").unwrap_or_default().trim();
                    if text.is_empty() {
                        println!("需要反馈内容。用法：/feedback <文本>");
                    } else {
                        a.runtime.session().append(onion::session::SessionEvent::FeedbackRecord {
                            text: Some(text.to_string()),
                            category: None,
                        });
                        println!("（已记录反馈）");
                    }
                    continue;
                }
                if line == "/model" || line.starts_with("/model ") {
                    // 模型目标切换：带参目录校验后置换
                    // current + 写回 settings + append ModelSelection 事件；无参列出目录。
                    let model = line.strip_prefix("/model ").map(str::trim).filter(|s| !s.is_empty());
                    let Some(model) = model else {
                        if a.provider_catalog.providers.is_empty() {
                            println!("（模型目录为空：配置 ONION_PROVIDER_CATALOG 或 <root>/providers.json）");
                        } else {
                            println!("模型目录（/model <id> 切换）：");
                            for p in &a.provider_catalog.providers {
                                println!("  {}（{}）", p.name, p.base_url);
                                for m in &p.models {
                                    let effort = m
                                        .reasoning
                                        .as_ref()
                                        .map(|r| r.default_effort.clone().unwrap_or_else(|| "…".into()))
                                        .unwrap_or_else(|| "-".into());
                                    println!("    - {}\tname={}\teffort={}", m.id, m.name, effort);
                                }
                            }
                        }
                        continue;
                    };
                    let Some(target) = a.provider_catalog.target_for(model) else {
                        println!("（模型目录中无 {model}；/model 列出可用模型后重试）");
                        continue;
                    };
                    let label = format!("{} @ {}", target.model, target.base_url);
                    a.model_target.swap_current(target.clone());
                    // 写回 settings.json（失败仅 warn，不影响本会话）。
                    let persisted = onion::settings::PersistedModelTarget {
                        model: target.model.clone(),
                        base_url: target.base_url.clone(),
                        effort: target.effort.clone(),
                    };
                    if let Err(error) = onion::settings::SettingsFile::save_model_target(
                        &onion::paths::data_home(),
                        &persisted,
                    ) {
                        println!("（模型写回 settings 失败，仅本次会话生效：{error}）");
                    }
                    // append durable ModelSelection 事件（log-only）。
                    a.runtime.session().append(onion::session::SessionEvent::ModelSelection {
                        model: target.model.clone(),
                        base_url: target.base_url.clone(),
                        effort: target.effort,
                    });
                    println!("（已切换模型目标 → {label}，下一个请求生效）");
                    continue;
                }
                if line == "/approve" || line == "/deny" {
                    // plan-review 优先（工具审批与 plan-review 共用命令通道）。
                    if let Some(reply) = pending_plan_review.take() {
                        let verdict = if line == "/approve" {
                            onion::plan::service::PlanVerdict::Approve
                        } else {
                            onion::plan::service::PlanVerdict::KeepPlanning
                        };
                        let _ = reply.send(verdict);
                        continue;
                    }
                    match pending_approval.take() {
                        Some(reply) => {
                            let decision = if line == "/approve" {
                                onion::approval::ApprovalDecision::AllowedOnce
                            } else {
                                onion::approval::ApprovalDecision::Rejected
                            };
                            let _ = reply.send(decision);
                        }
                        None => println!("（当前无待审批请求）"),
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("/answer ") {
                    // ask_user 问询答复：/answer <id> <选项标签或自由文本>。
                    // 多问题一次只答一个，其余保持待答；全部答完合并回填宿主。
                    // timed 场景：前台已超时（oneshot 已 drop，send 失败）时，答复转为
                    // AnswerToPending user 消息注入 inbox。
                    let Some(pending) = pending_ask_user.take() else {
                        println!("（当前无待答问询）");
                        continue;
                    };
                    let PendingAskUser { reply, mut questions, mut answered, call_id, timeout, inbox } = pending;
                    let rest = rest.trim();
                    // 单问题快捷答复：/answer <编号> 或 /answer <标签/文本>（省略问题 id）。
                    // 仅当 rest 不是任何待答问题的 id 时，将其整段作为唯一问题的值。
                    let single_question = questions.len() == 1;
                    let single_id = single_question
                        .then(|| questions[0].id.clone())
                        .filter(|id| id != rest);
                    let (qid, value) = match rest.split_once(char::is_whitespace) {
                        Some((id, value)) => (id.trim().to_string(), value.trim().to_string()),
                        None => match single_id {
                            Some(id) => (id, rest.to_string()),
                            None => (rest.to_string(), String::new()),
                        },
                    };
                    let Some(question) = questions.iter().find(|q| q.id == qid) else {
                        println!("（无此问题 id：{qid}）");
                        pending_ask_user = Some(PendingAskUser { reply, questions, answered, call_id, timeout, inbox });
                        continue;
                    };
                    if value.is_empty() {
                        println!("（用法：/answer <id> <选项编号/标签或自由文本>，或单问题直接 /answer <编号/文本>）");
                        pending_ask_user = Some(PendingAskUser { reply, questions, answered, call_id, timeout, inbox });
                        continue;
                    }
                    let selected = if let Some(options) = question.options.as_ref().filter(|o| !o.is_empty()) {
                        // 有选项：答复可用选项编号（1-based）或完整标签；多选逗号分隔。
                        let labels: Vec<&str> = value.split(',').map(str::trim).collect();
                        let unknown: Vec<&str> = labels
                            .iter()
                            .filter(|l| {
                                // 编号：解析为 1..=len 视为合法；否则须匹配某个标签。
                                match l.parse::<usize>() {
                                    Ok(n) => n < 1 || n > options.len(),
                                    Err(_) => !options.iter().any(|o| o.label == **l),
                                }
                            })
                            .copied()
                            .collect();
                        if !unknown.is_empty() {
                            println!("（未知选项：{}）", unknown.join(", "));
                            pending_ask_user = Some(PendingAskUser { reply, questions, answered, call_id, timeout, inbox });
                            continue;
                        }
                        labels
                            .into_iter()
                            .map(|l| {
                                // 编号 → 对应标签（回填引擎的 selected 语义为标签）。
                                match l.parse::<usize>() {
                                    Ok(n) => options[n - 1].label.clone(),
                                    Err(_) => l.to_string(),
                                }
                            })
                            .collect()
                    } else {
                        // 无选项：整段作为自定义答复。
                        vec![value]
                    };
                    answered.push(AskUserAnswerItem { id: qid.to_string(), selected, custom: None });
                    questions.retain(|q| q.id != qid);
                    if questions.is_empty() {
                        // 全部答完：优先经 oneshot 回填宿主（legacy/未超时 timed）。
                        // send 失败 = 前台已超时 drop → 转为 AnswerToPending 注入 inbox。
                        let answer = AskUserAnswer { answers: answered };
                        let serialized = serde_json::to_string(&answer.answers).unwrap_or_default();
                        if reply.send(answer).is_ok() {
                            println!("（问询已答复）");
                        } else {
                            let text = format!(
                                "answer_to_pending_question callId={call_id} answers={serialized}"
                            );
                            let msg = AgentMessage {
                                role: Role::User,
                                blocks: vec![ContentBlock::Text { text }],
                                source: Some(MessageSource::AnswerToPending { call_id }),
                            };
                            match inbox.steer(msg) {
                                Ok(()) => println!("（问询已超时，迟到答复已作为 answer_to_pending_question 注入）"),
                                Err(e) => println!("（问询已超时，答复注入失败：{e}）"),
                            }
                        }
                    } else {
                        // 逐一显示：答完当前问题，展示下一个待答问题。
                        let total = questions.len() + answered.len();
                        let next = answered.len() + 1;
                        println!("（已记录答复 {next}/{total}，继续下一个）");
                        print_ask_question(&questions[0], next, total);
                        pending_ask_user = Some(PendingAskUser { reply, questions, answered, call_id, timeout, inbox });
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("/steer ") {
                    // 统一经 inbox 投递 + 唤醒；空闲时由主循环 select 的 kick 分支开轮。
                    match a.runtime.inbox().steer(AgentMessage::user(rest)) {
                        Ok(()) => {
                            if a.busy.load(Ordering::SeqCst) {
                                println!("（已 steer，下一个 step 领取）");
                            } else {
                                println!("（空闲：已 steer，将由 kick 自动开轮）");
                            }
                        }
                        Err(error) => println!("（steer 失败：{error}）"),
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("/inject ") {
                    match a.runtime.inbox().inject(AgentMessage::user(rest)) {
                        Ok(()) => println!("（已 inject，不唤醒）"),
                        Err(error) => println!("（inject 失败：{error}）"),
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("/followup ") {
                    // 统一经 inbox 投递 + 唤醒；空闲时由 kick 分支开轮。
                    match a.runtime.inbox().followup(AgentMessage::user(rest)) {
                        Ok(()) => {
                            if a.busy.load(Ordering::SeqCst) {
                                println!("（已 followup 排队，一轮后独立成轮）");
                            } else {
                                println!("（空闲：已 followup 排队，将由 kick 自动开轮）");
                            }
                        }
                        Err(error) => println!("（followup 失败：{error}）"),
                    }
                    continue;
                }
                if line == "/compact" {
                    if a.busy.load(Ordering::SeqCst) {
                        match a.compact_tx.send(()) {
                            Ok(()) => println!("（已请求压缩：下一个 step 准入前执行）"),
                            Err(_) => println!("（compaction listener 未在运行）"),
                        }
                    } else {
                        // 空闲直驱：无 pre_step 窗口，main 直接执行压缩事务
                        //（串行 await，避免与开轮并发破坏 bracket 原子性）。
                        // 事务结果经 durable compaction_* 事件由 EchoObserver 回显。
                        a.compaction_listener.compact_now(&a.runtime.session()).await;
                    }
                    continue;
                }
                if line == "/goal" || line.starts_with("/goal ") {
                    handle_goal_command(&a.goal_service, &a.goal_driver, &a.runtime, &line, &a.busy).await;
                    continue;
                }
                if line == "/plan" || line.starts_with("/plan ") {
                    if let Some(command) = onion::plan::commands::parse_plan_command(&line) {
                        // run_plan_command 只做 plan 模式切换 + 附带消息 push inbox；
                        // 空闲时由 kick 分支开轮。切换结果由宿主回显（内核库不打印）。
                        if let Some(msg) = onion::plan::commands::run_plan_command(&a.plan_mode, &a.busy, command) {
                            if a.runtime.inbox().followup(AgentMessage::user(msg)).is_err() {
                                println!("（plan 附带消息入 inbox 失败）");
                            }
                        }
                        if a.plan_mode.pending().is_some() {
                            println!("（已在轮内切换 plan 模式，将在下一 step 边界生效）");
                        } else if a.plan_mode.active() {
                            println!("（已进入 plan 模式：产出计划后用 exit_plan_mode 提交审批）");
                        } else {
                            println!("（已退出 plan 模式）");
                        }
                    }
                    continue;
                }
                if line == "/usage" {
                    // 本地只读视图：聚合 durable 日志里已有的 usage 块，
                    // 不发起模型请求、不落新事件（与主流 CLI 的 /usage 同语义）。
                    let summary = onion::usage::summarize(&a.runtime.session().snapshot());
                    for text in summary.render(a.context_window_tokens).lines() {
                        println!("{text}");
                    }
                    continue;
                }
                if line == "/diff" {
                    // 展示层：diff 由 git 计算（与 Claude Code / Codex 同思路），
                    // 宿主只渲染。非 git 仓库明确报错，不伪装成「无改动」。
                    let cwd = a.session_cwd.current();
                    match onion::diff::collect(&cwd).await {
                        Ok(report) => {
                            for text in report.render(onion::diff::MAX_DIFF_CHARS).lines() {
                                println!("{text}");
                            }
                        }
                        Err(error) => println!("（{error}）"),
                    }
                    continue;
                }
                if line == "/export" || line.starts_with("/export ") {
                    // 导出是旁路动作：数据源是 durable 日志（不是内存渲染缓存），
                    // 目标文件已存在时拒绝覆盖（与 Codex 的 persist_noclobber 同目的）。
                    let session = a.runtime.session();
                    let events = session.snapshot();
                    let cwd = a.session_cwd.current();
                    let requested = line.strip_prefix("/export").unwrap_or_default().trim();
                    let target = if requested.is_empty() {
                        cwd.join(onion::export::default_filename(
                            &events,
                            onion::session::epoch_millis(),
                        ))
                    } else {
                        onion::export::resolve_target(&cwd, requested)
                    };
                    let markdown = onion::export::render_markdown(&events, session.session_id());
                    match onion::export::write_new(&target, &markdown) {
                        Ok(()) => println!("（已导出到 {}）", target.display()),
                        Err(error) => println!("（导出失败：{error}）"),
                    }
                    continue;
                }
                if line == "/init" {
                    // 与 Codex / Claude Code 同做法：不是模板生成器，而是把 prompt
                    // 交给模型读仓库后写 AGENTS.md。本地只判定「是否已存在」，
                    // 让「已存在不覆盖」成为确定性分支，不依赖模型自觉。
                    let cwd = a.session_cwd.current();
                    let (path, target) = onion::init::resolve(&cwd);
                    println!(
                        "（{}：{}）",
                        match target {
                            onion::init::InitTarget::Missing => "将创建",
                            onion::init::InitTarget::Exists => "已存在，仅提改进建议",
                        },
                        path.display()
                    );
                    let _ = a
                        .runtime
                        .inbox()
                        .followup(AgentMessage::user(onion::init::prompt(target)));
                    if a.busy.load(Ordering::SeqCst) {
                        println!("（busy，已 followup 排队）");
                    } else {
                        println!("（已 followup 排队，kick 将自动开轮）");
                    }
                    continue;
                }
                if line == "/memory" || line.starts_with("/memory ") {
                    // 查看 / 打开既有记忆文件（与 Claude Code 的 /memory 同语义）：
                    // 不新建记忆体系，写入由模型经 memory 工具完成。
                    let cwd = a.session_cwd.current();
                    let arg = line.strip_prefix("/memory").unwrap_or_default().trim();
                    match onion::memory_cmd::overview(&cwd) {
                        Ok(view) => {
                            if arg.is_empty() {
                                for text in view.render().lines() {
                                    println!("{text}");
                                }
                                continue;
                            }
                            match onion::memory_cmd::resolve_target(&view, arg) {
                                Some(path) => {
                                    let path = path.to_path_buf();
                                    match onion::memory_cmd::editor_command() {
                                        Some(editor) => {
                                            // 编辑器是交互式前台进程：spawn 后不等待，
                                            // 避免阻塞 REPL 的 select 循环。
                                            match std::process::Command::new(&editor)
                                                .arg(&path)
                                                .spawn()
                                            {
                                                Ok(_) => println!(
                                                    "（已用 {editor} 打开 {}）",
                                                    path.display()
                                                ),
                                                Err(error) => println!(
                                                    "（打开失败：{error}；文件路径：{}）",
                                                    path.display()
                                                ),
                                            }
                                        }
                                        None => println!(
                                            "（未配置 $VISUAL / $EDITOR；文件路径：{}）",
                                            path.display()
                                        ),
                                    }
                                }
                                None => println!("（无此记忆文件：{arg}；/memory 列出全部）"),
                            }
                        }
                        Err(error) => println!("（读取记忆失败：{error}）"),
                    }
                    continue;
                }
                // 走到这里说明没有任何分支消费该输入：若它仍是目录内已注册命令，
                // 说明本宿主未实现（前端能力差异），明确回执而非静默投给模型。
                if let Some(spec) = line
                    .strip_prefix('/')
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(onion::command::find)
                {
                    println!("（{} 由其它前端提供，当前 REPL 未实现）", spec.usage);
                    continue;
                }
                // 未注册的斜杠输入：按未知命令回执（路径样输入仍按普通消息发送）。
                if let Some(token) = onion::command::unknown_token(&line) {
                    println!("（未知命令 /{token}；启动横幅列出了全部可用命令）");
                    continue;
                }
                // 普通消息：先内联行内 `@path` 提及（与 TUI 共用内核实现），
                // 再统一经 inbox 投递 + 唤醒（followup），空闲时由主循环 select
                // 的 kick 分支自动开轮。
                let sandbox = onion::sandbox::Sandbox::with_cwd(a.session_cwd.clone());
                let raws = onion::input_prefix::scan_mentions(&line);
                let mentions = onion::input_prefix::resolve_mentions(&sandbox, &raws);
                let message =
                    onion::input_prefix::inline_mentions(&sandbox, &line, &mentions).await;
                let _ = a.runtime.inbox().followup(message);
                if a.busy.load(Ordering::SeqCst) {
                    println!("（busy，已 followup 排队）");
                } else {
                    println!("（已 followup 排队，kick 将自动开轮）");
                }
            }
            request = a.approval_rx.recv() => {
                match request {
                    Some(request) => {
                        let ApprovalRequest { name, input, reply, .. } = request;
                        let summary = input.to_string();
                        let summary: String = if summary.chars().count() > 80 {
                            format!("{}…", summary.chars().take(80).collect::<String>())
                        } else {
                            summary
                        };
                        println!("⏸ 待审批 {name}({summary}) — /approve 放行 /deny 拒绝");
                        pending_approval = Some(reply);
                    }
                    // 通道关闭（gate 已随 runtime 销毁）：防御性退出（正常运行不可达）。
                    None => break 'sessions,
                }
            }
            review = a.plan_review_rx.recv() => {
                match review {
                    Some(review) => {
                        let onion::plan::service::PlanReviewRequest { plan, reply } = review;
                        let summary: String = if plan.chars().count() > 80 {
                            format!("{}…", plan.chars().take(80).collect::<String>())
                        } else {
                            plan
                        };
                        println!("⏸ 待审批 exit_plan_mode — /approve 放行 /deny 继续规划");
                        println!("    {summary}");
                        pending_plan_review = Some(reply);
                    }
                    None => break 'sessions,
                }
            }
            ask = a.ask_user_rx.recv() => {
                match ask {
                    Some(ask) => {
                        let onion::ask_user::service::AskUserRequest { questions, reply, timeout, call_id } = ask;
                        let total = questions.len();
                        // timed 标记：显示前台等待超时（若有），提示迟到仍可答。
                        let timed_hint = match timeout {
                            Some(-1) => "（timed 无限阻塞）".to_string(),
                            Some(n) if n > 0 => format!("（timed 前台等待 {n}s，超时返回 pending，迟到仍可答）"),
                            _ => String::new(),
                        };
                        println!("⏸ 待答复 ask_user_question{timed_hint}（共 {total} 问，逐一作答；/answer <id> <选项编号或文本>）");
                        print_ask_question(&questions[0], 1, total);
                        pending_ask_user = Some(PendingAskUser {
                            reply,
                            questions,
                            answered: Vec::new(),
                            call_id,
                            timeout,
                            inbox: inbox.clone(),
                        });
                    }
                    None => break 'sessions,
                }
            }
            report = a.done_rx.recv() => {
                if let Some(report) = report {
                    println!(
                        "\n\x1b[36m[turn]\x1b[0m t{} · {} steps · {}",
                        report.turn, report.steps, report.reason_label()
                    );
                }
            }
            // 常驻 kick：inbox 被 followup/steer 唤醒，
            // 空闲（无在飞轮次）且有排队消息时开轮。busy 期间由 spawn_turn 内循环
            // 的续跑逻辑接管（活跃 driver 自己 claim 队列）。
            _ = inbox.notified() => {
                if !a.busy.load(Ordering::SeqCst) && inbox.has_pending() {
                    turn::spawn_turn(a.runtime.clone(), a.done_tx.clone(),
                               a.busy.clone(), a.goal_driver.clone(), a.plan_mode.clone(),
                               turn::Reporter::Stdout);
                }
            }
            // SIGINT：忙时只中断当前轮（不退出 REPL），闲时优雅收尾并显式以 130 退出。
            _ = crate::interrupt::wait() => {
                if a.busy.load(Ordering::SeqCst) {
                    a.runtime.cancel_handle().cancel();
                    println!("（已请求中断当前轮）");
                    continue;
                }
                drop(pending_approval.take());
                drop(pending_plan_review.take());
                drop(pending_ask_user.take());
                if let Some(cancel) = &a.hook_cancel {
                    cancel.cancel();
                }
                let _ = a.runtime.end("sigint").await;
                std::process::exit(cli::exit_code::INTERRUPTED);
            }
        }
        }

        // 内层循环 break = 会话切换：按目标装配下一会话（EOF/exit 已 break 'sessions）。
        next_session = match switch {
            Switch::New => None,
            Switch::Resume(id) => Some(id),
        };
    }
    Ok(())
}

/// 启动 goal 轮（create / edit 替换 / resume 共用）。goal 首轮消息 followup
/// 进 inbox（带 GoalRound source 锚点 + continuation prompt），由 kick 空轮
/// 消费；CAS 预留（record_round）在 followup 前建立，由 kernel pre-step
/// 边界校验。
fn start_goal_round(
    goal_driver: &Arc<GoalRoundDriver>,
    runtime: &Arc<Runtime>,
    busy: &Arc<AtomicBool>,
) {
    if busy.load(Ordering::SeqCst) {
        // 轮进行中设置/恢复目标：turn 循环边界的 should_continue 检查会接管
        // （此时目标已 armed），无需立即拉起。
        println!("（当前轮进行中，结束后自动续跑 goal 轮）");
        return;
    }
    goal_driver.service_enter();
    let Some(continuation) = goal_driver.continuation_input() else {
        goal_driver.service_exit();
        println!("（无法启动 goal 轮：轮预算耗尽或目标相位非 active）");
        return;
    };
    // 进入 inbox 前 CAS 预留 round（attempt 身份 = 烘焙进消息的轮号）；
    // 失败说明目标被并发变更，放弃本轮。
    if goal_driver.record_round(continuation.round).is_err() {
        goal_driver.service_exit();
        println!("（目标已被并发变更，放弃启动本轮）");
        return;
    }
    // followup 进 inbox + 唤醒；kick 分支会以空轮消费。
    if runtime.inbox().followup(continuation.message).is_err() {
        goal_driver.service_exit();
        println!("（goal 消息入 inbox 失败）");
        return;
    }
    println!("（goal 轮已入队，kick 将自动开轮）");
}

/// `/goal` 命令分发：创建 / 状态迁移 / 查看。
async fn handle_goal_command(
    goal_service: &Arc<GoalService>,
    goal_driver: &Arc<GoalRoundDriver>,
    runtime: &Arc<Runtime>,
    line: &str,
    busy: &Arc<AtomicBool>,
) {
    let rest = line.strip_prefix("/goal ").map(str::trim).unwrap_or("");
    if rest.is_empty() {
        match goal_service.view() {
            Some(view) => {
                println!(
                    "当前目标：{}（{} · round {}/{}）",
                    view.snapshot.objective,
                    view.snapshot.phase.label(),
                    view.rounds_started,
                    view.snapshot.max_goal_rounds
                );
                if let Some(reason) = &view.snapshot.blocked_reason {
                    println!("  阻塞：{} — {}", reason.code, reason.message);
                }
            }
            None => println!("（当前无目标）"),
        }
        return;
    }
    match rest {
        "edit" => println!("（用法：/goal edit <objective>）"),
        _ if rest.starts_with("edit ") => {
            let objective = rest[5..].trim();
            if objective.is_empty() {
                println!("（用法：/goal edit <objective>）");
                return;
            }
            let Some(view) = goal_service.view() else {
                println!("（当前无目标，请用 /goal <objective> 创建）");
                return;
            };
            // 当前 complete 视为替换（重新 create）；否则 edit 修订 objective。
            if view.snapshot.phase.label() == "complete" {
                match goal_service.create(objective.to_string(), view.snapshot.max_goal_rounds) {
                    Ok(snapshot) => {
                        println!("（目标已替换：{} · round 0/{}）", snapshot.objective, snapshot.max_goal_rounds);
                        start_goal_round(goal_driver, runtime, busy);
                    }
                    Err(e) => println!("（替换失败：{e}）"),
                }
            } else {
                let reference = view.snapshot.ref_of();
                match goal_service.edit(reference, Some(objective.to_string()), None) {
                    Ok(snapshot) => println!("（目标已编辑：{}）", snapshot.objective),
                    Err(e) => println!("（编辑失败：{e}）"),
                }
            }
        }
        "pause" => {
            if let Some(reference) = goal_service.view().map(|v| v.snapshot.ref_of()) {
                match goal_service.pause(reference) {
                    Ok(_) => println!("（目标已暂停）"),
                    Err(e) => println!("（暂停失败：{e}）"),
                }
            } else {
                println!("（当前无目标）");
            }
        }
        "resume" => {
            if let Some(reference) = goal_service.view().map(|v| v.snapshot.ref_of()) {
                match goal_service.resume(reference) {
                    Ok(_) => {
                        println!("（目标已恢复）");
                        start_goal_round(goal_driver, runtime, busy);
                    }
                    Err(e) => println!("（恢复失败：{e}）"),
                }
            } else {
                println!("（当前无目标）");
            }
        }
        "complete" => {
            if let Some(reference) = goal_service.view().map(|v| v.snapshot.ref_of()) {
                match goal_service.complete(reference) {
                    Ok(_) => println!("（目标已完成）"),
                    Err(e) => println!("（完成失败：{e}）"),
                }
            } else {
                println!("（当前无目标）");
            }
        }
        "clear" => {
            if let Some(reference) = goal_service.view().map(|v| v.snapshot.ref_of()) {
                match goal_service.clear(reference) {
                    Ok(_) => println!("（目标已清除）"),
                    Err(e) => println!("（清除失败：{e}）"),
                }
            } else {
                println!("（当前无目标）");
            }
        }
        _ => {
            // 视为创建/替换目标：objective = rest，max_goal_rounds 默认 256。
            match goal_service.create(rest.to_string(), 256) {
                Ok(snapshot) => {
                    println!(
                        "（目标已创建：{} · round 0/{}）",
                        snapshot.objective, snapshot.max_goal_rounds
                    );
                    start_goal_round(goal_driver, runtime, busy);
                }
                Err(e) => println!("（创建失败：{e}）"),
            }
        }
    }
}

/// 打印单个 ask_user_question（逐一显示模式；`idx`/`total` 为第几问/共几问）。
fn print_ask_question(q: &AskUserQuestion, idx: usize, total: usize) {
    let prefix = if total > 1 {
        format!("[{idx}/{total}]")
    } else {
        String::new()
    };
    if let Some(header) = &q.header {
        println!("  {} [{}] {}", prefix, q.id, header);
    }
    println!("  {} [{}] {}", prefix, q.id, q.question);
    if let Some(options) = &q.options {
        for (i, opt) in options.iter().enumerate() {
            let num = i + 1;
            match &opt.description {
                Some(desc) => println!("      [{num}] {}：{}", opt.label, desc),
                None => println!("      [{num}] {}", opt.label),
            }
        }
        if options.len() > 1 {
            println!("      输入编号（如 {}）或完整选项文本即可", options.first().map(|_| "1").unwrap_or(""));
        }
    } else {
        println!("      直接输入回答文本（/answer {} <文本>）", q.id);
    }
}
