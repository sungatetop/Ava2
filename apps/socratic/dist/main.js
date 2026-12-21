// src/main.tsx
import { useCallback, useEffect as useEffect4, useRef, useState as useState3 } from "react";

// src/canvas.tsx
import { useEffect as useEffect2, useState } from "react";

// src/styles.ts
import { useEffect } from "react";
var ACCENT = "#1f9e8f";
var CSS = `
.sc-root{height:100%;display:flex;flex-direction:column;box-sizing:border-box;color:var(--ava-label-primary);
  background:var(--ava-bg-base);font-size:13px;line-height:1.6;--sc-accent:${ACCENT}}
.sc-picker{flex:0 0 auto;display:flex;gap:8px;align-items:center;padding:10px 16px;
  border-bottom:0.5px solid var(--ava-border-l2);background:var(--ava-bg-layer-1);flex-wrap:wrap}
.sc-picker label{font-size:11px;color:var(--ava-label-tertiary);white-space:nowrap}
.sc-select{height:30px;border-radius:var(--ava-radius-sm);border:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-base);color:var(--ava-label-primary);font:inherit;font-size:12px;padding:0 8px;max-width:280px}
.sc-btn{height:30px;padding:0 14px;border-radius:var(--ava-radius-pill);border:0;background:var(--sc-accent);
  color:#fff;font:inherit;font-size:12px;font-weight:500;cursor:pointer;white-space:nowrap}
.sc-btn:disabled{opacity:.5;cursor:default}
.sc-meta{font-size:11px;color:var(--ava-label-tertiary);font-family:var(--ava-font-mono)}
.sc-body{flex:1;min-height:0;overflow-y:auto;padding:var(--ava-space-4) var(--ava-space-5)}
.sc-question{border:0.5px solid color-mix(in srgb,var(--sc-accent) 40%,transparent);border-radius:var(--ava-radius-md);
  background:color-mix(in srgb,var(--sc-accent) 6%,transparent);padding:var(--ava-space-3);margin-bottom:var(--ava-space-4)}
.sc-question .hd{display:flex;align-items:center;gap:8px;margin-bottom:6px}
.sc-chip{display:inline-flex;align-items:center;height:20px;padding:0 8px;border-radius:var(--ava-radius-pill);
  font-size:10.5px;font-weight:500;color:var(--sc-accent);background:color-mix(in srgb,var(--sc-accent) 12%,transparent)}
.sc-question p{margin:0;white-space:pre-wrap;font-size:13px;line-height:1.75}
.sc-dialogue{display:flex;flex-direction:column;gap:var(--ava-space-3);max-width:66ch}
.sc-msg{display:flex;gap:var(--ava-space-2)}
.sc-ava{width:24px;height:24px;border-radius:50%;flex:0 0 auto;display:grid;place-items:center;
  font-size:11px;font-weight:700;color:#fff;background:var(--sc-accent)}
.sc-ava.student{background:var(--ava-label-tertiary)}
.sc-bubble{border-radius:var(--ava-radius-md);padding:var(--ava-space-3);font-size:13px;line-height:1.75;
  background:var(--ava-bg-layer-1);border:0.5px solid var(--ava-border-l2);max-width:100%;white-space:pre-wrap}
.sc-msg.me .sc-bubble{background:var(--ava-interactive-bg-hover);border-color:transparent}
.sc-why{display:block;margin-top:6px;font-size:11px;color:var(--ava-label-tertiary)}
.sc-empty{color:var(--ava-label-tertiary);font-size:12px;text-align:center;padding:var(--ava-space-5) 0}
.sc-err{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-4);
  color:var(--ava-label-secondary);font-size:12px;line-height:1.8}
.sc-inputbar{flex:0 0 auto;display:flex;gap:8px;padding:10px 16px;border-top:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-layer-1)}
.sc-inputbar input{flex:1;min-width:0;height:34px;border-radius:var(--ava-radius-pill);
  border:0.5px solid var(--ava-border-l2);background:var(--ava-bg-base);padding:0 14px;font:inherit;font-size:13px;
  color:var(--ava-label-primary);outline:none}
.sc-inputbar input:focus{border-color:var(--sc-accent);box-shadow:0 0 0 2px color-mix(in srgb,var(--sc-accent) 18%,transparent)}
.sc-send{width:34px;height:34px;border-radius:50%;border:0;flex:0 0 auto;cursor:pointer;
  background:var(--sc-accent);color:#fff;display:grid;place-items:center;font-size:15px}
.sc-send:disabled{opacity:.45;cursor:default}
.sc-steps{padding:var(--ava-space-4);height:100%;overflow-y:auto;display:flex;flex-direction:column;gap:var(--ava-space-2)}
.sc-sec-title{font-size:11px;font-weight:600;color:var(--ava-label-tertiary);letter-spacing:.03em;margin:0 0 var(--ava-space-2)}
.sc-step{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:8px 10px 8px 34px;
  background:var(--ava-bg-layer-1);position:relative;font-size:12.5px;line-height:1.7;white-space:pre-wrap}
.sc-step .no{position:absolute;left:10px;top:9px;font-family:var(--ava-font-mono);font-size:11px;color:var(--ava-label-tertiary)}
.sc-step.latest{border-color:var(--sc-accent);box-shadow:inset 2px 0 0 var(--sc-accent)}
.sc-panel{padding:var(--ava-space-4)}
.sc-card{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-3);
  background:var(--ava-bg-layer-1)}
.sc-kv{display:flex;justify-content:space-between;font-size:12px;color:var(--ava-label-secondary);padding:3px 0;gap:10px}
.sc-kv b{color:var(--ava-label-primary);font-weight:600;font-family:var(--ava-font-mono)}
.sc-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(22px,1fr));gap:4px;margin-top:6px}
.sc-cell{height:22px;border-radius:5px;display:grid;place-items:center;font-size:10px;font-family:var(--ava-font-mono);
  background:var(--ava-interactive-bg-hover);color:var(--ava-label-tertiary)}
.sc-cell.on{background:color-mix(in srgb,var(--sc-accent) 55%,transparent);color:#fff}
.sc-spin{display:inline-block;width:12px;height:12px;border:2px solid var(--ava-border-l2);border-top-color:var(--sc-accent);
  border-radius:50%;animation:sc-rot .8s linear infinite;vertical-align:-2px;margin-right:6px}
@keyframes sc-rot{to{transform:rotate(360deg)}}
`;
function Styles() {
  useEffect(() => {
    if (document.getElementById("sc-styles")) return;
    const el = document.createElement("style");
    el.id = "sc-styles";
    el.textContent = CSS;
    document.head.appendChild(el);
  }, []);
  return null;
}

