//! JSON-RPC 错误码闭集 + 错误对象。
//!
//! 标准码（-32700 … -32603）与业务码（-32000 起）统一在此定义，
//! 所有传输共用，避免各入口自定义码导致客户端无法统一处理。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 标准错误码（JSON-RPC 2.0 规范）。
pub mod codes {
    /// 解析错误（非法 JSON）。
    pub const PARSE_ERROR: i64 = -32700;
    /// 无效请求（信封结构不合法）。
    pub const INVALID_REQUEST: i64 = -32600;
    /// 方法不存在。
    pub const METHOD_NOT_FOUND: i64 = -32601;
    /// 参数无效。
    pub const INVALID_PARAMS: i64 = -32602;
    /// 内部错误。
    pub const INTERNAL_ERROR: i64 = -32603;
    /// 业务错误（会话不存在 / 状态冲突等）。
    pub const BUSINESS_ERROR: i64 = -32000;
    /// 会话不存在。
    pub const SESSION_NOT_FOUND: i64 = -32001;
    /// 审批被拒（fail-closed）。
    pub const APPROVAL_REJECTED: i64 = -32002;
    /// 轮次超时。
    pub const TURN_TIMEOUT: i64 = -32003;
    /// 服务正在关闭。
    pub const SHUTTING_DOWN: i64 = -32004;
    /// 状态冲突（资源已存在 / 通道已关闭等）。
    pub const CONFLICT: i64 = -32005;
}

/// JSON-RPC 错误对象。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    /// 构造错误（无 data）。
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// 附加结构化 data。
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    /// 方法不存在。
    pub fn method_not_found(method: &str) -> Self {
        Self::new(codes::METHOD_NOT_FOUND, format!("method not found: {method}"))
    }

    /// 参数无效。
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(codes::INVALID_PARAMS, message)
    }

    /// 内部错误。
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(codes::INTERNAL_ERROR, message)
    }

    /// 业务错误。
    pub fn business(message: impl Into<String>) -> Self {
        Self::new(codes::BUSINESS_ERROR, message)
    }

    /// 会话不存在。
    pub fn session_not_found(id: &str) -> Self {
        Self::new(codes::SESSION_NOT_FOUND, format!("session not found: {id}"))
    }

    /// 状态冲突（资源已存在 / 通道已关闭等）。
    pub fn conflict(kind: &str, message: impl Into<String>) -> Self {
        Self::new(codes::CONFLICT, message).with_data(serde_json::json!({ "kind": kind }))
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for RpcError {}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
