// RPC 传输层（唯一直接使用 fetch / WebSocket 的位置）。
//
// 两个通道：
// - unary：`POST /rpc`，一请求一响应（JSON-RPC 2.0 信封）；
// - 通知：`GET /rpc/ws?session_id=...`，每会话一条 WS mux 连接，引用归零即关闭。
//
// 上层（src/host/agent.ts）只做「参数整形 → call() → 结果整形」，不感知传输。
// 协议契约见 crates/onion-rpc（信封 / 错误码 / 通知方法名）。

import { RpcCallError, RpcTransportError, type RpcErrorPayload } from "./rpc-errors";

/** 后端基址（boot 时由 loader 经 env.resolveBackendBase 校准）。 */
let base = "http://127.0.0.1:9800";

/** 可选访问令牌（`ONION_SERVER_TOKEN`；空 = 服务端未启用鉴权）。 */
let token: string | undefined;

/** 设置后端基址（去掉尾部斜杠）。 */
export function setRpcBase(value: string): void {
  base = value.replace(/\/$/, "");
}

/** 读取当前后端基址。 */
export function getRpcBase(): string {
  return base;
}

/** 设置访问令牌（服务端启用 `ONION_SERVER_TOKEN` 时必填）。 */
export function setRpcToken(value: string | undefined): void {
  token = value;
}

/** 请求头：令牌存在时带 `X-Onion-Token`（与 REST 面同一信任域）。 */
function headers(): Record<string, string> {
  const out: Record<string, string> = { "content-type": "application/json" };
  if (token) out["X-Onion-Token"] = token;
  return out;
}

/** 单调递增的请求 id（同一进程内唯一即可，服务端只做回显）。 */
let nextId = 1;

/** 服务端响应帧（只取本层关心的字段）。 */
interface ResponseFrame {
  id?: unknown;
  result?: unknown;
  error?: RpcErrorPayload;
}

/**
 * unary 调用：`POST /rpc`。
 *
 * 成功返回 `result`；协议错误抛 [`RpcCallError`]（带 code / data），
 * 传输失败抛 [`RpcTransportError`]。
 */
export async function call<T>(method: string, params?: unknown): Promise<T> {
  const id = nextId++;
  let response: Response;
  try {
    response = await fetch(`${base}/rpc`, {
      method: "POST",
      headers: headers(),
      body: JSON.stringify({ jsonrpc: "2.0", id, method, params: params ?? {} }),
    });
  } catch (e) {
    throw new RpcTransportError(e instanceof Error ? e.message : String(e));
  }
  if (!response.ok) {
    throw new RpcTransportError(`HTTP ${response.status}`, response.status);
  }
  let frame: ResponseFrame;
  try {
    frame = (await response.json()) as ResponseFrame;
  } catch (e) {
    throw new RpcTransportError(`响应体非法：${e instanceof Error ? e.message : String(e)}`);
  }
  if (frame.error) throw new RpcCallError(method, frame.error);
  return frame.result as T;
}

/** 服务端通知帧（JSON-RPC notification：有 method 无 id）。 */
export interface RpcNotification {
  method: string;
  params: Record<string, unknown>;
}

/** 订阅句柄。 */
export interface RpcSubscription {
  dispose(): void;
}

/** 每会话一条 WS mux 连接：首个订阅者建立，最后一个退订者关闭。 */
interface SessionConn {
  ws: WebSocket;
  listeners: Set<(n: RpcNotification) => void>;
}

const conns = new Map<string, SessionConn>();

/** 取（或建立）会话连接。 */
function connFor(sessionId: string): SessionConn {
  const existing = conns.get(sessionId);
  if (existing) return existing;
  const wsBase = base.replace(/^http/, "ws");
  const ws = new WebSocket(`${wsBase}/rpc/ws?session_id=${encodeURIComponent(sessionId)}`);
  const conn: SessionConn = { ws, listeners: new Set() };
  ws.onmessage = (ev) => {
    let frame: { method?: unknown; params?: unknown; id?: unknown };
    try {
      frame = JSON.parse(ev.data as string) as typeof frame;
    } catch {
      return; // 非 JSON 帧忽略
    }
    // 只分发通知帧（有 method 无 id）；响应帧（有 id）本层不消费。
    if (typeof frame.method !== "string" || frame.id !== undefined) return;
    const notification: RpcNotification = {
      method: frame.method,
      params: (frame.params ?? {}) as Record<string, unknown>,
    };
    conn.listeners.forEach((fn) => fn(notification));
  };
  ws.onclose = () => conns.delete(sessionId);
  conns.set(sessionId, conn);
  return conn;
}

/**
 * 订阅会话通知：每会话一条 WS mux 连接，引用归零即关闭。
 *
 * 连接建立后服务端先下发 `session.snapshot`（全量历史 + 就绪信号），
 * 随后逐条推送 `session.event` / `session.turn_report` / `session.closed` 等。
 */
export function subscribe(
  sessionId: string,
  fn: (n: RpcNotification) => void,
): RpcSubscription {
  const conn = connFor(sessionId);
  conn.listeners.add(fn);
  return {
    dispose: () => {
      conn.listeners.delete(fn);
      if (conn.listeners.size === 0) {
        conns.delete(sessionId);
        if (conn.ws.readyState === WebSocket.OPEN || conn.ws.readyState === WebSocket.CONNECTING) {
          conn.ws.close();
        }
      }
    },
  };
}
