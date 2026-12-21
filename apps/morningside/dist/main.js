// src/main.tsx
import { useCallback, useEffect, useState } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
var CSS = `
.ms-root{height:100%;overflow:auto;box-sizing:border-box;font-size:13px;line-height:1.6;
  color:var(--ava-label-primary)}
.ms-inner{padding:var(--ava-space-5) var(--ava-space-5);max-width:760px;margin:0 auto}
.ms-head{margin-bottom:var(--ava-space-4)}
.ms-eyebrow{font-size:11px;color:var(--ava-label-tertiary);letter-spacing:.03em}
.ms-title{margin:var(--ava-space-1) 0 0;font-size:22px;font-weight:700;letter-spacing:-.4px;line-height:1.25}
.ms-sub{margin:var(--ava-space-1) 0 0;font-size:13px;color:var(--ava-label-secondary)}
.ms-card{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  background:var(--ava-bg-layer-1);padding:var(--ava-space-4);margin-top:var(--ava-space-3)}
.ms-card-hd{display:flex;align-items:center;gap:var(--ava-space-2);margin-bottom:var(--ava-space-3)}
.ms-card-title{font-size:12px;font-weight:600;margin:0}
.ms-card-hd .ms-spacer{flex:1}
.ms-chip{display:inline-flex;align-items:center;height:20px;padding:0 8px;border-radius:var(--ava-radius-pill);
  font-size:10.5px;color:var(--ava-label-tertiary);background:var(--ava-interactive-bg-hover)}
.ms-item{display:flex;align-items:flex-start;gap:var(--ava-space-3);padding:var(--ava-space-2) 0}
.ms-item+.ms-item{border-top:0.5px solid var(--ava-border-l1)}
.ms-idx{width:22px;height:22px;border-radius:50%;flex:0 0 auto;display:grid;place-items:center;
  font-size:11px;font-weight:700;background:var(--ava-interactive-bg-hover);color:var(--ava-label-secondary)}
.ms-item.hot .ms-idx{background:var(--ava-state-business-primary);color:#fff}
.ms-body{flex:1;min-width:0}
.ms-line{font-size:13px;font-weight:600}
.ms-item .ms-line{font-weight:500}
.ms-meta{font-size:11px;color:var(--ava-label-tertiary);margin-top:2px}
.ms-meta .mono{font-family:var(--ava-font-mono)}
.ms-empty{color:var(--ava-label-tertiary);font-size:12px;text-align:center;padding:var(--ava-space-5) 0}
.ms-err{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  padding:var(--ava-space-4);color:var(--ava-label-secondary);font-size:12px;line-height:1.8}
.ms-actions{display:flex;gap:var(--ava-space-2);margin-top:var(--ava-space-2);flex-wrap:wrap}
.ms-btn{height:26px;padding:0 12px;border-radius:var(--ava-radius-pill);border:0.5px solid var(--ava-border-l2);
  background:transparent;color:var(--ava-label-secondary);font:inherit;font-size:11px;cursor:pointer}
.ms-btn:hover{background:var(--ava-interactive-bg-hover)}
.ms-btn.go{color:var(--ava-state-success);border-color:color-mix(in srgb,var(--ava-state-success) 40%,transparent)}
.ms-btn.danger{color:var(--ava-state-danger);border-color:color-mix(in srgb,var(--ava-state-danger) 40%,transparent)}
.ms-btn.primary{background:var(--ava-state-business-primary);border-color:var(--ava-state-business-primary);color:#fff}
.ms-question{font-size:13px;font-weight:600}
.ms-opt{display:inline-flex;align-items:center;height:26px;padding:0 12px;border-radius:var(--ava-radius-pill);
  border:0.5px solid var(--ava-border-l2);background:var(--ava-bg-layer-1);font:inherit;font-size:12px;
  cursor:pointer;color:var(--ava-label-primary)}
.ms-opt:hover{border-color:var(--ava-state-business-primary);color:var(--ava-state-business-primary)}
.ms-opt.on{background:var(--ava-state-business-primary);border-color:var(--ava-state-business-primary);color:#fff}
.ms-phase{font-size:10.5px;font-weight:600;letter-spacing:.02em}
.ms-phase.active{color:var(--ava-state-business-primary)}
.ms-phase.paused{color:var(--ava-state-warning)}
.ms-phase.blocked{color:var(--ava-state-danger)}
.ms-phase.complete{color:var(--ava-state-success)}
.ms-live{width:7px;height:7px;border-radius:50%;background:var(--ava-state-success);flex:0 0 auto}
.ms-goal{padding:var(--ava-space-4);display:flex;flex-direction:column;gap:var(--ava-space-3);height:100%;overflow:auto}
.ms-ring{display:block;margin:0 auto}
.ms-goal-obj{font-size:13px;font-weight:600;text-align:center;line-height:1.5}
.ms-kv{display:flex;justify-content:space-between;font-size:12px;color:var(--ava-label-secondary);padding:2px 0}
.ms-kv b{color:var(--ava-label-primary);font-weight:600;font-family:var(--ava-font-mono)}
.ms-tl{height:100%;overflow:auto;padding:var(--ava-space-4);display:flex;flex-direction:column;gap:var(--ava-space-2)}
.ms-tl-item{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);
  background:var(--ava-bg-layer-1);padding:var(--ava-space-2) var(--ava-space-3)}
.ms-tl-item .hd{display:flex;align-items:center;gap:var(--ava-space-2)}
.ms-tl-item .title{font-size:12px;font-weight:600;flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.ms-tl-item .meta{font-size:10.5px;color:var(--ava-label-tertiary);margin-top:2px;font-family:var(--ava-font-mono)}
`;
var PHASE_LABEL = {
  active: "\u8FDB\u884C\u4E2D",
  paused: "\u5DF2\u6682\u505C",
  blocked: "\u53D7\u963B",
  complete: "\u5DF2\u5B8C\u6210",
  "": "\u65E0\u76EE\u6807"
};
function relTime(ms) {
  if (!ms) return "\u2014";
  const diff = Date.now() - ms;
  const m = Math.floor(diff / 6e4);
  if (m < 1) return "\u521A\u521A";
  if (m < 60) return `${m} \u5206\u949F\u524D`;
  const hh = Math.floor(m / 60);
  if (hh < 24) return `${hh} \u5C0F\u65F6\u524D`;
  const d = Math.floor(hh / 24);
  if (d < 7) return `${d} \u5929\u524D`;
  return new Date(ms).toLocaleDateString("zh-CN");
}
async function loadBrief(agent) {
  const sessions = await agent.listSessions() || [];
  const recent = [...sessions].sort((a, b) => (b.updatedAtMs || 0) - (a.updatedAtMs || 0)).slice(0, 6);
  const todos = [];
  const pending = [];
  let goal = null;
  for (const s of recent) {
    try {
      const t = await agent.getTodos(s.id) || [];
      for (const x of t) {
        if (x.status !== "completed") {
          todos.push({ sessionId: s.id, sessionTitle: s.title, content: x.content, status: x.status });
        }
      }
    } catch (_) {
    }
    try {
      const p = await agent.getPending(s.id) || [];
      for (const it of p) pending.push({ sessionId: s.id, sessionTitle: s.title, item: it });
    } catch (_) {
    }
    if (!goal) {
      try {
        const g = await agent.getGoal(s.id);
        if (g && g.phase !== "complete") goal = { sessionId: s.id, sessionTitle: s.title, goal: g };
      } catch (_) {
      }
    }
  }
  return { sessions: recent, todos, pending, goal };
}
function useBrief(agent) {
  const [state, setState] = useState({
    loading: true,
    error: null,
    data: null
  });
  const reload = useCallback(() => {
    let alive = true;
    setState((s) => ({ ...s, loading: true }));
    loadBrief(agent).then((data) => alive && setState({ loading: false, error: null, data })).catch((e) => {
      alive && setState({ loading: false, error: e instanceof Error ? e : new Error(String(e)), data: null });
    });
    return () => {
      alive = false;
    };
  }, [agent]);
  useEffect(reload, [reload]);
  return { ...state, reload };
}
function Styles() {
  useEffect(() => {
    if (document.getElementById("ms-styles")) return;
    const el = document.createElement("style");
    el.id = "ms-styles";
    el.textContent = CSS;
    document.head.appendChild(el);
  }, []);
  return null;
}
function Main({ agent }) {
  const { loading, error, data, reload } = useBrief(agent);
  if (loading) return null;
  if (error) {
    return /* @__PURE__ */ jsxs("div", { className: "ms-root", children: [
      /* @__PURE__ */ jsx(Styles, {}),
      /* @__PURE__ */ jsx("div", { className: "ms-inner", children: /* @__PURE__ */ jsxs("div", { className: "ms-err", children: [
        "\u8FB9\u8F66\u4E0D\u53EF\u8FBE\uFF0C\u65E0\u6CD5\u6C47\u603B\u7B80\u62A5\uFF1A",
        error.message,
        "\u3002\u786E\u8BA4 ava2 \u5B9E\u4F8B\u5DF2\u542F\u52A8\u540E\u5237\u65B0\u91CD\u8BD5\u3002"
      ] }) })
    ] });
  }
  const { sessions, todos, pending, goal } = data;
  const inProgress = todos.filter((t) => t.status === "in_progress");
  const rest = todos.filter((t) => t.status === "pending");
  const top3 = [...inProgress, ...rest].slice(0, 3);
  const approvals = pending.filter((p) => p.item.kind === "approval");
  const planReviews = pending.filter((p) => p.item.kind === "plan_review");
  const questions = pending.filter((p) => p.item.kind === "question");
  return /* @__PURE__ */ jsxs("div", { className: "ms-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsxs("div", { className: "ms-inner", children: [
      /* @__PURE__ */ jsxs("header", { className: "ms-head", children: [
        /* @__PURE__ */ jsx("div", { className: "ms-eyebrow", children: (/* @__PURE__ */ new Date()).toLocaleDateString("zh-CN", { weekday: "long", month: "long", day: "numeric" }) }),
        /* @__PURE__ */ jsx("h1", { className: "ms-title", children: "\u65E9\u4E0A\u597D\u3002\u8FD9\u91CC\u662F\u4ECA\u5929\u7684\u6982\u51B5\u3002" }),
        /* @__PURE__ */ jsx("p", { className: "ms-sub", children: "\u7531\u4F60\u7684\u4F1A\u8BDD\u3001\u5F85\u529E\u4E0E\u76EE\u6807\u5B9E\u65F6\u6C47\u603B\uFF1B\u70B9\u4EFB\u4F55\u4E00\u6761\u56DE\u586B\u9879\u5373\u53EF\u5904\u7406\u3002" })
      ] }),
      /* @__PURE__ */ jsxs("section", { className: "ms-card", children: [
        /* @__PURE__ */ jsxs("div", { className: "ms-card-hd", children: [
          /* @__PURE__ */ jsx("h2", { className: "ms-card-title", children: "\u4ECA\u65E5\u4E09\u4EF6\u8981\u4E8B" }),
          /* @__PURE__ */ jsx("div", { className: "ms-spacer" }),
          /* @__PURE__ */ jsxs("span", { className: "ms-chip", children: [
            "\u5F85\u529E ",
            todos.length
          ] })
        ] }),
        top3.length === 0 ? /* @__PURE__ */ jsx("div", { className: "ms-empty", children: "\u6CA1\u6709\u672A\u5B8C\u6210\u7684\u5F85\u529E\u2014\u2014\u653E\u677E\u4E00\u4E0B\uFF0C\u6216\u53BB\u4F1A\u8BDD\u91CC\u6D3E\u4E2A\u65B0\u4EFB\u52A1\u3002" }) : top3.map((t, i) => /* @__PURE__ */ jsxs("div", { className: "ms-item" + (i === 0 ? " hot" : ""), children: [
          /* @__PURE__ */ jsx("div", { className: "ms-idx", children: String(i + 1) }),
          /* @__PURE__ */ jsxs("div", { className: "ms-body", children: [
            /* @__PURE__ */ jsx("div", { className: "ms-line", children: t.content }),
            /* @__PURE__ */ jsxs("div", { className: "ms-meta", children: [
              /* @__PURE__ */ jsx("span", { className: "mono", children: t.sessionId.slice(0, 8) }),
              " \xB7 ",
              t.sessionTitle
            ] })
          ] })
        ] }, t.sessionId + ":" + t.content))
      ] }),
      /* @__PURE__ */ jsxs("section", { className: "ms-card", children: [
        /* @__PURE__ */ jsxs("div", { className: "ms-card-hd", children: [
          /* @__PURE__ */ jsx("h2", { className: "ms-card-title", children: "\u5F85\u56DE\u586B" }),
          /* @__PURE__ */ jsx("div", { className: "ms-spacer" }),
          /* @__PURE__ */ jsx("span", { className: "ms-chip", children: String(approvals.length + planReviews.length) })
        ] }),
        approvals.length + planReviews.length === 0 ? /* @__PURE__ */ jsx("div", { className: "ms-empty", children: "\u6682\u65E0\u9700\u8981\u4F60\u56DE\u586B\u7684\u5BA1\u6279\u6216\u8BA1\u5212\u8BC4\u5BA1\u3002" }) : [...approvals, ...planReviews].map((p) => /* @__PURE__ */ jsx("div", { className: "ms-item", children: /* @__PURE__ */ jsxs("div", { className: "ms-body", children: [
          /* @__PURE__ */ jsx("div", { className: "ms-line", children: p.item.kind === "approval" ? `\u5BA1\u6279\uFF1A${p.item.tool || "\u5DE5\u5177\u6267\u884C"}` : "\u8BA1\u5212\u8BC4\u5BA1" }),
          /* @__PURE__ */ jsxs("div", { className: "ms-meta", children: [
            /* @__PURE__ */ jsx("span", { className: "mono", children: p.sessionId.slice(0, 8) }),
            " \xB7 ",
            p.sessionTitle
          ] }),
          /* @__PURE__ */ jsx("div", { className: "ms-actions", children: p.item.kind === "approval" ? /* @__PURE__ */ jsxs(Fragment, { children: [
            /* @__PURE__ */ jsx("button", { className: "ms-btn go", onClick: () => agent.replyApproval(p.sessionId, p.item.requestId, "approve").then(reload), children: "\u6279\u51C6" }),
            /* @__PURE__ */ jsx("button", { className: "ms-btn danger", onClick: () => agent.replyApproval(p.sessionId, p.item.requestId, "deny").then(reload), children: "\u62D2\u7EDD" })
          ] }) : /* @__PURE__ */ jsxs(Fragment, { children: [
            /* @__PURE__ */ jsx("button", { className: "ms-btn go", onClick: () => agent.replyPlanReview(p.sessionId, p.item.requestId, "approve").then(reload), children: "\u901A\u8FC7" }),
            /* @__PURE__ */ jsx("button", { className: "ms-btn danger", onClick: () => agent.replyPlanReview(p.sessionId, p.item.requestId, "keep_planning").then(reload), children: "\u7EE7\u7EED\u89C4\u5212" })
          ] }) })
        ] }) }, p.item.requestId))
      ] }),
      questions.length > 0 && /* @__PURE__ */ jsxs("section", { className: "ms-card", children: [
        /* @__PURE__ */ jsxs("div", { className: "ms-card-hd", children: [
          /* @__PURE__ */ jsx("h2", { className: "ms-card-title", children: "\u9700\u8981\u4F60\u51B3\u7B56" }),
          /* @__PURE__ */ jsx("div", { className: "ms-spacer" }),
          /* @__PURE__ */ jsx("span", { className: "ms-chip", children: String(questions.length) })
        ] }),
        questions.map((p) => /* @__PURE__ */ jsx(QuestionBlock, { row: p, agent, reload }, p.item.requestId))
      ] }),
      /* @__PURE__ */ jsxs("section", { className: "ms-card", children: [
        /* @__PURE__ */ jsxs("div", { className: "ms-card-hd", children: [
          /* @__PURE__ */ jsx("h2", { className: "ms-card-title", children: "\u6700\u8FD1\u4F1A\u8BDD" }),
          /* @__PURE__ */ jsx("div", { className: "ms-spacer" }),
          /* @__PURE__ */ jsx("span", { className: "ms-chip", children: String(sessions.length) })
        ] }),
        sessions.length === 0 ? /* @__PURE__ */ jsx("div", { className: "ms-empty", children: "\u8FD8\u6CA1\u6709\u4F1A\u8BDD\u3002\u53BB\u5BF9\u8BDD\u9875\u5F00\u4E00\u4E2A\u5427\u3002" }) : sessions.map((s) => /* @__PURE__ */ jsxs("div", { className: "ms-item", children: [
          s.live ? /* @__PURE__ */ jsx("span", { className: "ms-live", style: { marginTop: "6px" } }) : null,
          /* @__PURE__ */ jsxs("div", { className: "ms-body", children: [
            /* @__PURE__ */ jsx("div", { className: "ms-line", children: s.title || "\uFF08\u65E0\u6807\u9898\uFF09" }),
            /* @__PURE__ */ jsxs("div", { className: "ms-meta", children: [
              relTime(s.updatedAtMs),
              " \xB7 ",
              /* @__PURE__ */ jsx("span", { className: "mono", children: s.id.slice(0, 8) })
            ] })
          ] }),
          s.goalPhase ? /* @__PURE__ */ jsx("span", { className: "ms-phase " + s.goalPhase, children: PHASE_LABEL[s.goalPhase] || s.goalPhase }) : null
        ] }, s.id))
      ] })
    ] })
  ] });
}
function QuestionBlock({
  row,
  agent,
  reload
}) {
  const q = row.item.questions && row.item.questions[0] || null;
  const [sel, setSel] = useState([]);
  if (!q) {
    return /* @__PURE__ */ jsx("div", { className: "ms-item", children: /* @__PURE__ */ jsxs("div", { className: "ms-body", children: [
      /* @__PURE__ */ jsxs("div", { className: "ms-question", children: [
        "\u4F1A\u8BDD\u5411\u4F60\u63D0\u51FA\u4E86\u4E00\u4E2A\u95EE\u8BE2\uFF08",
        row.sessionTitle,
        "\uFF09"
      ] }),
      /* @__PURE__ */ jsx("div", { className: "ms-actions", children: /* @__PURE__ */ jsx("button", { className: "ms-btn primary", onClick: () => agent.answerQuestion(row.sessionId, row.item.requestId, []).then(reload), children: "\u8DF3\u8FC7" }) })
    ] }) });
  }
  const toggle = (label) => {
    setSel(
      (prev) => q.multiSelect ? prev.includes(label) ? prev.filter((x) => x !== label) : [...prev, label] : [label]
    );
  };
  return /* @__PURE__ */ jsx("div", { className: "ms-item", children: /* @__PURE__ */ jsxs("div", { className: "ms-body", children: [
    /* @__PURE__ */ jsx("div", { className: "ms-question", children: q.header || q.question }),
    /* @__PURE__ */ jsxs("div", { className: "ms-meta", children: [
      "\u6765\u81EA ",
      row.sessionTitle
    ] }),
    /* @__PURE__ */ jsxs("div", { className: "ms-actions", children: [
      q.options.map((o) => /* @__PURE__ */ jsx(
        "button",
        {
          className: "ms-opt" + (sel.includes(o.label) ? " on" : ""),
          onClick: () => toggle(o.label),
          title: o.description || "",
          children: o.label
        },
        o.label
      )),
      /* @__PURE__ */ jsx(
        "button",
        {
          className: "ms-btn primary",
          onClick: () => agent.answerQuestion(row.sessionId, row.item.requestId, [{ id: q.id, selected: sel }]).then(reload),
          children: "\u63D0\u4EA4"
        }
      )
    ] })
  ] }) });
}
function GoalRing({ goal }) {
  const max = goal.maxGoalRounds || 1;
  const pct = goal.phase === "complete" ? 1 : Math.min(1, goal.roundsStarted / max);
  const C = 2 * Math.PI * 40;
  const color = goal.phase === "blocked" ? "var(--ava-state-danger)" : "var(--ava-state-business-primary)";
  return /* @__PURE__ */ jsxs("svg", { className: "ms-ring", width: 96, height: 96, viewBox: "0 0 100 100", children: [
    /* @__PURE__ */ jsx("circle", { cx: 50, cy: 50, r: 40, fill: "none", stroke: "var(--ava-interactive-bg-hover)", strokeWidth: 9 }),
    /* @__PURE__ */ jsx(
      "circle",
      {
        cx: 50,
        cy: 50,
        r: 40,
        fill: "none",
        stroke: color,
        strokeWidth: 9,
        strokeLinecap: "round",
        strokeDasharray: C,
        strokeDashoffset: C * (1 - pct),
        transform: "rotate(-90 50 50)"
      }
    ),
    /* @__PURE__ */ jsxs("text", { x: 50, y: 47, textAnchor: "middle", style: { fontSize: 18, fontWeight: 700, fill: "var(--ava-label-primary)" }, children: [
      Math.round(pct * 100),
      "%"
    ] }),
    /* @__PURE__ */ jsx("text", { x: 50, y: 63, textAnchor: "middle", style: { fontSize: 8, fill: "var(--ava-label-tertiary)" }, children: "\u76EE\u6807\u8FDB\u5EA6" })
  ] });
}
function GoalPanel({ agent }) {
  const { loading, error, data } = useBrief(agent);
  if (loading) return null;
  return /* @__PURE__ */ jsxs("div", { className: "ms-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    error || !data || !data.goal ? /* @__PURE__ */ jsxs("div", { className: "ms-goal", children: [
      /* @__PURE__ */ jsx("div", { className: "ms-empty", children: "\u6682\u65E0\u8FDB\u884C\u4E2D\u7684\u76EE\u6807\u3002" }),
      /* @__PURE__ */ jsx("div", { className: "ms-empty", style: { paddingTop: 0 }, children: "\u5728\u4F1A\u8BDD\u4E2D\u8BBE\u5B9A\u76EE\u6807\u540E\uFF0C\u8FD9\u91CC\u4F1A\u663E\u793A\u8FDB\u5EA6\u73AF\u3002" })
    ] }) : /* @__PURE__ */ jsxs("div", { className: "ms-goal", children: [
      /* @__PURE__ */ jsx(GoalRing, { goal: data.goal.goal }),
      /* @__PURE__ */ jsx("div", { className: "ms-goal-obj", children: data.goal.goal.objective }),
      /* @__PURE__ */ jsxs("div", { children: [
        /* @__PURE__ */ jsxs("div", { className: "ms-kv", children: [
          /* @__PURE__ */ jsx("span", { children: "\u9636\u6BB5" }),
          /* @__PURE__ */ jsx("b", { children: PHASE_LABEL[data.goal.goal.phase] || data.goal.goal.phase })
        ] }),
        /* @__PURE__ */ jsxs("div", { className: "ms-kv", children: [
          /* @__PURE__ */ jsx("span", { children: "\u8F6E\u6B21" }),
          /* @__PURE__ */ jsxs("b", { children: [
            data.goal.goal.roundsStarted,
            "/",
            data.goal.goal.maxGoalRounds || "\u221E"
          ] })
        ] }),
        /* @__PURE__ */ jsxs("div", { className: "ms-kv", children: [
          /* @__PURE__ */ jsx("span", { children: "\u4F1A\u8BDD" }),
          /* @__PURE__ */ jsx("b", { children: data.goal.sessionId.slice(0, 8) })
        ] })
      ] })
    ] })
  ] });
}
function Timeline({ agent }) {
  const { loading, error, data } = useBrief(agent);
  if (loading) return null;
  const sessions = data && data.sessions ? data.sessions : [];
  return /* @__PURE__ */ jsxs("div", { className: "ms-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsx("div", { className: "ms-tl", children: error ? /* @__PURE__ */ jsxs("div", { className: "ms-err", children: [
      "\u8FB9\u8F66\u4E0D\u53EF\u8FBE\uFF1A",
      error.message
    ] }) : sessions.length === 0 ? /* @__PURE__ */ jsx("div", { className: "ms-empty", children: "\u6682\u65E0\u4F1A\u8BDD" }) : sessions.map((s) => /* @__PURE__ */ jsxs("div", { className: "ms-tl-item", children: [
      /* @__PURE__ */ jsxs("div", { className: "hd", children: [
        s.live ? /* @__PURE__ */ jsx("span", { className: "ms-live" }) : null,
        /* @__PURE__ */ jsx("div", { className: "title", children: s.title || "\uFF08\u65E0\u6807\u9898\uFF09" }),
        s.goalPhase ? /* @__PURE__ */ jsx("span", { className: "ms-phase " + s.goalPhase, children: PHASE_LABEL[s.goalPhase] || s.goalPhase }) : null
      ] }),
      /* @__PURE__ */ jsxs("div", { className: "meta", children: [
        relTime(s.updatedAtMs),
        " \xB7 ",
        s.id.slice(0, 8),
        s.workingDir ? " \xB7 " + s.workingDir : ""
      ] })
    ] }, s.id)) })
  ] });
}
function setup(ctx) {
  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 5,
      viewId: "morningside",
      title: "\u6668\u95F4\u7B80\u62A5",
      icon: "M12 2a1 1 0 0 1 1 1v1.05a8 8 0 1 1-2 0V3a1 1 0 0 1 1-1zM5 16a1 1 0 0 1 1 1v2h12v-2a1 1 0 0 1 2 0v3a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "morningside",
      title: "\u6668\u95F4\u7B80\u62A5",
      component: async () => ({ default: () => /* @__PURE__ */ jsx(Main, { agent: ctx.agent }) })
    }),
    ctx.slots.inject("surface.canvas", {
      viewId: "morningside-canvas",
      title: "\u4F1A\u8BDD\u65F6\u95F4\u8F74",
      component: async () => ({ default: () => /* @__PURE__ */ jsx(Timeline, { agent: ctx.agent }) })
    }),
    ctx.slots.inject("panel.sidebar", {
      order: 5,
      viewId: "morningside",
      title: "\u76EE\u6807\u8FDB\u5EA6",
      component: async () => ({ default: () => /* @__PURE__ */ jsx(GoalPanel, { agent: ctx.agent }) })
    })
  ];
  return {
    dispose() {
      for (const d of disposers) d.dispose();
    }
  };
}
export {
  setup
};
