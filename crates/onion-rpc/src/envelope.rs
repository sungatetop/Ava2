//! JSON-RPC 2.0 信封类型（请求 / 响应 / 通知）。
//!
//! 单一权威定义：所有传输（stdio / HTTP / WS / SSE）共用本模块的类型，
//! 避免各入口各自定义导致字段漂移。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 请求 / 响应 / 通知通用信封。
///
/// 判别规则（JSON-RPC 2.0）：
/// - 有 `id` + `method` = 请求；
/// - 只有 `id` = 响应；
/// - 只有 `method` = 通知。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcMessage {
    /// 协议版本，恒为 `"2.0"`。
    #[serde(rename = "jsonrpc")]
    pub jsonrpc: String,
    /// 请求 / 响应标识（通知无）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    /// 方法名（响应无）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// 方法参数（通知 / 请求）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    /// 成功结果（响应）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// 错误对象（响应）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<crate::error::RpcError>,
}

impl RpcMessage {
    /// 是否为请求（有 id 且有 method）。
    pub fn is_request(&self) -> bool {
        self.id.is_some() && self.method.is_some()
    }

    /// 是否为通知（有 method 无 id）。
    pub fn is_notification(&self) -> bool {
        self.id.is_none() && self.method.is_some()
    }
}

/// 请求（已校验：id + method 均存在）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl JsonRpcRequest {
    /// 从通用信封提取请求；非请求返回 `None`。
    pub fn from_message(message: RpcMessage) -> Option<Self> {
        let id = message.id?;
        let method = message.method?;
        Some(Self {
            id,
            method,
            params: message.params.unwrap_or(Value::Null),
        })
    }
}

/// 响应（成功或错误二选一）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    #[serde(rename = "jsonrpc")]
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<crate::error::RpcError>,
}

impl JsonRpcResponse {
    /// 成功响应。
    pub fn success(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    /// 错误响应。
    pub fn error(id: Value, error: crate::error::RpcError) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// 通知（服务端 → 客户端，无 id）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notification {
    #[serde(rename = "jsonrpc")]
    pub jsonrpc: String,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Notification {
    /// 构造通知。
    pub fn new(method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            method: method.into(),
            params: Some(params),
        }
    }
}

#[cfg(test)]
#[path = "envelope_tests.rs"]
mod tests;
