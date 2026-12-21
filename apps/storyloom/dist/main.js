// src/main.tsx
import { useCallback as useCallback2, useEffect as useEffect4, useState as useState3 } from "react";

// src/lib.ts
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
async function listScripts(agent, w) {
  const out = [];
  const keep = (list) => {
    for (const f of list || []) {
      const n = f.name.toLowerCase();
      if ((n.endsWith(".md") || n.endsWith(".txt") || n.endsWith(".markdown")) && !out.some((x) => x.path === f.path)) {
        out.push(f);
      }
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
var STOP = /* @__PURE__ */ new Set([
  "\u6211\u4EEC",
  "\u4F60\u4EEC",
  "\u4ED6\u4EEC",
  "\u4EC0\u4E48",
  "\u8FD9\u4E2A",
  "\u90A3\u4E2A",
  "\u81EA\u5DF1",
  "\u5DF2\u7ECF",
  "\u6CA1\u6709",
  "\u53EF\u4EE5",
  "\u56E0\u4E3A",
  "\u6240\u4EE5",
  "\u4F46\u662F",
  "\u5982\u679C",
  "\u5C31\u662F",
  "\u8FD8\u662F",
  "\u65F6\u5019",
  "\u73B0\u5728",
  "\u77E5\u9053",
  "\u89C9\u5F97",
  "\u4E00\u4E2A",
  "\u8FD9\u6837",
  "\u90A3\u6837",
  "\u7136\u540E",
  "\u4E8E\u662F",
  "\u800C\u4E14",
  "\u867D\u7136",
  "\u5BF9\u4E8E",
  "\u5173\u4E8E",
  "\u8FD9\u6837",
  "\u8D77\u6765",
  "\u51FA\u6765",
  "\u770B\u5230",
  "\u542C\u89C1",
  "\u4E00\u6837",
  "\u53EA\u662F",
  "\u5FFD\u7136",
  "\u7A81\u7136",
  "\u7EC8\u4E8E",
  "\u53EA\u662F",
  "\u4E0D\u662F",
  "\u8FD8\u6709",
  "\u6240\u6709",
  "\u6BCF\u4E2A",
  "\u4E00\u76F4",
  "\u521A\u624D",
  "\u4E4B\u524D",
  "\u4E4B\u540E"
]);
function extractCharacters(text, limit = 5) {
  const counts = /* @__PURE__ */ new Map();
  const re = /[\u4e00-\u9fa5]{2,3}/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    const w = m[0];
    if (STOP.has(w)) continue;
    counts.set(w, (counts.get(w) || 0) + 1);
  }
  return [...counts.entries()].filter(([, c]) => c >= 3).sort((a, b) => b[1] - a[1]).slice(0, limit).map(([name, count]) => ({ name, count }));
}
function parseScript(name, path, text) {
  const lines = text.split(/\r?\n/);
  const chunks = [];
  let cur = null;
  const push = () => {
    if (cur && cur.lines.join("\n").trim()) {
      chunks.push({ title: cur.title, text: cur.lines.join("\n").trim() });
    }
  };
  for (const line of lines) {
    const heading = /^(#{1,4})\s+(.*)$/.exec(line);
    if (heading) {
      push();
      cur = { title: heading[2].trim(), lines: [] };
      continue;
    }
    if (!cur) cur = { title: name.replace(/\.[^.]+$/, ""), lines: [] };
    cur.lines.push(line);
  }
  push();
  if (chunks.length <= 1) {
    const blocks = text.split(/\n\s*\n+/).map((b) => b.trim()).filter(Boolean);
    chunks.length = 0;
    blocks.forEach((b, i) => {
      const first = b.split(/\r?\n/)[0] ?? "";
      chunks.push({ title: first.slice(0, 26) || `\u6BB5\u843D ${i + 1}`, text: b });
    });
  }
  const counted = chunks.map((c) => ({
    ...c,
    words: c.text.replace(/\s/g, "").length
  }));
  const maxWords = Math.max(1, ...counted.map((c) => c.words));
  const beats = counted.map((c, i) => ({
    no: `BEAT ${String(i + 1).padStart(2, "0")}`,
    title: c.title,
    words: c.words,
    text: c.text,
    ratio: c.words / maxWords
  }));
  const totalWords = beats.reduce((a, b) => a + b.words, 0);
  return { name, path, beats, chars: extractCharacters(text), totalWords };
}

// src/styles.ts
import { useEffect } from "react";
var ACCENT = "#b8873d";
var CSS = `
.sl-root{height:100%;display:flex;flex-direction:column;box-sizing:border-box;color:var(--ava-label-primary);
  background:var(--ava-bg-base);font-size:13px;line-height:1.6;--sl-accent:${ACCENT}}
.sl-split{flex:1;display:grid;grid-template-columns:280px 1fr;min-height:0}
.sl-picker{flex:0 0 auto;display:flex;gap:8px;align-items:center;padding:10px 16px;
  border-bottom:0.5px solid var(--ava-border-l2);background:var(--ava-bg-layer-1);flex-wrap:wrap}
.sl-picker label{font-size:11px;color:var(--ava-label-tertiary);white-space:nowrap}
.sl-select{height:30px;border-radius:var(--ava-radius-sm);border:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-base);color:var(--ava-label-primary);font:inherit;font-size:12px;padding:0 8px;max-width:280px}
.sl-btn{height:30px;border-radius:var(--ava-radius-sm);border:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-base);color:var(--ava-label-primary);font:inherit;font-size:12px;padding:0 10px;cursor:pointer}
.sl-btn:hover:not(:disabled){border-color:color-mix(in srgb,var(--sl-accent) 55%,transparent)}
.sl-btn:disabled{opacity:.45;cursor:default}
.sl-meta{font-size:11px;color:var(--ava-label-tertiary);font-family:var(--ava-font-mono)}
.sl-beats{border-right:0.5px solid var(--ava-border-l2);overflow-y:auto;padding:var(--ava-space-3)}
.sl-sec-title{font-size:11px;font-weight:600;color:var(--ava-label-tertiary);letter-spacing:.03em;margin:0 0 var(--ava-space-2)}
.sl-beat{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:8px 10px;
  margin-bottom:var(--ava-space-2);cursor:pointer;background:var(--ava-bg-layer-1);position:relative}
.sl-beat:hover{border-color:color-mix(in srgb,var(--sl-accent) 55%,transparent)}
.sl-beat.active{border-color:var(--sl-accent);box-shadow:inset 2px 0 0 var(--sl-accent)}
.sl-beat .n{font-family:var(--ava-font-mono);font-size:10.5px;color:var(--ava-label-tertiary)}
.sl-beat h4{margin:2px 0 4px;font-size:12.5px;font-weight:600;line-height:1.45;
  display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.sl-stress{display:flex;gap:2px;margin-top:6px}
.sl-stress i{width:10px;height:4px;border-radius:2px;background:var(--ava-interactive-bg-hover)}
.sl-stress i.on{background:var(--sl-accent)}
.sl-budget{font-size:10.5px;color:var(--ava-label-tertiary);margin-top:4px;font-family:var(--ava-font-mono)}
.sl-paper{overflow-y:auto;padding:calc(var(--ava-space-5) + 16px) var(--ava-space-6)}
.sl-dialog{max-width:66ch;font-size:14px;line-height:1.9;margin:0;text-indent:2em;white-space:pre-wrap}
.sl-speaker{font-size:11px;color:var(--ava-label-tertiary);letter-spacing:.06em;display:block;margin-bottom:6px;font-family:var(--ava-font-mono)}
.sl-lock{border:0.5px solid color-mix(in srgb,var(--sl-accent) 45%,transparent);border-radius:var(--ava-radius-md);
  background:color-mix(in srgb,var(--sl-accent) 7%,transparent);padding:var(--ava-space-3);margin-top:var(--ava-space-3);font-size:12px}
.sl-chip{display:inline-flex;align-items:center;height:20px;padding:0 8px;border-radius:var(--ava-radius-pill);
  font-size:10.5px;font-weight:500;color:var(--sl-accent);background:color-mix(in srgb,var(--sl-accent) 12%,transparent)}
.sl-kv{display:flex;justify-content:space-between;font-size:12px;color:var(--ava-label-secondary);padding:3px 0;gap:12px}
.sl-kv b{color:var(--ava-label-primary);font-weight:600;text-align:right;word-break:break-all}
.sl-canvas{padding:var(--ava-space-4);height:100%;overflow-y:auto}
.sl-map{width:100%;height:auto}
.sl-node circle{fill:var(--ava-bg-layer-2);stroke:var(--sl-accent);stroke-width:1.2}
.sl-node.hub circle{fill:var(--sl-accent)}
.sl-node text{fill:var(--ava-label-secondary);font-size:10px;font-family:var(--ava-font-ui)}
.sl-node.hub text{fill:#fff;font-weight:600}
.sl-edge{stroke:var(--ava-border-l3);stroke-width:1}
.sl-heat{display:flex;align-items:center;gap:6px;font-size:11px;color:var(--ava-label-secondary);margin-top:6px}
.sl-heat .lbl{width:48px;flex:0 0 auto;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.sl-bar{flex:1;height:6px;border-radius:999px;background:var(--ava-interactive-bg-hover);overflow:hidden}
.sl-bar i{display:block;height:100%;border-radius:999px;background:var(--sl-accent)}
.sl-heat .mono{font-family:var(--ava-font-mono);font-size:10.5px;color:var(--ava-label-tertiary)}
.sl-panel{padding:var(--ava-space-3) var(--ava-space-4)}
.sl-curve{width:100%;height:80px}
.sl-empty{color:var(--ava-label-tertiary);font-size:12px;text-align:center;padding:var(--ava-space-5) 0}
.sl-err{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-4);
  color:var(--ava-label-secondary);font-size:12px;line-height:1.8}
.sl-spin{display:inline-block;width:12px;height:12px;border:2px solid var(--ava-border-l2);border-top-color:var(--sl-accent);
  border-radius:50%;animation:sl-rot .8s linear infinite;vertical-align:-2px;margin-right:6px}
@keyframes sl-rot{to{transform:rotate(360deg)}}
.sl-tip{display:inline-flex;align-items:center;height:22px;padding:0 10px;border-radius:var(--ava-radius-pill);
  background:var(--ava-interactive-bg-hover);color:var(--ava-label-secondary);font-size:11px;margin:4px 6px 0 0}
`;
function Styles() {
  useEffect(() => {
    if (document.getElementById("sl-styles")) return;
    const el = document.createElement("style");
    el.id = "sl-styles";
    el.textContent = CSS;
    document.head.appendChild(el);
  }, []);
  return null;
}

// src/canvas.tsx
import { useCallback, useEffect as useEffect2, useState } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
function Canvas({ agent, events, storage }) {
  const [script, setScript] = useState(null);
  const adopt = useCallback((p) => {
    const beats = (p.beats || []).map((b) => ({
      ...b,
      ratio: b.words / Math.max(1, ...(p.beats || []).map((x) => x.words))
    }));
    setScript({
      name: p.name,
      path: p.path,
      beats,
      chars: p.chars || [],
      totalWords: p.totalWords ?? beats.reduce((a, b) => a + b.words, 0)
    });
  }, []);
  useEffect2(() => {
    let alive = true;
    const d = events.on("storyloom.open", (e) => {
      if (alive) adopt(e);
    });
    void storage.get("script").then((saved) => {
      if (alive && saved && saved.beats) adopt(saved);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage, adopt]);
  const chars = script?.chars ?? [];
  const maxCount = Math.max(1, ...chars.map((c) => c.count));
  const hub = chars[0];
  const rest = chars.slice(1);
  return /* @__PURE__ */ jsxs("div", { className: "sl-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsx("div", { className: "sl-canvas", children: chars.length === 0 ? /* @__PURE__ */ jsx("div", { className: "sl-empty", children: "\u9009\u62E9\u6587\u7A3F\u540E\uFF0C\u8FD9\u91CC\u663E\u793A\u6309\u771F\u5B9E\u51FA\u73B0\u9891\u6B21\u7EDF\u8BA1\u7684\u4EBA\u7269\u5173\u7CFB\u3002" }) : /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsxs("svg", { className: "sl-map", viewBox: "0 0 340 250", children: [
        rest.map((c, i) => {
          const step = 220 / Math.max(1, rest.length);
          const x = 60 + Math.max(0, rest.length - 1) * step / 2 + i * step;
          return /* @__PURE__ */ jsx("line", { className: "sl-edge", x1: "170", y1: "70", x2: x, y2: "180" }, c.name);
        }),
        hub && /* @__PURE__ */ jsxs("g", { className: "sl-node hub", children: [
          /* @__PURE__ */ jsx("circle", { cx: "170", cy: "70", r: "24" }),
          /* @__PURE__ */ jsx("text", { x: "170", y: "74", textAnchor: "middle", children: hub.name.slice(0, 3) })
        ] }),
        rest.map((c, i) => {
          const step = 220 / Math.max(1, rest.length);
          const x = 60 + Math.max(0, rest.length - 1) * step / 2 + i * step;
          const r = 14 + c.count / maxCount * 10;
          return /* @__PURE__ */ jsxs("g", { className: "sl-node", children: [
            /* @__PURE__ */ jsx("circle", { cx: x, cy: "180", r }),
            /* @__PURE__ */ jsx("text", { x, y: 184, textAnchor: "middle", children: c.name.slice(0, 3) })
          ] }, c.name);
        })
      ] }),
      /* @__PURE__ */ jsx("div", { style: { height: "0.5px", background: "var(--ava-border-l2)", margin: "var(--ava-space-3) 0" } }),
      /* @__PURE__ */ jsx("p", { className: "sl-sec-title", children: "\u4EBA\u540D\u51FA\u73B0\u9891\u6B21\uFF08\u771F\u5B9E\u7EDF\u8BA1\uFF09" }),
      chars.map((c) => /* @__PURE__ */ jsxs("div", { className: "sl-heat", children: [
        /* @__PURE__ */ jsx("span", { className: "lbl", children: c.name }),
        /* @__PURE__ */ jsx("div", { className: "sl-bar", children: /* @__PURE__ */ jsx("i", { style: { width: Math.round(c.count / maxCount * 100) + "%" } }) }),
        /* @__PURE__ */ jsx("span", { className: "mono", children: c.count })
      ] }, c.name))
    ] }) })
  ] });
}

