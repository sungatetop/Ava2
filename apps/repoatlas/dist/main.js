// src/main.tsx
import { useCallback as useCallback2, useEffect as useEffect3, useState as useState2 } from "react";

// src/canvas.tsx
import { useCallback, useEffect as useEffect2, useState } from "react";

// src/styles.ts
import { useEffect } from "react";

// src/lib.ts
var ACCENT = "#c2632a";
function escRe(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}
var SCAN_CAP = 80;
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
async function scanRepo(agent, root, symbol, sessionId) {
  const sym = symbol.trim();
  if (!sym) return null;
  try {
    const listing = await agent.listDirs(root, { files: true });
    const subdirs = listing.entries || [];
    let files = [];
    files.push(...(listing.files || []).map((f) => ({ path: f.path, name: f.name, dir: "" })));
    for (const d of subdirs) {
      try {
        const sub = await agent.listDirs(d.path, { files: true });
        files.push(...(sub.files || []).map((f) => ({ path: f.path, name: f.name, dir: d.name })));
      } catch {
      }
      if (files.length >= SCAN_CAP) break;
    }
    const totalFiles = files.length;
    const scannedFiles = files.slice(0, SCAN_CAP);
    const rx = new RegExp(escRe(sym), "g");
    const hitFiles = [];
    for (const f of scannedFiles) {
      try {
        const res = await agent.readWorkspaceFile(f.path, sessionId);
        const text = res.text ?? "";
        const lines = text.split(/\r?\n/);
        const matched = lines.filter((l) => l.includes(sym));
        if (matched.length > 0) {
          hitFiles.push({ path: f.path, name: f.name, dir: f.dir, hits: matched.length, sample: matched.slice(0, 3) });
        }
      } catch {
      }
    }
    const direct = hitFiles.filter((f) => !/test|spec|_tests|\.test\.|\.spec\./i.test(f.path));
    const tests = hitFiles.filter((f) => /test|spec|_tests|\.test\.|\.spec\./i.test(f.path));
    const hitDirs = new Set(hitFiles.map((f) => f.dir).filter(Boolean));
    const indirect = [];
    for (const d of subdirs) {
      if (!hitDirs.has(d.name)) continue;
      try {
        const sub = await agent.listDirs(d.path, { files: true });
        const siblings = (sub.files || []).filter((sf) => !hitFiles.some((h) => h.path === sf.path)).slice(0, 3);
        indirect.push(...siblings.map((sf) => ({ path: sf.path, name: sf.name, dir: d.name, hits: 0, sample: [] })));
      } catch {
      }
    }
    const byDirMap = /* @__PURE__ */ new Map();
    for (const f of hitFiles) {
      const key = f.dir || "(\u6839)";
      byDirMap.set(key, (byDirMap.get(key) || 0) + f.hits);
    }
    const byDir = [...byDirMap.entries()].map(([name, hits]) => ({ name, hits })).sort((a, b) => b.hits - a.hits);
    return { symbol: sym, root, scanned: scannedFiles.length, totalFiles, direct, tests, indirect, byDir };
  } catch {
    return null;
  }
}

