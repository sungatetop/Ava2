//! CLI 参数层（clap）：**运行模式**与**运维子命令**两类入口。
//!
//! 结构分层（不是在同一层堆 flag）：
//! - 不带子命令 → 运行模式，由 [`RunArgs`] 承载全部运行参数；
//! - 带子命令 → 运维工具，由 [`Command`] 分发（`config` / `mcp` / `skills` / …），
//!   子命令自身不再重复定义运行参数，需要时从顶层继承（[`Cli::run`]）。
//!
//! 三种互斥运行模式（对齐 `dsh headless` / `codex exec`）：
//! - 默认：交互式 REPL；
//! - `--print`：无头一次性执行（跑完一轮打印结果退出）；
//! - `--stdio <MODE>`：作为 RPC server（`sdk` / `acp`）。
//!
//! `--connect <URL>`（RPC client）与后两者三方互斥。

use clap::{Args, Parser, Subcommand, ValueEnum};

/// 脚本化输出格式（`--print` / `--connect`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// 只打印最终 assistant 文本。
    Text,
    /// 单条终态 JSON（含 `thread_id` 与 usage）。
    Json,
    /// 全过程 NDJSON（`item.*` + 增量 + 终态）。
    StreamJson,
}

/// 运行模式（互斥）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum StdioMode {
    /// SDK wire 协议（JSON-RPC 方法集）。
    Sdk,
    /// ACP 协议（编辑器接入）。
    Acp,
}

/// 任务输入格式（`--print`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum InputFormat {
    /// 纯文本：整个 stdin / PROMPT 作为一条 user 消息。
    Text,
    /// NDJSON：stdin 每行一条 user 消息（`{"type":"user","content":...}` 或裸文本），
    /// 逐条串行驱动多轮。
    StreamJson,
}

/// onion CLI。
#[derive(Parser, Debug)]
#[command(
    name = "onion-cli",
    about = "onion agent CLI：交互式 REPL / 无头执行 / RPC server / RPC client / 运维子命令",
    version,
    group = clap::ArgGroup::new("output_mode").args(["print", "connect"])
)]
pub struct Cli {
    /// 运维子命令（省略时为运行模式，参数由 [`RunArgs`] 承接）。
    #[command(subcommand)]
    pub command: Option<Command>,

    /// 运行参数（无子命令时生效；部分参数（如 `--cwd` / `--model`）子命令也会继承）。
    #[command(flatten)]
    pub run: RunArgs,
}

/// 运行模式参数（不带子命令时生效）。
#[derive(Args, Debug, Default)]
pub struct RunArgs {
    /// 首轮提示词（`-` 或省略时由管道读 stdin；无 `--print` 时作为 REPL 首条消息）。
    #[arg(value_name = "PROMPT")]
    pub prompt: Option<String>,

    /// 无头模式：执行一轮后打印结果并退出。
    #[arg(short = 'p', long = "print", conflicts_with = "stdio")]
    pub print: bool,

    /// 作为 RPC server 运行（stdio NDJSON）。
    #[arg(long = "stdio", value_enum, value_name = "MODE", conflicts_with = "print")]
    pub stdio: Option<StdioMode>,

    /// 作为 RPC client 连接远端 server（P4 落地）。
    #[arg(long = "connect", value_name = "URL", conflicts_with_all = ["print", "stdio"])]
    pub connect: Option<String>,

