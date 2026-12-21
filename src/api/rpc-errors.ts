// JSON-RPC 2.0 错误码闭集 + 前端错误类型。
// 与 crates/onion-rpc/src/error.rs 的 codes 模块一一对应，禁止在此新增服务端未定义的码。

/** 标准错误码（JSON-RPC 2.0 规范）。 */
export const RPC_CODES = {
  PARSE_ERROR: -32700,
  INVALID_REQUEST: -32600,
  METHOD_NOT_FOUND: -32601,
  INVALID_PARAMS: -32602,
  INTERNAL_ERROR: -32603,
  BUSINESS_ERROR: -32000,
  SESSION_NOT_FOUND: -32001,
  APPROVAL_REJECTED: -32002,
  TURN_TIMEOUT: -32003,
  SHUTTING_DOWN: -32004,
  CONFLICT: -32005,
} as const;

/** 服务端错误对象（JSON-RPC `error` 字段）。 */
export interface RpcErrorPayload {
  code: number;
  message: string;
  data?: unknown;
}

/** RPC 调用失败：保留协议错误码与结构化 data，供调用方按码分支。 */
export class RpcCallError extends Error {
  readonly code: number;
  readonly data: unknown;
  readonly method: string;

  constructor(method: string, payload: RpcErrorPayload) {
    super(`[${payload.code}] ${payload.message}`);
    this.name = "RpcCallError";
    this.code = payload.code;
    this.data = payload.data;
    this.method = method;
  }

  /** 是否为「会话不存在」（REST 404 的 RPC 等价物）。 */
  get isSessionNotFound(): boolean {
    return this.code === RPC_CODES.SESSION_NOT_FOUND;
  }
}

/** 传输层失败（网络中断 / 非 2xx / 响应体非法），非协议错误。 */
export class RpcTransportError extends Error {
  readonly status?: number;

  constructor(message: string, status?: number) {
    super(message);
    this.name = "RpcTransportError";
    this.status = status;
  }
}
