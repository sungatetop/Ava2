import { spawn, type ChildProcess } from 'node:child_process';
import { createInterface } from 'node:readline';
import { OnionError } from './errors.js';

export interface StdioTransportOptions {
  /** 边车可执行文件路径（如 onion-server.exe），args 配合 `['--stdio', 'sdk']`。 */
  executable: string;
  args?: string[];
  cwd?: string;
  /** 追加到 process.env 之上的环境变量（如 ONION_HOME）。 */
  env?: Record<string, string>;
  /** 单请求默认超时（毫秒），默认 30000；长调用（session/wait）在 call 时覆盖。 */
  requestTimeoutMs?: number;
  /** 关闭梯队：shutdown 后等待退出的宽限（毫秒），默认 3000。 */
  exitGraceMs?: number;
}

export interface RpcNotificationFrame {
  jsonrpc: '2.0';
  method: string;
  params?: unknown;
}

interface PendingEntry {
  resolve: (value: unknown) => void;
  reject: (e: Error) => void;
  timer: NodeJS.Timeout;
}

/**
 * 托管 stdio JSON-RPC 2.0 传输（NDJSON 行帧，与 onion-server sdk_wire / onion-sdk-client 同协议）：
 * id 对账请求响应、通知多播（订阅点起、无重放）、stderr 环形留尾、关闭梯队 shutdown→宽限→kill。
 */
export class StdioTransport {
  readonly executable: string;
  private child: ChildProcess;
  private readonly pending = new Map<number, PendingEntry>();
  private nextId = 1;
  private readonly consumers: Array<{
    queue: RpcNotificationFrame[];
    wake: (() => void) | null;
  }> = [];
  private stderrChunks: string[] = [];
  private stderrBytes = 0;
  private closed = false;
  exitCode: number | null = null;
  exited = false;
  private readonly requestTimeoutMs: number;
  private readonly exitGraceMs: number;
  private exitWaiters: Array<(code: number) => void> = [];

  constructor(opts: StdioTransportOptions) {
    this.executable = opts.executable;
    this.requestTimeoutMs = opts.requestTimeoutMs ?? 30000;
    this.exitGraceMs = opts.exitGraceMs ?? 3000;
    this.child = spawn(opts.executable, opts.args ?? [], {
      cwd: opts.cwd,
      env: { ...process.env, ...opts.env },
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
    });
    const rl = createInterface({ input: this.child.stdout! });
    rl.on('line', (line) => this.handleLine(line));
    this.child.stderr!.on('data', (chunk: Buffer) => {
      this.stderrChunks.push(chunk.toString('utf8'));
      this.stderrBytes += chunk.length;
      while (this.stderrBytes > 4000 && this.stderrChunks.length > 1) {
        const head = this.stderrChunks[0];
        this.stderrBytes -= Buffer.byteLength(head);
        this.stderrChunks.shift();
      }
    });
    this.child.on('error', (err) => {
      this.failAll(new OnionError('unavailable', `子进程错误: ${err.message}（${this.stderrTail()}）`, { cause: err }));
    });
    this.child.on('exit', (code) => {
      this.exitCode = code;
      this.exited = true;
      for (const w of this.exitWaiters.splice(0)) w(code ?? -1);
      this.failAll(new OnionError('unavailable', `stdio 子进程已退出（code=${code}）${this.stderrTail()}`));
    });
  }

  private handleLine(line: string): void {
    const trimmed = line.trim();
    if (!trimmed) return;
    let msg: Record<string, unknown>;
    try {
      msg = JSON.parse(trimmed) as Record<string, unknown>;
    } catch {
      return; // 非协议行（调试输出等）忽略
    }
    if (typeof msg.method === 'string' && msg.id == null) {
      const notif: RpcNotificationFrame = {
        jsonrpc: '2.0',
        method: msg.method,
        params: msg.params,
      };
      for (const c of this.consumers) {
        c.queue.push(notif);
        c.wake?.();
      }
      return;
    }
    if (msg.id != null) {
      const entry = this.pending.get(msg.id as number);
      if (!entry) return;
      this.pending.delete(msg.id as number);
      clearTimeout(entry.timer);
      const err = msg.error as { code?: number; message?: string; data?: unknown } | undefined;
      if (err) entry.reject(OnionError.rpc(err.code ?? -32603, err.message ?? '未知 RPC 错误', err.data));
      else entry.resolve(msg.result);
    }
  }

