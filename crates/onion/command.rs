//! 斜杠命令目录（单一权威定义）。
//!
//! 参考 deepseek-harness 的单一 host 命令注册表：命令在一个表里定义
//! （名字 / 别名 / 用法 / 摘要 / 作用域），前端只负责把用户输入交给命令层，
//! 命令层解析后按**作用域**分流到不同的执行者，避免每个宿主各写一套目录。
//!
//! 调用关系：
//!
//! ```text
//! UI（REPL / TUI / Web）── `/name args` ──▶ command::parse（本模块，单一解析）
//!   ├─ Scope::Host → 内核能力执行体（compact / goal / plan / permission / feedback）
//!   │     边车经 `POST /v1/sessions/{id}/commands`（RPC `session/commands/run`）
//!   │     单点执行并落 durable `command/run` + `command/done` 事件；
//!   │     CLI / TUI 持有同一套内核句柄，直调同一内核 API（同语义，不落 server 回执）。
//!   └─ Scope::Ui   → 前端自身设施（会话切换 / 选择器 / overlay / 审批回填），
//!         由各宿主自行实现，**不进入边车命令表**（边车回执为「客户端命令」）。
//! ```
//!
//! 表即契约：新增命令先在此注册，再在对应作用域的实现处补执行体；
//! 未注册的拼写一律按未知命令处理，不允许各宿主自行扩展命令名。

/// 命令作用域：决定这条命令由哪一层执行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// 宿主业务命令：改会话状态 / 驱动内核能力，可由边车单点执行并落 durable 事件。
    Host,
    /// 客户端命令：依赖前端交互设施（终端、选择器、弹窗），由各宿主自行实现。
    Ui,
}

impl Scope {
    /// 线上标签（下发给前端的命令目录用；`host` / `ui`）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Ui => "ui",
        }
    }
}

/// 一条斜杠命令的定义。
#[derive(Debug)]
pub struct CommandSpec {
    /// 规范命令名（`^[a-z][a-z0-9_-]*$`，不带前导 `/`）。
    pub name: &'static str,
    /// 中文别名（解析时归一为 `name`；时间线与回执只出现规范名）。
    pub aliases: &'static [&'static str],
    /// 展示用法（含前导 `/`，供帮助与补全菜单）。
    pub usage: &'static str,
    /// 一句话描述。
    pub summary: &'static str,
    /// 执行归属。
    pub scope: Scope,
}

impl CommandSpec {
    /// 输入拼写是否命中该命令（规范名或任一别名）。
    pub fn matches(&self, token: &str) -> bool {
        self.name == token || self.aliases.contains(&token)
    }
}

