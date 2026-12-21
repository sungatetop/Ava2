import { OnionError } from './errors.js';
import { SseParser } from './sse.js';

export interface HttpTransportOptions {
  baseUrl?: string;
  headers?: Record<string, string>;
  fetchImpl?: typeof fetch;
}

export interface SseMessage {
  event: string;
  data: unknown;
}

/** HTTP REST 传输：JSON 请求封装 + SSE 流解析 + 错误归一。 */
export class HttpTransport {
  readonly baseUrl: string;
  private readonly headers: Record<string, string>;
  private readonly fetchImpl: typeof fetch;

  constructor(opts: HttpTransportOptions = {}) {
    this.baseUrl = (opts.baseUrl ?? 'http://127.0.0.1:9800').replace(/\/+$/, '');
    this.headers = { 'content-type': 'application/json', ...opts.headers };
    this.fetchImpl = opts.fetchImpl ?? fetch;
  }

  async request<T>(method: 'GET' | 'POST' | 'PUT' | 'DELETE', path: string, body?: unknown): Promise<T> {
    let res: Response;
    try {
      res = await this.fetchImpl(this.baseUrl + path, {
        method,
        headers: this.headers,
        body: body === undefined ? undefined : JSON.stringify(body),
      });
    } catch (cause) {
      throw new OnionError('unavailable', `请求失败（${method} ${path}）: ${String(cause)}`, { cause });
    }
    const text = await res.text();
    if (!res.ok) throw OnionError.fromHttp(res.status, text);
    if (!text) return undefined as T;
    try {
      return JSON.parse(text) as T;
    } catch {
      return text as unknown as T; // healthz 等纯文本端点
    }
  }

  /** SSE 流 → {event, data(JSON)} 异步序列；断流由 AbortSignal 或服务端关闭终止。 */
  async *sse(path: string, signal?: AbortSignal): AsyncGenerator<SseMessage> {
    let res: Response;
    try {
      res = await this.fetchImpl(this.baseUrl + path, {
        headers: { ...this.headers, accept: 'text/event-stream' },
        signal,
      });
    } catch (cause) {
      throw new OnionError('unavailable', `SSE 连接失败（${path}）: ${String(cause)}`, { cause });
    }
    if (!res.ok || !res.body) throw OnionError.fromHttp(res.status, await res.text().catch(() => ''));
    const parser = new SseParser();
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        for (const frame of parser.push(decoder.decode(value, { stream: true }))) {
          const text = frame.data.join('\n');
          let parsed: unknown;
          try {
            parsed = JSON.parse(text);
          } catch {
            parsed = text;
          }
          yield { event: frame.event, data: parsed };
        }
      }
    } finally {
      reader.releaseLock();
    }
  }
}