  private stderrTail(): string {
    const tail = this.stderrChunks.join('').trim();
    return tail ? `；stderr 尾部: ${tail.slice(-400)}` : '';
  }

  private failAll(error: Error): void {
    const entries = [...this.pending.values()];
    this.pending.clear();
    for (const entry of entries) {
      clearTimeout(entry.timer);
      entry.reject(error);
    }
    for (const c of this.consumers) c.wake?.();
  }

  call<T = unknown>(method: string, params?: unknown, timeoutMs?: number): Promise<T> {
    if (this.exited || this.closed) {
      return Promise.reject(new OnionError('unavailable', `stdio 已关闭，无法调用 ${method}`));
    }
    const id = this.nextId++;
    const timeout = timeoutMs ?? this.requestTimeoutMs;
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new OnionError('timeout', `请求超时：${method}（${timeout}ms）`));
      }, timeout);
      this.pending.set(id, {
        resolve: (v) => resolve(v as T),
        reject,
        timer,
      });
      const frame = JSON.stringify({ jsonrpc: '2.0', id, method, params: params ?? {} });
      this.child.stdin!.write(frame + '\n', (err) => {
        if (err) {
          clearTimeout(timer);
          this.pending.delete(id);
          reject(new OnionError('unavailable', `写入 stdin 失败: ${err.message}`));
        }
      });
    });
  }

  /**
   * 通知流（AsyncGenerator）：从订阅点起消费，通知无重放。
   * 生成器内不吞错误；进程退出后排空余量并结束。
   */
  async *notifications(): AsyncGenerator<RpcNotificationFrame> {
    const consumer = { queue: [] as RpcNotificationFrame[], wake: null as (() => void) | null };
    this.consumers.push(consumer);
    try {
      while (!this.exited && !this.closed) {
        while (consumer.queue.length > 0) {
          yield consumer.queue.shift()!;
        }
        if (this.exited || this.closed) break;
        await new Promise<void>((r) => {
          consumer.wake = r;
        });
        consumer.wake = null;
      }
      while (consumer.queue.length > 0) {
        yield consumer.queue.shift()!;
      }
    } finally {
      const i = this.consumers.indexOf(consumer);
      if (i !== -1) this.consumers.splice(i, 1);
    }
  }

  stderr(): string {
    return this.stderrChunks.join('');
  }

  /** 关闭梯队：shutdown 请求 → stdin EOF → 等待宽限 → SIGTERM → SIGKILL。返回退出码。 */
  async close(): Promise<number> {
    if (this.exited) return this.exitCode ?? 0;
    this.closed = true;
    try {
      this.child.stdin!.write(JSON.stringify({ jsonrpc: '2.0', id: this.nextId++, method: 'shutdown', params: {} }) + '\n');
    } catch {
      // 写失败不阻塞关闭梯队
    }
    try {
      this.child.stdin!.end();
    } catch {
      // 忽略
    }
    return await new Promise<number>((resolve) => {
      if (this.exited) {
        resolve(this.exitCode ?? 0);
        return;
      }
      let settled = false;
      const settle = (code: number) => {
        if (settled) return;
        settled = true;
        clearTimeout(graceTimer);
        resolve(code);
      };
      const graceTimer = setTimeout(() => {
        try {
          this.child.kill('SIGTERM');
        } catch {
          // 忽略
        }
        setTimeout(() => {
          try {
            this.child.kill('SIGKILL');
          } catch {
            // 忽略
          }
        }, 1000).unref?.();
      }, this.exitGraceMs);
      this.exitWaiters.push((code) => settle(code));
      this.child.once('exit', (code) => settle(code ?? -1));
    });
  }
}