/// 全部内置命令（作用域分组：先 host 业务命令，再客户端命令）。
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "compact",
        aliases: &["压缩"],
        usage: "/compact",
        summary: "请求上下文压缩",
        scope: Scope::Host,
    },
    CommandSpec {
        name: "goal",
        aliases: &["目标"],
        usage: "/goal [obj]",
        summary: "查看 / 创建 / 编辑目标",
        scope: Scope::Host,
    },
    CommandSpec {
        name: "plan",
        aliases: &["计划"],
        usage: "/plan [msg]",
        summary: "plan 模式（enter / exit）",
        scope: Scope::Host,
    },
    CommandSpec {
        name: "permission",
        aliases: &["权限"],
        usage: "/permission [...]",
        summary: "审批预设管理",
        scope: Scope::Host,
    },
    CommandSpec {
        name: "feedback",
        aliases: &["反馈"],
        usage: "/feedback <text>",
        summary: "记录反馈（log-only）",
        scope: Scope::Host,
    },
    CommandSpec {
        name: "new",
        aliases: &[],
        usage: "/new",
        summary: "新建会话（收尾当前会话）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "resume",
        aliases: &[],
        usage: "/resume [id]",
        summary: "恢复历史会话（无参列出）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "agent",
        aliases: &[],
        usage: "/agent [id]",
        summary: "切换 Agent（无参列出可选 id）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "model",
        aliases: &[],
        usage: "/model [id]",
        summary: "切换模型（无参开选择器）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "provider",
        aliases: &[],
        usage: "/provider [model]",
        summary: "新增供应商/模型（无参开表单）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "steer",
        aliases: &[],
        usage: "/steer <msg>",
        summary: "运行中引导（下一 step 生效）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "inject",
        aliases: &[],
        usage: "/inject <msg>",
        summary: "注入消息（不唤醒新轮）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "followup",
        aliases: &[],
        usage: "/followup <msg>",
        summary: "排队为下一轮",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "status",
        aliases: &[],
        usage: "/status",
        summary: "会话状态一览",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "usage",
        aliases: &["用量"],
        usage: "/usage",
        summary: "查看 token 用量与上下文占用",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "diff",
        aliases: &["改动"],
        usage: "/diff",
        summary: "查看工作区改动（含未跟踪文件）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "export",
        aliases: &["导出"],
        usage: "/export [file]",
        summary: "导出会话为 markdown（不覆盖）",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "init",
        aliases: &["初始化"],
        usage: "/init",
        summary: "生成 AGENTS.md 仓库指南",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "memory",
        aliases: &["记忆"],
        usage: "/memory [file]",
        summary: "查看 / 打开记忆文件",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "approve",
        aliases: &[],
        usage: "/approve",
        summary: "批准当前待决审批",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "deny",
        aliases: &[],
        usage: "/deny",
        summary: "拒绝当前待决审批",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "answer",
        aliases: &[],
        usage: "/answer <id> <val>",
        summary: "答复 ask_user 问询",
        scope: Scope::Ui,
    },
    CommandSpec {
        name: "exit",
        aliases: &[],
        usage: "/exit",
        summary: "退出",
        scope: Scope::Ui,
    },
];

/// 一条解析后的命令调用。
#[derive(Debug)]
pub struct Invocation<'a> {
    /// 命中的命令定义（别名已归一为规范名）。
    pub spec: &'static CommandSpec,
    /// 命令后的原始参数（已去首尾空白；无参数为空串）。
    pub args: &'a str,
}

/// 命令名合法字符集（`^[a-z][a-z0-9_-]*$`）。
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// 输入拼写 → 命令定义（规范名优先，其次中文别名；大小写不敏感）。
pub fn find(token: &str) -> Option<&'static CommandSpec> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    if let Some(spec) = COMMANDS.iter().find(|spec| spec.name == token) {
        return Some(spec);
    }
    let lower = token.to_ascii_lowercase();
    COMMANDS.iter().find(|spec| spec.matches(lower.as_str()))
}

/// 解析一行斜杠命令（`/name [args]`）。
///
/// 非斜杠输入、空命令名、未注册命令均返回 `None`（调用方按普通消息或未知命令处理）。
pub fn parse(line: &str) -> Option<Invocation<'_>> {
    let rest = line.trim().strip_prefix('/')?;
    let (name, args) = match rest.find(char::is_whitespace) {
        Some(index) => (&rest[..index], rest[index..].trim()),
        None => (rest, ""),
    };
    let spec = find(name)?;
    Some(Invocation { spec, args })
}

/// 按作用域列出命令定义。
pub fn specs(scope: Scope) -> impl Iterator<Item = &'static CommandSpec> {
    COMMANDS.iter().filter(move |spec| spec.scope == scope)
}

/// 形如 `/name` 但不是已注册命令：返回该 token（供宿主回执「未知命令」）。
///
/// 路径样输入（token 含 `/`、`.`、`\`，如 `/etc/hosts`）不视为命令，返回 `None`，
/// 由宿主按普通消息处理——避免把路径正文误判成命令。
pub fn unknown_token(line: &str) -> Option<&str> {
    let token = line.trim().strip_prefix('/')?.split_whitespace().next()?;
    if token.is_empty() || token.contains(['/', '.', '\\']) || find(token).is_some() {
        return None;
    }
    Some(token)
}

/// 帮助 / 补全菜单同源数据：(用法, 描述)。
pub fn usage_entries() -> impl Iterator<Item = (&'static str, &'static str)> {
    COMMANDS.iter().map(|spec| (spec.usage, spec.summary))
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
