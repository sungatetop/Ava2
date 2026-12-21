//! `/rpc/ws` WS mux 端到端冒烟：同一连接承载 unary 分派与会话通知。
//!
//! 覆盖：握手鉴权、请求帧 → 响应帧（成功 / 未知方法 / 非法 JSON）、
//! 订阅会话通知（`session_event` 关闭通知 + Close 帧）、未知会话的失败告知。

// 集成测试的装配辅助函数不在 `#[test]` 体内，`allow-expect-in-tests` 不覆盖，
// 这里按测试文件粒度放行（失败即断言失败）。
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

/// 测试用访问令牌。
const TOKEN: &str = "test-onion-token";

/// WS 连接类型。
type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// 子进程守卫：退出时 kill 并清理临时数据目录。
struct Server {
    child: Child,
    base: String,
    root: std::path::PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// 选一个空闲端口（bind 后立即释放）。
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

/// 启动服务并等待 `/healthz` 就绪。
async fn spawn_server(label: &str) -> Server {
    let root = std::env::temp_dir().join(format!("onion_rpc_ws_{label}_{}", std::process::id()));
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&workspace).expect("create temp workspace");
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_onion-server"))
        .arg("--port")
        .arg(port.to_string())
        .env("ONION_HOME", &root)
        .env("ONION_SERVER_WORKSPACE", &workspace)
        .env("ONION_SERVER_TOKEN", TOKEN)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn onion-server");
    let base = format!("http://127.0.0.1:{port}");
    let client = reqwest::Client::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(response) = client.get(format!("{base}/healthz")).send().await {
            if response.status() == reqwest::StatusCode::OK {
                break;
            }
        }
        assert!(Instant::now() < deadline, "onion-server 未在 30s 内就绪");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Server { child, base, root }
}

/// 连接 `/rpc/ws`（`query` 形如 `?session_id=xxx`，可为空）。
async fn connect(server: &Server, query: &str) -> Ws {
    let url = format!("{}/rpc/ws{query}", server.base.replace("http", "ws"));
    let mut request =
        tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(
            url.as_str(),
        )
        .expect("ws request");
    request
        .headers_mut()
        .insert("X-Onion-Token", TOKEN.parse().expect("header value"));
    let (ws, _) = tokio_tungstenite::connect_async(request)
        .await
        .expect("ws handshake");
    ws
}

/// 读下一帧（跳过 Ping / Pong / Binary），10s 超时。
async fn next_message(ws: &mut Ws) -> Message {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(10), ws.next())
            .await
            .expect("ws frame timeout")
            .expect("ws stream ended")
            .expect("ws frame error");
        match frame {
            Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_) => continue,
            other => return other,
        }
    }
}

/// 发一个请求帧并读回响应帧（会话通知帧跳过）。
async fn call(ws: &mut Ws, body: &str) -> Value {
    use futures_util::SinkExt;
    ws.send(Message::Text(body.into()))
        .await
        .expect("ws send request");
    loop {
        match next_message(ws).await {
            Message::Text(text) => {
                let value: Value = serde_json::from_str(&text).expect("json frame");
                // 通知帧只有 method，没有 result / error。
                if value.get("result").is_none() && value.get("error").is_none() {
                    continue;
                }
                return value;
            }
            Message::Close(_) => panic!("连接在收到响应前关闭"),
            _ => continue,
        }
    }
}

#[tokio::test]
async fn rpc_ws_mux_smoke() {
    let server = spawn_server("mux").await;
    let client = reqwest::Client::new();

    let created = client
        .post(format!("{}/v1/sessions", server.base))
        .header("X-Onion-Token", TOKEN)
        .json(&json!({ "id": "ws-mux" }))
        .send()
        .await
        .expect("create session");
    assert_eq!(created.status(), reqwest::StatusCode::CREATED);

    // ---- 无订阅连接：unary 分派。----
    let mut ws = connect(&server, "").await;
    let health = call(&mut ws, r#"{"jsonrpc":"2.0","id":"1","method":"health"}"#).await;
    assert_eq!(health["id"], "1");
    assert_eq!(health["result"]["status"], "ok");
    assert!(
        health["result"]["version"].as_str().is_some_and(|v| !v.is_empty()),
        "health 应带 version：{health}"
    );

    let unknown = call(&mut ws, r#"{"jsonrpc":"2.0","id":2,"method":"nope/nope"}"#).await;
    assert_eq!(unknown["id"], 2);
    assert_eq!(unknown["error"]["code"], onion_rpc::error::codes::METHOD_NOT_FOUND);

    let broken = call(&mut ws, "not json").await;
    assert!(broken["id"].is_null());
    assert_eq!(broken["error"]["code"], onion_rpc::error::codes::PARSE_ERROR);
    drop(ws);

    // ---- 未知会话：握手后经错误帧告知，连接仍可继续 unary。----
    let mut ws = connect(&server, "?session_id=missing").await;
    let missing = next_message(&mut ws).await;
    let missing_text = match missing {
        Message::Text(text) => text.to_string(),
        other => panic!("未知会话应先收错误帧，实际 {other:?}"),
    };
    let missing_value: Value = serde_json::from_str(&missing_text).expect("json frame");
    assert!(missing_value["id"].is_null());
    assert_eq!(
        missing_value["error"]["code"],
        onion_rpc::error::codes::SESSION_NOT_FOUND
    );
    let still_alive = call(&mut ws, r#"{"jsonrpc":"2.0","id":"3","method":"health"}"#).await;
    assert_eq!(still_alive["result"]["status"], "ok");
    drop(ws);

    // ---- 已订阅连接：首帧 session.snapshot，DELETE 后 session.closed + Close。----
    let mut ws = connect(&server, "?session_id=ws-mux").await;
    let first = next_message(&mut ws).await;
    let first_text = match first {
        Message::Text(text) => text.to_string(),
        other => panic!("订阅后首帧应为 session.snapshot，实际 {other:?}"),
    };
    assert!(
        first_text.contains(onion_rpc::method::notification::SESSION_SNAPSHOT),
        "首帧应为 session.snapshot：{first_text}"
    );
    assert!(
        first_text.contains("\"events\""),
        "快照应携带 events 数组：{first_text}"
    );

    let deleted = client
        .delete(format!("{}/v1/sessions/ws-mux", server.base))
        .header("X-Onion-Token", TOKEN)
        .send()
        .await
        .expect("delete session");
    assert_eq!(deleted.status(), reqwest::StatusCode::NO_CONTENT);

    let mut closed_seen = false;
    let mut close_seen = false;
    for _ in 0..64 {
        match next_message(&mut ws).await {
            Message::Text(text) => {
                if text.contains(onion_rpc::method::notification::SESSION_CLOSED) {
                    assert!(
                        text.contains("\"reason\""),
                        "关闭通知应携带 reason：{text}"
                    );
                    closed_seen = true;
                }
            }
            Message::Close(_) => {
                close_seen = true;
                break;
            }
            _ => continue,
        }
    }
    assert!(closed_seen, "应收到会话关闭通知");
    assert!(close_seen, "关闭通知后应收到 Close 帧");
}
