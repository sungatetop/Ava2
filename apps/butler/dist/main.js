// src/main.tsx
import { useState as useState4 } from "react";

// src/engine.ts
import { useCallback, useEffect, useState } from "react";
var DEFAULT_SETTINGS = {
  killSwitch: false,
  quietHours: { start: "22:00", end: "08:00" },
  discipline: "disciplined"
};
var HIGH_RISK_HINTS = [
  "publish",
  "push",
  "deploy",
  "delete",
  "drop",
  "remove",
  "rm ",
  "uninstall",
  "pay",
  "payment",
  "billing",
  "credential",
  "secret",
  "token",
  "api_key",
  "apikey",
  "force",
  "sudo",
  "reset",
  "migrate",
  "truncate",
  "purge"
];
var LOW_RISK_HINTS = [
  "build",
  "test",
  "lint",
  "fmt",
  "format",
  "read",
  "cat",
  "ls",
  "grep",
  "find",
  "backup",
  "install",
  "echo",
  "list",
  "get",
  "status",
  "diff",
  "log",
  "check",
  "version",
  "watch",
  "typecheck",
  "tsc"
];
function assessToolRisk(tool) {
  const t = (tool || "").toLowerCase();
  if (HIGH_RISK_HINTS.some((h) => t.includes(h))) return "high";
  if (LOW_RISK_HINTS.some((h) => t.includes(h))) return "low";
  return "unknown";
}
function decideApproval(item, settings) {
  if (settings.killSwitch) return "escalate";
  if (settings.discipline === "escalate-only") return "escalate";
  const risk = assessToolRisk(item.tool);
  if (risk === "high") return "escalate";
  if (risk === "low") return "approve";
  return settings.discipline === "relaxed" ? "approve" : "escalate";
}
function idOf(prefix) {
  return prefix + Date.now() + Math.random().toString(36).slice(2, 6);
}
function now() {
  return Date.now();
}
function isAssistant(e) {
  return e?.type === "assistant_message";
}
function textBlocks(message) {
  const m = message;
  const blocks = Array.isArray(m?.blocks) ? m.blocks : [];
  return blocks.map((b) => {
    const r = b;
    return r?.type === "text" ? String(r.text ?? "") : "";
  }).join("");
}
function parsePlan(raw) {
  const text = (raw || "").trim();
  if (!text) return { reply: "", subtasks: [] };
  const objMatch = text.match(/\{[\s\S]*?\}/);
  if (objMatch) {
    try {
      const o = JSON.parse(objMatch[0]);
      const reply = typeof o.reply === "string" ? o.reply.trim() : "";
      const arr = Array.isArray(o.subtasks) ? o.subtasks : [];
      const subtasks = arr.filter((x) => typeof x === "string" && x.trim().length > 0).map((x) => x.trim());
      if (reply || subtasks.length) return { reply, subtasks };
    } catch {
    }
  }
  const arrMatch = text.match(/\[.*?\]/);
  if (arrMatch) {
    try {
      const arr = JSON.parse(arrMatch[0]);
      if (Array.isArray(arr)) {
        const subtasks = arr.filter((x) => typeof x === "string" && x.trim().length > 0).map((x) => x.trim());
        if (subtasks.length) return { reply: "", subtasks };
      }
    } catch {
    }
  }
  return { reply: text.replace(/^```[a-z]*\n?|```$/g, "").trim(), subtasks: [] };
}
var POLL_MS = 8e3;
var STALE_MS = 45e3;
var SCHEMA = 2;
var ButlerEngine = class {
  constructor(agent, storage) {
    this.agent = agent;
    this.storage = storage;
  }
  settings = DEFAULT_SETTINGS;
  workers = [];
  conversation = [];
  disposers = [];
  timer = null;
  listeners = /* @__PURE__ */ new Set();
  ready = false;
  /** 思考会话 id（借力 LLM 决策复用，不重复建会话）。 */
  thinkerId = null;
  /** 决策锁：同一时刻只允许一个 LLM 决策进行（串行化避免回复串扰）。 */
  thinking = false;
  /** 最近一次决策失败的真实原因（供失败卡展示，避免一律显示「未响应」）。 */
  lastBrainError = "";
  /** 管家忙碌态（思考/派发中），驱动 UI「正在思考…」。 */
  busy = false;
  /** 忙碌阶段文案（运行态活动条展示）。 */
  phase = "";
  /** 当前轮开始时间（活动条计时）。 */
  turnStartedMs = 0;
  get snapshot() {
    return {
      ready: this.ready,
      busy: this.busy,
      phase: this.phase,
      turnStartedMs: this.turnStartedMs,
      settings: this.settings,
      conversation: this.conversation,
      workers: this.workers,
      escalations: this._escalations
    };
  }
  _escalations = [];
  notify() {
    const s = this.snapshot;
    for (const fn of this.listeners) fn(s);
  }
  subscribe(fn) {
    this.listeners.add(fn);
    fn(this.snapshot);
    return () => {
      this.listeners.delete(fn);
    };
  }
  async persistWorkers() {
    await this.storage.set("workers", this.workers).catch(() => {
    });
  }
  async persistConversation() {
    await this.storage.set("conversation", this.conversation).catch(() => {
    });
  }
  async persistSettings() {
    await this.storage.set("settings", this.settings).catch(() => {
    });
  }
  async persistEscalations() {
    await this.storage.set("escalations", this._escalations).catch(() => {
    });
  }
  pushNotice(n) {
    this.conversation.push({ ...n, id: idOf("n"), ts: now() });
    this.persistConversation();
  }
  /** 启动代管：加载持久化状态 → 恢复订阅 running workers → 启动轮询。 */
  async start() {
    const [workers, conv, settings, escalations, schema] = await Promise.all([
      this.storage.get("workers"),
      this.storage.get("conversation"),
      this.storage.get("settings"),
      this.storage.get("escalations"),
      this.storage.get("schema")
    ]);
    const fresh = schema !== SCHEMA;
    if (fresh) {
      await this.storage.set("schema", SCHEMA).catch(() => {
      });
      await this.storage.set("thinkerId", null).catch(() => {
      });
      this.thinkerId = null;
    }
    this.workers = !fresh && Array.isArray(workers) ? workers : [];
    this._escalations = !fresh && Array.isArray(escalations) ? escalations : [];
    if (!fresh && Array.isArray(conv) && conv.length) {
      this.conversation = conv;
    } else {
      this.conversation = [{
        id: idOf("n"),
        role: "butler",
        kind: "text",
        ts: now(),
        text: "\u4F60\u597D\uFF0C\u6211\u662F\u603B\u7BA1\u5BB6\u3002\u7ED9\u6211\u4E00\u53E5\u8BDD\uFF0C\u6211\u4F1A\u62C6\u89E3\u6210\u4EFB\u52A1\u6D3E\u7ED9\u72EC\u7ACB\u4F1A\u8BDD\u6267\u884C\uFF0C\u518D\u628A\u7ED3\u679C\u6536\u56DE\u6765\u6C47\u62A5\u7ED9\u4F60\u3002"
      }];
      this.persistConversation();
    }
    if (fresh) {
      this.persistWorkers();
      this.persistEscalations();
    }
    this.settings = settings ? { ...DEFAULT_SETTINGS, ...settings, quietHours: { ...DEFAULT_SETTINGS.quietHours, ...settings.quietHours || {} } } : DEFAULT_SETTINGS;
    for (const w of this.workers) {
      if (w.status === "running") this.subscribeWorker(w.sessionId);
    }
    this.ready = true;
    this.timer = setInterval(() => void this.poll(), POLL_MS);
    void this.poll();
    this.notify();
  }
  stop() {
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
    for (const d of this.disposers) d.dispose();
    this.disposers = [];
    this.ready = false;
    this.notify();
  }
  subscribeWorker(sessionId) {
    const d = this.agent.onSessionEvent(sessionId, (frame) => this.onEvent(sessionId, frame));
    this.disposers.push(d);
  }
  /** 事件帧处理：turn 收束 / session_closed → 本轮完成；approval_requested → 触发一次代批扫描。
   *  注意：`live` 只表示会话进程存在，任务跑完后会话仍 live，故不能靠 live 判断完成，
   *  真正的完成信号是 turn_end（一轮完整 assistant 回复结束）与 session_closed。 */
  onEvent(sessionId, frame) {
    const w = this.workers.find((x) => x.sessionId === sessionId);
    if (!w) return;
    const type = frame.type;
    if (type === "turn_end" || type === "session_closed") {
      void this.finishWorker(w, type);
    } else if (type === "turn_start") {
      w.updatedAtMs = now();
      w.phase = "\u6267\u884C\u4E2D";
      this.persistWorkers();
    } else if (type === "approval_requested") {
      void this.scanApprovals();
    }
    this.notify();
  }
  /** 轮询：刷新 worker 存活态 + 扫描待批（事件丢帧兜底）。 */
  async poll() {
    if (!this.ready || this.settings.killSwitch) return;
    await this.refreshWorkers();
    await this.scanApprovals();
    this.notify();
  }
  /** 轮询兜底：事件丢帧时，用会话自身的 `busy` 判定本轮是否已收束
   *  （`live` 只表示进程存在，不能用来判完成），收尾时回读最后回复。 */
  async refreshWorkers() {
    let sessions = [];
    try {
      sessions = await this.agent.listSessions() || [];
    } catch (_) {
      return;
    }
    const byId = new Map(sessions.map((s) => [s.id, s]));
    for (const w of this.workers) {
      if (w.status !== "running") continue;
      if (!byId.has(w.sessionId)) {
        await this.finishWorker(w, "session_missing");
        continue;
      }
      if (now() - w.createdAtMs < STALE_MS) continue;
      let busy = true;
      try {
        busy = (await this.agent.getSession(w.sessionId)).busy;
      } catch (_) {
        continue;
      }
      if (busy) {
        if (w.phase !== "\u6267\u884C\u4E2D") {
          w.phase = "\u6267\u884C\u4E2D";
          w.updatedAtMs = now();
          this.persistWorkers();
        }
        continue;
      }
      let pending = [];
      try {
        pending = await this.agent.getPending(w.sessionId) || [];
      } catch (_) {
        continue;
      }
      if (pending.length > 0) continue;
      await this.finishWorker(w, "poll_idle");
    }
  }
  /** 扫描待回填：对每个 running worker 的审批按纪律裁决。 */
  async scanApprovals() {
    if (!this.ready || this.settings.killSwitch) return;
    for (const w of this.workers) {
      if (w.status !== "running") continue;
      let pending = [];
      try {
        pending = await this.agent.getPending(w.sessionId) || [];
      } catch (_) {
        continue;
      }
      for (const item of pending) {
        if (item.kind !== "approval" && item.kind !== "plan_review") continue;
        if (this._escalations.some((e) => e.workerId === w.sessionId && e.item.requestId === item.requestId)) continue;
        const decision = decideApproval(item, this.settings);
        if (decision === "escalate") {
          this._escalations.push({ workerId: w.sessionId, sessionTitle: w.task, item });
          this.persistEscalations();
          this.pushNotice({ role: "butler", kind: "report", workerId: w.sessionId, text: `\u4EFB\u52A1\u300C${w.task}\u300D\u8BF7\u6C42 ${item.tool || item.kind}\uFF0C\u9700\u4F60\u88C1\u51B3\u3002` });
        } else {
          try {
            if (item.kind === "plan_review") {
              await this.agent.replyPlanReview(w.sessionId, item.requestId, "approve");
            } else {
              await this.agent.replyApproval(w.sessionId, item.requestId, "approve");
            }
            this.pushNotice({ role: "butler", kind: "text", text: `\u5DF2\u6309\u7EAA\u5F8B\u4EE3\u6279\uFF1A${item.tool || item.kind}\uFF08\u6761\u6B3E ${item.kind === "plan_review" ? "R1 \u8BA1\u5212" : "R2 \u6784\u5EFA/\u6D4B\u8BD5"}\uFF0C\u4EFB\u52A1\u300C${w.task}\u300D\uFF09\u3002` });
          } catch (_) {
          }
        }
      }
    }
  }
  /** 委派：先由管家回应（LLM），再按决策逐个子任务建会话派发 → 登记 worker → 订阅。
   *  `echoUser=false` 用于「重试」：沿用上一条用户气泡，不再重复插入。 */
  async delegate(task, opts = {}) {
    const text = task.trim();
    if (!text) return;
    if (opts.echoUser !== false) this.pushNotice({ role: "user", kind: "text", text });
    this.busy = true;
    this.phase = "\u6B63\u5728\u7406\u89E3\u4F60\u7684\u610F\u56FE";
    this.turnStartedMs = now();
    this.notify();
    let plan = { reply: "", subtasks: [] };
    let brainFailed = false;
    try {
      const raw = await this.askBrain(
        `\u4F60\u662F\u7528\u6237\u7684\u300C\u603B\u7BA1\u5BB6\u300D\uFF0C\u8D1F\u8D23\u4EE3\u7528\u6237\u7BA1\u7406\u4F1A\u8BDD\u4E0E\u4EFB\u52A1\u3002\u7528\u6237\u521A\u5BF9\u4F60\u8BF4\uFF1A
"""${text}"""

\u8BF7\u5224\u65AD\u8FD9\u53E5\u8BDD\u7684\u6027\u8D28\u5E76\u53EA\u8F93\u51FA\u4E00\u4E2A JSON \u5BF9\u8C61\uFF0C\u4E0D\u8981\u4EFB\u4F55\u89E3\u91CA\uFF1A
{"reply":"\u7ED9\u7528\u6237\u7684\u7B80\u77ED\u56DE\u5E94\uFF081-3 \u53E5\uFF0C\u53E3\u8BED\u5316\uFF0C\u50CF\u7BA1\u5BB6\u8BF4\u8BDD\uFF09","subtasks":["\u9700\u8981\u5B9E\u9645\u6267\u884C\u7684\u4EFB\u52A1\uFF0C\u6BCF\u6761\u4E00\u53E5\u8BDD"]}
\u89C4\u5219\uFF1A
- \u82E5\u53EA\u662F\u5BD2\u6684/\u63D0\u95EE/\u95F2\u804A\uFF0Csubtasks \u8F93\u51FA []\uFF0Creply \u6B63\u5E38\u56DE\u7B54\u7528\u6237\u3002
- \u82E5\u662F\u9700\u8981\u52A8\u624B\u505A\u7684\u4E8B\uFF0Csubtasks \u62C6\u6210\u6700\u5C11\u6570\u91CF\u7684\u53EF\u72EC\u7ACB\u6267\u884C\u5B50\u4EFB\u52A1\uFF0Creply \u8BF4\u660E\u4F60\u6253\u7B97\u600E\u4E48\u505A\u3002
- reply \u5FC5\u987B\u975E\u7A7A\u3002`
      );
      plan = parsePlan(raw);
      if (!plan.reply && plan.subtasks.length === 0) {
        brainFailed = true;
        if (!this.lastBrainError) this.lastBrainError = "\u6A21\u578B\u8FD4\u56DE\u7684\u5185\u5BB9\u65E0\u6CD5\u89E3\u6790\u6210\u4EFB\u52A1\u8BA1\u5212";
      }
    } catch {
      brainFailed = true;
      if (!this.lastBrainError) this.lastBrainError = "\u6A21\u578B\u8C03\u7528\u5F02\u5E38";
    }
    if (plan.reply) {
      this.pushNotice({ role: "butler", kind: "text", text: plan.reply });
    } else if (brainFailed) {
      this.pushNotice({
        role: "butler",
        kind: "failure",
        text: "\u672C\u8F6E\u672A\u5B8C\u6210",
        body: this.lastBrainError || "\u5DF2\u4FDD\u7559\u4F60\u7684\u8F93\u5165\uFF0C\u53EF\u76F4\u63A5\u91CD\u8BD5\uFF1B\u82E5\u6301\u7EED\u5931\u8D25\u8BF7\u68C0\u67E5\u6A21\u578B\u670D\u52A1\u72B6\u6001\u3002",
        retryText: text
      });
      this.busy = false;
      this.phase = "";
      this.notify();
      return;
    }
    this.phase = plan.subtasks.length > 0 ? "\u6B63\u5728\u6D3E\u53D1\u4F1A\u8BDD" : "";
    this.notify();
    for (const sub of plan.subtasks) {
      let created = null;
      try {
        const s = await this.agent.createSession();
        created = s.id;
        this.workers.push({
          sessionId: s.id,
          task: sub,
          status: "running",
          createdAtMs: now(),
          updatedAtMs: now(),
          phase: "\u5DF2\u6D3E\u53D1\uFF0C\u7B49\u5F85\u54CD\u5E94"
        });
        this.persistWorkers();
        this.subscribeWorker(s.id);
        this.pushNotice({ role: "butler", kind: "delegate", workerId: s.id, text: sub });
        await this.agent.send(s.id, sub);
      } catch (e) {
        if (created) this.workers = this.workers.filter((w) => w.sessionId !== created);
        this.pushNotice({
          role: "butler",
          kind: "failure",
          text: `\u6D3E\u53D1\u300C${sub}\u300D\u5931\u8D25`,
          body: e instanceof Error ? e.message : String(e),
          retryText: sub
        });
      }
    }
    await this.persistWorkers();
    this.busy = false;
    this.phase = "";
    this.notify();
  }
  /** 重试一次失败的委派：沿用原用户气泡，并移除该失败卡（原地重来，不堆叠历史）。 */
  async retry(text, failureId) {
    if (failureId) {
      this.conversation = this.conversation.filter((n) => n.id !== failureId);
      this.persistConversation();
      this.notify();
    }
    await this.delegate(text, { echoUser: false });
  }
  /** 读回某会话最后一条 assistant 文本（durable 历史）。 */
  async readLastReply(sessionId) {
    try {
      const frames = await this.agent.getMessages(sessionId);
      let last = "";
      for (const ev of frames || []) {
        const e = ev;
        if (e.type === "assistant_message") {
          const t = textBlocks(e.message);
          if (t.trim()) last = t.trim();
        }
      }
      return last;
    } catch {
      return "";
    }
  }
  /** worker 收尾：标记完成并把真实回复读回对话流（这是「有回应」的关键）。 */
  async finishWorker(w, reason) {
    if (w.status === "done") return;
    w.status = "done";
    w.updatedAtMs = now();
    w.doneAtMs = now();
    w.phase = "\u5DF2\u5B8C\u6210";
    w.lastEvent = reason;
    this.persistWorkers();
    const reply = await this.readLastReply(w.sessionId);
    this.pushNotice({
      role: "butler",
      kind: "report",
      workerId: w.sessionId,
      text: `\u300C${w.task}\u300D\u5DF2\u5B8C\u6210`,
      body: reply || "\u8BE5\u4F1A\u8BDD\u6CA1\u6709\u4EA7\u51FA\u6587\u672C\u56DE\u590D\uFF0C\u53EF\u5728\u4F1A\u8BDD\u5185\u67E5\u770B\u8BE6\u60C5\u3002"
    });
    this.notify();
  }
  /** 确保思考会话存在（复用持久化的 thinkerId，首次则新建）。 */
  async ensureThinker() {
    if (this.thinkerId) return this.thinkerId;
    const saved = await this.storage.get("thinkerId").catch(() => void 0);
    if (saved) {
      this.thinkerId = saved;
      return saved;
    }
    const s = await this.agent.createSession();
    this.thinkerId = s.id;
    await this.storage.set("thinkerId", s.id).catch(() => {
    });
    return s.id;
  }
  /**
   * 借力 LLM 决策：向思考会话发 prompt，等本轮收束（turn_report/turn_end），
   * 再经 getMessages 拉 durable 历史提取**本轮**的 assistant 文本。
   *
   * 注意：思考会话跨轮复用，durable 历史里堆着前几轮的计划 JSON，直接拼接会把
   * 旧轮的计划当成新答复（曾导致「不派发、管家复读旧话」）。故发问前记录
   * assistant 帧数，回读时只取其后新增的帧。
   *
   * 超时（含建会话/发送本身）或失败时返回空串并把真实原因记进 lastBrainError，
   * 由调用方渲染成失败卡。超时阈值给到 120s：本地模型首轮冷启动 + 长篇思考
   * 常见超过 1 分钟，45s 会把仍在正常流式输出的回复打断成「未响应」。
   * 真正超时才打断思考轮，避免其与下一次提问交叉。
   */
  async askBrain(prompt, timeoutMs = 12e4) {
    if (this.thinking) {
      this.lastBrainError = "\u4E0A\u4E00\u8F6E\u51B3\u7B56\u4ECD\u5728\u8FDB\u884C\uFF0C\u672C\u6B21\u76F4\u63A5\u56DE\u9000\uFF08\u4E0D\u6392\u961F\uFF09";
      return "";
    }
    this.thinking = true;
    this.lastBrainError = "";
    const round = this.brainRound(prompt);
    let tm = null;
    try {
      const guard = new Promise((_, reject) => {
        tm = setTimeout(() => reject(new Error("timeout")), timeoutMs);
      });
      const raw = await Promise.race([round, guard]);
      if (!raw.trim()) this.lastBrainError = "\u6A21\u578B\u8FD4\u56DE\u4E86\u7A7A\u5185\u5BB9";
      return raw;
    } catch (e) {
      if (e instanceof Error && e.message === "timeout") {
        this.lastBrainError = `\u51B3\u7B56\u8D85\u65F6\uFF08${Math.round(timeoutMs / 1e3)}s \u5185\u672A\u54CD\u5E94\uFF09`;
        const thinker = this.thinkerId;
        if (thinker) await this.agent.interrupt(thinker).catch(() => void 0);
      } else {
        this.lastBrainError = `\u6A21\u578B\u8C03\u7528\u5931\u8D25\uFF1A${e instanceof Error ? e.message : String(e)}`;
      }
      return "";
    } finally {
      if (tm) clearTimeout(tm);
      this.thinking = false;
    }
  }
  /** 单轮决策：订阅收束事件 → 发送 → 回读本轮 assistant 文本。
   *  思考会话可能已被销毁（进程重启 / 数据清理）：404 时重建一次再重试，
   *  避免「管家永远报错、只能手动清存储」的死局。 */
  async brainRound(prompt) {
    try {
      return await this.brainRoundOnce(prompt);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (!/session_not_found/i.test(msg)) throw e;
      this.thinkerId = null;
      await this.storage.set("thinkerId", "").catch(() => {
      });
      return await this.brainRoundOnce(prompt);
    }
  }
  async brainRoundOnce(prompt) {
    const id = await this.ensureThinker();
    const before = (await this.agent.getMessages(id)).filter(isAssistant).length;
    let settle = null;
    const ended = new Promise((resolve) => {
      settle = resolve;
    });
    let seen = false;
    const sub = this.agent.onSessionEvent(id, (frame) => {
      const t = frame.type;
      if (t !== "turn_end" && t !== "turn_report" && t !== "session_closed") return;
      if (seen) return;
      seen = true;
      sub.dispose();
      settle?.();
    });
    try {
      await this.agent.send(id, prompt);
    } catch (e) {
      sub.dispose();
      throw e;
    }
    await ended;
    const frames = await this.agent.getMessages(id);
    const added = frames.filter(isAssistant).slice(before);
    return added.length ? textBlocks(added[added.length - 1].message).trim() : "";
  }
  /** 用户手动裁决升级审批。 */
  async resolveApproval(workerId, requestId, decision) {
    const esc = this._escalations.find((e) => e.workerId === workerId && e.item.requestId === requestId);
    if (!esc) return;
    try {
      if (esc.item.kind === "plan_review") {
        await this.agent.replyPlanReview(workerId, requestId, decision === "approve" ? "approve" : "keep_planning");
      } else {
        await this.agent.replyApproval(workerId, requestId, decision === "approve" ? "approve" : "deny");
      }
    } finally {
      this._escalations = this._escalations.filter((e) => !(e.workerId === workerId && e.item.requestId === requestId));
      this.persistEscalations();
      this.pushNotice({ role: "butler", kind: "text", text: `\u4F60\u5DF2${decision === "approve" ? "\u6279\u51C6" : "\u62D2\u7EDD"}\u5BA1\u6279\uFF08\u4EFB\u52A1\u300C${esc.sessionTitle}\u300D\uFF09\u3002` });
      this.notify();
    }
  }
  async updateSettings(patch) {
    this.settings = { ...this.settings, ...patch };
    this.persistSettings();
    this.notify();
  }
  async generateMorning() {
    const running = this.workers.filter((w) => w.status === "running").length;
    const done = this.workers.filter((w) => w.status === "done").length;
    const pending = this._escalations.length;
    this.pushNotice({
      role: "butler",
      kind: "morning",
      text: "",
      summary: [`\u8FDB\u884C\u4E2D\u4F1A\u8BDD ${running} \u4E2A`, `\u5DF2\u5B8C\u6210 ${done} \u4E2A`, `\u5F85\u4F60\u88C1\u51B3 ${pending} \u9879`]
    });
    this.notify();
  }
};
function useButler(engine) {
  const [snapshot, setSnapshot] = useState(() => ({
    ready: false,
    busy: false,
    phase: "",
    turnStartedMs: 0,
    settings: DEFAULT_SETTINGS,
    conversation: [],
    workers: [],
    escalations: []
  }));
  useEffect(() => engine.subscribe(setSnapshot), [engine]);
  const delegate = useCallback((task) => engine.delegate(task), [engine]);
  const retry = useCallback((text) => engine.retry(text), [engine]);
  const resolveApproval = useCallback(
    (workerId, requestId, decision) => engine.resolveApproval(workerId, requestId, decision),
    [engine]
  );
  const updateSettings = useCallback((patch) => engine.updateSettings(patch), [engine]);
  const generateMorning = useCallback(() => engine.generateMorning(), [engine]);
  return { snapshot, delegate, retry, resolveApproval, updateSettings, generateMorning };
}

