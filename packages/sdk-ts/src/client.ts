import { OnionError } from './errors.js';
import { resolveServerExecutable } from './executable.js';
import { HttpTransport, type HttpTransportOptions } from './http.js';
import { Session } from './session.js';
import {
  StdioTransport,
  type RpcNotificationFrame,
  type StdioTransportOptions,
} from './stdio.js';
import { randomUUID } from 'node:crypto';
import type {
  AgentDescriptor,
  AppInfo,
  CreateSessionOptions,
  SessionInfo,
} from './types.js';

export interface OnionConnectOptions extends HttpTransportOptions {
  /** 连接后立即 GET /v1/meta 校验可达（默认 true）。 */
  verify?: boolean;
}

export interface OnionStartOptions extends Omit<StdioTransportOptions, 'executable'> {
  /**
   * 边车可执行文件路径；缺省按解析链自动定位：
   * `ONION_SERVER_EXE` → npm 平台子包（@ava-ai/onion-server-<platform>-<arch>）→ 报错指引。
   */
  executable?: string;
  /** initialize 参数（cwd 作为懒建会话的工作目录）。 */
  initializeParams?: { cwd?: string };
  /** stdio 会话 id（缺省自动生成；session/prompt 以此懒建会话）。 */
  sessionId?: string;
}

export interface StdioEventNotice {
  kind: 'event';
  sessionId: string;
  event: unknown;
}

export interface StdioStatusNotice {
  kind: 'status';
  sessionId: string;
  status: string;
}

/**
 * ava2 边车 SDK 门面（双传输单门面）：
 * - {@link Onion.connect}：HTTP REST 模式，连已运行边车（默认 http://127.0.0.1:9800）；
 * - {@link Onion.start}：托管 stdio 模式，spawn `onion-server --stdio sdk` 并 initialize 握手。
 * HTTP 面方法在 stdio 模式下抛 unsupported；stdio 面方法在 HTTP 模式下同理。
 */
export class Onion {
  readonly mode: 'http' | 'stdio';
  private readonly http?: HttpTransport;
  private readonly stdio?: StdioTransport;

  /** stdio 模式：initialize 握手结果原样保留（键名以线上为准）。 */
  initializeResult: Record<string, unknown>;

  private constructor(http?: HttpTransport, stdio?: StdioTransport, sessionId?: string) {
    this.http = http;
    this.stdio = stdio;
    this.mode = http ? 'http' : 'stdio';
    this.initializeResult = {};
    this._sessionId = sessionId ?? randomUUID();
  }

  /** stdio 模式会话 id（prompt 懒建即用此 id）。 */
  readonly _sessionId: string;

  static async connect(opts: OnionConnectOptions = {}): Promise<Onion> {
    const http = new HttpTransport(opts);
    const onion = new Onion(http, undefined);
    if (opts.verify !== false) await onion.meta();
    return onion;
  }

  static async start(opts: OnionStartOptions): Promise<Onion> {
    const executable = opts.executable ?? resolveServerExecutable({ env: opts.env ? { ...process.env, ...opts.env } : process.env });
    const stdio = new StdioTransport({ ...opts, executable });
    const onion = new Onion(undefined, stdio, opts.sessionId);
    try {
      onion.initializeResult = (await stdio.call<Record<string, unknown>>(
        'initialize',
        opts.initializeParams ?? {},
      )) as Record<string, unknown>;
    } catch (e) {
      await stdio.close().catch(() => {});
      throw e;
    }
    return onion;
  }

  /** stdio：关闭梯队（shutdown→EOF→kill），返回退出码；HTTP：无操作，返回 0。 */
  async close(): Promise<number> {
    if (this.stdio) return this.stdio.close();
    return 0;
  }

  // ────────────────────────────── HTTP 面 ──────────────────────────────

  private requireHttp(): HttpTransport {
    if (!this.http) {
      throw new OnionError('invalid-input', `当前为 stdio 模式，不支持 HTTP 面方法`);
    }
    return this.http;
  }

  /** 能力元信息（providers/agents 计数等）。 */
  meta(): Promise<Record<string, unknown>> {
    return this.requireHttp().request('GET', '/v1/meta');
  }

  /** 健康检查（纯文本 ok）。 */
  async health(): Promise<string> {
    const text = await this.requireHttp().request<string>('GET', '/healthz');
    return typeof text === 'string' ? text.trim() : String(text);
  }

  async agents(): Promise<AgentDescriptor[]> {
    const data = await this.requireHttp().request<unknown>('GET', '/v1/agents');
    return unwrapArray<AgentDescriptor>(data, 'agents');
  }