// src/styles.ts
var CSS = `
.ra-root{height:100%;display:flex;flex-direction:column;box-sizing:border-box;color:var(--ava-label-primary);
  background:var(--ava-bg-base);font-size:13px;line-height:1.6;--ra-accent:${ACCENT}}
.ra-body{flex:1;overflow-y:auto;padding:var(--ava-space-4) var(--ava-space-5);max-width:780px}
.ra-bar{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-3) var(--ava-space-4);
  display:flex;gap:var(--ava-space-2);align-items:center;background:var(--ava-bg-layer-1);flex-wrap:wrap}
.ra-bar label{font-size:11px;color:var(--ava-label-tertiary);white-space:nowrap}
.ra-select{height:32px;border-radius:var(--ava-radius-sm);border:0.5px solid var(--ava-border-l2);background:var(--ava-bg-base);
  color:var(--ava-label-primary);font:inherit;font-size:12px;padding:0 8px;min-width:200px;flex:1;max-width:360px}
.ra-query{flex:1;min-width:140px;height:32px;border-radius:var(--ava-radius-sm);border:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-base);padding:0 10px;font:inherit;color:var(--ava-label-primary)}
.ra-btn{height:32px;padding:0 16px;border-radius:var(--ava-radius-pill);border:0;background:var(--ra-accent);
  color:#fff;font:inherit;font-size:12px;font-weight:500;cursor:pointer;white-space:nowrap}
.ra-btn:disabled{opacity:.5;cursor:default}
.ra-btn-ghost{height:32px;padding:0 14px;border-radius:var(--ava-radius-pill);border:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-base);color:var(--ava-label-secondary);font:inherit;font-size:12px;cursor:pointer;white-space:nowrap}
.ra-btn-ghost:disabled{opacity:.5;cursor:default}
.ra-meta{font-size:11px;color:var(--ava-label-tertiary);margin-top:6px;font-family:var(--ava-font-mono)}
.ra-summary{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-3) var(--ava-space-4);
  margin-top:var(--ava-space-3);display:flex;gap:var(--ava-space-5);align-items:center;background:var(--ava-bg-layer-1);flex-wrap:wrap}
.ra-metric{display:flex;flex-direction:column;gap:2px}
.ra-metric b{font-size:20px;font-weight:700;font-variant-numeric:tabular-nums}
.ra-metric span{font-size:11px;color:var(--ava-label-tertiary)}
.ra-risk{display:flex;align-items:center;gap:8px;padding:var(--ava-space-2) var(--ava-space-3);border-radius:var(--ava-radius-sm);
  background:color-mix(in srgb,var(--ava-state-danger) 8%,transparent);font-size:12px;margin-top:var(--ava-space-3)}
.ra-tag{display:inline-flex;height:20px;align-items:center;padding:0 8px;border-radius:var(--ava-radius-pill);font-size:10.5px;
  border:0.5px solid var(--ava-border-l2);color:var(--ava-label-secondary)}
.ra-tag.bad{color:var(--ava-state-danger);border-color:color-mix(in srgb,var(--ava-state-danger) 40%,transparent)}
.ra-sec-title{font-size:11px;font-weight:600;color:var(--ava-label-tertiary);letter-spacing:.03em;margin:var(--ava-space-4) 0 var(--ava-space-2)}
.ra-row{display:flex;gap:var(--ava-space-3);padding:var(--ava-space-2) 0;border-bottom:0.5px solid var(--ava-border-l1)}
.ra-row:last-child{border-bottom:0}
.ra-row .lvl{width:56px;flex:0 0 auto;font-size:11px;font-weight:600;letter-spacing:.02em}
.lvl.direct{color:var(--ava-state-danger)}
.lvl.test{color:var(--ava-state-success)}
.lvl.indirect{color:var(--ava-state-warning)}
.ra-row .body{flex:1;min-width:0}
.ra-row .file{font-family:var(--ava-font-mono);font-size:12px;word-break:break-all}
.ra-row .hits{font-size:11px;color:var(--ra-accent);font-family:var(--ava-font-mono);white-space:nowrap}
.ra-row .note{font-size:11px;color:var(--ava-label-tertiary);margin-top:2px;font-family:var(--ava-font-mono)}
.ra-mono{font-family:var(--ava-font-mono)}
.ra-empty{color:var(--ava-label-tertiary);font-size:12px;text-align:center;padding:var(--ava-space-5) 0;white-space:pre-line}
.ra-err{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-4);
  color:var(--ava-label-secondary);font-size:12px;line-height:1.8}
.ra-spin{display:inline-block;width:12px;height:12px;border:2px solid var(--ava-border-l2);border-top-color:var(--ra-accent);
  border-radius:50%;animation:ra-rot 0.8s linear infinite;vertical-align:-2px;margin-right:6px}
@keyframes ra-rot{to{transform:rotate(360deg)}}
/* \u753B\u5E03\uFF1A\u67B6\u6784\u5730\u56FE */
.ra-mapwrap{position:relative;border-radius:var(--ava-radius-md);background:var(--ava-bg-layer-1);
  border:0.5px solid var(--ava-border-l1);padding:var(--ava-space-2)}
.ra-module{cursor:pointer}
.ra-module rect{fill:var(--ava-bg-layer-2);stroke:var(--ava-border-l2);stroke-width:1;rx:7}
.ra-module:hover rect{stroke:var(--ra-accent)}
.ra-module.sel rect{fill:color-mix(in srgb,var(--ra-accent) 14%,transparent);stroke:var(--ra-accent);stroke-width:1.4}
.ra-module text{fill:var(--ava-label-secondary);font-size:9.5px;font-family:var(--ava-font-mono);pointer-events:none}
.ra-module.sel text{fill:var(--ra-accent);font-weight:700}
.ra-edge{stroke:var(--ava-border-l3);stroke-width:1;fill:none}
.ra-edge.hot{stroke:var(--ra-accent);stroke-width:1.6}
.ra-canvas{padding:var(--ava-space-4);height:100%;overflow-y:auto}
.ra-legend{display:flex;gap:var(--ava-space-3);font-size:10px;color:var(--ava-label-tertiary);margin-top:var(--ava-space-2)}
.ra-heat{display:flex;align-items:center;gap:6px;font-size:11px;color:var(--ava-label-secondary);margin-top:6px}
.ra-heat .lbl{width:70px;flex:0 0 auto;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.ra-heat-bar{flex:1;height:6px;border-radius:999px;background:var(--ava-interactive-bg-hover);overflow:hidden}
.ra-heat-bar i{display:block;height:100%;border-radius:999px;background:var(--ra-accent)}
.ra-panel{padding:var(--ava-space-4)}
.ra-kv{display:flex;justify-content:space-between;font-size:12px;color:var(--ava-label-secondary);padding:4px 0}
.ra-kv b{color:var(--ava-label-primary);font-weight:500}
`;
function Styles() {
  useEffect(() => {
    if (document.getElementById("ra-styles")) return;
    const el = document.createElement("style");
    el.id = "ra-styles";
    el.textContent = CSS;
    document.head.appendChild(el);
  }, []);
  return null;
}

