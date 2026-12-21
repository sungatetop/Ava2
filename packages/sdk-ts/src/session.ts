import type { HttpTransport } from './http.js';
import type {
  AnswerInput,
  ContentPart,
  PendingSet,
  RunResult,
  SessionInfo,
  SessionNotice,
  StoredRecord,
} from './types.js';

export interface SendOptions {
  /** true（默认）：阻塞至本轮收尾，返回 completed；false：入队即回。 */
  wait?: boolean;
  taskId?: string;
}

/** HTTP 模式下的会话句柄：发送/事件流/历史/待回填三件套/中断/压缩。 */
export class Session {
  constructor(
    private readonly http: HttpTransport,
    readonly id: string,
  ) {}

  info(): Promise<SessionInfo> {
    return this.http.request<SessionInfo>('GET', `/v1/sessions/${encodeURIComponent(this.id)}`);
  }

  /** durable 落盘历史（全量数组）。 */
  async messages(): Promise<StoredRecord[]> {
    const data = await this.http.request<unknown>('GET', `/v1/sessions/${encodeURIComponent(this.id)}/messages`);
    if (Array.isArray(data)) return data as StoredRecord[];
    const wrapper = data as { events?: unknown[] } | null;
    return (wrapper?.events ?? []) as StoredRecord[];
  }

  send(message: string | ContentPart[], opts: SendOptions = {}): Promise<RunResult> {
    const parts: ContentPart[] = typeof message === 'string' ? [{ kind: 'text', text: message }] : message;
    const body: Record<string, unknown> = { parts, wait: opts.wait ?? true };
    if (opts.taskId !== undefined) body.task_id = opts.taskId;
    return this.http.request<RunResult>('POST', `/v1/sessions/${encodeURIComponent(this.id)}/messages`, body);
  }

  /** SSE 事件流：snapshot → durable/live/待回填/turn_report → session_closed。signal 终止断流。 */
  async *events(signal?: AbortSignal): AsyncGenerator<SessionNotice> {
    for await (const frame of this.http.sse(`/v1/sessions/${encodeURIComponent(this.id)}/events`, signal)) {
      yield frame.data as SessionNotice;
    }
  }

  interrupt(): Promise<unknown> {
    return this.http.request('POST', `/v1/sessions/${encodeURIComponent(this.id)}/interrupt`);
  }

  compact(): Promise<unknown> {
    return this.http.request('POST', `/v1/sessions/${encodeURIComponent(this.id)}/compact`);
  }

  pending(): Promise<PendingSet> {
    return this.http.request<PendingSet>('GET', `/v1/sessions/${encodeURIComponent(this.id)}/pending`);
  }

  /** 审批回填：decision 取服务端约定值（如 approve / deny）。 */
  replyApproval(requestId: string, decision: string): Promise<unknown> {
    return this.http.request(
      'POST',
      `/v1/sessions/${encodeURIComponent(this.id)}/approvals/${encodeURIComponent(requestId)}`,
      { decision },
    );
  }

  /** plan 裁决回填：verdict 取服务端约定值（如 approve / reject）。 */
  replyPlanReview(requestId: string, verdict: string): Promise<unknown> {
    return this.http.request(
      'POST',
      `/v1/sessions/${encodeURIComponent(this.id)}/plan-reviews/${encodeURIComponent(requestId)}`,
      { verdict },
    );
  }

  /** 人工问答回填。 */
  replyQuestions(requestId: string, answers: AnswerInput[]): Promise<unknown> {
    return this.http.request(
      'POST',
      `/v1/sessions/${encodeURIComponent(this.id)}/questions/${encodeURIComponent(requestId)}`,
      { answers },
    );
  }
}
