//! `transport::stdio` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用内存字节流验证帧解析、响应写回、通知外发与错误处理。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use super::serve_io;
use crate::dispatch::{BoxFuture, Dispatcher, SessionOps};
use crate::error::{codes, RpcError};
use crate::method;

/// 假分派器：`echo` 回显参数，其余走 method_not_found。
struct EchoDispatcher;

impl Dispatcher for EchoDispatcher {
    fn dispatch(&self, method_name: &str, params: Value) -> BoxFuture<Result<Value, RpcError>> {
        let method_name = method_name.to_string();
        Box::pin(async move {
            match method_name.as_str() {
                "echo" => Ok(params),
                other => Err(RpcError::method_not_found(other)),
            }
        })
    }
}

/// 跑一次 stdio 会话：写入 `input`，返回 stdout 全部行。
async fn run(input: &str) -> Vec<Value> {
    let (mut client_writer, server_reader) = tokio::io::duplex(8192);
    let (server_writer, client_reader) = tokio::io::duplex(8192);
    let (_tx, mut outbound) = tokio::sync::mpsc::unbounded_channel();
    let dispatcher: Arc<dyn Dispatcher> = Arc::new(EchoDispatcher);

    let server = tokio::spawn(async move {
        serve_io(dispatcher, server_reader, server_writer, &mut outbound).await
    });
    client_writer.write_all(input.as_bytes()).await.expect("write input");
    client_writer.shutdown().await.expect("shutdown input");
    server.await.expect("server task").expect("serve ok");

    let mut reader = tokio::io::BufReader::new(client_reader);
    let mut lines = Vec::new();
    use tokio::io::AsyncBufReadExt;
    let mut line = String::new();
    loop {
        line.clear();
        match lines_next(&mut reader, &mut line).await {
            Some(()) => lines.push(serde_json::from_str(&line).expect("json line")),
            None => break,
        }
    }
    lines
}

async fn lines_next<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut tokio::io::BufReader<R>,
    line: &mut String,
) -> Option<()> {
    use tokio::io::AsyncBufReadExt;
    match reader.read_line(line).await {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(()),
    }
}

#[tokio::test]
async fn request_gets_success_response() {
    let lines = run("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"echo\",\"params\":{\"x\":1}}\n").await;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["x"], 1);
    assert!(lines[0].get("error").is_none());
}

#[tokio::test]
async fn unknown_method_gets_error_response() {
    let lines = run("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"nope\"}\n").await;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["error"]["code"], codes::METHOD_NOT_FOUND);
}

#[tokio::test]
async fn malformed_json_gets_parse_error() {
    let lines = run("not json\n").await;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["error"]["code"], codes::PARSE_ERROR);
}

#[tokio::test]
async fn blank_and_comment_lines_are_ignored() {
    let lines = run("\n# comment\n{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"echo\"}\n").await;
    assert_eq!(lines.len(), 1, "only the real request produces a response");
    assert_eq!(lines[0]["id"], 3);
}

#[tokio::test]
async fn multiple_requests_are_answered_in_order() {
    let input = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"echo\"}\n\
                 {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"echo\"}\n";
    let lines = run(input).await;
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[1]["id"], 2);
}

#[tokio::test]
async fn client_notification_is_rejected() {
    let lines = run("{\"jsonrpc\":\"2.0\",\"method\":\"echo\"}\n").await;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["error"]["code"], codes::INVALID_REQUEST);
}

#[tokio::test]
async fn outbound_notification_is_written() {
    let (mut client_writer, server_reader) = tokio::io::duplex(8192);
    let (server_writer, client_reader) = tokio::io::duplex(8192);
    let (tx, mut outbound) = tokio::sync::mpsc::unbounded_channel();
    let dispatcher: Arc<dyn Dispatcher> = Arc::new(EchoDispatcher);

    let server = tokio::spawn(async move {
        serve_io(dispatcher, server_reader, server_writer, &mut outbound).await
    });
    // 先发一条通知，再关闭输入。
    tx.send(crate::notify::session_status("s1", true, 1)).expect("send notification");
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    client_writer.shutdown().await.expect("shutdown");
    server.await.expect("server task").expect("serve ok");

    let mut reader = tokio::io::BufReader::new(client_reader);
    let mut line = String::new();
    lines_next(&mut reader, &mut line).await.expect("one line");
    let value: Value = serde_json::from_str(&line).expect("json");
    assert_eq!(value["method"], method::notification::SESSION_STATUS);
    assert!(value.get("id").is_none(), "notification must not carry id");
}

/// 编译期确认 `SessionOps` 默认实现返回 method_not_found（供应用层按需覆写）。
#[tokio::test]
async fn default_session_ops_returns_method_not_found() {
    struct EmptyOps;
    impl SessionOps for EmptyOps {}

    let error = EmptyOps.create(json!({})).await.expect_err("default unimplemented");
    assert_eq!(error.code, codes::METHOD_NOT_FOUND);
}