// src/panels.tsx
import { useEffect as useEffect3, useState as useState2 } from "react";
import { Fragment as Fragment2, jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
function SidebarPanel({ agent, events, storage }) {
  const [script, setScript] = useState2(null);
  useEffect3(() => {
    let alive = true;
    const apply = (p) => {
      if (!alive) return;
      const beats2 = p.beats || [];
      setScript({
        name: p.name,
        path: p.path,
        chars: [],
        beats: beats2,
        totalWords: beats2.reduce((a, b) => a + b.words, 0)
      });
    };
    const d = events.on("storyloom.open", (e) => apply(e));
    void storage.get("script").then((saved) => {
      if (saved) apply(saved);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage]);
  if (!script || script.beats.length === 0) {
    return /* @__PURE__ */ jsxs2("div", { className: "sl-root", children: [
      /* @__PURE__ */ jsx2(Styles, {}),
      /* @__PURE__ */ jsx2("div", { className: "sl-empty", children: "\u9009\u62E9\u6587\u7A3F\u540E\u663E\u793A\u5F20\u529B\u66F2\u7EBF\u3002" })
    ] });
  }
  const beats = script.beats;
  const maxWords = Math.max(1, ...beats.map((b) => b.words));
  const avg = script.totalWords / beats.length;
  const pts = beats.map((b, i) => {
    const x = 20 + i * 560 / Math.max(1, beats.length - 1);
    const y = 70 - b.words / maxWords * 58;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(" ");
  const shortBeats = beats.filter((b) => b.words < avg * 0.6).length;
  return /* @__PURE__ */ jsxs2("div", { className: "sl-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "sl-panel", children: [
      /* @__PURE__ */ jsxs2("div", { style: { display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }, children: [
        /* @__PURE__ */ jsx2("p", { className: "sl-sec-title", style: { margin: 0 }, children: "\u8282\u594F\u8BCA\u65AD \xB7 \u6BCF\u62CD\u5B57\u6570" }),
        /* @__PURE__ */ jsxs2("span", { className: "sl-chip", children: [
          beats.length,
          " \u62CD"
        ] })
      ] }),
      /* @__PURE__ */ jsxs2("svg", { className: "sl-curve", viewBox: "0 0 600 80", preserveAspectRatio: "none", children: [
        /* @__PURE__ */ jsx2("line", { x1: "20", y1: "70", x2: "580", y2: "70", stroke: "var(--ava-border-l2)", strokeWidth: "1" }),
        /* @__PURE__ */ jsx2("polyline", { points: pts, fill: "none", stroke: ACCENT, strokeWidth: "2" })
      ] }),
      /* @__PURE__ */ jsxs2("div", { children: [
        /* @__PURE__ */ jsxs2("span", { className: "sl-tip", children: [
          "\u5747\u957F ",
          Math.round(avg),
          " \u5B57/\u62CD"
        ] }),
        /* @__PURE__ */ jsxs2("span", { className: "sl-tip", children: [
          "\u6700\u957F ",
          maxWords,
          " \u5B57"
        ] }),
        shortBeats > 0 && /* @__PURE__ */ jsxs2("span", { className: "sl-tip", children: [
          "\u504F\u77ED\u62CD ",
          shortBeats,
          " \u4E2A\uFF08\u4F4E\u4E8E\u5747\u957F 60%\uFF09"
        ] })
      ] })
    ] })
  ] });
}
function CanvasPanel({ agent, events, storage }) {
  const [script, setScript] = useState2(null);
  useEffect3(() => {
    let alive = true;
    const apply = (p) => {
      if (alive) setScript(p);
    };
    const d = events.on("storyloom.open", (e) => apply(e));
    void storage.get("script").then((s) => {
      if (s) apply(s);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage]);
  return /* @__PURE__ */ jsxs2("div", { className: "sl-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "sl-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "sl-sec-title", children: "\u89D2\u8272\u7EDF\u8BA1" }),
      !script || script.chars.length === 0 ? /* @__PURE__ */ jsx2("div", { className: "sl-empty", children: "\u9009\u62E9\u6587\u7A3F\u540E\u663E\u793A\u3002" }) : /* @__PURE__ */ jsxs2(Fragment2, { children: [
        /* @__PURE__ */ jsxs2("div", { className: "sl-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u6587\u7A3F" }),
          /* @__PURE__ */ jsx2("b", { children: script.name })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "sl-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u8BC6\u522B\u89D2\u8272" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            script.chars.length,
            " \u4E2A"
          ] })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "sl-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u9996\u4F4D" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            script.chars[0].name,
            "\uFF08",
            script.chars[0].count,
            " \u6B21\uFF09"
          ] })
        ] }),
        /* @__PURE__ */ jsx2("p", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 8, marginBottom: 0 }, children: "\u6309\u6587\u4E2D\u8FDE\u7EED\u6C49\u5B57\u4E32\u771F\u5B9E\u8BCD\u9891\u7EDF\u8BA1\uFF0C\u5DF2\u8FC7\u6EE4\u5E38\u89C1\u865A\u8BCD\u3002" })
      ] })
    ] })
  ] });
}