    /// 恢复会话：给 ID 恢复指定会话；不给值则进入交互式选择器。
    #[arg(
        short = 'r',
        long = "resume",
        value_name = "ID",
        num_args = 0..=1,
        default_missing_value = "",
        conflicts_with = "continue_session"
    )]
    pub resume: Option<String>,

    /// 继续最近一次会话（等价 `--resume <最近会话>`）。
    #[arg(short = 'c', long = "continue", conflicts_with = "resume")]
    pub continue_session: bool,

    /// 恢复时不改写源会话，而是 fork 出子会话（需配合 `--resume` / `--continue`）。
    #[arg(long = "fork-session")]
    pub fork_session: bool,

    /// 指定 Agent 预设（coding / work / 自定义）。
    #[arg(short = 'a', long = "agent", value_name = "ID")]
    pub agent: Option<String>,

    /// 指定模型目标。
    #[arg(short = 'm', long = "model", value_name = "ID")]
    pub model: Option<String>,

    /// 审批预设（read-only / workspace-write / auto / danger-full-access）。
    #[arg(long = "permission", value_name = "PRESET")]
    pub permission: Option<String>,

    /// 审批策略（ask / never）：覆盖预设自带的策略，独立于沙箱级别。
    #[arg(long = "approval-policy", value_name = "POLICY")]
    pub approval_policy: Option<String>,

    /// 追加可写目录（可重复；与权限根、系统临时目录并列为写类遏制边界）。
    #[arg(long = "add-dir", value_name = "DIR", action = clap::ArgAction::Append)]
    pub add_dir: Vec<String>,

    /// 随首条消息附带的图片路径（可重复；`--print` 全部生效，REPL 仅首条消息）。
    #[arg(
        short = 'i',
        long = "image",
        value_name = "PATH",
        action = clap::ArgAction::Append
    )]
    pub image: Vec<String>,

    /// 工作目录（权限根）。
    #[arg(long = "cwd", value_name = "DIR")]
    pub cwd: Option<String>,

    /// 输出格式（仅 `--print` / `--connect`）：`text` 只打印结果，
    /// `json` 单条终态 JSON，`stream-json` 全过程 NDJSON。
    #[arg(
        long = "output-format",
        value_enum,
        value_name = "FORMAT",
        requires = "output_mode",
        conflicts_with = "json"
    )]
    pub output_format: Option<OutputFormat>,

    /// `--output-format stream-json` 的历史别名（仅 `--print` / `--connect`）。
    #[arg(long = "json", requires = "output_mode", conflicts_with = "output_format")]
    pub json: bool,

    /// 结果写入文件（仅 `--print` / `--connect`）。
    #[arg(long = "output", value_name = "FILE", requires = "output_mode")]
    pub output: Option<String>,

    /// 单轮超时秒数（仅 `--print` / `--connect`）。
    #[arg(long = "timeout", value_name = "SECS", requires = "output_mode")]
    pub timeout: Option<u64>,

    /// 结构化输出约束（仅 `--print`）：JSON Schema 文件路径或内联 JSON。
    /// `type` 为 `text` / `json_object` / `json_schema` 时视为完整 `response_format`
    /// 原样透传；其余（裸 schema）自动包成 `json_schema`（`strict: true`）。
    #[arg(long = "output-schema", value_name = "FILE|JSON", requires = "print")]
    pub output_schema: Option<String>,

    /// 每轮 step 预算上限（仅 `--print`）：超限由宿主侧拒绝下一步，
    /// 终态 `limit_exceeded`（退出码 5），内核不内建预算。
    #[arg(long = "max-turns", value_name = "N", requires = "print")]
    pub max_turns: Option<u32>,

    /// 任务输入格式（仅 `--print`）：`text`（缺省）/ `stream-json`。
    #[arg(
        long = "input-format",
        value_enum,
        value_name = "FORMAT",
        requires = "print"
    )]
    pub input_format: Option<InputFormat>,

    /// 工具白名单：只保留列出的工具（可重复，逗号分隔；与 Agent 工具面取交集）。
    /// 例：`--allowed-tools read,grep`。
    #[arg(
        long = "allowed-tools",
        value_name = "TOOLS",
        action = clap::ArgAction::Append
    )]
    pub allowed_tools: Vec<String>,

    /// 工具黑名单：从 Agent 工具面移除列出的工具（可重复，逗号分隔；
    /// 面外名字静默忽略）。例：`--disallowed-tools bash,pwsh`。
    #[arg(
        long = "disallowed-tools",
        value_name = "TOOLS",
        action = clap::ArgAction::Append
    )]
    pub disallowed_tools: Vec<String>,

    /// 覆盖系统提示词基线（替换部署 persona 前缀段）。
    #[arg(long = "system-prompt", value_name = "PROMPT")]
    pub system_prompt: Option<String>,

    /// 追加系统提示词（渲染在系统提示词末尾）。
    #[arg(long = "append-system-prompt", value_name = "PROMPT", conflicts_with = "append_system_prompt_file")]
    pub append_system_prompt: Option<String>,

    /// 从文件读取追加系统提示词（UTF-8 文本）。
    #[arg(long = "append-system-prompt-file", value_name = "FILE")]
    pub append_system_prompt_file: Option<String>,
}

/// 运维子命令：与运行模式互斥（给了子命令就只做该运维动作并退出）。
#[derive(Subcommand, Debug)]
pub enum Command {
    /// 配置导出：当前生效配置 / 配置项契约 / 环境基线。
    Config(ConfigArgs),
    /// MCP server 配置：列出 / 查看 / 新增 / 移除。
    Mcp(McpArgs),
    /// 技能：列出 / 查看 / 启用 / 禁用。
    Skills(SkillsArgs),
    /// 生成 shell 补全脚本（输出到 stdout，由调用方重定向到对应位置）。
    Completion(CompletionArgs),
    /// 环境自检：数据根 / 配置 / 凭据 / 会话目录 / MCP / 技能的可用性诊断。
    Doctor(DoctorArgs),
    /// 代码审查：采集 git 差异并交给模型跑一轮审查。
    Review(ReviewArgs),
}

