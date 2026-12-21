// RPC 通知 → AgentEventFrame 适配层。
//
// 服务端 `/rpc/ws` 下发 JSON-RPC 通知（方法名见 src/api/rpc-methods.ts），
// 而 App 契约（contracts/app-contract.json）与各 App 消费的是 `AgentEventFrame`
// （`{ type }` 判别，取值对齐 onion `SessionNotice` 的 snake_case 标签）。
// 本模块是两者之间唯一的转换点，纯函数、无副作用，便于单测。

import type { AgentEventFrame } from "../host/types";
import { METHOD } from "./rpc-methods";
import type { RpcNotification } from "./rpc-client";

/** 单条通知 → 事件帧；无法映射的通知返回 `null`（调用方丢弃）。 */
export function notificationToFrame(n: RpcNotification): AgentEventFrame | null {
  const params = n.params;
  switch (n.method) {
    case METHOD.notification.SESSION_SNAPSHOT:
      return { type: "snapshot", events: params.events ?? [] };
    case METHOD.notification.SESSION_EVENT: {
      // `kind` 由服务端标注（durable / live），缺省按 durable 处理。
      const kind = params.kind === "live" ? "live" : "durable";
      return { type: kind, event: params.event };
    }
    case METHOD.notification.SESSION_TURN_REPORT:
      return {
        type: "turn_report",
        turn: params.turn,
        steps: params.steps,
        reason: params.reason,
        usage: params.usage,
      };
    case METHOD.notification.SESSION_CLOSED:
      return { type: "session_closed", reason: params.reason };
    case METHOD.notification.APPROVAL_REQUESTED:
      return {
        type: "approval_requested",
        request_id: params.request_id,
        tool: params.tool,
        input: params.input,
      };
    case METHOD.notification.PLAN_REVIEW_REQUESTED:
      return {
        type: "plan_review_requested",
        request_id: params.request_id,
        plan: params.plan,
      };
    case METHOD.notification.QUESTION_REQUESTED:
      return {
        type: "question_requested",
        request_id: params.request_id,
        questions: params.questions,
      };
    default:
      return null;
  }
}
