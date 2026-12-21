/**
 * wire 镜像类型：与边车 serde 序列化 1:1（snake_case / camelCase 以线上实测为准），
 * 不做改名转换——与 Rust 侧 onion-sdk-client 同口径，杜绝双源漂移。
 * 带索引签名的接口表示「已知关键字段 + 透传余量」，服务端加字段不破坏消费方。
 */

// ────────────────────────────── REST 面 ──────────────────────────────

/** 消息内容块（POST /v1/sessions/{id}/messages 的 parts 元素）。 */
export interface ContentPart {
  kind: 'text' | 'file' | 'data';
  text?: string;
  file?: string;
  data?: unknown;
  name?: string;
}

/** 会话信息（POST /v1/sessions 响应 / 会话列表元素）。 */
export interface SessionInfo {
  id: string;
  agent: string;
  interactive: boolean;
  busy: boolean;
  working_dir: string;
  root: string;
  model: string;
  approval_preset: string;
  created_at_ms: number;
  event_count: number;
  context_tokens: number;
  context_window_tokens: number;
  [key: string]: unknown;
}

export interface CreateSessionOptions {
  id?: string;
  agent?: string;
  interactive?: boolean;
  cwd?: string;
}

/** 发送消息回执（wait:true 时 completed 表示轮次已收尾）。 */
export interface RunResult {
  sessionId: string;
  taskId: string;
  completed: boolean;
  [key: string]: unknown;
}

export interface AgentDescriptor {
  name: string;
  [key: string]: unknown;
}

export interface AppInfo {
  /** 清单位置取 manifest.id（服务端 AppEntry 仅含 manifest/enabled/installed_at_ms）。 */
  id?: string;
  manifest: Record<string, unknown>;
  enabled?: boolean;
  installed_at_ms?: number;
  [key: string]: unknown;
}

// ────────────────────────────── 事件面 ──────────────────────────────

/**
 * 引擎 durable 事件标签（onion::session::SessionEvent，serde tag=type snake_case）。
 * 完整字段经索引签名透传；SDK 不重复定义服务端事件结构。
 */
export const SESSION_EVENT_TAGS = [
  'session_started',
  'turn_start',
  'system_message',
  'user_message',
  'assistant_message',
  'assistant_attempt',
  'tool_call',
  'tool_result',
  'step_start',
  'step_end',
  'turn_end',
  'session_end',
  'compaction_start',
  'compaction_summary',
  'compaction_end',
  'compaction_pruned',
  'hook_invoked',
  'hook_result',
  'workspace_instructions',
  'workspace_changed',
  'goal_change',
  'plan_mode',
  'plan_wanted',
  'plan_run_done',
  'approval_audited',
  'subagent_descriptor',
] as const;

export type SessionEventTag = (typeof SESSION_EVENT_TAGS)[number];

export interface SessionEvent {
  type: SessionEventTag;
  turn?: number;
  step?: number;
  [key: string]: unknown;
}

/** SSE `/v1/sessions/{id}/events` 帧载荷（onion-server SessionNotice，event: 名 == type 标签）。 */
export type SessionNoticeType =
  | 'snapshot'
  | 'durable'
  | 'live'
  | 'approval_requested'
  | 'plan_review_requested'
  | 'question_requested'
  | 'turn_report'
  | 'session_closed'
  | 'inputs_cancelled';

export interface SessionNotice {
  type: SessionNoticeType;
  [key: string]: unknown;
}

/** GET /v1/sessions/{id}/messages 历史条目（durable 落盘记录）。 */
export interface StoredRecord {
  ts?: number;
  event?: SessionEvent;
  [key: string]: unknown;
}

// ────────────────────────────── 待回填面 ──────────────────────────────

export interface PendingApproval {
  requestId: string;
  kind?: 'approval';
  tool?: string;
  input?: unknown;
  reason?: string;
  [key: string]: unknown;
}

export interface PendingPlanReview {
  requestId: string;
  kind?: 'plan_review';
  plan?: string;
  [key: string]: unknown;
}

export interface PendingQuestion {
  requestId: string;
  kind?: 'question';
  callId?: string;
  questions?: unknown[];
  [key: string]: unknown;
}

/** GET /v1/sessions/{id}/pending 响应（按类别分桶；具体键名以线上为准）。 */
export interface PendingSet {
  approvals?: PendingApproval[];
  planReviews?: PendingPlanReview[];
  questions?: PendingQuestion[];
  [key: string]: unknown;
}

/** questions 回填单题答复（POST .../questions/{requestId} 的 answers 元素）。 */
export interface AnswerInput {
  id: string;
  selected?: string[];
  custom?: string;
}