  async listSessions(): Promise<SessionInfo[]> {
    const data = await this.requireHttp().request<unknown>('GET', '/v1/sessions');
    return unwrapArray<SessionInfo>(data, 'sessions');
  }

  async createSession(opts: CreateSessionOptions = {}): Promise<SessionInfo> {
    const data = await this.requireHttp().request<Record<string, unknown>>('POST', '/v1/sessions', opts);
    const info = (data?.session ?? data) as SessionInfo;
    if (!info || typeof info.id !== 'string') {
      throw new OnionError('protocol', `createSession 响应缺少 id 字段: ${JSON.stringify(data).slice(0, 200)}`);
    }
    return info;
  }

  session(id: string): Session {
    return new Session(this.requireHttp(), id);
  }

  async listApps(): Promise<AppInfo[]> {
    const data = await this.requireHttp().request<unknown>('GET', '/v1/apps');
    return unwrapArray<AppInfo>(data, 'apps');
  }

  installApp(params: { path: string; overwrite?: boolean }): Promise<unknown> {
    return this.requireHttp().request('POST', '/v1/apps/install', params);
  }

  setAppEnabled(id: string, enabled: boolean): Promise<unknown> {
    return this.requireHttp().request('POST', `/v1/apps/${encodeURIComponent(id)}/enabled`, { enabled });
  }

  removeApp(id: string): Promise<unknown> {
    return this.requireHttp().request('DELETE', `/v1/apps/${encodeURIComponent(id)}`);
  }

  // ────────────────────────────── stdio 面 ──────────────────────────────

  private requireStdio(): StdioTransport {
    if (!this.stdio) {
      throw new OnionError('invalid-input', `当前为 HTTP 模式，不支持 stdio 面方法（请用 Onion.start）`);
    }
    return this.stdio;
  }

  /** stdio 会话 id。 */
  get sessionId(): string {
    return this._sessionId;
  }

  /**
   * 投递消息（回执式，不等待轮次）：session/prompt {sessionId, contentBlocks} → {messageId}。
   * 实际进展经 events() 的 session.event 通知流式回推。
   */
  async prompt(message: string): Promise<string> {
    const result = (await this.requireStdio().call<Record<string, unknown>>('session/prompt', {
      sessionId: this._sessionId,
      contentBlocks: [{ type: 'text', text: message }],
    })) as Record<string, unknown>;
    const id = result?.['messageId'];
    return typeof id === 'string' ? id : '';
  }

  /** 等待当前轮收尾（session/wait 阻塞至空闲）；timeoutMs 作请求超时。 */
  async waitIdle(timeoutMs?: number): Promise<void> {
    await this.requireStdio().call('session/wait', { sessionId: this._sessionId }, timeoutMs);
  }

  /** 懒建会话的工作目录。 */
  async workingDirectory(): Promise<string> {
    const result = (await this.requireStdio().call<Record<string, unknown>>(
      'session/working-directory/get',
      { sessionId: this._sessionId },
    )) as Record<string, unknown>;
    return typeof result?.['cwd'] === 'string' ? (result['cwd'] as string) : '';
  }

  /** 原始通知流（session.event / session.status 等）。 */
  notifications(): AsyncGenerator<RpcNotificationFrame> {
    return this.requireStdio().notifications();
  }

  /** session.event / session.status 通知投影（按 kind 区分）。 */
  async *events(): AsyncGenerator<StdioEventNotice | StdioStatusNotice> {
    for await (const notif of this.requireStdio().notifications()) {
      const params = (notif.params ?? {}) as Record<string, unknown>;
      const sessionId = (params['sessionId'] ?? params['session_id']) as string | undefined;
      if (notif.method === 'session.event') {
        yield { kind: 'event', sessionId: sessionId ?? '', event: params['event'] };
      } else if (notif.method === 'session.status') {
        yield { kind: 'status', sessionId: sessionId ?? '', status: String(params['status'] ?? '') };
      }
      // 其他通知（未来扩展）不投影，经 notifications() 原样可得
    }
  }

  /** stdio 子进程 stderr 留尾（诊断用）。 */
  stdioStderr(): string {
    return this.stdio?.stderr() ?? '';
  }
}

/** 容器解包：{key: [...]} 或裸数组，皆可。 */
function unwrapArray<T>(data: unknown, key: string): T[] {
  if (Array.isArray(data)) return data as T[];
  const wrapper = data as Record<string, unknown> | null;
  const arr = wrapper?.[key];
  return Array.isArray(arr) ? (arr as T[]) : [];
}
