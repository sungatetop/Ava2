//! `/rpc` 端点：统一 RPC 协议（JSON-RPC 2.0 over HTTP / WebSocket）。
//!
//! 与 `/v1` REST 面并存：REST 是兼容层（前端已依赖），`/rpc` 是新能力的唯一入口。
//! 两者共用同一 [`SessionRegistry`]，业务逻辑经 [`onion_rpc::Dispatcher`] 分派。
//!
//! 端点：
//! - `POST /rpc`：unary 请求（body = JSON-RPC 请求帧，响应 = JSON-RPC 响应帧）；
//! - `GET /rpc/events?session_id=...`：SSE 通知流（`session.event` 等）；
//! - `GET /rpc/ws?session_id=...`：WS mux（同一连接承载 unary 分派 + 会话通知）。

use std::time::Duration;

use axum::extract::ws::{Message as WsMessage, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::sse::{Event as SseFrame, KeepAlive, Sse};
use axum::response::Response;
use axum::Json;
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::rest::error::ApiError;
use crate::router::RouterState;
use crate::session::SessionNotice;
use onion_rpc::dispatch::Dispatcher;
use onion_rpc::Notification;

/// 服务端保活 Ping 间隔（对齐 SSE `KeepAlive` 与 REST WS 的 15s）。
const PING_INTERVAL: Duration = Duration::from_secs(15);

/// `POST /rpc`：单次 JSON-RPC 请求。
pub(crate) async fn handle(
    State(state): State<RouterState>,
    Json(request): Json<onion_rpc::JsonRpcRequest>,
) -> Json<onion_rpc::JsonRpcResponse> {
    let dispatcher = crate::rpc_ops::dispatcher(state);
    match dispatcher.dispatch(&request.method, request.params).await {
        Ok(result) => Json(onion_rpc::JsonRpcResponse::success(request.id, result)),
        Err(error) => Json(onion_rpc::JsonRpcResponse::error(request.id, error)),
    }
}

/// `GET /rpc/events` 查询参数。
#[derive(Debug, Deserialize)]
pub(crate) struct EventsQuery {
    /// 会话 id。
    pub session_id: String,
}

/// `GET /rpc/events`：会话事件 SSE 通知流（`session.event` 帧）。
pub(crate) async fn events(
    State(state): State<RouterState>,
    Query(query): Query<EventsQuery>,
) -> Result<
    Sse<impl futures_util::Stream<Item = Result<SseFrame, axum::Error>> + Send>,
    ApiError,
> {
    let session = crate::rest::require_session(&state, &query.session_id).await?;
    let rx = session.channels.subscribe();
    let session_id = session.id.clone();
    // 首帧：durable 快照（重连对齐）。
    let snapshot = session.handle.runtime.session().snapshot();
    let snapshot_id = session_id.clone();
    let snapshot_frames = snapshot.into_iter().map(move |event| {
        let payload = serde_json::to_value(&event).unwrap_or(Value::Null);
        let notification = onion_rpc::notify::session_event(&snapshot_id, "durable", &payload);
        SseFrame::default()
            .event(onion_rpc::method::notification::SESSION_EVENT)
            .data(serde_json::to_string(&notification).unwrap_or_else(|_| "{}".to_string()))
    });
    let stream = futures_util::stream::iter(snapshot_frames.map(Ok::<_, axum::Error>)).chain(futures_util::stream::unfold(
        (rx, session_id),
        |(mut rx, session_id)| async move {
            loop {
                match rx.recv().await {
                    Ok(notice) => {
                        let frame = notice_to_frame(&session_id, &notice);
                        return Some((Ok(frame), (rx, session_id)));
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        eprintln!("[onion-server] /rpc/events 订阅滞后，跳过 {skipped} 个事件");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                }
            }
        },
    ));
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// 会话通知 → RPC 通知（统一投影）。
///
/// SSE（`/rpc/events`）与 WS mux（`/rpc/ws`）共用本投影，两条通知通道载荷同源。
/// 快照 / 轮次摘要 / 关闭各有独立方法名，客户端据此分派（不再折叠进 `session.event`）。
fn notice_to_notification(session_id: &str, notice: &SessionNotice) -> Notification {
    match notice {
        SessionNotice::Snapshot { events } => {
            let payload = serde_json::to_value(events).unwrap_or(Value::Null);
            onion_rpc::notify::session_snapshot(session_id, &payload)
        }
        SessionNotice::Durable { event, .. } => {
            let payload = serde_json::to_value(event).unwrap_or(Value::Null);
            onion_rpc::notify::session_event(session_id, "durable", &payload)
        }
        SessionNotice::Live { event } => {
            let payload = serde_json::to_value(event).unwrap_or(Value::Null);
            onion_rpc::notify::session_event(session_id, "live", &payload)
        }
        SessionNotice::TurnReport { turn, steps, reason, usage } => {
            let usage = serde_json::to_value(usage).unwrap_or(Value::Null);
            onion_rpc::notify::session_turn_report(session_id, *turn, *steps, reason, &usage)
        }
        SessionNotice::SessionClosed { reason } => {
            onion_rpc::notify::session_closed(session_id, reason)
        }
        SessionNotice::InputsCancelled { request_ids, reason } => {
            onion_rpc::notify::inputs_cancelled(session_id, request_ids, reason)
        }
        SessionNotice::ApprovalRequested { request_id, tool, input, .. } => {
            onion_rpc::notify::approval_requested(session_id, request_id, tool, input)
        }
        SessionNotice::PlanReviewRequested { request_id, plan } => {
            onion_rpc::notify::plan_review_requested(session_id, request_id, plan)
        }
        SessionNotice::QuestionRequested { request_id, questions, .. } => {
            let questions = serde_json::to_value(questions).unwrap_or(Value::Null);
            onion_rpc::notify::question_requested(session_id, request_id, &questions)
        }
    }
}

/// 会话通知 → SSE 帧。
fn notice_to_frame(session_id: &str, notice: &SessionNotice) -> SseFrame {
    let notification = notice_to_notification(session_id, notice);
    SseFrame::default()
        .event(notification.method.clone())
        .data(serde_json::to_string(&notification).unwrap_or_else(|_| "{}".to_string()))
}

/// `GET /rpc/ws` 查询参数。
#[derive(Debug, Deserialize)]
pub(crate) struct WsQuery {
    /// 可选：握手时自动订阅该会话的通知（不传则只做 unary 分派）。
    pub session_id: Option<String>,
}

/// `GET /rpc/ws`：WS mux —— 同一连接既承载 unary 分派，也承载会话通知。
///
/// 与 `POST /rpc` + `GET /rpc/events` 的组合能力等价，但只需一次握手：
/// 客户端在同一连接上发请求帧、收响应帧，同时接收 `session.event` 等通知帧。
pub(crate) async fn ws(
    State(state): State<RouterState>,
    Query(query): Query<WsQuery>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade.on_upgrade(move |socket| mux(state, query.session_id, socket))
}

/// 订阅通道的下一步。
enum NoticeStep {
    /// 一条会话通知。
    Notice(SessionNotice),
    /// 订阅滞后（丢弃了若干条）。
    Lagged(u64),
    /// 通道关闭（会话已销毁）。
    Closed,
}

/// 升级后的 mux 泵：读帧 → 分派 → 回响应，并行转发订阅会话的通知。
async fn mux(state: RouterState, session_id: Option<String>, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let mut rx = None;
    if let Some(id) = &session_id {
        match subscribe(&state, id).await {
            Ok((receiver, snapshot)) => {
                rx = Some(receiver);
                // 首帧：一条 `session.snapshot`（durable 全量 + 连接就绪信号）。
                let events = Value::Array(snapshot);
                let notification = onion_rpc::notify::session_snapshot(id, &events);
                if !send_json(&mut sink, &notification).await {
                    return;
                }
            }
            Err(error) => {
                // 101 已握手，只能经帧告知；结构与 unary 错误响应一致（id 为 null）。
                let response =
                    onion_rpc::JsonRpcResponse::error(Value::Null, crate::rpc_ops::to_rpc(error));
                if !send_json(&mut sink, &response).await {
                    return;
                }
            }
        }
    }
    let mut ping = tokio::time::interval(PING_INTERVAL);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ping.tick().await; // interval 首次 tick 立即完成，消费掉。
    loop {
        tokio::select! {
            incoming = stream.next() => match incoming {
                Some(Ok(WsMessage::Text(text))) => {
                    let dispatcher = crate::rpc_ops::dispatcher(state.clone());
                    let response =
                        onion_rpc::transport::mux::handle_frame(&dispatcher, text.as_str()).await;
                    if let Some(response) = response {
                        if !send_json(&mut sink, &response).await {
                            return;
                        }
                    }
                }
                Some(Ok(_)) => {} // Ping / Pong / Binary：无需处理。
                Some(Err(_)) | None => return,
            },
            step = next_notice(&mut rx) => match step {
                NoticeStep::Notice(notice) => {
                    let id = session_id.as_deref().unwrap_or_default();
                    let closed = matches!(notice, SessionNotice::SessionClosed { .. });
                    if !send_json(&mut sink, &notice_to_notification(id, &notice)).await {
                        return;
                    }
                    if closed {
                        // 会话关闭：转发关闭通知后主动断开（对齐 REST WS）。
                        let _ = sink.send(WsMessage::Close(None)).await;
                        return;
                    }
                }
                NoticeStep::Lagged(skipped) => {
                    eprintln!("[onion-server] /rpc/ws 订阅滞后，跳过 {skipped} 个事件");
                }
                NoticeStep::Closed => {
                    let _ = sink.send(WsMessage::Close(None)).await;
                    return;
                }
            },
            _ = ping.tick() => {
                if sink.send(WsMessage::Ping(axum::body::Bytes::new())).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// 订阅会话通知：返回（广播接收端，durable 快照事件）。
async fn subscribe(
    state: &RouterState,
    id: &str,
) -> Result<(broadcast::Receiver<SessionNotice>, Vec<Value>), ApiError> {
    let session = crate::rest::require_session(state, id).await?;
    let rx = session.channels.subscribe();
    let snapshot = session
        .handle
        .runtime
        .session()
        .snapshot()
        .into_iter()
        .map(|event| serde_json::to_value(&event).unwrap_or(Value::Null))
        .collect();
    drop(session); // 释放 Arc：否则 broadcast sender 常驻，关闭永远无法到达。
    Ok((rx, snapshot))
}

/// 等待下一条订阅通知；未订阅（`None`）时永久挂起。
async fn next_notice(rx: &mut Option<broadcast::Receiver<SessionNotice>>) -> NoticeStep {
    match rx {
        Some(receiver) => match receiver.recv().await {
            Ok(notice) => NoticeStep::Notice(notice),
            Err(broadcast::error::RecvError::Lagged(skipped)) => NoticeStep::Lagged(skipped),
            Err(broadcast::error::RecvError::Closed) => NoticeStep::Closed,
        },
        None => std::future::pending().await,
    }
}

/// 发送一个 JSON 帧；对端已断开即返回 `false`。
async fn send_json<T: serde::Serialize>(
    sink: &mut SplitSink<WebSocket, WsMessage>,
    value: &T,
) -> bool {
    let data = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    sink.send(WsMessage::Text(Utf8Bytes::from(data))).await.is_ok()
}