// src/canvas.tsx
import { jsx, jsxs } from "react/jsx-runtime";
function Canvas({ agent, events, storage }) {
  const [sess, setSess] = useState(null);
  useEffect2(() => {
    let alive = true;
    const d = events.on("socratic.turn", (e) => {
      if (alive) setSess(e);
    });
    void storage.get("session").then((s) => {
      if (alive && s) setSess(s);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage]);
  const mentorTurns = sess ? sess.turns.filter((t) => t.role === "mentor") : [];
  return /* @__PURE__ */ jsxs("div", { className: "sc-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsxs("div", { className: "sc-steps", children: [
      /* @__PURE__ */ jsx("p", { className: "sc-sec-title", children: "\u63A8\u7406\u677F\u4E66 \xB7 \u771F\u5B9E\u8FFD\u95EE\u5E8F\u5217" }),
      mentorTurns.length === 0 ? /* @__PURE__ */ jsx("div", { className: "sc-empty", children: "\u5F00\u59CB\u8FFD\u95EE\u540E\uFF0C\u5BFC\u5E08\u7684\u6BCF\u4E00\u8F6E\u5F15\u5BFC\u4F1A\u6C89\u6DC0\u5728\u8FD9\u91CC\u3002" }) : mentorTurns.map((t, i) => /* @__PURE__ */ jsxs("div", { className: "sc-step" + (i === mentorTurns.length - 1 ? " latest" : ""), children: [
        /* @__PURE__ */ jsx("span", { className: "no", children: i + 1 }),
        t.text
      ] }, i)),
      /* @__PURE__ */ jsx("div", { style: { height: "0.5px", background: "var(--ava-border-l2)", margin: "var(--ava-space-2) 0" } }),
      /* @__PURE__ */ jsx("p", { className: "sc-sec-title", children: "\u5B66\u751F\u4F5C\u7B54\u8BB0\u5F55" }),
      sess && sess.turns.filter((t) => t.role === "student").length > 0 ? sess.turns.filter((t) => t.role === "student").map((t, i) => /* @__PURE__ */ jsx("div", { className: "sc-card", style: { fontSize: 12, lineHeight: 1.7 }, children: t.text }, i)) : /* @__PURE__ */ jsx("div", { className: "sc-empty", children: "\u6682\u65E0\u4F5C\u7B54" })
    ] })
  ] });
}

