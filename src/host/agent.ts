// L4 Agent 通道平台服务（onion 版）：host 持有「每会话一条」WS 连接并多路分发，
// 引用归零即关闭；REST 会话管理端点一并收敛于此。App 不直连 WS。
// 事件流原样透传 onion `SessionNotice`（type 标签见 crates/onion-server/src/session.rs）。
import type {
  AddModelInput,
  AddProviderInput,
  AgentChannel,
  AgentEventFrame,
  AgentInfo,
  AnswerInput,
  CommandResultInfo,
  CreateTaskInput,
  DirListing,
  Disposable,
  GoalAction,
  GoalInfo,
  MessageAttachment,
  MetaInfo,
  PendingItem,
  PlanInfo,
  ProviderInfo,
  SessionInfo,
  SessionListItem,
  SetGoalInput,
  NetFetchRequest,
  NetFetchResult,
  SkillHubInstallResult,
  SkillInfo,
  SkillManagerInfo,
  TaskInfo,
  TestModelInput,
  TestModelResult,
  UpdateTaskInput,
  TodoItem,
  WorkspaceFile,
} from "./types";
import { getRpcBase, setRpcBase, subscribe } from "../api/rpc-client";
import { call } from "../api/rpc-client";
import { notificationToFrame } from "../api/rpc-frames";
import { RpcCallError } from "../api/rpc-errors";
import { METHOD } from "../api/rpc-methods";

/** 后端基址（boot 时由 loader 经 env.resolveBackendBase 校准） */
export function setAgentBase(value: string): void {
  setRpcBase(value);
}

export function getAgentBase(): string {
  return getRpcBase();
}

/** 非 2xx → 统一 Error（带响应文本，便于 App 层 fail-loud 展示） */
async function unwrap(res: Response): Promise<Response> {
  if (res.ok) return res;
  let detail = "";
  try {
    detail = await res.text();
  } catch {
    /* 忽略 */
  }
  throw new Error(`HTTP ${res.status}${detail ? `: ${detail}` : ""}`);
}

