/**
 * @ava-ai/sdk —— ava2 边车 TypeScript SDK。
 *
 * 双传输单门面：
 * - `Onion.connect({ baseUrl })`：HTTP REST（外部宿主 / 脚本 / CI，连已运行边车）；
 * - `Onion.start()`：托管 stdio JSON-RPC（spawn `onion-server --stdio sdk`；可执行文件按
 *   显式 executable > ONION_SERVER_EXE > npm 平台子包 解析，见 executable.ts）。
 *
 * wire 类型与 serde 序列化 1:1 镜像（见 types.ts），不做改名转换。
 */
export { Onion } from './client.js';
export type {
  OnionConnectOptions,
  OnionStartOptions,
  StdioEventNotice,
  StdioStatusNotice,
} from './client.js';
export { OnionError, isOnionError } from './errors.js';
export type { OnionErrorCode, OnionErrorOptions } from './errors.js';
export { platformBinary, resolveServerExecutable } from './executable.js';
export type { PlatformBinary } from './executable.js';
export { HttpTransport } from './http.js';
export type { HttpTransportOptions, SseMessage } from './http.js';
export { Session } from './session.js';
export type { SendOptions } from './session.js';
export { SseParser } from './sse.js';
export type { SseFrame } from './sse.js';
export { StdioTransport } from './stdio.js';
export type { RpcNotificationFrame, StdioTransportOptions } from './stdio.js';
export {
  SESSION_EVENT_TAGS,
  type AgentDescriptor,
  type AnswerInput,
  type AppInfo,
  type ContentPart,
  type CreateSessionOptions,
  type PendingApproval,
  type PendingPlanReview,
  type PendingQuestion,
  type PendingSet,
  type RunResult,
  type SessionEvent,
  type SessionEventTag,
  type SessionInfo,
  type SessionNotice,
  type SessionNoticeType,
  type StoredRecord,
} from './types.js';
