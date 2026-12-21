//! ACP（Agent Client Protocol）宿主实现：会话表 + 轮次驱动。
//!
//! 帧循环、错误信封、`session/update` 投影与 `stopReason` 映射统一由
//! [`onion_rpc::acp`] 承载（协议层），本模块只提供宿主能力：把 `session/new`
//! 映射到 [`SessionRegistry`]、把 `session/prompt` 映射到「入队 + 起轮次 + 等
//! 终态」。ACP 无审批通道，会话按**非交互**装配（工具准入与 A2A 一致自动放行）。

use std::collections::HashMap;
use std::sync::Arc;

use onion::types::AgentMessage;
use serde_json::Value;
use tokio::sync::{mpsc, Mutex};

use onion_rpc::acp::{self, AcpError, AcpHost};
use onion_rpc::BoxFuture;

use crate::session::{ServerSession, SessionRegistry};

/// 连接级会话表（`session/new` 建立，`session/prompt` / `session/cancel` 消费）。
type Sessions = Arc<Mutex<HashMap<String, Arc<ServerSession>>>>;

/// 以本进程 stdin/stdout 提供 ACP 服务（正常结束 = 客户端关闭 stdin）。
pub(crate) async fn serve(registry: SessionRegistry) -> std::io::Result<()> {
    acp::serve(RegistryHost { registry, sessions: Arc::new(Mutex::new(HashMap::new())) }).await
}

/// `SessionRegistry` 之上的 ACP 宿主。
struct RegistryHost {
    registry: SessionRegistry,
    sessions: Sessions,
}

impl AcpHost for RegistryHost {
    fn new_session(&self, cwd: Option<String>) -> BoxFuture<Result<String, AcpError>> {
        let registry = self.registry.clone();
        let sessions = self.sessions.clone();
        Box::pin(async move {
            let session = registry
                .create(None, None, false, cwd)
                .await
                .map_err(|error| AcpError::internal(format!("create session failed: {error}")))?;
            let id = session.id.clone();
            sessions.lock().await.insert(id.clone(), session);
            Ok(id)
        })
    }

    fn prompt(
        &self,
        session_id: String,
        text: String,
        tx: mpsc::Sender<Value>,
    ) -> BoxFuture<Result<&'static str, AcpError>> {
        let registry = self.registry.clone();
        let sessions = self.sessions.clone();
        Box::pin(async move {
            let session = resolve_session(&registry, &sessions, &session_id).await?;
            // 基线：本轮新增的 durable 事件据此识别（含投递前的历史，不重放）。
            let mut seen = session.handle.runtime.session().snapshot().len();
            // 入队与起轮次共用 REST / RPC 的同一份实现。
            let seq = crate::rpc_ops::sessions::enqueue_user_message(
                &session,
                AgentMessage::user(text),
            )
            .map_err(|error| AcpError::internal(error.into_parts().2))?;
            loop {
                seen = flush_updates(&session, &session_id, seen, &tx).await;
                if session.handle.gate.is_done(seq) {
                    break;
                }
                tokio::time::sleep(acp::POLL_INTERVAL).await;
            }
            // 终态补扫：`TurnEnd` 前后可能还有尾随的 assistant/tool 事件。
            flush_updates(&session, &session_id, seen, &tx).await;
            let reason = session.channels.last_report().map(|report| report.reason);
            Ok(acp::stop_reason(reason.as_deref()))
        })
    }

    fn cancel(&self, session_id: String) -> BoxFuture<()> {
        let sessions = self.sessions.clone();
        Box::pin(async move {
            let session = sessions.lock().await.get(&session_id).cloned();
            if let Some(session) = session {
                session.handle.runtime.cancel_handle().cancel();
            }
        })
    }
}

/// 会话定位：连接表优先，其次是已落盘/已在内存的历史会话（`open`）。
async fn resolve_session(
    registry: &SessionRegistry,
    sessions: &Sessions,
    session_id: &str,
) -> Result<Arc<ServerSession>, AcpError> {
    if let Some(session) = sessions.lock().await.get(session_id) {
        return Ok(session.clone());
    }
    let session = registry
        .open(session_id, false)
        .await
        .map_err(|error| AcpError::internal(format!("open session failed: {error}")))?
        .ok_or_else(|| AcpError::invalid_params(format!("unknown session `{session_id}`")))?;
    sessions.lock().await.insert(session.id.clone(), session.clone());
    Ok(session)
}

/// 把 `seen` 之后的新事件转成 `session/update` 通知；返回新的游标。
async fn flush_updates(
    session: &Arc<ServerSession>,
    session_id: &str,
    seen: usize,
    tx: &mpsc::Sender<Value>,
) -> usize {
    let events = session.handle.runtime.session().snapshot();
    acp::flush_events(&events, seen, session_id, tx).await
}