// src/chat.tsx
import { useEffect as useEffect3, useRef, useState as useState2 } from "react";

// src/styles.tsx
import { useEffect as useEffect2 } from "react";

// src/styles-data.ts
var CSS = `
.bt-root{height:100%;display:flex;min-height:0;box-sizing:border-box;color:var(--ava-label-primary);
  background:var(--ava-bg-base);font-size:13px;line-height:1.6}
.bt-mainpane{flex:1;min-width:0;display:flex;flex-direction:column}

/* \u2500\u2500 \u9876\u90E8\u6807\u7B7E\u6761\uFF1A\u603B\u7BA1\u5BB6 + worker \u4F1A\u8BDD \u2500\u2500 */
.bt-tabs{height:40px;flex:0 0 auto;display:flex;align-items:center;gap:2px;padding:0 8px;
  border-bottom:0.5px solid var(--ava-border-l2);overflow-x:auto;scrollbar-width:none}
.bt-tabs::-webkit-scrollbar{display:none}
.bt-tab{display:inline-flex;align-items:center;gap:6px;font-size:12px;color:var(--ava-label-secondary);
  padding:5px 9px;border-radius:var(--ava-radius-sm);cursor:pointer;white-space:nowrap;border:0;background:transparent;font-family:inherit}
.bt-tab:hover{background:var(--ava-interactive-bg-hover)}
.bt-tab.on{background:var(--ava-interactive-bg-hover);color:var(--ava-label-primary);font-weight:600}
.bt-tab .dot{width:5px;height:5px;border-radius:50%;background:var(--ava-state-business-primary);
  animation:bt-pulse 1.4s ease-in-out infinite;flex:0 0 auto}
.bt-tab .dot.done{background:var(--ava-label-tertiary);animation:none}
@keyframes bt-pulse{0%,100%{opacity:1}50%{opacity:.35}}
.bt-tab-spacer{flex:1}

/* \u2500\u2500 \u6EDA\u52A8\u533A \u2500\u2500 */
.bt-scroll{flex:1;min-height:0;overflow-y:auto;padding:16px 20px 12px}
.bt-flow{display:flex;flex-direction:column;gap:14px;max-width:720px}
.bt-divider{display:flex;align-items:center;gap:10px;font-size:10px;color:var(--ava-label-tertiary);margin:2px 0}
.bt-divider::before,.bt-divider::after{content:"";flex:1;height:0.5px;background:var(--ava-border-l2)}

/* \u7528\u6237\u53D1\u8A00\uFF1A\u53F3\u5BF9\u9F50\u8272\u5757\uFF0C\u65E0\u5934\u50CF */
.bt-self{display:flex;justify-content:flex-end}
.bt-self .bubble{max-width:78%;padding:8px 12px;border-radius:var(--ava-radius-lg);
  border-top-right-radius:4px;background:color-mix(in srgb,var(--ava-state-business-primary) 10%,transparent);
  font-size:13px;line-height:1.7;white-space:pre-wrap;word-break:break-word}

/* \u7BA1\u5BB6\u53D1\u8A00\uFF1A\u6587\u6863\u5F0F\u6392\u7248\uFF0C\u65E0\u6C14\u6CE1 */
.bt-prose{font-size:13.5px;line-height:1.85;color:var(--ava-label-primary);max-width:100%}
.bt-prose p{margin:0 0 8px}
.bt-prose p:last-child{margin-bottom:0}
.bt-prose ul,.bt-prose ol{margin:0 0 8px;padding-left:20px}
.bt-prose li{margin:2px 0}
.bt-prose code{font-family:var(--ava-font-mono);font-size:12px;padding:1px 5px;border-radius:4px;
  background:var(--ava-interactive-bg-hover);color:var(--ava-label-primary)}
.bt-prose b,.bt-prose strong{font-weight:650}

/* \u6D3E\u53D1\u5361\uFF1A\u53EA\u63CF\u8FF0\u5728\u505A\u4EC0\u4E48\uFF0C\u4E0D\u66B4\u9732\u5185\u90E8\u8FC7\u7A0B */
.bt-dispatch{display:flex;align-items:center;gap:9px;padding:9px 11px;
  border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);background:var(--ava-bg-layer-1)}
.bt-dispatch .glyph{width:24px;height:24px;flex:0 0 auto;border-radius:6px;display:grid;place-items:center;
  font-size:12px;font-weight:650;color:var(--ava-state-business-primary);
  background:color-mix(in srgb,var(--ava-state-business-primary) 12%,transparent)}
.bt-dispatch .body{min-width:0;flex:1}
.bt-dispatch .name{font-size:12.5px;font-weight:550;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.bt-dispatch .meta{font-size:10.5px;color:var(--ava-label-tertiary);margin-top:2px;
  display:flex;gap:6px;align-items:center}
.bt-chip{font-size:10px;padding:1px 6px;border-radius:var(--ava-radius-pill);
  background:var(--ava-interactive-bg-hover);color:var(--ava-label-secondary)}
.bt-chip.ok{background:color-mix(in srgb,var(--ava-state-business-primary) 12%,transparent);color:var(--ava-state-business-primary)}
.bt-chip.warn{background:color-mix(in srgb,var(--ava-state-warning) 14%,transparent);color:var(--ava-state-warning)}
.bt-dispatch .arrow{color:var(--ava-label-tertiary);font-size:12px}
.bt-dispatch.clickable{cursor:pointer;transition:background .15s,border-color .15s}
.bt-dispatch.clickable:hover{background:var(--ava-interactive-bg-hover);border-color:var(--ava-border-l3)}
.bt-dispatch.clickable:hover .arrow{color:var(--ava-label-secondary)}
.bt-dispatch.clickable:focus-visible{outline:2px solid var(--ava-state-business-primary);outline-offset:1px}

/* \u8FD0\u884C\u6001\u6D3B\u52A8\u6761\uFF1A\u9636\u6BB5 + \u8BA1\u65F6 + \u505C\u6B62 */
.bt-activity{display:flex;align-items:center;gap:8px;padding:8px 11px;border-radius:var(--ava-radius-md);
  background:var(--ava-bg-layer-1);border:0.5px solid var(--ava-border-l2);font-size:12px;
  color:var(--ava-label-secondary)}
.bt-activity .spin{width:11px;height:11px;flex:0 0 auto;border-radius:50%;
  border:1.5px solid color-mix(in srgb,var(--ava-state-business-primary) 30%,transparent);
  border-top-color:var(--ava-state-business-primary);animation:bt-spin .9s linear infinite}
@keyframes bt-spin{to{transform:rotate(360deg)}}
.bt-activity .phase{color:var(--ava-label-primary)}
.bt-activity .elapsed{margin-left:auto;font-variant-numeric:tabular-nums;
  color:var(--ava-label-tertiary);font-size:11px;font-family:var(--ava-font-mono)}
.bt-activity .stop{appearance:none;border:0.5px solid var(--ava-border-l2);background:transparent;
  color:var(--ava-label-secondary);font:inherit;font-size:11px;padding:2px 8px;
  border-radius:5px;cursor:pointer}
.bt-activity .stop:hover{color:var(--ava-label-primary)}

/* \u5347\u7EA7\u5361\uFF1A\u5FC5\u8FBE\u4FE1\u606F\uFF0C\u4FDD\u7559\u5F3A\u8C03 */
.bt-escalation{border:0.5px solid color-mix(in srgb,var(--ava-state-danger) 30%,var(--ava-border-l2));
  border-left:2.5px solid var(--ava-state-danger);border-radius:var(--ava-radius-md);
  background:var(--ava-bg-layer-1);padding:9px 11px}
.bt-escalation .head{display:flex;align-items:center;gap:6px;font-size:11px;font-weight:650;
  color:var(--ava-state-danger)}
.bt-escalation .head .tag{border:0.5px solid var(--ava-state-danger);border-radius:4px;
  padding:0 4px;font-size:10px;font-weight:650}
.bt-escalation .body{margin-top:5px;font-size:12.5px;line-height:1.65}
.bt-escalation .body code{font-family:var(--ava-font-mono);font-size:11.5px;padding:1px 5px;
  border-radius:4px;background:var(--ava-interactive-bg-hover)}
.bt-escalation .acts{display:flex;gap:8px;margin-top:8px;flex-wrap:wrap}
.bt-escalation .acts button{appearance:none;border:0.5px solid var(--ava-border-l2);background:transparent;
  color:var(--ava-label-secondary);font:inherit;font-size:11px;padding:3px 9px;
  border-radius:5px;cursor:pointer}
.bt-escalation .acts button.go{border-color:var(--ava-state-danger);color:var(--ava-state-danger)}

/* \u5931\u8D25\u5361\uFF1A\u672C\u5730\u884C\uFF0C\u5E26\u91CD\u8BD5 */
.bt-failure{border:0.5px solid color-mix(in srgb,var(--ava-state-danger) 26%,var(--ava-border-l2));
  border-radius:var(--ava-radius-md);background:color-mix(in srgb,var(--ava-state-danger) 5%,var(--ava-bg-layer-1));
  padding:9px 11px;font-size:12px;line-height:1.6}
.bt-failure .head{color:var(--ava-state-danger);font-weight:600;font-size:11.5px}
.bt-failure .detail{color:var(--ava-label-secondary);margin-top:3px;word-break:break-word}
.bt-failure .acts{display:flex;gap:8px;margin-top:7px}
.bt-failure button{appearance:none;font:inherit;font-size:11px;cursor:pointer;
  padding:2px 9px;border-radius:5px;border:0.5px solid var(--ava-border-l2);
  background:transparent;color:var(--ava-label-secondary)}
.bt-failure button.primary{border-color:var(--ava-state-danger);color:var(--ava-state-danger)}

/* \u6267\u884C\u7ED3\u679C\uFF1A\u53EF\u6298\u53E0 */
.bt-result{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  background:var(--ava-bg-layer-1);overflow:hidden}
.bt-result .rh{display:flex;align-items:center;gap:8px;padding:8px 11px;font-size:12px;
  cursor:pointer;user-select:none}
.bt-result .rh .tick{width:16px;height:16px;border-radius:50%;display:grid;place-items:center;
  font-size:9px;color:#fff;background:var(--ava-state-success);flex:0 0 auto}
.bt-result .rh .name{flex:1;min-width:0;font-weight:550;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.bt-result .rh .fold{font-size:10.5px;color:var(--ava-label-tertiary)}
.bt-result .rbody{padding:0 11px 10px;font-size:12.5px;line-height:1.8;white-space:pre-wrap;
  color:var(--ava-label-secondary);word-break:break-word}
.bt-result.collapsed .rbody{display:none}

/* \u6668\u62A5 */
.bt-morning{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  background:var(--ava-bg-layer-1);padding:10px 12px}
.bt-morning .hd{display:flex;align-items:center;gap:6px;font-size:12px;font-weight:600;margin-bottom:6px}
.bt-morning .hd .sun{width:17px;height:17px;border-radius:50%;background:var(--ava-state-warning);
  color:#fff;display:grid;place-items:center;font-size:10px}
.bt-morning ul{margin:0;padding-left:18px;font-size:12px;color:var(--ava-label-secondary);line-height:1.9}

/* \u2500\u2500 \u8F93\u5165\u533A\u80F6\u56CA \u2500\u2500 */
.bt-composer{flex:0 0 auto;padding:8px 16px 10px;border-top:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-layer-1)}
.bt-capsule{display:flex;align-items:flex-end;gap:6px;padding:6px 6px 6px 12px;
  background:var(--ava-bg-base);border:0.5px solid transparent;border-radius:var(--ava-radius-lg);
  transition:border-color .15s,background .15s}
.bt-capsule:focus-within{background:var(--ava-bg-layer-1);
  border-color:color-mix(in srgb,var(--ava-state-business-primary) 45%,var(--ava-border-l2))}
.bt-capsule textarea{flex:1;min-width:0;border:0;outline:0;resize:none;background:transparent;
  font:inherit;font-size:13px;line-height:1.55;color:var(--ava-label-primary);
  max-height:92px;padding:4px 0;overflow-y:auto}
.bt-capsule textarea::placeholder{color:var(--ava-label-tertiary)}
.bt-send{width:26px;height:26px;border-radius:6px;border:0;flex:0 0 auto;cursor:pointer;
  background:var(--ava-state-business-primary);color:#fff;display:grid;place-items:center;padding:0;
  transition:opacity .15s,transform .1s}
.bt-send:hover{opacity:.9}
.bt-send:active{transform:scale(.95)}
.bt-send:disabled{opacity:.4;cursor:default;transform:none}
.bt-send svg{width:14px;height:14px}
.bt-hint{display:flex;align-items:center;justify-content:space-between;padding:5px 3px 0;
  font-size:10px;color:var(--ava-label-tertiary)}
.bt-hint .model{display:inline-flex;align-items:center;gap:4px}

/* \u2500\u2500 \u5DE5\u4F5C\u53F0\u4FA7\u680F \u2500\u2500 */
.bt-workbench{width:300px;flex:0 0 auto;border-left:0.5px solid var(--ava-border-l2);
  display:flex;flex-direction:column;min-height:0;background:var(--ava-bg-base)}
.bt-wb-head{height:40px;flex:0 0 auto;display:flex;align-items:center;gap:6px;padding:0 12px;
  border-bottom:0.5px solid var(--ava-border-l2)}
.bt-wb-title{font-size:12.5px;font-weight:600}
.bt-wb-body{flex:1;min-height:0;overflow-y:auto;padding:12px 10px 18px}
.bt-wb-section{margin-bottom:16px}
.bt-wb-section h4{margin:0 0 6px;padding-left:3px;font-size:10.5px;font-weight:600;
  letter-spacing:.05em;color:var(--ava-label-tertiary);display:flex;align-items:center;gap:6px}
.bt-wb-section h4 .count{font-weight:500;opacity:.9}
.bt-stats{display:grid;grid-template-columns:repeat(3,1fr);gap:6px;margin-bottom:8px}
.bt-stat{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:7px 8px}
.bt-stat .n{font-size:15px;font-weight:650;font-variant-numeric:tabular-nums;letter-spacing:-.01em}
.bt-stat .k{font-size:10px;color:var(--ava-label-tertiary);margin-top:1px}
.bt-stat.alert .n{color:var(--ava-state-danger)}
.bt-wb-card{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  padding:9px 10px;margin-bottom:8px;cursor:pointer;transition:border-color .15s,background .15s}
.bt-wb-card:hover{border-color:var(--ava-label-tertiary)}
.bt-wb-card.on{border-color:color-mix(in srgb,var(--ava-state-business-primary) 55%,var(--ava-border-l2));
  background:color-mix(in srgb,var(--ava-state-business-primary) 4%,transparent)}
.bt-wb-card .top{display:flex;align-items:flex-start;gap:8px}
.bt-wb-av{width:22px;height:22px;border-radius:6px;flex:0 0 auto;margin-top:1px;
  display:grid;place-items:center;font-size:11px;font-weight:650;
  background:color-mix(in srgb,var(--ava-state-business-primary) 12%,transparent);
  color:var(--ava-state-business-primary)}
.bt-wb-card .name{font-size:12px;font-weight:550;line-height:1.4;
  display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.bt-wb-card .sub{margin-top:3px;font-size:10.5px;color:var(--ava-label-tertiary);
  display:flex;align-items:center;gap:6px}
.bt-wb-card .step{margin-top:7px;font-size:10.5px;color:var(--ava-label-secondary);
  display:flex;align-items:center;gap:6px}
.bt-wb-card .step .elapsed{margin-left:auto;font-variant-numeric:tabular-nums;
  color:var(--ava-label-tertiary);font-family:var(--ava-font-mono)}
.bt-wb-item{display:flex;align-items:center;gap:8px;padding:6px 8px;border-radius:6px;
  font-size:11.5px;color:var(--ava-label-primary);cursor:pointer}
.bt-wb-item:hover{background:var(--ava-interactive-bg-hover)}
.bt-wb-item .txt{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.bt-wb-item .when{font-size:10px;color:var(--ava-label-tertiary);flex:0 0 auto}
.bt-empty{color:var(--ava-label-tertiary);font-size:11.5px;text-align:center;padding:16px 0}

/* \u2500\u2500 \u9762\u677F\u89C6\u56FE\uFF08\u53F0\u8D26 / \u8BBE\u7F6E / \u7EAA\u5F8B\uFF09 \u2500\u2500 */
.bt-panel{height:100%;overflow-y:auto;padding:var(--ava-space-4);font-size:13px}
.bt-sec-title{font-size:11px;font-weight:600;color:var(--ava-label-tertiary);
  letter-spacing:.04em;margin:0 0 var(--ava-space-2)}
.bt-set-row{display:flex;align-items:center;justify-content:space-between;padding:8px 0;
  border-bottom:0.5px solid var(--ava-border-l1);font-size:12px}
.bt-set-row .lbl{color:var(--ava-label-secondary)}
.bt-switch{width:32px;height:18px;border-radius:999px;background:var(--ava-border-l3);
  position:relative;cursor:pointer;flex:0 0 auto}
.bt-switch.on{background:var(--ava-state-success)}
.bt-switch::after{content:"";position:absolute;top:2px;left:2px;width:14px;height:14px;
  border-radius:50%;background:#fff;transition:left .15s}
.bt-switch.on::after{left:16px}
.bt-seg{display:flex;border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-pill);overflow:hidden}
.bt-seg button{flex:1;height:24px;border:0;background:transparent;font:inherit;font-size:10.5px;
  cursor:pointer;color:var(--ava-label-secondary);white-space:nowrap;padding:0 8px}
.bt-seg button.on{background:var(--ava-nav-active);color:var(--ava-label-primary);font-weight:600}
.bt-kv{display:flex;justify-content:space-between;font-size:12px;color:var(--ava-label-secondary);padding:3px 0}
.bt-kv b{color:var(--ava-label-primary);font-weight:600}
.bt-kv b.no{color:var(--ava-state-danger)}
.bt-note{font-size:11px;color:var(--ava-label-tertiary);line-height:1.6}
.bt-banner{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  padding:8px 12px;background:var(--ava-interactive-bg-hover);color:var(--ava-label-secondary);
  font-size:12px;margin-bottom:12px}

/* \u7A84\u5BB9\u5668\u9690\u85CF\u5DE5\u4F5C\u53F0 */
@media (max-width: 900px){ .bt-workbench{display:none} }
`;