/// `review` 子命令：差异范围三选一（缺省 `--uncommitted`）。
#[derive(Args, Debug)]
pub struct ReviewArgs {
    /// 审查工作区未提交改动（含已暂存与未暂存）。
    #[arg(long = "uncommitted", conflicts_with_all = ["base", "commit"])]
    pub uncommitted: bool,

    /// 审查当前分支相对某个基线分支的差异（`git diff <base>...HEAD`）。
    #[arg(long = "base", value_name = "BRANCH", conflicts_with_all = ["uncommitted", "commit"])]
    pub base: Option<String>,

    /// 审查某个提交（`git show <sha>`）。
    #[arg(long = "commit", value_name = "SHA", conflicts_with_all = ["uncommitted", "base"])]
    pub commit: Option<String>,

    /// 额外的审查聚焦说明（如「重点看并发与错误处理」）。
    #[arg(long = "focus", value_name = "TEXT")]
    pub focus: Option<String>,
}

impl ReviewArgs {
    /// 解析差异来源（缺省未提交改动）。
    pub fn scope(&self) -> ReviewScope {
        if let Some(base) = &self.base {
            ReviewScope::Base(base.clone())
        } else if let Some(commit) = &self.commit {
            ReviewScope::Commit(commit.clone())
        } else {
            ReviewScope::Uncommitted
        }
    }
}

/// 审查差异来源。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewScope {
    /// 工作区未提交改动。
    Uncommitted,
    /// 相对基线分支的差异。
    Base(String),
    /// 单个提交。
    Commit(String),
}

/// `completion` 子命令：把一个 shell 的补全脚本打印到 stdout。
#[derive(Args, Debug)]
pub struct CompletionArgs {
    /// 目标 shell。
    #[arg(value_enum, value_name = "SHELL")]
    pub shell: CompletionShell,
}

/// 支持生成补全的 shell（对齐 `clap_complete::Shell` 的常用集合）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    /// Bash。
    Bash,
    /// Zsh。
    Zsh,
    /// Fish。
    Fish,
    /// PowerShell。
    Powershell,
    /// Elvish。
    Elvish,
}

impl CompletionShell {
    /// 映射到 `clap_complete` 的 shell 枚举。
    pub fn to_complete(self) -> clap_complete::Shell {
        match self {
            Self::Bash => clap_complete::Shell::Bash,
            Self::Zsh => clap_complete::Shell::Zsh,
            Self::Fish => clap_complete::Shell::Fish,
            Self::Powershell => clap_complete::Shell::PowerShell,
            Self::Elvish => clap_complete::Shell::Elvish,
        }
    }
}

/// `doctor` 子命令参数。
#[derive(Args, Debug)]
pub struct DoctorArgs {
    /// 输出 JSON（便于脚本消费）；缺省为人类可读的逐项清单。
    #[arg(long = "json")]
    pub json: bool,
}

/// 配置写入作用域（`mcp add` / `skills` 等需要落盘时）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ConfigScope {
    /// 工作区级（`<cwd>/.onion/`，随仓库走）。
    Workspace,
    /// 全局级（`<ONION_HOME>/`，跨项目共享）。
    Global,
}

/// `mcp` 子命令。
#[derive(Args, Debug)]
pub struct McpArgs {
    #[command(subcommand)]
    pub action: McpAction,
}

/// `mcp` 的动作集合。
#[derive(Subcommand, Debug)]
pub enum McpAction {
    /// 列出全部生效 server（全局 → 工作区 → 显式路径，同名后者覆盖）。
    List(McpListArgs),
    /// 查看单个 server 的生效配置。
    Get(McpGetArgs),
    /// 新增或覆盖单个 server 配置。
    Add(McpAddArgs),
    /// 从配置文件中移除 server（扫描全部候选文件）。
    Remove(McpRemoveArgs),
}

/// `mcp list` 参数。
#[derive(Args, Debug)]
pub struct McpListArgs {
    /// 输出 JSON（`{"servers":[...]}`）。
    #[arg(long = "json")]
    pub json: bool,
}

