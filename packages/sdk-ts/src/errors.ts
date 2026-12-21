/** 结构化错误分级（对齐 openworker HarnessError 思路：码可编程消费，消息仅给人看）。 */
export type OnionErrorCode =
  | 'invalid-input'
  | 'not-found'
  | 'unavailable'
  | 'timeout'
  | 'protocol'
  | 'server';

export interface OnionErrorOptions {
  status?: number;
  detail?: unknown;
  cause?: unknown;
}

export class OnionError extends Error {
  readonly code: OnionErrorCode;
  readonly status?: number;
  readonly detail?: unknown;

  constructor(code: OnionErrorCode, message: string, opts: OnionErrorOptions = {}) {
    super(message);
    this.name = 'OnionError';
    this.code = code;
    if (opts.status !== undefined) this.status = opts.status;
    if (opts.detail !== undefined) this.detail = opts.detail;
    if (opts.cause !== undefined) this.cause = opts.cause;
  }

  /** HTTP 非 2xx 响应归一：尽力解析 {error:{code,message}} / {message} 形状。 */
  static fromHttp(status: number, bodyText: string): OnionError {
    let message = `HTTP ${status}`;
    let serverCode: unknown;
    let detail: unknown = undefined;
    const text = bodyText.trim();
    if (text) {
      try {
        const parsed = JSON.parse(text) as Record<string, unknown>;
        detail = parsed;
        const err = parsed.error as Record<string, unknown> | undefined;
        if (err && typeof err.message === 'string') {
          message = err.message;
          serverCode = err.code;
        } else if (typeof parsed.message === 'string') {
          message = parsed.message;
        } else if (typeof parsed.error === 'string') {
          message = parsed.error;
        } else {
          message = text.length > 200 ? text.slice(0, 200) + '…' : text;
        }
      } catch {
        message = text.length > 200 ? text.slice(0, 200) + '…' : text;
      }
    }
    return new OnionError(mapHttpStatus(status, serverCode), message, { status, detail });
  }

  /** JSON-RPC error 对象归一（stdio 面）。 */
  static rpc(code: number, message: string, data?: unknown): OnionError {
    let mapped: OnionErrorCode = 'server';
    if (code === -32602 || code === -32600) mapped = 'invalid-input';
    else if (code === -32700 || code === -32601) mapped = 'protocol';
    else if (code === -32603) mapped = 'server';
    return new OnionError(mapped, message, { detail: data });
  }
}

function mapHttpStatus(status: number, serverCode: unknown): OnionErrorCode {
  if (serverCode === 'invalid-input') return 'invalid-input';
  switch (status) {
    case 400:
    case 405:
    case 415:
    case 422:
      return 'invalid-input';
    case 404:
      return 'not-found';
    case 408:
      return 'timeout';
    case 503:
    case 502:
      return 'unavailable';
    default:
      return 'server';
  }
}

export function isOnionError(e: unknown): e is OnionError {
  return e instanceof OnionError;
}