const service: AgentChannel = {
  onSessionEvent(sessionId: string, fn: (e: AgentEventFrame) => void): Disposable {
    // 经 rpc-client 的 WS mux 订阅：每会话一条连接，引用归零即关闭。
    const sub = subscribe(sessionId, (n) => {
      const frame = notificationToFrame(n);
      if (frame) fn(frame);
    });
    return { dispose: () => sub.dispose() };
  },

  async listSessions(): Promise<SessionListItem[]> {
    const data = await call<{ sessions?: SessionListItem[] }>(METHOD.session.LIST, {});
    return data.sessions ?? [];
  },

  listDirs(path?: string, opts?: { files?: boolean }): Promise<DirListing> {
    const params: Record<string, unknown> = {};
    if (path) params.path = path;
    if (opts?.files) params.files = true;
    return call<DirListing>(METHOD.fs.DIRS, params);
  },

  getSession(id: string): Promise<SessionInfo> {
    return call<SessionInfo>(METHOD.session.GET, { session_id: id });
  },

  /** 创建会话：cwd 为工作目录；agentId 选 Agent 预设（如 `creator` 创造模式），缺省走服务端默认。 */
  createSession(cwd?: string, agentId?: string): Promise<SessionInfo> {
    const params: Record<string, string> = {};
    if (cwd) params.cwd = cwd;
    if (agentId) params.agent = agentId;
    return call<SessionInfo>(METHOD.session.CREATE, params);
  },

  async deleteSession(id: string): Promise<void> {
    try {
      await call(METHOD.session.DELETE, { session_id: id });
    } catch (e) {
      // 磁盘与内存都无该会话时 SESSION_NOT_FOUND 属预期（幂等删除）
      if (!(e instanceof RpcCallError) || !e.isSessionNotFound) throw e;
    }
  },

  async getMessages(id: string): Promise<AgentEventFrame[]> {
    try {
      return await call<AgentEventFrame[]>(METHOD.session.MESSAGES, { session_id: id });
    } catch (e) {
      // 会话不存在 → 空历史（对齐原 REST 404 语义）
      if (e instanceof RpcCallError && e.isSessionNotFound) return [];
      throw e;
    }
  },

  /** 工作区文件预览：相对路径按会话权限根解析；图片转 data URL；视频/音频/PDF 与
   *  Office 文档返回原始字节（媒体由前端 Blob URL 播放、Office 由解析库渲染）、
   *  其余按文本返回。超过服务端 2 MiB 上限时抛错。 */
  async readWorkspaceFile(path: string, sessionId?: string): Promise<WorkspaceFile> {
    const params: Record<string, unknown> = { path };
    if (sessionId) params.session_id = sessionId;
    const r = await call<{
      path: string;
      mime: string;
      size: number;
      encoding: "utf8" | "base64";
      text?: string;
      data?: string;
    }>(METHOD.fs.READ, params);
    if (r.encoding === "utf8") return { path, mime: r.mime, text: r.text ?? "" };
    const data = r.data ?? "";
    if (r.mime.startsWith("image/")) return { path, mime: r.mime, dataUrl: `data:${r.mime};base64,${data}` };
    const buffer = new ArrayBuffer(Math.ceil((data.length * 3) / 4));
    const view = new Uint8Array(buffer);
    const binary = atob(data);
    for (let i = 0; i < binary.length; i += 1) view[i] = binary.charCodeAt(i);
    // 去掉 base64 填充带来的尾部空字节
    return { path, mime: r.mime, buffer: view.slice(0, binary.length).buffer as ArrayBuffer };
  },

  async send(
    id: string,
    text: string,
    attachments: MessageAttachment[] = [],
  ): Promise<{ sessionId: string; taskId: string; completed: boolean }> {
    // parts 顺序：文本在前、附件在后（onion 侧 file → ContentBlock::Image）
    const parts: unknown[] = [];
    if (text) parts.push({ kind: "text", text });
    for (const a of attachments) {
      parts.push({ kind: "file", file: { name: a.name, mimeType: a.mimeType, uri: a.dataUrl } });
    }
    if (parts.length === 0) parts.push({ kind: "text", text: "" });
    // wait=false：异步受理，轮次进度经 WS 推送
    const ack = await call<{ message_id: string; task_id: string; completed: boolean }>(
      METHOD.session.PROMPT,
      { session_id: id, parts, wait: false },
    );
    return { sessionId: id, taskId: ack.task_id, completed: ack.completed };
  },

  async listModels(): Promise<{ defaultModel: string; providers: ProviderInfo[] }> {
    const data = await call<{ defaultModel?: string; providers?: ProviderInfo[] }>(
      METHOD.capability.MODELS,
      {},
    );
    return { defaultModel: data.defaultModel ?? "", providers: data.providers ?? [] };
  },

  addModel(input: AddModelInput): Promise<{ provider: string; id: string }> {
    return call<{ provider: string; id: string }>(METHOD.models.ADD, input);
  },

  async removeModel(provider: string, model: string): Promise<void> {
    await call(METHOD.models.REMOVE, { provider, model });
  },

  setDefaultModel(model: string): Promise<{ defaultModel: string }> {
    return call<{ defaultModel: string }>(METHOD.models.DEFAULT_SET, { model });
  },

  addProvider(input: AddProviderInput): Promise<{ id: string }> {
    return call<{ id: string }>(METHOD.providers.ADD, input);
  },

  async removeProvider(id: string): Promise<void> {
    await call(METHOD.providers.REMOVE, { id });
  },

  async listSkills(sessionId?: string): Promise<SkillInfo[]> {
    const data = await call<{ skills?: SkillInfo[] }>(METHOD.capability.SKILLS, {
      ...(sessionId ? { session_id: sessionId } : {}),
    });
    return data.skills ?? [];
  },

  getSkillManager(sessionId?: string): Promise<SkillManagerInfo> {
    return call<SkillManagerInfo>(METHOD.skills.MANAGER_GET, {
      ...(sessionId ? { session_id: sessionId } : {}),
    });
  },

  putSkillManager(disabled: string[], sessionId?: string): Promise<SkillManagerInfo> {
    return call<SkillManagerInfo>(METHOD.skills.MANAGER_SET, {
      ...(sessionId ? { session_id: sessionId } : {}),
      disabled,
    });
  },

  installSkillHub(slug: string, sessionId: string): Promise<SkillHubInstallResult> {
    return call<SkillHubInstallResult>(METHOD.skills.HUB_INSTALL, {
      session_id: sessionId,
      slug,
    });
  },

  testModel(input: TestModelInput): Promise<TestModelResult> {
    return call<TestModelResult>(METHOD.models.TEST, input);
  },

  async listTasks(): Promise<{ tasks: TaskInfo[] }> {
    const data = await call<{ tasks?: TaskInfo[] }>(METHOD.schedules.LIST, {});
    return { tasks: data.tasks ?? [] };
  },

  createTask(input: CreateTaskInput): Promise<TaskInfo> {
    return call<TaskInfo>(METHOD.schedules.CREATE, input);
  },

  toggleTask(id: string, enabled: boolean): Promise<TaskInfo> {
    return call<TaskInfo>(METHOD.schedules.UPDATE, { id, enabled });
  },

  updateTask(id: string, input: UpdateTaskInput): Promise<TaskInfo> {
    return call<TaskInfo>(METHOD.schedules.UPDATE, { id, ...input });
  },

  async deleteTask(id: string): Promise<void> {
    await call(METHOD.schedules.DELETE, { id });
  },

  runTask(id: string): Promise<{ id: string; messageId: string }> {
    return call<{ id: string; messageId: string }>(METHOD.schedules.RUN, { id });
  },

  setSessionModel(id: string, model: string): Promise<SessionInfo> {
    return call<SessionInfo>(METHOD.control.MODEL_SET, { session_id: id, model });
  },

  setApprovalPreset(
    id: string,
    preset: "read-only" | "workspace-write" | "auto" | "danger-full-access",
  ): Promise<SessionInfo> {
    return call<SessionInfo>(METHOD.control.APPROVAL_SET, { session_id: id, preset });
  },

  listAgents(): Promise<AgentInfo[]> {
    // capabilities/agents 顶层即数组
    return call<AgentInfo[]>(METHOD.capability.AGENTS, {});
  },

  async interrupt(id: string): Promise<void> {
    await call(METHOD.session.INTERRUPT, { session_id: id });
  },

  async compact(id: string): Promise<void> {
    await call(METHOD.session.COMPACT, { session_id: id });
  },

  async runCommand(id: string, name: string, args = ""): Promise<CommandResultInfo> {
    return call<CommandResultInfo>(METHOD.session.COMMANDS_RUN, {
      session_id: id,
      name,
      args,
    });
  },

  meta(): Promise<MetaInfo> {
    return call<MetaInfo>(METHOD.capability.META, {});
  },

  async getPending(id: string): Promise<PendingItem[]> {
    const data = await call<{ pending?: PendingItem[] }>(METHOD.session.PENDING, {
      session_id: id,
    });
    return data.pending ?? [];
  },

  async replyApproval(
    id: string,
    requestId: string,
    decision: "approve" | "approve_for_session" | "deny",
  ): Promise<void> {
    await call(METHOD.input.APPROVAL_REPLY, {
      session_id: id,
      request_id: requestId,
      decision,
    });
  },

  async replyPlanReview(id: string, requestId: string, verdict: "approve" | "keep_planning" | "dismissed"): Promise<void> {
    await call(METHOD.input.PLAN_REVIEW_REPLY, {
      session_id: id,
      request_id: requestId,
      verdict,
    });
  },

  async answerQuestion(id: string, requestId: string, answers: AnswerInput[]): Promise<void> {
    await call(METHOD.input.QUESTION_REPLY, {
      session_id: id,
      request_id: requestId,
      answers,
    });
  },

  async getTodos(id: string): Promise<TodoItem[]> {
    const data = await call<{ todos?: TodoItem[] }>(METHOD.session.TODOS, { session_id: id });
    return data.todos ?? [];
  },

  getGoal(id: string): Promise<GoalInfo | null> {
    return call<GoalInfo | null>(METHOD.control.GOAL_GET, { session_id: id });
  },

  setGoal(id: string, input: SetGoalInput): Promise<GoalInfo | null> {
    return call<GoalInfo | null>(METHOD.control.GOAL_SET, { session_id: id, ...input });
  },

  goalAction(id: string, action: GoalAction, revision: number, reason?: string): Promise<GoalInfo | null> {
    return call<GoalInfo | null>(METHOD.control.GOAL_ACTION, {
      session_id: id,
      action,
      revision,
      ...(reason ? { reason } : {}),
    });
  },

  getPlan(id: string): Promise<PlanInfo> {
    return call<PlanInfo>(METHOD.control.PLAN_GET, { session_id: id });
  },

  setPlan(id: string, active: boolean): Promise<PlanInfo> {
    return call<PlanInfo>(METHOD.control.PLAN_SET, { session_id: id, active });
  },
};

let instance: AgentChannel | undefined;

/** AppContext.agent 单例：所有 App 共享同一组 WS 连接与 REST 客户端 */
export function getAgent(): AgentChannel {
  return (instance ??= service);
}

/** 统一联网服务（POST /v1/net/fetch 通用形态）：App 级域白名单由 registry 的
 *  net 能力面包装校验，本函数只负责传输。 */
export async function netFetch(input: NetFetchRequest): Promise<NetFetchResult> {
  const r = await unwrap(
    await fetch(`${getRpcBase()}/v1/net/fetch`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(input),
    }),
  );
  return (await r.json()) as NetFetchResult;
}