// src/canvas.tsx
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
function Canvas({ ctx }) {
  const { agent, storage, events } = ctx;
  const [state, setState] = useState({ workdirs: [], workdir: "", sessionId: void 0, subRepos: [], root: "", result: null, error: null });
  const [symbol, setSymbol] = useState("refund");
  const [scanning, setScanning] = useState(false);
  useEffect2(() => {
    const d = events.on("repoatlas.scan", (e) => {
      const p = e;
      if (!p || typeof p.root !== "string") return;
      setState((st) => ({ ...st, root: p.root, result: p.result }));
      setSymbol(p.symbol);
    });
    return () => d.dispose();
  }, [events]);
  const selectWorkdir = useCallback(async (w) => {
    try {
      const listing = await agent.listDirs(w.workingDir);
      setState((st) => ({ ...st, workdir: w.workingDir, sessionId: w.sessionId, root: w.workingDir, subRepos: listing.entries || [], result: null, error: null }));
    } catch (e) {
      setState((st) => ({ ...st, error: e instanceof Error ? e.message : String(e) }));
    }
  }, [agent]);
  const initWorkdirs = useCallback(async () => {
    const list = await listWorkdirs(agent);
    setState((st) => ({ ...st, workdirs: list }));
    if (list.length === 0) {
      setState((st) => ({ ...st, error: "\u672A\u627E\u5230\u4F1A\u8BDD\u5DE5\u4F5C\u533A\u3002" }));
      return;
    }
    const saved = await storage.get("scan");
    if (saved?.result && typeof saved.root === "string") {
      setState((st) => st.result ? st : { ...st, root: saved.root, result: saved.result });
      setSymbol(saved.symbol);
      return;
    }
    await selectWorkdir(list[0]);
  }, [agent, storage, selectWorkdir]);
  useEffect2(() => {
    void initWorkdirs();
  }, [initWorkdirs]);
  const selectRepo = useCallback(async (path) => {
    setState((s) => ({ ...s, root: path, result: null }));
  }, []);
  const analyze = useCallback(async () => {
    if (!state.root || !symbol.trim() || scanning) return;
    setScanning(true);
    const r = await scanRepo(agent, state.root, symbol, state.sessionId);
    setState((s) => ({ ...s, result: r }));
    setScanning(false);
  }, [agent, state.root, state.sessionId, symbol, scanning]);
  return /* @__PURE__ */ jsxs("div", { className: "ra-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsxs("div", { className: "ra-canvas", children: [
      /* @__PURE__ */ jsxs("div", { className: "ra-bar", children: [
        /* @__PURE__ */ jsxs("select", { className: "ra-select", value: state.workdir, onChange: (e) => {
          const w = state.workdirs.find((x) => x.workingDir === e.target.value);
          if (w) void selectWorkdir(w);
        }, children: [
          state.workdirs.length === 0 && /* @__PURE__ */ jsx("option", { value: "", children: "\u65E0\u5DE5\u4F5C\u533A" }),
          state.workdirs.map((w) => /* @__PURE__ */ jsx("option", { value: w.workingDir, children: w.workingDir }, w.workingDir))
        ] }),
        /* @__PURE__ */ jsxs("select", { className: "ra-select", value: state.root, onChange: (e) => void selectRepo(e.target.value), children: [
          state.root === state.workdir && /* @__PURE__ */ jsx("option", { value: state.workdir, children: "\uFF08\u5DE5\u4F5C\u533A\u6839\uFF09" }),
          state.root && state.root !== state.workdir && !state.subRepos.some((d) => d.path === state.root) && /* @__PURE__ */ jsx("option", { value: state.root, children: state.root.split(/[\\/]/).pop() }),
          state.subRepos.map((d) => /* @__PURE__ */ jsx("option", { value: d.path, children: d.name }, d.path))
        ] }),
        /* @__PURE__ */ jsx("input", { className: "ra-query", value: symbol, placeholder: "\u7B26\u53F7", onChange: (e) => setSymbol(e.target.value) }),
        /* @__PURE__ */ jsx("button", { className: "ra-btn", onClick: analyze, disabled: !state.root || !symbol.trim() || scanning, children: scanning ? "\u626B\u63CF\u2026" : "\u5206\u6790" })
      ] }),
      state.error ? /* @__PURE__ */ jsx("div", { className: "ra-err", style: { marginTop: 8 }, children: state.error }) : null,
      state.result && /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsx("div", { className: "ra-mapwrap", style: { marginTop: 10 }, children: /* @__PURE__ */ jsxs("svg", { viewBox: "0 0 380 300", style: { width: "100%", height: "auto" }, children: [
          (() => {
            const dirs = state.result.byDir;
            const shown = dirs.slice(0, 8);
            const overflow = dirs.length - shown.length;
            const n = shown.length + (overflow > 0 ? 1 : 0);
            const ring = (i) => {
              const th = 2 * Math.PI * i / n - Math.PI / 2;
              return { cx: 190 + 100 * Math.cos(th), cy: 150 + 100 * Math.sin(th) };
            };
            return /* @__PURE__ */ jsxs(Fragment, { children: [
              shown.map((d, i) => {
                const { cx, cy } = ring(i);
                const hot = i === 0;
                return /* @__PURE__ */ jsxs("g", { children: [
                  /* @__PURE__ */ jsx("path", { className: "ra-edge" + (hot ? " hot" : ""), d: `M190,150 L${cx},${cy}` }),
                  /* @__PURE__ */ jsxs("g", { className: "ra-module" + (hot ? " sel" : ""), children: [
                    /* @__PURE__ */ jsx("rect", { x: cx - 60, y: cy - 17, width: "120", height: "34", rx: "7" }),
                    /* @__PURE__ */ jsx("text", { x: cx - 48, y: cy + 4, children: d.name.length > 13 ? d.name.slice(0, 13) + "\u2026" : d.name }),
                    /* @__PURE__ */ jsxs("text", { x: cx - 48, y: cy + 28, style: { fontSize: 8.5, fill: "var(--ava-label-tertiary)", fontFamily: "var(--ava-font-mono)" }, children: [
                      d.hits,
                      " \u5904\u547D\u4E2D"
                    ] })
                  ] })
                ] }, d.name);
              }),
              overflow > 0 && (() => {
                const { cx, cy } = ring(shown.length);
                return /* @__PURE__ */ jsxs("text", { x: cx, y: cy + 3, textAnchor: "middle", style: { fontSize: 9.5, fill: "var(--ava-label-tertiary)", fontFamily: "var(--ava-font-mono)" }, children: [
                  "+",
                  overflow,
                  " \u66F4\u591A\u76EE\u5F55"
                ] });
              })()
            ] });
          })(),
          /* @__PURE__ */ jsx("circle", { cx: "190", cy: "150", r: "16", fill: ACCENT }),
          /* @__PURE__ */ jsx("text", { x: "190", y: "155", textAnchor: "middle", style: { fontSize: 10, fill: "#fff", fontWeight: 700, fontFamily: "var(--ava-font-mono)" }, children: state.result.symbol.slice(0, 6) })
        ] }) }),
        /* @__PURE__ */ jsx("div", { className: "ra-legend", children: /* @__PURE__ */ jsx("span", { children: "\u2014 \u76EE\u5F55\u5185\u547D\u4E2D\u6570\uFF08\u70ED\u8FB9 = \u547D\u4E2D\u6700\u591A\uFF09" }) }),
        /* @__PURE__ */ jsx("div", { style: { height: "0.5px", background: "var(--ava-border-l2)", margin: "var(--ava-space-3) 0" } }),
        /* @__PURE__ */ jsx("p", { className: "ra-sec-title", children: "\u76EE\u5F55\u547D\u4E2D\u70ED\u5EA6\uFF08\u771F\u5B9E\uFF09" }),
        (() => {
          const byDir = state.result.byDir;
          const max = Math.max(...byDir.map((x) => x.hits)) || 1;
          return byDir.length === 0 ? /* @__PURE__ */ jsx("div", { className: "ra-empty", children: "\u65E0\u547D\u4E2D\u76EE\u5F55" }) : byDir.slice(0, 6).map((d) => /* @__PURE__ */ jsxs("div", { className: "ra-heat", children: [
            /* @__PURE__ */ jsx("span", { className: "lbl", children: d.name }),
            /* @__PURE__ */ jsx("div", { className: "ra-heat-bar", children: /* @__PURE__ */ jsx("i", { style: { width: Math.round(d.hits / max * 100) + "%" } }) }),
            /* @__PURE__ */ jsx("span", { className: "ra-mono", style: { fontSize: 10.5, color: "var(--ava-label-tertiary)" }, children: d.hits })
          ] }, d.name));
        })()
      ] })
    ] })
  ] });
}