// src/main.tsx
import { jsx as jsx3, jsxs as jsxs3 } from "react/jsx-runtime";
function Main({ agent, events, storage }) {
  const [workdirs, setWorkdirs] = useState3([]);
  const [workdir, setWorkdir] = useState3(null);
  const [files, setFiles] = useState3([]);
  const [script, setScript] = useState3(null);
  const [active, setActive] = useState3(0);
  const [loading, setLoading] = useState3(false);
  const [error, setError] = useState3(null);
  const loadFiles = useCallback2(async (w) => {
    setLoading(true);
    try {
      const list = await listScripts(agent, w);
      setFiles(list);
      setError(list.length === 0 ? "\u8BE5\u5DE5\u4F5C\u533A\u672A\u627E\u5230 .md / .txt \u6587\u7A3F\u3002" : null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setFiles([]);
    } finally {
      setLoading(false);
    }
  }, [agent]);
  const selectWorkdir = useCallback2(async (w) => {
    setWorkdir(w);
    setScript(null);
    await storage.set("workdir", { workingDir: w.workingDir, sessionId: w.sessionId }).catch(() => {
    });
    await loadFiles(w);
  }, [loadFiles, storage]);
  const open = useCallback2(async (f) => {
    if (!workdir) return;
    setLoading(true);
    try {
      const res = await agent.readWorkspaceFile(f.path, workdir.sessionId);
      const parsed = parseScript(f.name, f.path, res.text ?? "");
      setScript(parsed);
      setActive(0);
      setError(parsed.beats.length === 0 ? "\u8BE5\u6587\u7A3F\u4E3A\u7A7A\u6216\u65E0\u6CD5\u5207\u5206\u3002" : null);
      const payload = {
        workingDir: workdir.workingDir,
        sessionId: workdir.sessionId,
        path: f.path,
        name: f.name,
        beats: parsed.beats,
        chars: parsed.chars
      };
      await storage.set("script", payload).catch(() => {
      });
      events.emit("storyloom.open", payload);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [agent, workdir, events, storage]);
  const init = useCallback2(async () => {
    const list = await listWorkdirs(agent);
    setWorkdirs(list);
    if (list.length === 0) {
      setError("\u672A\u627E\u5230\u4F1A\u8BDD\u5DE5\u4F5C\u533A\uFF1B\u8BF7\u5148\u5728\u5BF9\u8BDD\u9875\u6253\u5F00\u4E00\u4E2A\u4F1A\u8BDD\u3002");
      return;
    }
    const saved = await storage.get("workdir").catch(() => void 0);
    const restored = saved ? list.find((w) => w.workingDir === saved.workingDir) : void 0;
    await selectWorkdir(restored ?? list[0]);
  }, [agent, selectWorkdir, storage]);
  useEffect4(() => {
    void init();
  }, [init]);
  const beat = script && script.beats[active] ? script.beats[active] : null;
  return /* @__PURE__ */ jsxs3("div", { className: "sl-root", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsxs3("div", { className: "sl-picker", children: [
      /* @__PURE__ */ jsx3("label", { children: "\u5DE5\u4F5C\u533A" }),
      /* @__PURE__ */ jsxs3("select", { className: "sl-select", value: workdir?.workingDir ?? "", onChange: (e) => {
        const w = workdirs.find((x) => x.workingDir === e.target.value);
        if (w) void selectWorkdir(w);
      }, children: [
        workdirs.length === 0 && /* @__PURE__ */ jsx3("option", { value: "", children: "\u65E0\u53EF\u7528\u5DE5\u4F5C\u533A" }),
        workdirs.map((w) => /* @__PURE__ */ jsx3("option", { value: w.workingDir, children: w.workingDir }, w.workingDir))
      ] }),
      /* @__PURE__ */ jsx3("label", { children: "\u6587\u7A3F" }),
      /* @__PURE__ */ jsxs3("select", { className: "sl-select", value: "", onChange: (e) => {
        const f = files.find((x) => x.path === e.target.value);
        if (f) void open(f);
      }, disabled: files.length === 0, children: [
        /* @__PURE__ */ jsx3("option", { value: "", children: files.length === 0 ? "\u65E0\u6587\u7A3F\u6587\u4EF6" : `\u9009\u62E9\u6587\u7A3F\uFF08${files.length}\uFF09\u2026` }),
        files.map((f) => /* @__PURE__ */ jsx3("option", { value: f.path, children: f.name }, f.path))
      ] }),
      /* @__PURE__ */ jsx3(
        "button",
        {
          className: "sl-btn",
          disabled: !workdir || loading,
          onClick: () => {
            if (workdir) void loadFiles(workdir);
          },
          children: "\u5237\u65B0"
        }
      ),
      script && /* @__PURE__ */ jsxs3("span", { className: "sl-meta", children: [
        script.beats.length,
        " \u62CD \xB7 ",
        script.totalWords,
        " \u5B57"
      ] })
    ] }),
    error ? /* @__PURE__ */ jsxs3("div", { style: { padding: "var(--ava-space-4)" }, children: [
      /* @__PURE__ */ jsx3("div", { className: "sl-err", children: error }),
      /* @__PURE__ */ jsx3("div", { style: { marginTop: 8 }, children: /* @__PURE__ */ jsx3("button", { className: "sl-btn", onClick: () => void (workdir ? loadFiles(workdir) : init()), children: "\u91CD\u8BD5" }) })
    ] }) : null,
    loading && !script ? /* @__PURE__ */ jsxs3("div", { className: "sl-empty", style: { flex: 1 }, children: [
      /* @__PURE__ */ jsx3("span", { className: "sl-spin" }),
      "\u6B63\u5728\u8BFB\u53D6\u5E76\u89E3\u6790\u6587\u7A3F\u2026"
    ] }) : script && beat ? /* @__PURE__ */ jsxs3("div", { className: "sl-split", children: [
      /* @__PURE__ */ jsxs3("div", { className: "sl-beats", children: [
        /* @__PURE__ */ jsx3("p", { className: "sl-sec-title", children: "\u7AE0\u8282\u8282\u62CD \xB7 \u771F\u5B9E\u5207\u5206" }),
        script.beats.map((b, i) => /* @__PURE__ */ jsxs3("div", { className: "sl-beat" + (i === active ? " active" : ""), onClick: () => setActive(i), children: [
          /* @__PURE__ */ jsx3("div", { className: "n", children: b.no }),
          /* @__PURE__ */ jsx3("h4", { children: b.title }),
          /* @__PURE__ */ jsx3("div", { className: "sl-stress", children: [0, 1, 2, 3, 4].map((k) => /* @__PURE__ */ jsx3("i", { className: b.ratio * 5 > k ? "on" : "" }, k)) }),
          /* @__PURE__ */ jsxs3("div", { className: "sl-budget", children: [
            b.words,
            " \u5B57"
          ] })
        ] }, b.no))
      ] }),
      /* @__PURE__ */ jsxs3("div", { className: "sl-paper", children: [
        /* @__PURE__ */ jsxs3("span", { className: "sl-speaker", children: [
          beat.no,
          " \xB7 ",
          beat.words,
          " \u5B57"
        ] }),
        /* @__PURE__ */ jsx3("p", { className: "sl-dialog", children: beat.text }),
        /* @__PURE__ */ jsxs3("div", { className: "sl-lock", children: [
          /* @__PURE__ */ jsx3("div", { style: { marginBottom: 6 }, children: /* @__PURE__ */ jsx3("span", { className: "sl-chip", children: "\u672C\u62CD\u8FB9\u754C" }) }),
          /* @__PURE__ */ jsxs3("div", { className: "sl-kv", children: [
            /* @__PURE__ */ jsx3("span", { children: "\u6587\u7A3F" }),
            /* @__PURE__ */ jsx3("b", { children: script.name })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "sl-kv", children: [
            /* @__PURE__ */ jsx3("span", { children: "\u8DEF\u5F84" }),
            /* @__PURE__ */ jsx3("b", { children: script.path })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "sl-kv", children: [
            /* @__PURE__ */ jsx3("span", { children: "\u5168\u7BC7" }),
            /* @__PURE__ */ jsxs3("b", { children: [
              script.beats.length,
              " \u62CD \xB7 ",
              script.totalWords,
              " \u5B57"
            ] })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "sl-kv", children: [
            /* @__PURE__ */ jsx3("span", { children: "\u672C\u62CD\u5360\u6BD4" }),
            /* @__PURE__ */ jsxs3("b", { children: [
              Math.round(beat.words / Math.max(1, script.totalWords) * 100),
              "%"
            ] })
          ] })
        ] })
      ] })
    ] }) : /* @__PURE__ */ jsx3("div", { className: "sl-empty", style: { flex: 1 }, children: "\u8BF7\u9009\u62E9\u5DE5\u4F5C\u533A\u5E76\u6311\u9009\u4E00\u4E2A\u6587\u7A3F\u6587\u4EF6\u5F00\u59CB\u3002" })
  ] });
}
function setup(ctx) {
  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 8,
      viewId: "storyloom",
      title: "\u6545\u4E8B\u7EC7\u673A",
      icon: "M12 2a3 3 0 0 1 3 3v1.2a3 3 0 0 1 3 3V19a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3V9.2a3 3 0 0 1 3-3V5a3 3 0 0 1 3-3zM8 6.2h8V5a1 1 0 0 0-1-1H9a1 1 0 0 0-1 1v1.2z"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "storyloom",
      title: "\u6545\u4E8B\u7EC7\u673A",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Main, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("surface.canvas", {
      viewId: "story-map",
      title: "\u89D2\u8272\u5173\u7CFB\u56FE",
      description: "\u6309\u771F\u5B9E\u4EBA\u540D\u9891\u6B21\u7ED8\u5236",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Canvas, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("panel.sidebar", {
      order: 8,
      viewId: "storyloom",
      title: "\u8282\u594F\u8BCA\u65AD",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(SidebarPanel, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("panel.canvas", {
      order: 8,
      viewId: "story-map",
      title: "\u89D2\u8272\u7EDF\u8BA1",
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
