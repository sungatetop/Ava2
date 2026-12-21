//! 传输抽象 + stdio NDJSON / HTTP 客户端 / WS mux 帧语义实现。
//!
//! [`Transport`] 是服务端传输层唯一契约：读帧 → 分派 → 写响应，通知经 outbound
//! 通道外发。各传输（stdio / HTTP / WS / SSE）只负责字节流与帧边界，不感知方法语义。
//! [`http::HttpClient`] 是对称的客户端实现（`POST /rpc` + `GET /rpc/events`）；
//! [`mux`] 是 WS mux 的「一帧进 → 一帧出」语义（升级与保活由应用层适配）。

pub mod http;
pub mod mux;
pub mod stdio;

use std::sync::Arc;

use crate::dispatch::Dispatcher;
use crate::envelope::Notification;

/// 一条 RPC 传输。
///
/// 实现方负责：帧解码（字节 → 请求）、帧编码（响应 / 通知 → 字节）、
/// 连接生命周期。方法语义由 [`Dispatcher`] 承接。
pub trait Transport: Send + Sync {
    /// 启动传输循环：读帧 → 分派 → 写响应；通知经 `outbound` 外发。
    ///
    /// 返回 `Ok(())` 表示对端正常关闭（如 stdin EOF）。
    fn serve(
        &self,
        dispatcher: Arc<dyn Dispatcher>,
        outbound: tokio::sync::mpsc::UnboundedReceiver<Notification>,
    ) -> impl std::future::Future<Output = std::io::Result<()>> + Send;
}