// src/panels.tsx
import { jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
function SidebarPanel() {
  return /* @__PURE__ */ jsxs2("div", { className: "ra-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "ra-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "ra-sec-title", children: "\u5206\u6790\u65C5\u7A0B" }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "1 \xB7 \u9009\u4ED3\u5E93" }),
        /* @__PURE__ */ jsx2("b", { children: "\u6D4F\u89C8\u9876\u5C42\u76EE\u5F55" })
      ] }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "2 \xB7 \u5B9A\u7B26\u53F7" }),
        /* @__PURE__ */ jsx2("b", { children: "\u51FD\u6570\u540D\u6216\u7C7B\u578B\u540D" })
      ] }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "3 \xB7 \u626B\u63CF" }),
        /* @__PURE__ */ jsx2("b", { children: "\u8BFB\u53D6\u5DE5\u4F5C\u533A\u6E90\u7801" })
      ] }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "4 \xB7 \u805A\u5408" }),
        /* @__PURE__ */ jsx2("b", { children: "\u6309\u76EE\u5F55\u7EDF\u8BA1\u547D\u4E2D" })
      ] }),
      /* @__PURE__ */ jsx2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 8 }, children: "\u7ED3\u679C\u5747\u53D6\u81EA\u4ED3\u5E93\u771F\u5B9E\u6E90\u7801\uFF0C\u5355\u6B21\u6700\u591A\u626B\u63CF 80 \u4E2A\u6587\u4EF6\u3002" })
    ] })
  ] });
}
function CanvasPanel() {
  return /* @__PURE__ */ jsxs2("div", { className: "ra-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "ra-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "ra-sec-title", children: "\u5206\u7EA7\u53E3\u5F84" }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "\u76F4\u63A5" }),
        /* @__PURE__ */ jsx2("b", { children: "\u6E90\u7801\u4E2D\u76F4\u63A5\u51FA\u73B0\u8BE5\u7B26\u53F7" })
      ] }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "\u6D4B\u8BD5" }),
        /* @__PURE__ */ jsx2("b", { children: "\u6D4B\u8BD5\u6587\u4EF6\u4E2D\u51FA\u73B0\u8BE5\u7B26\u53F7" })
      ] }),
      /* @__PURE__ */ jsxs2("div", { className: "ra-kv", children: [
        /* @__PURE__ */ jsx2("span", { children: "\u6CE2\u53CA" }),
        /* @__PURE__ */ jsx2("b", { children: "\u540C\u76EE\u5F55\u4E0B\u53D7\u7275\u8FDE\u7684\u6587\u4EF6" })
      ] }),
      /* @__PURE__ */ jsx2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 8 }, children: "\u547D\u4E2D\u6307\u6587\u4EF6\u5185\u5BB9\u5305\u542B\u8BE5\u7B26\u53F7\uFF1B\u56DE\u5F52\u4F18\u5148\u7EA7\uFF1A\u76F4\u63A5 > \u6D4B\u8BD5 > \u6CE2\u53CA\u3002" })
    ] })
  ] });
}

