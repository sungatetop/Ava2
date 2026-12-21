//! onion 统一 RPC 协议层。
//!
//! 职责边界（见 `docs/solutions/onion-unified-rpc-and-headless-plan.md` §1.2）：
//! - **本 crate（L2 协议层）**：JSON-RPC 2.0 信封、方法名常量、错误码闭集、
//!   方法分派抽象、传输抽象（stdio / HTTP / WS / SSE）；
//! - **不实现业务**：分派实现（[`dispatch::EngineDispatcher`]）只做「方法名 →
//!   引擎调用」映射，业务逻辑全在 `onion` 内核与 `onion-runtime` 装配层；
//! - **不实现宿主能力**：App 仓库 / 定时任务 / webhook / 跨实例桥属应用层。
//!
//! 所有传输共享同一份方法表与分派实现，传输层只做「帧 ↔ 调用」映射。
//!
//! 另含 [`acp`]：ACP（Agent Client Protocol）第二协议面，方法名与通知形态独立于
//! JSON-RPC 方法表，宿主实现 [`acp::AcpHost`] 即可复用同一套帧循环与事件投影。

pub mod acp;
pub mod dispatch;
pub mod envelope;
pub mod error;
pub mod method;
pub mod notify;
pub mod transport;

pub use dispatch::{BoxFuture, Dispatcher, EngineDispatcher, ServerInfo, SessionOps};
pub use envelope::{JsonRpcRequest, JsonRpcResponse, Notification, RpcMessage};
pub use error::{codes, RpcError};