// src/styles.tsx
function Styles() {
  useEffect2(() => {
    if (document.getElementById("bt-styles")) return;
    const el = document.createElement("style");
    el.id = "bt-styles";
    el.textContent = CSS;
    document.head.appendChild(el);
  }, []);
  return null;
}

// src/chat.tsx
import { jsx, jsxs } from "react/jsx-runtime";
function relTime(ts) {
  const diff = Date.now() - ts;
  if (diff < 6e4) return "\u521A\u521A";
  if (diff < 36e5) return `${Math.floor(diff / 6e4)} \u5206\u949F\u524D`;
  const d = new Date(ts);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}
function elapsed(from) {
  const s = Math.max(0, Math.floor((Date.now() - from) / 1e3));
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}
function Prose({ text }) {
  const blocks = [];
  const lines = text.split(/\r?\n/);
  let para = [];
  let list = [];
  let ordered = false;
  const flushPara = () => {
    if (para.length) {
      blocks.push(/* @__PURE__ */ jsx("p", { children: inline(para.join(" ")) }, `p${blocks.length}`));
      para = [];
    }
  };
  const flushList = () => {
    if (list.length) {
      const items = list.map((t, i) => /* @__PURE__ */ jsx("li", { children: inline(t) }, i));
      blocks.push(ordered ? /* @__PURE__ */ jsx("ol", { children: items }, `l${blocks.length}`) : /* @__PURE__ */ jsx("ul", { children: items }, `l${blocks.length}`));
      list = [];
    }
  };
  for (const raw of lines) {
    const line = raw.trimEnd();
    const ul = /^\s*[-*•]\s+(.*)$/.exec(line);
    const ol = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    if (ul || ol) {
      flushPara();
      const isOrdered = Boolean(ol);
      if (list.length && ordered !== isOrdered) flushList();
      ordered = isOrdered;
      list.push((ul ? ul[1] : ol[1]).trim());
      continue;
    }
    if (!line.trim()) {
      flushPara();
      flushList();
      continue;
    }
    flushList();
    para.push(line);
  }
  flushPara();
  flushList();
  return /* @__PURE__ */ jsx("div", { className: "bt-prose", children: blocks.length ? blocks : /* @__PURE__ */ jsx("p", { children: inline(text) }) });
}
function inline(s) {
  const out = [];
  const re = /`([^`]+)`|\*\*([^*]+)\*\*/g;
  let last = 0;
  let m;
  while ((m = re.exec(s)) !== null) {
    if (m.index > last) out.push(s.slice(last, m.index));
    if (m[1] !== void 0) out.push(/* @__PURE__ */ jsx("code", { children: m[1] }, m.index));
    else out.push(/* @__PURE__ */ jsx("b", { children: m[2] }, m.index));
    last = m.index + m[0].length;
  }
  if (last < s.length) out.push(s.slice(last));
  return out;
}
function ResultCard({ text, body, workerId }) {
  const long = body.length > 220;
  const [open, setOpen] = useState2(!long);
  return /* @__PURE__ */ jsxs("div", { className: "bt-result" + (open ? "" : " collapsed"), children: [
    /* @__PURE__ */ jsxs("div", { className: "rh", onClick: () => setOpen((v) => !v), children: [
      /* @__PURE__ */ jsx("span", { className: "tick", children: "\u2713" }),
      /* @__PURE__ */ jsx("span", { className: "name", children: text }),
      workerId ? /* @__PURE__ */ jsx("span", { className: "bt-chip", children: workerId.slice(0, 8) }) : null,
      long ? /* @__PURE__ */ jsx("span", { className: "fold", children: open ? "\u6536\u8D77" : "\u5C55\u5F00\u5168\u6587" }) : null
    ] }),
    /* @__PURE__ */ jsx("div", { className: "rbody", children: /* @__PURE__ */ jsx(Prose, { text: body }) })
  ] });
}
function Notice({ n, onOpenWorker }) {
  if (n.kind === "delegate") {
    const w = n.workerId ?? "";
    const open = w && onOpenWorker ? () => onOpenWorker(w) : void 0;
    return /* @__PURE__ */ jsxs(
      "div",
      {
        className: "bt-dispatch" + (open ? " clickable" : ""),
        role: open ? "button" : void 0,
        tabIndex: open ? 0 : void 0,
        title: open ? "\u6253\u5F00\u8BE5\u4F1A\u8BDD" : void 0,
        onClick: open,
        onKeyDown: (e) => {
          if (open && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            open();
          }
        },
        children: [
          /* @__PURE__ */ jsx("span", { className: "glyph", children: "D" }),
          /* @__PURE__ */ jsxs("span", { className: "body", children: [
            /* @__PURE__ */ jsx("span", { className: "name", children: n.text }),
            /* @__PURE__ */ jsxs("span", { className: "meta", children: [
              /* @__PURE__ */ jsx("span", { className: "bt-chip ok", children: "\u5DF2\u6D3E\u53D1" }),
              /* @__PURE__ */ jsxs("span", { children: [
                "\u4F1A\u8BDD ",
                w.slice(0, 8),
                " \xB7 ",
                relTime(n.ts)
              ] })
            ] })
          ] }),
          open ? /* @__PURE__ */ jsx("span", { className: "arrow", children: "\u203A" }) : null
        ]
      }
    );
  }
  if (n.kind === "report") {
    return /* @__PURE__ */ jsx(ResultCard, { text: n.text, body: n.body ?? "", workerId: n.workerId });
  }
  if (n.kind === "morning") {
    return /* @__PURE__ */ jsxs("div", { className: "bt-morning", children: [
      /* @__PURE__ */ jsxs("div", { className: "hd", children: [
        /* @__PURE__ */ jsx("span", { className: "sun", children: "\u6668" }),
        "\u6668\u62A5 \xB7 \u4ECA\u65E5\u6982\u51B5"
      ] }),
      /* @__PURE__ */ jsx("ul", { children: (n.summary || []).map((s, i) => /* @__PURE__ */ jsx("li", { children: s }, i)) })
    ] });
  }
  if (n.kind === "failure") {
    return /* @__PURE__ */ jsx(FailureCard, { notice: n });
  }
  if (n.role === "user") {
    return /* @__PURE__ */ jsx("div", { className: "bt-self", children: /* @__PURE__ */ jsx("div", { className: "bubble", children: n.text }) });
  }
  return /* @__PURE__ */ jsx(Prose, { text: n.text });
}
function FailureCard({ notice }) {
  const { retry } = useButlerEngineSafe();
  return /* @__PURE__ */ jsxs("div", { className: "bt-failure", children: [
    /* @__PURE__ */ jsx("div", { className: "head", children: notice.text }),
    notice.body ? /* @__PURE__ */ jsx("div", { className: "detail", children: notice.body }) : null,
    /* @__PURE__ */ jsxs("div", { className: "acts", children: [
      notice.retryText && retry ? /* @__PURE__ */ jsx("button", { className: "primary", onClick: () => retry(notice.retryText, notice.id), children: "\u91CD\u8BD5" }) : null,
      /* @__PURE__ */ jsx("button", { onClick: () => void navigator.clipboard?.writeText(`${notice.text}