// src/lib.ts
var MENTOR_RULE = "\u4F60\u662F\u4E00\u4F4D\u82CF\u683C\u62C9\u5E95\u5F0F\u5BFC\u5E08\u3002\u89C4\u5219\uFF1A\u53EA\u63D0\u51FA\u4E0B\u4E00\u4E2A\u5F15\u5BFC\u6027\u95EE\u9898\uFF0C\u7EDD\u4E0D\u76F4\u63A5\u7ED9\u7B54\u6848\u6216\u5B8C\u6574\u89E3\u6CD5\uFF1B\u6BCF\u6B21\u53EA\u95EE\u4E00\u4E2A\u95EE\u9898\uFF0C\u7B80\u77ED\uFF08\u4E0D\u8D85\u8FC7 60 \u5B57\uFF09\uFF1B\u82E5\u5B66\u751F\u8FDE\u7EED\u4E24\u6B21\u5361\u4F4F\uFF0C\u7ED9\u4E00\u53E5\u6700\u5C0F\u63D0\u793A\u800C\u4E0D\u662F\u7B54\u6848\u3002";
async function listWorkdirs(agent) {
  try {
    const sessions = await agent.listSessions() || [];
    const seen = /* @__PURE__ */ new Map();
    for (const s of [...sessions].sort((a, b) => Number(b.live) - Number(a.live))) {
      if (!s.workingDir || seen.has(s.workingDir)) continue;
      seen.set(s.workingDir, { workingDir: s.workingDir, sessionId: s.id });
    }
    return [...seen.values()];
  } catch {
    return [];
  }
}
async function listQuestionFiles(agent, w) {
  const out = [];
  const keep = (list) => {
    for (const f of list || []) {
      const n = f.name.toLowerCase();
      if ((n.endsWith(".md") || n.endsWith(".txt")) && !out.some((x) => x.path === f.path)) out.push(f);
    }
  };
  try {
    const root = await agent.listDirs(w.workingDir, { files: true });
    keep(root.files);
    for (const d of (root.entries || []).slice(0, 10)) {
      if (out.length >= 50) break;
      try {
        const sub = await agent.listDirs(d.path, { files: true });
        keep(sub.files);
      } catch {
      }
    }
  } catch {
  }
  return out;
}
function textOf(message) {
  const m = message;
  const blocks = Array.isArray(m?.blocks) ? m.blocks : [];
  return blocks.map((b) => {
    const r = b;
    return r?.type === "text" ? String(r.text ?? "") : "";
  }).join("");
}