// src/main.tsx
import { Fragment as Fragment2, jsx as jsx3, jsxs as jsxs3 } from "react/jsx-runtime";
function Main({ ctx }) {
  const { agent, storage, events } = ctx;
  const [workdirs, setWorkdirs] = useState2([]);
  const [workdir, setWorkdir] = useState2("");
  const [sessionId, setSessionId] = useState2(void 0);
  const [subRepos, setSubRepos] = useState2([]);
  const [root, setRoot] = useState2("");
  const [symbol, setSymbol] = useState2("refund");
  const [scanning, setScanning] = useState2(false);
  const [result, setResult] = useState2(null);
  const [error, setError] = useState2(null);
  const [subdirs, setSubdirs] = useState2([]);
  const [rootFiles, setRootFiles] = useState2(0);
  const [hydrated, setHydrated] = useState2(false);
  const selectWorkdir = useCallback2(async (w) => {
    setWorkdir(w.workingDir);
    setSessionId(w.sessionId);
    setResult(null);
    try {
      const listing = await agent.listDirs(w.workingDir, { files: true });
      setSubRepos(listing.entries || []);
      setSubdirs(listing.entries || []);
      setRootFiles((listing.files || []).length);
      setRoot(w.workingDir);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setSubRepos([]);
      setSubdirs([]);
      setRootFiles(0);
    }
  }, [agent]);
  const selectRepo = useCallback2(async (path) => {
    setRoot(path);
    setResult(null);
    try {
      const listing = await agent.listDirs(path, { files: true });
      setSubdirs(listing.entries || []);
      setRootFiles((listing.files || []).length);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setSubdirs([]);
      setRootFiles(0);
    }
  }, [agent]);
  const initWorkdirs = useCallback2(async () => {
    const list = await listWorkdirs(agent);
    setWorkdirs(list);
    if (list.length === 0) {
      setError("\u672A\u627E\u5230\u4F1A\u8BDD\u5DE5\u4F5C\u533A\uFF1B\u8BF7\u5148\u5728\u5BF9\u8BDD\u9875\u6253\u5F00\u4E00\u4E2A\u4F1A\u8BDD\u3002");
      return;
    }
    const last = await storage.get("last");
    const target = last && list.find((w) => w.workingDir === last.workdir) || list[0];
    await selectWorkdir(target);
    if (last?.root && last.root !== target.workingDir) await selectRepo(last.root);
    if (last?.symbol) setSymbol(last.symbol);
    setHydrated(true);
  }, [agent, storage, selectWorkdir, selectRepo]);
  useEffect3(() => {
    void initWorkdirs();
  }, [initWorkdirs]);
  useEffect3(() => {
    if (!hydrated) return;
    void storage.set("last", { workdir, root, symbol });
  }, [hydrated, workdir, root, symbol, storage]);
  const refresh = useCallback2(async () => {
    const list = await listWorkdirs(agent);
    setWorkdirs(list);
    if (list.length === 0) {
      setError("\u672A\u627E\u5230\u4F1A\u8BDD\u5DE5\u4F5C\u533A\uFF1B\u8BF7\u5148\u5728\u5BF9\u8BDD\u9875\u6253\u5F00\u4E00\u4E2A\u4F1A\u8BDD\u3002");
      return;
    }
    const cur = list.find((w) => w.workingDir === workdir) || list[0];
    await selectWorkdir(cur);
    if (root && root !== cur.workingDir) await selectRepo(root);
  }, [agent, workdir, root, selectWorkdir, selectRepo]);
  const analyze = useCallback2(async () => {
    if (!root || !symbol.trim() || scanning) return;
    setScanning(true);
    setResult(null);
    const r = await scanRepo(agent, root, symbol, sessionId);
    setResult(r);
    setScanning(false);
    const payload = { root, symbol: symbol.trim(), result: r };
    await storage.set("scan", payload);
    events.emit("repoatlas.scan", payload);
  }, [agent, storage, events, root, symbol, scanning, sessionId]);
  return /* @__PURE__ */ jsxs3("div", { className: "ra-root", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsxs3("div", { className: "ra-body", children: [
      /* @__PURE__ */ jsxs3("div", { className: "ra-bar", children: [
        /* @__PURE__ */ jsx3("label", { children: "\u5DE5\u4F5C\u533A" }),
        /* @__PURE__ */ jsxs3("select", { className: "ra-select", value: workdir, onChange: (e) => {
          const w = workdirs.find((x) => x.workingDir === e.target.value);
          if (w) void selectWorkdir(w);
        }, children: [
          workdirs.length === 0 && /* @__PURE__ */ jsx3("option", { value: "", children: "\u65E0\u53EF\u7528\u5DE5\u4F5C\u533A" }),
          workdirs.map((w) => /* @__PURE__ */ jsx3("option", { value: w.workingDir, children: w.workingDir }, w.workingDir))
        ] }),
        /* @__PURE__ */ jsx3("button", { className: "ra-btn-ghost", onClick: () => void refresh(), children: "\u5237\u65B0" }),
        /* @__PURE__ */ jsx3("label", { children: "\u4ED3\u5E93" }),
        /* @__PURE__ */ jsxs3("select", { className: "ra-select", value: root, onChange: (e) => void selectRepo(e.target.value), children: [
          root === workdir && /* @__PURE__ */ jsx3("option", { value: workdir, children: "\uFF08\u5DE5\u4F5C\u533A\u6839\uFF09" }),
          subRepos.map((d) => /* @__PURE__ */ jsx3("option", { value: d.path, children: d.name }, d.path))
        ] })
      ] }),
      /* @__PURE__ */ jsxs3("div", { className: "ra-bar", style: { marginTop: 8 }, children: [
        /* @__PURE__ */ jsx3("label", { children: "\u76EE\u6807\u7B26\u53F7" }),
        /* @__PURE__ */ jsx3("input", { className: "ra-query", value: symbol, placeholder: "\u5982 apply_refund / TodoItem / setup", onChange: (e) => setSymbol(e.target.value), onKeyDown: (e) => e.key === "Enter" && analyze() }),
        /* @__PURE__ */ jsx3("button", { className: "ra-btn", onClick: analyze, disabled: !root || !symbol.trim() || scanning, children: scanning ? "\u626B\u63CF\u4E2D\u2026" : "\u5206\u6790\u5F71\u54CD\u9762" })
      ] }),
      root && /* @__PURE__ */ jsxs3("div", { className: "ra-meta", children: [
        "\u626B\u63CF\u8303\u56F4\uFF1A",
        root,
        "\u3000\xB7\u3000\u5B50\u76EE\u5F55 ",
        subdirs.length,
        " \u4E2A \xB7 \u6587\u4EF6 ",
        rootFiles,
        " \u4E2A"
      ] }),
      error ? /* @__PURE__ */ jsxs3("div", { className: "ra-err", style: { marginTop: 12 }, children: [
        error,
        /* @__PURE__ */ jsx3("div", { style: { marginTop: 8 }, children: /* @__PURE__ */ jsx3("button", { className: "ra-btn-ghost", onClick: () => void initWorkdirs(), children: "\u91CD\u8BD5" }) })
      ] }) : null,
      scanning ? /* @__PURE__ */ jsxs3("div", { className: "ra-empty", style: { padding: "var(--ava-space-5) 0" }, children: [
        /* @__PURE__ */ jsx3("span", { className: "ra-spin" }),
        "\u6B63\u5728\u8BFB\u53D6\u4ED3\u5E93\u6587\u4EF6\u5185\u5BB9\u5E76\u7EDF\u8BA1\u5F15\u7528\u2026"
      ] }) : result ? /* @__PURE__ */ jsxs3(Fragment2, { children: [
        /* @__PURE__ */ jsxs3("div", { className: "ra-summary", children: [
          /* @__PURE__ */ jsxs3("div", { className: "ra-metric", children: [
            /* @__PURE__ */ jsx3("b", { children: result.direct.length }),
            /* @__PURE__ */ jsx3("span", { children: "\u76F4\u63A5\u5F15\u7528\u6587\u4EF6" })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "ra-metric", children: [
            /* @__PURE__ */ jsx3("b", { children: result.tests.length }),
            /* @__PURE__ */ jsx3("span", { children: "\u6D4B\u8BD5\u5F15\u7528" })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "ra-metric", children: [
            /* @__PURE__ */ jsx3("b", { children: result.indirect.length }),
            /* @__PURE__ */ jsx3("span", { children: "\u6A21\u5757\u5185\u6CE2\u53CA" })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "ra-metric", children: [
            /* @__PURE__ */ jsx3("b", { children: result.byDir.length }),
            /* @__PURE__ */ jsx3("span", { children: "\u547D\u4E2D\u76EE\u5F55" })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "ra-metric", children: [
            /* @__PURE__ */ jsxs3("b", { children: [
              result.scanned,
              "/",
              result.totalFiles
            ] }),
            /* @__PURE__ */ jsx3("span", { children: "\u5DF2\u626B\u63CF\u6587\u4EF6" })
          ] })
        ] }),
        result.direct.length > 0 && /* @__PURE__ */ jsxs3("div", { className: "ra-risk", children: [
          /* @__PURE__ */ jsx3("span", { className: "ra-tag bad", children: "\u5F71\u54CD\u9762" }),
          /* @__PURE__ */ jsxs3("span", { children: [
            "\u7B26\u53F7\u300C",
            result.symbol,
            "\u300D\u88AB ",
            result.direct.length,
            " \u4E2A\u6E90\u6587\u4EF6\u76F4\u63A5\u5F15\u7528\uFF0C\u6539\u52A8\u9700\u56DE\u5F52\u8FD9\u4E9B\u6587\u4EF6\u3002"
          ] })
        ] }),
        /* @__PURE__ */ jsxs3("p", { className: "ra-sec-title", children: [
          "\u76F4\u63A5\u5F15\u7528 \xB7 ",
          result.direct.length
        ] }),
        result.direct.length === 0 ? /* @__PURE__ */ jsx3("div", { className: "ra-empty", children: "\u672A\u627E\u5230\u5F15\u7528\u8BE5\u7B26\u53F7\u7684\u6E90\u6587\u4EF6\u3002" }) : result.direct.map((f) => /* @__PURE__ */ jsxs3("div", { className: "ra-row", children: [
          /* @__PURE__ */ jsx3("div", { className: "lvl direct", children: "\u76F4\u63A5" }),
          /* @__PURE__ */ jsxs3("div", { className: "body", children: [
            /* @__PURE__ */ jsx3("div", { className: "file", children: f.path }),
            f.sample.length > 0 && /* @__PURE__ */ jsxs3("div", { className: "note", children: [
              "\u4F8B\uFF1A",
              f.sample[0].slice(0, 80)
            ] })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "hits", children: [
            f.hits,
            " \u5904"
          ] })
        ] }, f.path)),
        result.tests.length > 0 && /* @__PURE__ */ jsxs3(Fragment2, { children: [
          /* @__PURE__ */ jsxs3("p", { className: "ra-sec-title", children: [
            "\u6D4B\u8BD5\u5F15\u7528 \xB7 ",
            result.tests.length
          ] }),
          result.tests.map((f) => /* @__PURE__ */ jsxs3("div", { className: "ra-row", children: [
            /* @__PURE__ */ jsx3("div", { className: "lvl test", children: "\u6D4B\u8BD5" }),
            /* @__PURE__ */ jsx3("div", { className: "body", children: /* @__PURE__ */ jsx3("div", { className: "file", children: f.path }) }),
            /* @__PURE__ */ jsxs3("div", { className: "hits", children: [
              f.hits,
              " \u5904"
            ] })
          ] }, f.path))
        ] }),
        result.indirect.length > 0 && /* @__PURE__ */ jsxs3(Fragment2, { children: [
          /* @__PURE__ */ jsxs3("p", { className: "ra-sec-title", children: [
            "\u6A21\u5757\u5185\u6CE2\u53CA\uFF08\u540C\u76EE\u5F55\u672A\u547D\u4E2D\uFF09\xB7 ",
            result.indirect.length
          ] }),
          result.indirect.map((f) => /* @__PURE__ */ jsxs3("div", { className: "ra-row", children: [
            /* @__PURE__ */ jsx3("div", { className: "lvl indirect", children: "\u6CE2\u53CA" }),
            /* @__PURE__ */ jsx3("div", { className: "body", children: /* @__PURE__ */ jsx3("div", { className: "file", children: f.path }) })
          ] }, f.path))
        ] }),
        result.direct.length === 0 && result.tests.length === 0 && /* @__PURE__ */ jsxs3("div", { className: "ra-empty", children: [
          "\u8BE5\u7B26\u53F7\u5728 ",
          result.scanned,
          " \u4E2A\u6587\u4EF6\u4E2D\u65E0\u5F15\u7528\u3002\u6362\u4E00\u4E2A\u7B26\u53F7\u91CD\u8BD5\uFF0C\u6216\u786E\u8BA4\u4ED3\u5E93\u9009\u62E9\u6B63\u786E\u3002"
        ] })
      ] }) : /* @__PURE__ */ jsx3("div", { className: "ra-empty", children: root ? "\u8F93\u5165\u8981\u8FFD\u6EAF\u7684\u51FD\u6570\u540D\u6216\u7C7B\u578B\u540D\uFF0C\u70B9\u51FB\u300C\u5206\u6790\u5F71\u54CD\u9762\u300D\u5373\u53EF\u67E5\u770B\u5B83\u88AB\u54EA\u4E9B\u6587\u4EF6\u5F15\u7528\u3002\n\u5F53\u524D\u4ED3\u5E93\uFF1A\u5B50\u76EE\u5F55 " + subdirs.length + " \u4E2A \xB7 \u6587\u4EF6 " + rootFiles + " \u4E2A" : "\u8BF7\u5148\u9009\u62E9\u4E00\u4E2A\u4ED3\u5E93\u3002" })
    ] })
  ] });
}
function setup(ctx) {
  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 11,
      viewId: "repoatlas",
      title: "\u4EE3\u7801\u8003\u53E4",
      icon: "M12 2a10 10 0 0 1 10 10 10 10 0 0 1-10 10A10 10 0 0 1 2 12 10 10 0 0 1 12 2zm0 4a6 6 0 0 0-6 6 6 6 0 0 0 6 6 6 6 0 0 0 6-6 6 6 0 0 0-6-6zM12 8a4 4 0 0 1 4 4 4 4 0 0 1-4 4 4 4 0 0 1-4-4 4 4 0 0 1 4-4z"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "repoatlas",
      title: "\u4EE3\u7801\u8003\u53E4",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Main, { ctx }) })
    }),
    ctx.slots.inject("surface.canvas", {
      viewId: "repo-atlas",
      title: "\u67B6\u6784\u5730\u56FE",
      description: "\u771F\u5B9E\u76EE\u5F55\u547D\u4E2D\u70ED\u5EA6",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Canvas, { ctx }) })
    }),
    ctx.slots.inject("panel.sidebar", {
      order: 11,
      viewId: "repoatlas",
      title: "\u5206\u6790\u65C5\u7A0B",
      component: async () => ({ default: SidebarPanel })
    }),
    ctx.slots.inject("panel.canvas", {
      order: 11,
      viewId: "repo-atlas",
      title: "\u5206\u7EA7\u53E3\u5F84",
      component: async () => ({ default: CanvasPanel })
    })
  ];
  return { dispose() {
    for (const d of disposers) d.dispose();
  } };
}
export {
  setup
};