${notice.body ?? ""}`), children: "\u590D\u5236\u9519\u8BEF" })
    ] })
  ] });
}
var currentEngine = null;
function useButlerEngineSafe() {
  if (!currentEngine) return { retry: null };
  const engine = currentEngine;
  return { retry: (t, failureId) => void engine.retry(t, failureId) };
}
function EscalationCard({ e, onResolve }) {
  const isPlan = e.item.kind === "plan_review";
  return /* @__PURE__ */ jsxs("div", { className: "bt-escalation", children: [
    /* @__PURE__ */ jsxs("div", { className: "head", children: [
      /* @__PURE__ */ jsx("span", { className: "tag", children: "L4" }),
      /* @__PURE__ */ jsx("span", { children: "\u9700\u8981\u4F60\u5904\u7406" })
    ] }),
    /* @__PURE__ */ jsxs("div", { className: "body", children: [
      "\u4EFB\u52A1\u300C",
      e.sessionTitle,
      "\u300D\u8BF7\u6C42\u6267\u884C ",
      /* @__PURE__ */ jsx("code", { children: e.item.tool || e.item.kind }),
      e.item.reason === "sandbox-retry" ? "\uFF0C\u5DF2\u88AB\u786C\u62A4\u680F\u62E6\u622A" : "",
      "\uFF0C\u9700\u4F60\u786E\u8BA4\u3002"
    ] }),
    /* @__PURE__ */ jsxs("div", { className: "acts", children: [
      /* @__PURE__ */ jsx("button", { className: "go", onClick: () => onResolve("approve"), children: isPlan ? "\u901A\u8FC7\u8BA1\u5212" : "\u6279\u51C6" }),
      /* @__PURE__ */ jsx("button", { onClick: () => onResolve("deny"), children: isPlan ? "\u7EE7\u7EED\u89C4\u5212" : "\u62D2\u7EDD" })
    ] })
  ] });
}
function Activity({ phase, from }) {
  const [, tick] = useState2(0);
  useEffect3(() => {
    const t = setInterval(() => tick((v) => v + 1), 1e3);
    return () => clearInterval(t);
  }, []);
  return /* @__PURE__ */ jsxs("div", { className: "bt-activity", children: [
    /* @__PURE__ */ jsx("span", { className: "spin" }),
    /* @__PURE__ */ jsx("span", { className: "phase", children: phase || "\u6B63\u5728\u5904\u7406" }),
    /* @__PURE__ */ jsx("span", { className: "elapsed", children: elapsed(from || Date.now()) })
  ] });
}
function ChatView({ engine, onOpenWorker }) {
  currentEngine = engine;
  const { snapshot, delegate, resolveApproval, generateMorning } = useButler(engine);
  const [input, setInput] = useState2("");
  const scrollRef = useRef(null);
  const taRef = useRef(null);
  useEffect3(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [snapshot.conversation, snapshot.escalations, snapshot.busy]);
  useEffect3(() => {
    const ta = taRef.current;
    if (!ta) return;
    ta.style.height = "auto";
    ta.style.height = Math.min(92, ta.scrollHeight) + "px";
  }, [input]);
  const send = () => {
    const text = input.trim();
    if (!text || snapshot.busy) return;
    setInput("");
    void delegate(text);
  };
  return /* @__PURE__ */ jsxs("div", { className: "bt-mainpane", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsxs("div", { className: "bt-scroll", ref: scrollRef, children: [
      snapshot.settings.killSwitch && /* @__PURE__ */ jsx("div", { className: "bt-banner", children: "\u81EA\u6CBB\u5DF2\u6682\u505C\uFF08kill switch \u5F00\u542F\uFF09\u3002\u53EF\u7EE7\u7EED\u624B\u52A8\u59D4\u6D3E\uFF0C\u4F46\u4E0D\u4F1A\u81EA\u52A8\u76EF\u8FDB\u5EA6\u6216\u4EE3\u6279\u3002" }),
      /* @__PURE__ */ jsxs("div", { className: "bt-flow", children: [
        snapshot.conversation.map((n) => /* @__PURE__ */ jsx(
          Notice,
          {
            n,
            onOpenWorker: onOpenWorker && n.workerId && snapshot.workers.some((w) => w.sessionId === n.workerId) ? onOpenWorker : void 0
          },
          n.id
        )),
        snapshot.escalations.map((e) => /* @__PURE__ */ jsx(
          EscalationCard,
          {
            e,
            onResolve: (d) => void resolveApproval(e.workerId, e.item.requestId, d)
          },
          e.item.requestId
        )),
        snapshot.busy && /* @__PURE__ */ jsx(Activity, { phase: snapshot.phase, from: snapshot.turnStartedMs })
      ] })
    ] }),
    /* @__PURE__ */ jsxs("div", { className: "bt-composer", children: [
      /* @__PURE__ */ jsxs("div", { className: "bt-capsule", children: [
        /* @__PURE__ */ jsx(
          "textarea",
          {
            ref: taRef,
            rows: 1,
            value: input,
            placeholder: "\u4EA4\u7ED9\u603B\u7BA1\u5BB6\uFF1A\u4E00\u53E5\u8BDD\u63CF\u8FF0\u76EE\u6807\uFF0C\u5B83\u4F1A\u62C6\u89E3\u5E76\u6D3E\u53D1\uFF1B\u4E5F\u53EF\u76F4\u63A5\u804A",
            onChange: (e) => setInput(e.target.value),
            onKeyDown: (e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send();
              }
            }
          }
        ),
        /* @__PURE__ */ jsx("button", { className: "bt-send", onClick: send, disabled: !input.trim() || snapshot.busy, "aria-label": "\u53D1\u9001", children: /* @__PURE__ */ jsxs("svg", { viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: "2", strokeLinecap: "round", strokeLinejoin: "round", children: [
          /* @__PURE__ */ jsx("path", { d: "M12 19V5" }),
          /* @__PURE__ */ jsx("path", { d: "m5 12 7-7 7 7" })
        ] }) })
      ] }),
      /* @__PURE__ */ jsxs("div", { className: "bt-hint", children: [
        /* @__PURE__ */ jsx("span", { children: "Enter \u53D1\u9001 \xB7 Shift+Enter \u6362\u884C" }),
        /* @__PURE__ */ jsx("span", { className: "model", onClick: generateMorning, children: "\u751F\u6210\u6668\u62A5" })
      ] })
    ] })
  ] });
}

// src/workbench.tsx
import { useEffect as useEffect4, useState as useState3 } from "react";
import { jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
function elapsed2(from) {
  const s = Math.max(0, Math.floor((Date.now() - from) / 1e3));
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}
function Workbench({ engine, onOpenWorker }) {
  const { snapshot } = useButler(engine);
  const running = snapshot.workers.filter((w) => w.status === "running");
  const done = snapshot.workers.filter((w) => w.status === "done");
  const [, tick] = useState3(0);
  useEffect4(() => {
    const t = setInterval(() => tick((v) => v + 1), 1e3);
    return () => clearInterval(t);
  }, []);
  return /* @__PURE__ */ jsxs2("div", { className: "bt-workbench", children: [
    /* @__PURE__ */ jsx2("div", { className: "bt-wb-head", children: /* @__PURE__ */ jsx2("span", { className: "bt-wb-title", children: "\u5DE5\u4F5C\u53F0" }) }),
    /* @__PURE__ */ jsxs2("div", { className: "bt-wb-body", children: [
      /* @__PURE__ */ jsx2("div", { className: "bt-wb-section", children: /* @__PURE__ */ jsxs2("div", { className: "bt-stats", children: [
        /* @__PURE__ */ jsxs2("div", { className: "bt-stat", children: [
          /* @__PURE__ */ jsx2("div", { className: "n", children: running.length }),
          /* @__PURE__ */ jsx2("div", { className: "k", children: "\u8FD0\u884C\u4E2D" })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "bt-stat", children: [
          /* @__PURE__ */ jsx2("div", { className: "n", children: done.length }),
          /* @__PURE__ */ jsx2("div", { className: "k", children: "\u5DF2\u7ED3\u7B97" })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "bt-stat" + (snapshot.escalations.length > 0 ? " alert" : ""), children: [
          /* @__PURE__ */ jsx2("div", { className: "n", children: snapshot.escalations.length }),
          /* @__PURE__ */ jsx2("div", { className: "k", children: "\u5F85\u5904\u7406" })
        ] })
      ] }) }),
      /* @__PURE__ */ jsxs2("div", { className: "bt-wb-section", children: [
        /* @__PURE__ */ jsxs2("h4", { children: [
          "\u8FD0\u884C\u4E2D ",
          /* @__PURE__ */ jsx2("span", { className: "count", children: running.length })
        ] }),
        running.length === 0 ? /* @__PURE__ */ jsx2("div", { className: "bt-empty", children: "\u6CA1\u6709\u6B63\u5728\u6267\u884C\u7684\u4F1A\u8BDD" }) : running.map((w) => /* @__PURE__ */ jsxs2("div", { className: "bt-wb-card", onClick: () => onOpenWorker(w.sessionId), children: [
          /* @__PURE__ */ jsxs2("div", { className: "top", children: [
            /* @__PURE__ */ jsx2("span", { className: "bt-wb-av", children: w.task.slice(0, 1) }),
            /* @__PURE__ */ jsxs2("div", { style: { minWidth: 0 }, children: [
              /* @__PURE__ */ jsx2("div", { className: "name", children: w.task }),
              /* @__PURE__ */ jsxs2("div", { className: "sub", children: [
                /* @__PURE__ */ jsx2("span", { className: "bt-chip ok", children: "\u8FD0\u884C\u4E2D" }),
                /* @__PURE__ */ jsx2("span", { children: w.sessionId.slice(0, 8) })
              ] })
            ] })
          ] }),
          /* @__PURE__ */ jsxs2("div", { className: "step", children: [
            /* @__PURE__ */ jsx2("span", { children: w.phase || "\u8DDF\u8FDB\u4E2D" }),
            /* @__PURE__ */ jsx2("span", { className: "elapsed", children: elapsed2(w.createdAtMs) })
          ] })
        ] }, w.sessionId))
      ] }),
      /* @__PURE__ */ jsxs2("div", { className: "bt-wb-section", children: [
        /* @__PURE__ */ jsxs2("h4", { children: [
          "\u6700\u8FD1\u7ED3\u7B97 ",
          /* @__PURE__ */ jsx2("span", { className: "count", children: done.length })
        ] }),
        done.length === 0 ? /* @__PURE__ */ jsx2("div", { className: "bt-empty", children: "\u8FD8\u6CA1\u6709\u5B8C\u6210\u7684\u4F1A\u8BDD" }) : done.slice().reverse().slice(0, 8).map((w) => /* @__PURE__ */ jsxs2("div", { className: "bt-wb-item", onClick: () => onOpenWorker(w.sessionId), children: [
          /* @__PURE__ */ jsx2("span", { className: "txt", children: w.task }),
          /* @__PURE__ */ jsx2("span", { className: "when", children: relTime(w.doneAtMs || w.updatedAtMs) })
        ] }, w.sessionId))
      ] })
    ] })
  ] });
}
function WorkerView({ engine, sessionId }) {
  const { snapshot } = useButler(engine);
  const w = snapshot.workers.find((x) => x.sessionId === sessionId);
  const notices = snapshot.conversation.filter((n) => n.workerId === sessionId);
  const [, tick] = useState3(0);
  useEffect4(() => {
    if (!w || w.status === "done") return;
    const t = setInterval(() => tick((v) => v + 1), 1e3);
    return () => clearInterval(t);
  }, [w?.status, w]);
  return /* @__PURE__ */ jsx2("div", { className: "bt-mainpane", children: /* @__PURE__ */ jsx2("div", { className: "bt-scroll", children: /* @__PURE__ */ jsxs2("div", { className: "bt-flow", children: [
    /* @__PURE__ */ jsxs2("div", { className: "bt-wb-card", style: { cursor: "default", marginBottom: 4 }, children: [
      /* @__PURE__ */ jsxs2("div", { className: "top", children: [
        /* @__PURE__ */ jsx2("span", { className: "bt-wb-av", children: w ? w.task.slice(0, 1) : "\xB7" }),
        /* @__PURE__ */ jsxs2("div", { style: { minWidth: 0 }, children: [
          /* @__PURE__ */ jsx2("div", { className: "name", children: w ? w.task : "\u4F1A\u8BDD\u5DF2\u4E0D\u5728\u53F0\u8D26" }),
          /* @__PURE__ */ jsxs2("div", { className: "sub", children: [
            w ? /* @__PURE__ */ jsx2("span", { className: "bt-chip" + (w.status === "running" ? " ok" : ""), children: w.status === "running" ? "\u8FD0\u884C\u4E2D" : "\u5DF2\u5B8C\u6210" }) : null,
            /* @__PURE__ */ jsx2("span", { children: sessionId.slice(0, 8) })
          ] })
        ] })
      ] }),
      w && w.status === "running" ? /* @__PURE__ */ jsxs2("div", { className: "step", children: [
        /* @__PURE__ */ jsx2("span", { children: w.phase || "\u8DDF\u8FDB\u4E2D" }),
        /* @__PURE__ */ jsx2("span", { className: "elapsed", children: elapsed2(w.createdAtMs) })
      ] }) : null
    ] }),
    notices.length === 0 ? /* @__PURE__ */ jsx2("div", { className: "bt-empty", children: "\u8BE5\u4F1A\u8BDD\u8FD8\u6CA1\u6709\u56DE\u4F20\u5185\u5BB9" }) : notices.map((n) => /* @__PURE__ */ jsx2("div", { children: n.kind === "report" ? /* @__PURE__ */ jsxs2("div", { className: "bt-result", children: [
      /* @__PURE__ */ jsxs2("div", { className: "rh", children: [
        /* @__PURE__ */ jsx2("span", { className: "tick", children: "\u2713" }),
        /* @__PURE__ */ jsx2("span", { className: "name", children: n.text })
      ] }),
      /* @__PURE__ */ jsx2("div", { className: "rbody", children: n.body ?? "" })
    ] }) : /* @__PURE__ */ jsxs2("div", { className: "bt-dispatch", children: [
      /* @__PURE__ */ jsx2("span", { className: "glyph", children: "D" }),
      /* @__PURE__ */ jsxs2("span", { className: "body", children: [
        /* @__PURE__ */ jsx2("span", { className: "name", children: n.text }),
        /* @__PURE__ */ jsxs2("span", { className: "meta", children: [
          /* @__PURE__ */ jsx2("span", { className: "bt-chip ok", children: "\u5DF2\u6D3E\u53D1" }),
          /* @__PURE__ */ jsx2("span", { children: relTime(n.ts) })
        ] })
      ] })
    ] }) }, n.id))
  ] }) }) });
}

// src/panels.tsx
import { Fragment, jsx as jsx3, jsxs as jsxs3 } from "react/jsx-runtime";
var DISCIPLINE_LABEL = {
  "escalate-only": "\u4EC5\u5347\u7EA7",
  disciplined: "\u7EAA\u5F8B\u4EE3\u6279",
  relaxed: "\u5BBD\u677E\u4EE3\u6279"
};
function SettingsPanel({ engine }) {
  const { snapshot, updateSettings } = useButler(engine);
  const s = snapshot.settings;
  return /* @__PURE__ */ jsxs3("div", { className: "bt-panel", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsx3("h2", { className: "bt-sec-title", children: "\u6CE8\u610F\u529B / \u7EAA\u5F8B\u8BBE\u7F6E" }),
    /* @__PURE__ */ jsxs3("div", { className: "bt-set-row", children: [
      /* @__PURE__ */ jsx3("span", { className: "lbl", children: "\u6682\u505C\u81EA\u6CBB\uFF08kill switch\uFF09" }),
      /* @__PURE__ */ jsx3("div", { className: "bt-switch" + (s.killSwitch ? " on" : ""), onClick: () => updateSettings({ killSwitch: !s.killSwitch }) })
    ] }),
    /* @__PURE__ */ jsxs3("div", { className: "bt-set-row", style: { flexDirection: "column", alignItems: "stretch", gap: 6 }, children: [
      /* @__PURE__ */ jsx3("span", { className: "lbl", children: "\u5BA1\u6279\u7EAA\u5F8B\u6863\u4F4D" }),
      /* @__PURE__ */ jsx3("div", { className: "bt-seg", children: Object.keys(DISCIPLINE_LABEL).map((k) => /* @__PURE__ */ jsx3("button", { className: s.discipline === k ? "on" : "", onClick: () => updateSettings({ discipline: k }), children: DISCIPLINE_LABEL[k] }, k)) })
    ] }),
    /* @__PURE__ */ jsx3("p", { className: "bt-note", style: { marginTop: 8 }, children: "\u4EE3\u6279\u7559\u75D5 who=butler \xB7 rule=\u6761\u6B3E\u7F16\u53F7\uFF1B\u9AD8\u5371\u4E00\u5F8B\u5347\u7EA7\uFF0C\u4E0D\u731C\u6D4B\u3002" })
  ] });
}
function DisciplinePanel({ engine }) {
  const { snapshot } = useButler(engine);
  return /* @__PURE__ */ jsxs3("div", { className: "bt-panel", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsx3("h2", { className: "bt-sec-title", children: "\u5B89\u5168\u7EAA\u5F8B" }),
    /* @__PURE__ */ jsxs3("div", { className: "bt-kv", children: [
      /* @__PURE__ */ jsx3("span", { children: "\u5141\u8BB8\u4EE3\u6279" }),
      /* @__PURE__ */ jsx3("b", { children: "\u6784\u5EFA / \u6D4B\u8BD5 / lint / \u8BFB\u6587\u4EF6 / \u5907\u4EFD" })
    ] }),
    /* @__PURE__ */ jsxs3("div", { className: "bt-kv", children: [
      /* @__PURE__ */ jsx3("span", { children: "\u7981\u6B62\u4EE3\u6279" }),
      /* @__PURE__ */ jsx3("b", { className: "no", children: "\u53D1\u5E03 / \u63A8\u9001 / \u5220\u9664 / \u652F\u4ED8 / \u51ED\u636E" })
    ] }),
    /* @__PURE__ */ jsxs3("div", { className: "bt-kv", children: [
      /* @__PURE__ */ jsx3("span", { children: "\u4E0D\u786E\u5B9A" }),
      /* @__PURE__ */ jsx3("b", { children: "\u7EAA\u5F8B\u6863\u4E0B\u5347\u7EA7\uFF0C\u5BBD\u677E\u6863\u4E0B\u653E\u884C" })
    ] }),
    /* @__PURE__ */ jsxs3("div", { className: "bt-kv", children: [
      /* @__PURE__ */ jsx3("span", { children: "\u5F53\u524D\u6863\u4F4D" }),
      /* @__PURE__ */ jsx3("b", { children: DISCIPLINE_LABEL[snapshot.settings.discipline] })
    ] }),
    /* @__PURE__ */ jsx3("p", { className: "bt-note", style: { marginTop: 8 }, children: "App \u5C42\u89C4\u5219\u5F15\u64CE\uFF1A\u7531 assessToolRisk \u767D\u540D\u5355\u88C1\u51B3\uFF0C\u9AD8\u5371\u786C\u62A4\u680F\u4E0D\u4EA4\u7ED9\u6A21\u578B\u88C1\u91CF\u3002" })
  ] });
}
function RosterPanel({ engine }) {
  const { snapshot } = useButler(engine);
  const running = snapshot.workers.filter((w) => w.status === "running");
  const done = snapshot.workers.filter((w) => w.status === "done");
  const row = (label, list) => /* @__PURE__ */ jsxs3(Fragment, { children: [
    /* @__PURE__ */ jsxs3("h2", { className: "bt-sec-title", style: { marginTop: 12 }, children: [
      label,
      " ",
      /* @__PURE__ */ jsx3("span", { style: { opacity: 0.8 }, children: list.length })
    ] }),
    list.length === 0 ? /* @__PURE__ */ jsx3("div", { className: "bt-empty", children: "\u65E0" }) : list.slice().reverse().map((w) => /* @__PURE__ */ jsxs3("div", { className: "bt-wb-item", children: [
      /* @__PURE__ */ jsx3("span", { className: "txt", children: w.task }),
      /* @__PURE__ */ jsx3("span", { className: "when", children: w.status === "running" ? w.phase || "\u8FD0\u884C\u4E2D" : relTime(w.doneAtMs || w.updatedAtMs) })
    ] }, w.sessionId))
  ] });
  return /* @__PURE__ */ jsxs3("div", { className: "bt-panel", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsx3("h2", { className: "bt-sec-title", children: "\u6D3E\u53D1\u53F0\u8D26 \xB7 \u4EE3\u7BA1\u4F1A\u8BDD" }),
    row("\u8FD0\u884C\u4E2D", running),
    row("\u5DF2\u7ED3\u7B97", done)
  ] });
}

// src/main.tsx
import { jsx as jsx4, jsxs as jsxs4 } from "react/jsx-runtime";
function MainWindow({ engine }) {
  const { snapshot } = useButler(engine);
  const [tab, setTab] = useState4("butler");
  const workers = snapshot.workers;
  const active = tab !== "butler" && workers.some((w) => w.sessionId === tab) ? tab : "butler";
  return /* @__PURE__ */ jsxs4("div", { className: "bt-root", children: [
    /* @__PURE__ */ jsx4(Styles, {}),
    /* @__PURE__ */ jsxs4("div", { className: "bt-mainpane", children: [
      /* @__PURE__ */ jsxs4("div", { className: "bt-tabs", children: [
        /* @__PURE__ */ jsxs4("button", { className: "bt-tab" + (active === "butler" ? " on" : ""), onClick: () => setTab("butler"), children: [
          "\u603B\u7BA1\u5BB6",
          snapshot.busy ? /* @__PURE__ */ jsx4("span", { className: "dot" }) : null
        ] }),
        workers.slice().reverse().slice(0, 6).map((w) => /* @__PURE__ */ jsxs4(
          "button",
          {
            className: "bt-tab" + (active === w.sessionId ? " on" : ""),
            onClick: () => setTab(w.sessionId),
            title: w.task,
            children: [
              /* @__PURE__ */ jsx4("span", { className: "dot" + (w.status === "done" ? " done" : "") }),
              w.task.length > 12 ? w.task.slice(0, 12) + "\u2026" : w.task
            ]
          },
          w.sessionId
        )),
        /* @__PURE__ */ jsx4("span", { className: "bt-tab-spacer" })
      ] }),
      active === "butler" ? /* @__PURE__ */ jsx4(ChatView, { engine, onOpenWorker: (id) => setTab(id) }) : /* @__PURE__ */ jsx4(WorkerView, { engine, sessionId: active })
    ] }),
    /* @__PURE__ */ jsx4(Workbench, { engine, onOpenWorker: (id) => setTab(id) })
  ] });
}
function setup(ctx) {
  const engine = new ButlerEngine(ctx.agent, ctx.storage);
  void engine.start();
  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 6,
      viewId: "butler",
      title: "\u603B\u7BA1\u5BB6",
      icon: "M12 3a4 4 0 0 1 4 4v1.5a2 2 0 0 1 2 2V21a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V10.5a2 2 0 0 1 2-2V7a4 4 0 0 1 4-4zm2 5.5V7a2 2 0 1 0-4 0v1.5h4z"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "butler",
      title: "\u603B\u7BA1\u5BB6",
      component: async () => ({ default: () => /* @__PURE__ */ jsx4(MainWindow, { engine }) })
    }),
    ctx.slots.inject("surface.canvas", {
      viewId: "butler-roster",
      title: "\u6D3E\u53D1\u53F0\u8D26",
      component: async () => ({ default: () => /* @__PURE__ */ jsx4(RosterPanel, { engine }) })
    }),
    ctx.slots.inject("panel.sidebar", {
      order: 6,
      viewId: "butler",
      title: "\u6CE8\u610F\u529B\u8BBE\u7F6E",
      component: async () => ({ default: () => /* @__PURE__ */ jsx4(SettingsPanel, { engine }) })
    }),
    ctx.slots.inject("panel.canvas", {
      order: 6,
      viewId: "butler-roster",
      title: "\u5B89\u5168\u7EAA\u5F8B",
      component: async () => ({ default: () => /* @__PURE__ */ jsx4(DisciplinePanel, { engine }) })
    }),
    ctx.slots.inject("user.menu", {
      id: "butler-open",
      title: "\u6253\u5F00\u603B\u7BA1\u5BB6",
      action: { kind: "openView", viewId: "butler" }
    })
  ];
  return {
    dispose() {
      engine.stop();
      for (const d of disposers) d.dispose();
    }
  };
}
export {
  setup
};