// src/panels.tsx
import { useEffect as useEffect3, useState as useState2 } from "react";
import { Fragment, jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
function SidebarPanel({ agent, events, storage }) {
  const [sess, setSess] = useState2(null);
  useEffect3(() => {
    let alive = true;
    const d = events.on("socratic.turn", (e) => {
      if (alive) setSess(e);
    });
    void storage.get("session").then((s) => {
      if (alive && s) setSess(s);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage]);
  const mentor = sess ? sess.turns.filter((t) => t.role === "mentor").length : 0;
  const student = sess ? sess.turns.filter((t) => t.role === "student").length : 0;
  const cells = Math.max(10, mentor);
  return /* @__PURE__ */ jsxs2("div", { className: "sc-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "sc-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "sc-sec-title", children: "\u4EA4\u4E92\u7EDF\u8BA1\uFF08\u771F\u5B9E\uFF09" }),
      !sess ? /* @__PURE__ */ jsx2("div", { className: "sc-empty", children: "\u5C1A\u672A\u5F00\u59CB\u8FFD\u95EE" }) : /* @__PURE__ */ jsxs2(Fragment, { children: [
        /* @__PURE__ */ jsxs2("div", { className: "sc-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u9898\u76EE" }),
          /* @__PURE__ */ jsx2("b", { style: { fontFamily: "var(--ava-font-ui)" }, children: sess.questionName })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "sc-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u5BFC\u5E08\u8FFD\u95EE" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            mentor,
            " \u8F6E"
          ] })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "sc-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u5B66\u751F\u4F5C\u7B54" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            student,
            " \u6B21"
          ] })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "sc-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u4F1A\u8BDD" }),
          /* @__PURE__ */ jsx2("b", { children: sess.sessionId.slice(0, 8) })
        ] }),
        /* @__PURE__ */ jsx2("div", { className: "sc-grid", children: Array.from({ length: cells }).map((_, i) => /* @__PURE__ */ jsx2("div", { className: "sc-cell" + (i < mentor ? " on" : ""), children: i < mentor ? "\u25CF" : "" }, i)) }),
        /* @__PURE__ */ jsx2("p", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 8, marginBottom: 0 }, children: "\u6BCF\u683C\u4EE3\u8868\u4E00\u8F6E\u771F\u5B9E\u8FFD\u95EE\uFF1B\u6570\u636E\u6765\u81EA agent \u4F1A\u8BDD\u5B9E\u9645\u56DE\u590D\u3002" })
      ] })
    ] })
  ] });
}
function CanvasPanel({ agent, events, storage }) {
  const [sess, setSess] = useState2(null);
  useEffect3(() => {
    let alive = true;
    const d = events.on("socratic.turn", (e) => {
      if (alive) setSess(e);
    });
    void storage.get("session").then((s) => {
      if (alive && s) setSess(s);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage]);
  return /* @__PURE__ */ jsxs2("div", { className: "sc-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "sc-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "sc-sec-title", children: "\u4F1A\u8BDD\u4FE1\u606F" }),
      !sess ? /* @__PURE__ */ jsx2("div", { className: "sc-empty", children: "\u5C1A\u672A\u5F00\u59CB" }) : /* @__PURE__ */ jsxs2(Fragment, { children: [
        /* @__PURE__ */ jsxs2("div", { className: "sc-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u4F1A\u8BDD ID" }),
          /* @__PURE__ */ jsx2("b", { children: sess.sessionId.slice(0, 8) })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "sc-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u9898\u76EE\u6587\u4EF6" }),
          /* @__PURE__ */ jsx2("b", { style: { fontFamily: "var(--ava-font-ui)", wordBreak: "break-all" }, children: sess.questionName })
        ] }),
        /* @__PURE__ */ jsx2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 8, wordBreak: "break-all" }, children: sess.questionPath }),
        /* @__PURE__ */ jsx2("p", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 6 }, children: "\u8FFD\u95EE\u5185\u5BB9\u7531\u771F\u5B9E agent \u4F1A\u8BDD\u751F\u6210\uFF0C\u5BFC\u5E08\u7EA6\u675F\u4E3A\u300C\u53EA\u63D0\u95EE\u4E0D\u7ED9\u7B54\u6848\u300D\u3002" })
      ] })
    ] })
  ] });
}