/// `mcp get` 参数。
#[derive(Args, Debug)]
pub struct McpGetArgs {
    /// server 名（`serverName`）。
    pub name: String,
    /// 输出 JSON。
    #[arg(long = "json")]
    pub json: bool,
}

/// `mcp add` 参数：`--command`(stdio) 与 `--url`(streamable-http) 二选一。
#[derive(Args, Debug)]
pub struct McpAddArgs {
    /// server 名（`serverName`）。
    pub name: String,
    /// stdio transport 的启动命令。
    #[arg(long = "command", value_name = "CMD", conflicts_with = "url")]
    pub command: Option<String>,
    /// stdio transport 的命令参数（可重复；允许以 `-` 开头，如 `-y`）。
    #[arg(
        long = "arg",
        value_name = "ARG",
        action = clap::ArgAction::Append,
        allow_hyphen_values = true,
        requires = "command"
    )]
    pub args: Vec<String>,
    /// stdio transport 的环境变量，`K=V` 形式（可重复）。
    #[arg(long = "env", value_name = "K=V", action = clap::ArgAction::Append, requires = "command")]
    pub env: Vec<String>,
    /// streamable-http transport 的 URL。
    #[arg(long = "url", value_name = "URL", conflicts_with = "command")]
    pub url: Option<String>,
    /// streamable-http 的请求头，`K: V` 形式（可重复）。
    #[arg(long = "header", value_name = "K:V", action = clap::ArgAction::Append, requires = "url")]
    pub header: Vec<String>,
    /// 单次工具调用超时毫秒（缺省沿用内核默认）。
    #[arg(long = "timeout-ms", value_name = "MS")]
    pub timeout_ms: Option<u64>,
    /// 写入作用域（缺省工作区）。
    #[arg(long = "scope", value_enum, default_value = "workspace")]
    pub scope: ConfigScope,
}

/// `mcp remove` 参数。
#[derive(Args, Debug)]
pub struct McpRemoveArgs {
    /// server 名（`serverName`）。
    pub name: String,
}

/// `skills` 子命令。
#[derive(Args, Debug)]
pub struct SkillsArgs {
    #[command(subcommand)]
    pub action: SkillsAction,
}

/// `skills` 的动作集合。
#[derive(Subcommand, Debug)]
pub enum SkillsAction {
    /// 列出全部生效技能（分层决胜后的结果）。
    List(SkillsListArgs),
    /// 查看单个技能的元数据与指令正文。
    Get(SkillsGetArgs),
    /// 从工作区禁用清单中移除（重新启用）。
    Enable(SkillsToggleArgs),
    /// 加入工作区禁用清单（`.onion/skills-manager.json`）。
    Disable(SkillsToggleArgs),
}

/// `skills list` 参数。
#[derive(Args, Debug)]
pub struct SkillsListArgs {
    /// 输出 JSON。
    #[arg(long = "json")]
    pub json: bool,
}

/// `skills get` 参数。
#[derive(Args, Debug)]
pub struct SkillsGetArgs {
    /// 技能名（kebab-case）。
    pub name: String,
    /// 输出 JSON（含指令正文）。
    #[arg(long = "json")]
    pub json: bool,
}

/// `skills enable` / `skills disable` 参数。
#[derive(Args, Debug)]
pub struct SkillsToggleArgs {
    /// 技能名（kebab-case）。
    pub name: String,
}

/// `config` 子命令：三档导出（条目集合同源，不维护第二份清单）。
#[derive(Args, Debug)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub action: ConfigAction,
}

/// `config` 的导出档位。
#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// 打印当前生效配置（JSON，顶层运行参数覆盖已应用，密钥脱敏）。
    Dump,
    /// 打印配置项契约（JSON：key / 环境变量 / 类型）。
    Schema,
    /// 打印环境基线配置（JSON，不含运行参数覆盖）。
    Default,
}

/// 退出码约定（对齐 codex）。
pub mod exit_code {
    /// 成功完成。
    pub const SUCCESS: i32 = 0;
    /// 轮次失败（模型错误 / 工具错误未恢复）。
    pub const TURN_FAILED: i32 = 1;
    /// 参数错误。
    pub const BAD_ARGS: i32 = 2;
    /// 超时。
    pub const TIMEOUT: i32 = 3;
    /// 审批被拒（fail-closed）。
    pub const APPROVAL_REJECTED: i32 = 4;
    /// 宿主策略限额耗尽（`--max-turns`）。
    pub const LIMIT_EXCEEDED: i32 = 5;
    /// 被 SIGINT 中断（对齐 dsh：显式 130，而非平台默认收场码）。
    pub const INTERRUPTED: i32 = 130;
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
