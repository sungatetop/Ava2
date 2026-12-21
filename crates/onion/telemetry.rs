//! 遥测与匿名身份。
//!
//! 两个职责：
//! - **匿名身份**：`<root>/.anonymous-user-id` 持久化一个 uuid v4，跨会话稳定、
//!   不含任何可识别信息（对齐 dsh `anonymous-user-id` 的语义）；
//! - **事件遥测**：`<root>/logs/telemetry.jsonl` 追加结构化事件行（`ts` + `event`
//!   + 字段），供本地诊断与后续上报管线消费。覆盖**全部** durable 事件与全部
//!   非流式 live 事件（仅排除 token 级 `AssistantStream` 流帧）。
//!
//! 默认**关闭**（`ONION_TELEMETRY=1` 才启用）：遥测是 opt-in，未启用时不写任何
//! 文件、不生成匿名 id。诚实降级：不引入 otel SDK（无 exporter / 无 span 语义），
//! 只落本地 JSONL——上报由宿主侧另行承接。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

/// 匿名 id 文件名（数据根下）。
const ANONYMOUS_ID_FILE: &str = ".anonymous-user-id";

/// 遥测事件日志文件名（`<root>/logs/` 下）。
const TELEMETRY_LOG_FILE: &str = "telemetry.jsonl";

/// 遥测句柄（进程级单例语义：`from_env` 幂等，重复调用共享同一匿名 id）。
pub struct Telemetry {
    root: PathBuf,
    enabled: bool,
    anonymous_id: OnceLock<String>,
}

impl Telemetry {
    /// 按环境变量构造：`ONION_TELEMETRY=1` 启用（其余值 / 未设置 = 关闭）。
    pub fn from_env(root: &Path) -> Self {
        let enabled = std::env::var("ONION_TELEMETRY")
            .map(|value| matches!(value.trim(), "1" | "true" | "TRUE" | "yes"))
            .unwrap_or(false);
        Self { root: root.to_path_buf(), enabled, anonymous_id: OnceLock::new() }
    }

    /// 显式构造（测试 / 宿主强制启用）。
    pub fn new(root: &Path, enabled: bool) -> Self {
        Self { root: root.to_path_buf(), enabled, anonymous_id: OnceLock::new() }
    }

    /// 是否启用。
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// 匿名用户 id（未启用时返回空串；启用时读或创建 `<root>/.anonymous-user-id`）。
    ///
    /// 创建失败（只读数据根等）返回空串而非 panic——遥测不得影响主流程。
    pub fn anonymous_id(&self) -> &str {
        if !self.enabled {
            return "";
        }
        self.anonymous_id.get_or_init(|| {
            let path = self.root.join(ANONYMOUS_ID_FILE);
            if let Ok(existing) = std::fs::read_to_string(&path) {
                let trimmed = existing.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
            let id = uuid::Uuid::new_v4().to_string();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, &id);
            id
        })
    }

    /// 记录一条遥测事件（未启用时 no-op）。
    ///
    /// 落 `<root>/logs/telemetry.jsonl`，每行 `{ts, event, anonymous_id, ...fields}`。
    /// 写失败静默忽略（遥测不得影响主流程）。
    pub fn record(&self, event: &str, fields: &[(&str, Value)]) {
        if !self.enabled {
            return;
        }
        let mut payload = json!({
            "ts": crate::session::epoch_millis(),
            "event": event,
            "anonymous_id": self.anonymous_id(),
        });
        if let Some(object) = payload.as_object_mut() {
            for (key, value) in fields {
                object.insert((*key).to_string(), value.clone());
            }
        }
        let path = crate::paths::logs_dir(&self.root).join(TELEMETRY_LOG_FILE);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            use std::io::Write as _;
            let _ = writeln!(file, "{payload}");
        }
    }
}

/// 遥测 listener：把**全部**事件转成遥测行（纯观测，不改任何决策）。
///
/// 覆盖范围：
/// - 全部 durable 事件（`SessionEvent` 全变体，含会话/轮次/步骤/工具/压缩/hooks/
///   目标/计划/审批/团队/命令/子代理策略等）——事件体整体序列化进 `payload`，
///   新增变体自动纳入，无需逐项维护字段映射；
/// - 非流式 live 事件（`StateChanged` / `InboxInserted` / `InboxClaimed` /
///   `SubagentStart` / `SubagentEnd`）。
///
/// 唯一排除的是 `AssistantStream`（token 级流帧）：单轮可达数千帧，落盘会淹没
/// 其余事件且无诊断价值——其内容已由 durable 的 `AssistantMessage` 完整承载。
///
/// 未启用遥测时 `record` 是 no-op，listener 仍挂载（零分支成本）。
pub struct TelemetryListener {
    telemetry: Telemetry,
}

impl TelemetryListener {
    pub fn new(telemetry: Telemetry) -> Self {
        Self { telemetry }
    }
}

impl crate::listener::Listener for TelemetryListener {
    fn on_event(&self, _ctx: &crate::listener::ListenerCtx, event: &crate::session::LiveEvent) {
        use crate::session::LiveEvent;
        if !self.telemetry.enabled() {
            return;
        }
        match event {
            LiveEvent::Durable(durable) => {
                // 事件体整体序列化（`type` tag 由 serde 提供），新增变体自动覆盖。
                let payload = serde_json::to_value(durable).unwrap_or(Value::Null);
                let kind = payload
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                self.telemetry.record(&kind, &[("payload", payload)]);
            }
            LiveEvent::StateChanged { from, to } => {
                self.telemetry.record(
                    "state_changed",
                    &[("from", json!(from)), ("to", json!(to))],
                );
            }
            LiveEvent::InboxInserted { partition, .. } => {
                self.telemetry
                    .record("inbox_inserted", &[("partition", json!(partition))]);
            }
            LiveEvent::InboxClaimed { partition, messages } => {
                self.telemetry.record(
                    "inbox_claimed",
                    &[("partition", json!(partition)), ("count", json!(messages.len()))],
                );
            }
            LiveEvent::SubagentStart { run_id, agent_id, name, depth, .. } => {
                self.telemetry.record(
                    "subagent_start",
                    &[
                        ("run_id", json!(run_id)),
                        ("agent_id", json!(agent_id)),
                        ("name", json!(name)),
                        ("depth", json!(depth)),
                    ],
                );
            }
            LiveEvent::SubagentEnd { run_id, agent_id, stop_reason, .. } => {
                self.telemetry.record(
                    "subagent_end",
                    &[
                        ("run_id", json!(run_id)),
                        ("agent_id", json!(agent_id)),
                        ("stop_reason", json!(stop_reason)),
                    ],
                );
            }
            // token 级流帧不落遥测（见类型文档）。
            LiveEvent::AssistantStream(_) => {}
        }
    }
}

#[cfg(test)]
#[path = "telemetry_tests.rs"]
mod tests;