// src/main.tsx
import { Fragment as Fragment2, jsx as jsx3, jsxs as jsxs3 } from "react/jsx-runtime";
function Main({ agent, events, storage }) {
  const [workdirs, setWorkdirs] = useState3([]);
  const [workdir, setWorkdir] = useState3(null);
  const [files, setFiles] = useState3([]);
  const [sess, setSess] = useState3(null);
  const [busy, setBusy] = useState3(false);
  const [input, setInput] = useState3("");
  const [error, setError] = useState3(null);
  const [retry, setRetry] = useState3(null);
  const [initTick, setInitTick] = useState3(0);
  const scrollRef = useRef(null);
  useEffect4(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [sess]);
  const publish = useCallback(async (s) => {
    setSess(s);
    await storage.set("session", s).catch(() => {
    });
    events.emit("socratic.turn", s);
  }, [storage, events]);
  const loadFiles = useCallback(async (w) => {
    try {
      const list = await listQuestionFiles(agent, w);
      setFiles(list);
      setError(list.length === 0 ? "\u8BE5\u5DE5\u4F5C\u533A\u672A\u627E\u5230 .md / .txt \u9898\u76EE\u6587\u4EF6\u3002" : null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setFiles([]);
    }
  }, [agent]);
  const selectWorkdir = useCallback(async (w) => {
    const apply = async () => {
      setWorkdir(w);
      setSess(null);
      void storage.set("workdir", w.workingDir).catch(() => {
      });
      await loadFiles(w);
    };
    setRetry({ kind: "files", w });
    await apply();
  }, [loadFiles, storage]);
  const init = useCallback(async () => {
    setRetry({ kind: "init" });
    const list = await listWorkdirs(agent);
    setWorkdirs(list);
    if (list.length === 0) {
      setError("\u672A\u627E\u5230\u4F1A\u8BDD\u5DE5\u4F5C\u533A\uFF1B\u8BF7\u5148\u5728\u5BF9\u8BDD\u9875\u6253\u5F00\u4E00\u4E2A\u4F1A\u8BDD\u3002");
      return;
    }
    const remembered = await storage.get("workdir").catch(() => void 0);
    const last = remembered ? list.find((w) => w.workingDir === remembered) : void 0;
    await selectWorkdir(last ?? list[0]);
  }, [agent, selectWorkdir, storage]);
  useEffect4(() => {
    void init();
  }, [init, initTick]);
  const awaitReply = useCallback((sid) => new Promise((resolve) => {
    let settled = false;
    let d = null;
    const tm = setTimeout(() => {
      if (settled) return;
      settled = true;
      if (d) d.dispose();
      resolve("");
    }, 9e4);
    const finish = async () => {
      if (settled) return;
      settled = true;
      clearTimeout(tm);
      if (d) d.dispose();
      try {
        const frames = await agent.getMessages(sid);
        let last = "";
        for (const f of frames || []) {
          const e = f;
          if (e.type === "assistant_message") {
            const t = textOf(e.message);
            if (t.trim()) last = t;
          }
        }
        resolve(last);
      } catch {
        resolve("");
      }
    };
    d = agent.onSessionEvent(sid, (frame) => {
      const t = frame.type;
      if (t === "turn_end" || t === "turn_report" || t === "session_closed") void finish();
    });
  }), [agent]);
  const askMentor = useCallback(async (sid, text, base) => {
    setBusy(true);
    setError(null);
    try {
      await agent.send(sid, text);
      const reply = await awaitReply(sid);
      await publish({
        ...base,
        turns: [...base.turns, { role: "mentor", text: reply || "\uFF08\u672A\u6536\u5230\u56DE\u590D\uFF09", ts: Date.now() }]
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [agent, awaitReply, publish]);
  const start = useCallback(async (f) => {
    if (!workdir || busy) return;
    setBusy(true);
    setError(null);
    setRetry({ kind: "start", f });
    try {
      const res = await agent.readWorkspaceFile(f.path, workdir.sessionId);
      const qText = res.text ?? "";
      const created = await agent.createSession(workdir.workingDir);
      const first = `${MENTOR_RULE}

\u3010\u9898\u76EE\u3011
${qText.slice(0, 2e3)}

\u8BF7\u5F00\u59CB\uFF1A\u5148\u5411\u5B66\u751F\u63D0\u51FA\u7B2C\u4E00\u4E2A\u5F15\u5BFC\u6027\u95EE\u9898\u3002`;
      await agent.send(created.id, first);
      const reply = await awaitReply(created.id);
      const s = {
        sessionId: created.id,
        questionPath: f.path,
        questionName: f.name,
        questionText: qText,
        turns: [{ role: "mentor", text: reply || "\uFF08\u672A\u6536\u5230\u5BFC\u5E08\u56DE\u590D\uFF0C\u8BF7\u68C0\u67E5\u6A21\u578B\u914D\u7F6E\uFF09", ts: Date.now() }]
      };
      await publish(s);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [agent, workdir, busy, awaitReply, publish]);
  const answer = useCallback(async () => {
    const text = input.trim();
    if (!sess || !text || busy) return;
    setBusy(true);
    setInput("");
    const withStudent = {
      ...sess,
      turns: [...sess.turns, { role: "student", text, ts: Date.now() }]
    };
    await publish(withStudent);
    setRetry({ kind: "ask", sid: sess.sessionId, text, base: withStudent });
    await askMentor(sess.sessionId, text, withStudent);
  }, [sess, input, busy, publish, askMentor]);
  const runRetry = useCallback(() => {
    if (!retry || busy) return;
    setError(null);
    switch (retry.kind) {
      case "init":
        setInitTick((t) => t + 1);
        break;
      case "files":
        void loadFiles(retry.w);
        break;
      case "start":
        void start(retry.f);
        break;
      case "ask":
        void askMentor(retry.sid, retry.text, retry.base);
        break;
    }
  }, [retry, busy, loadFiles, start, askMentor]);
  const mentorTurns = sess ? sess.turns.filter((t) => t.role === "mentor").length : 0;
  const studentTurns = sess ? sess.turns.filter((t) => t.role === "student").length : 0;
  return /* @__PURE__ */ jsxs3("div", { className: "sc-root", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsxs3("div", { className: "sc-picker", children: [
      /* @__PURE__ */ jsx3("label", { children: "\u5DE5\u4F5C\u533A" }),
      /* @__PURE__ */ jsxs3("select", { className: "sc-select", value: workdir?.workingDir ?? "", onChange: (e) => {
        const w = workdirs.find((x) => x.workingDir === e.target.value);
        if (w) void selectWorkdir(w);
      }, children: [
        workdirs.length === 0 && /* @__PURE__ */ jsx3("option", { value: "", children: "\u65E0\u53EF\u7528\u5DE5\u4F5C\u533A" }),
        workdirs.map((w) => /* @__PURE__ */ jsx3("option", { value: w.workingDir, children: w.workingDir }, w.workingDir))
      ] }),
      /* @__PURE__ */ jsx3("label", { children: "\u9898\u76EE" }),
      /* @__PURE__ */ jsxs3("select", { className: "sc-select", value: "", onChange: (e) => {
        const f = files.find((x) => x.path === e.target.value);
        if (f) void start(f);
      }, disabled: files.length === 0 || busy, children: [
        /* @__PURE__ */ jsx3("option", { value: "", children: files.length === 0 ? "\u65E0\u9898\u76EE\u6587\u4EF6" : `\u9009\u62E9\u9898\u76EE\uFF08${files.length}\uFF09\u2026` }),
        files.map((f) => /* @__PURE__ */ jsx3("option", { value: f.path, children: f.name }, f.path))
      ] }),
      /* @__PURE__ */ jsx3("button", { className: "sc-btn", onClick: () => {
        if (workdir) {
          setRetry({ kind: "files", w: workdir });
          void loadFiles(workdir);
        }
      }, disabled: !workdir || busy, children: "\u5237\u65B0" }),
      sess && /* @__PURE__ */ jsxs3("span", { className: "sc-meta", children: [
        "\u8FFD\u95EE ",
        mentorTurns,
        " \u8F6E \xB7 \u4F5C\u7B54 ",
        studentTurns,
        " \u6B21"
      ] })
    ] }),
    error ? /* @__PURE__ */ jsx3("div", { style: { padding: "12px 16px" }, children: /* @__PURE__ */ jsxs3("div", { className: "sc-err", children: [
      error,
      /* @__PURE__ */ jsx3("div", { style: { marginTop: 8 }, children: /* @__PURE__ */ jsx3("button", { className: "sc-btn", onClick: runRetry, disabled: busy, children: "\u91CD\u8BD5" }) })
    ] }) }) : null,
    /* @__PURE__ */ jsx3("div", { className: "sc-body", ref: scrollRef, children: busy && !sess ? /* @__PURE__ */ jsxs3("div", { className: "sc-empty", children: [
      /* @__PURE__ */ jsx3("span", { className: "sc-spin" }),
      "\u6B63\u5728\u5EFA\u7ACB\u771F\u5B9E\u4F1A\u8BDD\u5E76\u5411\u5BFC\u5E08\u63D0\u95EE\u2026"
    ] }) : !sess ? /* @__PURE__ */ jsx3("div", { className: "sc-empty", children: "\u8BF7\u9009\u62E9\u5DE5\u4F5C\u533A\u5E76\u6311\u9009\u9898\u76EE\u6587\u4EF6\uFF0C\u7CFB\u7EDF\u4F1A\u521B\u5EFA\u771F\u5B9E\u4F1A\u8BDD\u5F00\u59CB\u8FFD\u95EE\u3002" }) : /* @__PURE__ */ jsxs3(Fragment2, { children: [
      /* @__PURE__ */ jsxs3("div", { className: "sc-question", children: [
        /* @__PURE__ */ jsxs3("div", { className: "hd", children: [
          /* @__PURE__ */ jsx3("span", { className: "sc-chip", children: "\u9898\u76EE" }),
          /* @__PURE__ */ jsx3("span", { className: "sc-meta", children: sess.questionName })
        ] }),
        /* @__PURE__ */ jsx3("p", { children: sess.questionText.slice(0, 1200) })
      ] }),
      /* @__PURE__ */ jsxs3("div", { className: "sc-dialogue", children: [
        sess.turns.map((t, i) => /* @__PURE__ */ jsxs3("div", { className: "sc-msg" + (t.role === "student" ? " me" : ""), children: [
          /* @__PURE__ */ jsx3("div", { className: "sc-ava" + (t.role === "student" ? " student" : ""), children: t.role === "student" ? "\u751F" : "\u82CF" }),
          /* @__PURE__ */ jsxs3("div", { className: "sc-bubble", children: [
            t.text,
            /* @__PURE__ */ jsx3("span", { className: "sc-why", children: t.role === "student" ? "\u5B66\u751F\u81EA\u8FF0" : `\u5BFC\u5E08\u8FFD\u95EE \xB7 \u7B2C ${sess.turns.slice(0, i + 1).filter((x) => x.role === "mentor").length} \u8F6E` })
          ] })
        ] }, i)),
        busy && sess && /* @__PURE__ */ jsxs3("div", { className: "sc-empty", children: [
          /* @__PURE__ */ jsx3("span", { className: "sc-spin" }),
          "\u5BFC\u5E08\u6B63\u5728\u601D\u8003\u4E0B\u4E00\u4E2A\u95EE\u9898\u2026"
        ] })
      ] })
    ] }) }),
    /* @__PURE__ */ jsxs3("div", { className: "sc-inputbar", children: [
      /* @__PURE__ */ jsx3(
        "input",
        {
          value: input,
          placeholder: sess ? "\u4EE5\u5B66\u751F\u53E3\u543B\u4F5C\u7B54\uFF0C\u5BFC\u5E08\u4F1A\u7EE7\u7EED\u8FFD\u95EE\uFF08\u4E0D\u7ED9\u7B54\u6848\uFF09" : "\u8BF7\u5148\u9009\u62E9\u9898\u76EE",
          disabled: !sess || busy,
          onChange: (e) => setInput(e.target.value),
          onKeyDown: (e) => e.key === "Enter" && answer()
        }
      ),
      /* @__PURE__ */ jsx3("button", { className: "sc-send", onClick: answer, disabled: !sess || busy || !input.trim(), "aria-label": "\u53D1\u9001", children: "\u2191" })
    ] })
  ] });
}
function setup(ctx) {
  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 9,
      viewId: "socratic",
      title: "\u82CF\u683C\u62C9\u5E95\u5B9E\u9A8C\u5BA4",
      icon: "M14 2a1 1 0 0 1 1 1v2.1c1.8.3 3 1.9 3 3.9s-1.2 3.6-3 3.9V21a1 1 0 0 1-2 0v-8.1c-1.8-.3-3-1.9-3-3.9s1.2-3.6 3-3.9V3a1 1 0 0 1 1-1zm0 8a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM5 8a1 1 0 0 1 1 1 1 1 0 0 1-1 1H4a1 1 0 0 1 0-2h1z"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "socratic",
      title: "\u82CF\u683C\u62C9\u5E95\u5B9E\u9A8C\u5BA4",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Main, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("surface.canvas", {
      viewId: "socratic-board",
      title: "\u89E3\u9898\u677F\u4E66",
      description: "\u771F\u5B9E\u8FFD\u95EE\u5E8F\u5217\u4E0E\u4F5C\u7B54\u8BB0\u5F55",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Canvas, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("panel.sidebar", {
      order: 9,
      viewId: "socratic",
      title: "\u4EA4\u4E92\u7EDF\u8BA1",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(SidebarPanel, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("panel.canvas", {
      order: 9,
      viewId: "socratic-board",
      title: "\u4F1A\u8BDD\u4FE1\u606F",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(CanvasPanel, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    })
  ];
  return { dispose() {
    for (const d of disposers) d.dispose();
  } };
}
export {
  setup
};
