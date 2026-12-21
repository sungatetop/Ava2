// src/main.tsx
import { useCallback as useCallback2, useEffect as useEffect3, useState as useState2 } from "react";

// src/lib.ts
function parseCsv(text) {
  const lines = text.split(/\r?\n/).filter((l) => l.trim().length > 0);
  if (lines.length === 0) return { headers: [], rows: [] };
  const split = (line) => {
    const out = [];
    let cur = "";
    let inQ = false;
    for (let i = 0; i < line.length; i++) {
      const c = line[i];
      if (inQ) {
        if (c === '"') {
          if (line[i + 1] === '"') {
            cur += '"';
            i++;
          } else inQ = false;
        } else cur += c;
      } else if (c === '"') inQ = true;
      else if (c === ",") {
        out.push(cur);
        cur = "";
      } else cur += c;
    }
    out.push(cur);
    return out;
  };
  const headers = split(lines[0]);
  const rows = lines.slice(1).map(split);
  return { headers, rows };
}
function isNumeric(v) {
  return v !== "" && !Number.isNaN(Number(v));
}
function fmtNum(n) {
  if (!Number.isFinite(n)) return "\u2014";
  return Math.abs(n) >= 1e3 ? n.toLocaleString("zh-CN") : String(Math.round(n * 10) / 10);
}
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
var SELECT_EVENT = "insight.select";
function computeInsights(parsed) {
  const { headers, rows } = parsed;
  if (headers.length === 0 || rows.length === 0) return null;
  const rowCount = rows.length;
  let numCol = headers.findIndex((h) => rows.some((r) => isNumeric(r[headers.indexOf(h)] ?? "")));
  if (numCol < 0) numCol = headers.length - 1;
  const nums = rows.map((r) => Number(r[numCol])).filter((n) => Number.isFinite(n));
  const sum = nums.reduce((a, b) => a + b, 0);
  const avg = nums.length ? sum / nums.length : 0;
  const max = nums.length ? Math.max(...nums) : 0;
  const min = nums.length ? Math.min(...nums) : 0;
  const spikes = rows.filter((r) => Number(r[numCol]) > avg * 2).length;
  const bucketCount = Math.min(9, Math.max(3, Math.ceil(nums.length / 2)));
  const buckets = new Array(bucketCount).fill(0);
  if (nums.length > 0 && max > min) {
    const span = max - min;
    for (const n of nums) {
      const idx = Math.min(bucketCount - 1, Math.floor((n - min) / span * bucketCount));
      buckets[idx] += 1;
    }
  } else if (nums.length > 0) {
    buckets[0] = nums.length;
  }
  const series = nums.slice(0, 12);
  return { headers, rowCount, numCol, avg, max, min, spikes, numName: headers[numCol], buckets, series, valid: nums.length };
}

// src/styles.ts
import { useEffect } from "react";
var ACCENT = "#3f5bd9";
var CSS = `
.in-root{height:100%;display:flex;flex-direction:column;box-sizing:border-box;color:var(--ava-label-primary);
  background:var(--ava-bg-base);font-size:13px;line-height:1.6;--in-accent:${ACCENT}}
.in-body{flex:1;overflow-y:auto;padding:var(--ava-space-4) var(--ava-space-5);max-width:760px}
.in-dataset{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-3) var(--ava-space-4);
  display:flex;align-items:center;gap:var(--ava-space-3);background:var(--ava-bg-layer-1)}
.in-file{width:30px;height:30px;border-radius:8px;display:grid;place-items:center;font-family:var(--ava-font-mono);
  font-size:10px;font-weight:700;color:#fff;background:var(--in-accent);flex:0 0 auto}
.in-insight{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-4);
  background:var(--ava-bg-layer-1);margin-top:var(--ava-space-3)}
.in-insight h3{margin:8px 0 6px;font-size:14px;font-weight:600;line-height:1.5}
.in-num{font-size:22px;font-weight:700;letter-spacing:-.4px;font-variant-numeric:tabular-nums}
.in-num small{font-size:12px;font-weight:500;color:var(--ava-label-tertiary);margin-left:6px;letter-spacing:0}
.in-detail{margin-top:8px;font-size:12px;color:var(--ava-label-secondary);line-height:1.7}
.in-conf{display:flex;align-items:center;gap:6px;font-size:11px;color:var(--ava-label-tertiary);margin-top:8px}
.in-conf .lbl{width:52px;flex:0 0 auto}
.in-bar{flex:1;max-width:160px;height:6px;border-radius:999px;background:var(--ava-interactive-bg-hover);overflow:hidden}
.in-bar i{display:block;height:100%;border-radius:999px;background:var(--in-accent)}
.in-mono{font-family:var(--ava-font-mono);font-size:11px}
.in-chip{display:inline-flex;align-items:center;height:20px;padding:0 8px;border-radius:var(--ava-radius-pill);
  font-size:10.5px;font-weight:500;color:var(--in-accent);background:color-mix(in srgb,var(--in-accent) 12%,transparent)}
.in-empty{color:var(--ava-label-tertiary);font-size:12px;text-align:center;padding:var(--ava-space-5) 0}
.in-err{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-4);
  color:var(--ava-label-secondary);font-size:12px;line-height:1.8}
.in-btn{height:24px;padding:0 10px;border-radius:var(--ava-radius-sm);border:0.5px solid var(--ava-border-l2);
  background:var(--ava-bg-layer-1);color:var(--ava-label-primary);font-size:11px;cursor:pointer;flex:0 0 auto}
.in-btn:hover:not(:disabled){background:var(--ava-interactive-bg-hover)}
.in-btn:disabled{opacity:.5;cursor:default}
.in-sec-title{font-size:11px;font-weight:600;color:var(--ava-label-tertiary);letter-spacing:.03em;margin:0 0 var(--ava-space-2)}
/* \u56FE\u8868\u5899 */
.in-charts{padding:var(--ava-space-4);display:flex;flex-direction:column;gap:var(--ava-space-3);height:100%;overflow-y:auto}
.in-chart{border:0.5px solid var(--ava-border-l2);border-radius:var(--ava-radius-md);padding:var(--ava-space-3);background:var(--ava-bg-layer-1)}
.in-chart .hd{display:flex;justify-content:space-between;align-items:center;font-size:12px;font-weight:600;margin-bottom:var(--ava-space-2)}
.in-chart svg{display:block;width:100%;height:auto}
.in-axis{stroke:var(--ava-border-l2);stroke-width:1}
.in-grid{stroke:var(--ava-border-l1);stroke-width:1}
.in-lbl{fill:var(--ava-label-tertiary);font-size:9px;font-family:var(--ava-font-mono)}
.in-hl{fill:color-mix(in srgb,var(--in-accent) 12%,transparent)}
/* \u9762\u677F */
.in-panel{padding:var(--ava-space-4)}
.in-kv{display:flex;justify-content:space-between;font-size:12px;color:var(--ava-label-secondary);padding:4px 0}
.in-kv b{color:var(--ava-label-primary);font-weight:600;font-family:var(--ava-font-mono)}
.in-nav{display:flex;flex-direction:column;gap:2px;padding:var(--ava-space-3)}
.in-nav-item{display:flex;align-items:center;gap:var(--ava-space-2);height:32px;padding:0 var(--ava-space-2);
  border-radius:var(--ava-radius-sm);color:var(--ava-label-secondary);cursor:pointer;font-size:13px}
.in-nav-item:hover{background:var(--ava-interactive-bg-hover)}
.in-nav-item.active{background:var(--ava-nav-active);color:var(--ava-label-primary);font-weight:500}
.in-nav-item .tail{margin-left:auto;font-size:11px;color:var(--ava-label-tertiary)}
`;
function Styles() {
  useEffect(() => {
    if (document.getElementById("in-styles")) return;
    const el = document.createElement("style");
    el.id = "in-styles";
    el.textContent = CSS;
    document.head.appendChild(el);
  }, []);
  return null;
}

// src/canvas.tsx
import { useCallback, useEffect as useEffect2, useState } from "react";
import { jsx, jsxs } from "react/jsx-runtime";
function useSelection(agent, events, storage) {
  const [dataset, setDataset] = useState(null);
  const [sel, setSel] = useState(null);
  const [error, setError] = useState(null);
  const load = useCallback(async (s) => {
    try {
      const res = await agent.readWorkspaceFile(s.path, s.sessionId);
      const text = res.text ?? "";
      setSel(s);
      setDataset({ name: s.name, csv: text, parsed: parseCsv(text) });
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [agent]);
  const retry = useCallback(() => {
    if (sel) {
      void load(sel);
      return;
    }
    void storage.get("selection").then((saved) => {
      if (saved && saved.path) void load(saved);
    });
  }, [sel, load, storage]);
  useEffect2(() => {
    let alive = true;
    const d = events.on(SELECT_EVENT, (e) => {
      if (alive) void load(e);
    });
    void storage.get("selection").then((saved) => {
      if (alive && saved && saved.path) void load(saved);
    });
    return () => {
      alive = false;
      d.dispose();
    };
  }, [events, storage, load]);
  return { dataset, sel, error, retry };
}
function Canvas({ agent, events, storage }) {
  const { dataset, error, retry } = useSelection(agent, events, storage);
  const ins = dataset ? computeInsights(dataset.parsed) : null;
  const maxBucket = ins ? Math.max(...ins.buckets, 1) : 1;
  const series = ins ? ins.series : [];
  const sMin = series.length ? Math.min(...series) : 0;
  const sMax = series.length ? Math.max(...series) : 1;
  const sSpan = sMax - sMin || 1;
  const bucketCount = ins ? ins.buckets.length : 0;
  const step = bucketCount > 0 ? 294 / bucketCount : 0;
  const barW = Math.max(4, step - 10);
  const pts = series.map((n, i) => {
    const x = 34 + i * 290 / Math.max(1, series.length - 1);
    const y = 88 - (n - sMin) / sSpan * 66;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(" ");
  return /* @__PURE__ */ jsxs("div", { className: "in-root", children: [
    /* @__PURE__ */ jsx(Styles, {}),
    /* @__PURE__ */ jsxs("div", { className: "in-charts", children: [
      error ? /* @__PURE__ */ jsxs("div", { className: "in-err", style: { display: "flex", alignItems: "center", gap: 10 }, children: [
        /* @__PURE__ */ jsx("span", { style: { flex: 1 }, children: error }),
        /* @__PURE__ */ jsx("button", { className: "in-btn", onClick: retry, children: "\u91CD\u8BD5" })
      ] }) : null,
      /* @__PURE__ */ jsxs("div", { className: "in-chart", children: [
        /* @__PURE__ */ jsxs("div", { className: "hd", children: [
          /* @__PURE__ */ jsxs("span", { children: [
            "\u6570\u503C\u5206\u5E03",
            ins ? `\uFF08${ins.numName}\uFF09` : ""
          ] }),
          /* @__PURE__ */ jsx("span", { className: "in-chip", children: "\u7ED3\u6784" })
        ] }),
        ins ? /* @__PURE__ */ jsxs("svg", { viewBox: "0 0 340 110", children: [
          /* @__PURE__ */ jsx("line", { className: "in-axis", x1: "28", y1: "92", x2: "330", y2: "92" }),
          /* @__PURE__ */ jsx("line", { className: "in-grid", x1: "28", y1: "46", x2: "330", y2: "46" }),
          ins.buckets.map((cnt, i) => {
            const h = Math.round(cnt / maxBucket * 66);
            return /* @__PURE__ */ jsx(
              "rect",
              {
                x: 36 + i * step + (step - barW) / 2,
                y: 92 - h,
                width: barW,
                height: Math.max(h, cnt > 0 ? 2 : 0),
                rx: 3,
                fill: cnt === maxBucket ? ACCENT : "color-mix(in srgb,var(--in-accent) 34%,transparent)"
              },
              i
            );
          }),
          /* @__PURE__ */ jsx("text", { className: "in-lbl", x: "36", y: "104", children: fmtNum(ins.min) }),
          /* @__PURE__ */ jsx("text", { className: "in-lbl", x: "286", y: "104", children: fmtNum(ins.max) })
        ] }) : /* @__PURE__ */ jsx("div", { className: "in-empty", children: "\u672A\u9009\u62E9\u6570\u636E\u96C6" })
      ] }),
      /* @__PURE__ */ jsxs("div", { className: "in-chart", children: [
        /* @__PURE__ */ jsxs("div", { className: "hd", children: [
          /* @__PURE__ */ jsxs("span", { children: [
            "\u6570\u503C\u8D70\u52BF\uFF08\u524D ",
            series.length,
            " \u884C\uFF09"
          ] }),
          /* @__PURE__ */ jsx("span", { className: "in-chip", children: "\u8D8B\u52BF" })
        ] }),
        ins && series.length > 0 ? /* @__PURE__ */ jsxs("svg", { viewBox: "0 0 340 110", children: [
          /* @__PURE__ */ jsx("line", { className: "in-axis", x1: "28", y1: "92", x2: "330", y2: "92" }),
          /* @__PURE__ */ jsx("line", { className: "in-grid", x1: "28", y1: "60", x2: "330", y2: "60" }),
          /* @__PURE__ */ jsx("line", { className: "in-grid", x1: "28", y1: "28", x2: "330", y2: "28" }),
          /* @__PURE__ */ jsx("polyline", { points: pts, fill: "none", stroke: ACCENT, strokeWidth: "2" }),
          /* @__PURE__ */ jsx("text", { className: "in-lbl", x: "28", y: "104", children: "\u7B2C 1 \u884C" }),
          /* @__PURE__ */ jsxs("text", { className: "in-lbl", x: "278", y: "104", children: [
            "\u7B2C ",
            series.length,
            " \u884C"
          ] })
        ] }) : /* @__PURE__ */ jsx("div", { className: "in-empty", children: "\u65E0\u53EF\u7528\u6570\u503C\u5217" })
      ] })
    ] })
  ] });
}

// src/panels.tsx
import { Fragment, jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
function SidebarPanel({ agent, events, storage }) {
  const { dataset, error, retry } = useSelection(agent, events, storage);
  const ins = dataset ? computeInsights(dataset.parsed) : null;
  const total = dataset ? dataset.parsed.rows.length : 0;
  const emptyCells = dataset ? dataset.parsed.rows.reduce((acc, r) => acc + r.filter((c) => c.trim() === "").length, 0) : 0;
  const cellTotal = total * (dataset ? dataset.parsed.headers.length : 0);
  const missingRate = cellTotal > 0 ? (emptyCells / cellTotal * 100).toFixed(1) : "0.0";
  return /* @__PURE__ */ jsxs2("div", { className: "in-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "in-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "in-sec-title", children: "\u6570\u636E\u4F53\u68C0" }),
      error ? /* @__PURE__ */ jsxs2("div", { className: "in-err", style: { display: "flex", alignItems: "center", gap: 10 }, children: [
        /* @__PURE__ */ jsx2("span", { style: { flex: 1 }, children: error }),
        /* @__PURE__ */ jsx2("button", { className: "in-btn", onClick: retry, children: "\u91CD\u8BD5" })
      ] }) : null,
      ins ? /* @__PURE__ */ jsxs2(Fragment, { children: [
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u6570\u636E\u96C6" }),
          /* @__PURE__ */ jsx2("b", { style: { fontFamily: "var(--ava-font-ui)" }, children: dataset.name })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u884C\u6570" }),
          /* @__PURE__ */ jsx2("b", { children: ins.rowCount })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u5217\u6570" }),
          /* @__PURE__ */ jsx2("b", { children: ins.headers.length })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u7F3A\u5931\u7387" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            missingRate,
            "%"
          ] })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u5F02\u5E38\u503C" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            ins.spikes,
            " \u884C"
          ] })
        ] }),
        /* @__PURE__ */ jsxs2("div", { style: { marginTop: 8 }, children: [
          /* @__PURE__ */ jsx2("div", { className: "in-bar", style: { maxWidth: "100%" }, children: /* @__PURE__ */ jsx2("i", { style: { width: Math.max(4, 100 - Number(missingRate) * 4) + "%" } }) }),
          /* @__PURE__ */ jsx2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 6 }, children: ins.spikes > 0 ? `\u68C0\u51FA ${ins.spikes} \u6761\u5F02\u5E38\u5C16\u5CF0\uFF0C\u5EFA\u8BAE\u6838\u5BF9` : "\u672A\u68C0\u51FA\u5F02\u5E38\u5C16\u5CF0" })
        ] })
      ] }) : /* @__PURE__ */ jsx2("div", { className: "in-empty", children: "\u672A\u9009\u62E9\u6570\u636E\u96C6" })
    ] })
  ] });
}
function CanvasPanel({ agent, events, storage }) {
  const { dataset, sel, error, retry } = useSelection(agent, events, storage);
  const ins = dataset ? computeInsights(dataset.parsed) : null;
  return /* @__PURE__ */ jsxs2("div", { className: "in-root", children: [
    /* @__PURE__ */ jsx2(Styles, {}),
    /* @__PURE__ */ jsxs2("div", { className: "in-panel", children: [
      /* @__PURE__ */ jsx2("p", { className: "in-sec-title", children: "\u53E3\u5F84\u8BF4\u660E" }),
      error ? /* @__PURE__ */ jsxs2("div", { className: "in-err", style: { display: "flex", alignItems: "center", gap: 10 }, children: [
        /* @__PURE__ */ jsx2("span", { style: { flex: 1 }, children: error }),
        /* @__PURE__ */ jsx2("button", { className: "in-btn", onClick: retry, children: "\u91CD\u8BD5" })
      ] }) : null,
      ins ? /* @__PURE__ */ jsxs2(Fragment, { children: [
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u7EDF\u8BA1\u5217" }),
          /* @__PURE__ */ jsx2("b", { style: { fontFamily: "var(--ava-font-ui)" }, children: ins.numName })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u884C\u6570" }),
          /* @__PURE__ */ jsx2("b", { children: ins.rowCount })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u533A\u95F4" }),
          /* @__PURE__ */ jsxs2("b", { children: [
            fmtNum(ins.min),
            " ~ ",
            fmtNum(ins.max)
          ] })
        ] }),
        /* @__PURE__ */ jsxs2("div", { className: "in-kv", children: [
          /* @__PURE__ */ jsx2("span", { children: "\u5747\u503C" }),
          /* @__PURE__ */ jsx2("b", { children: fmtNum(ins.avg) })
        ] }),
        /* @__PURE__ */ jsx2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 8, wordBreak: "break-all" }, children: sel ? sel.path : "\u2014" }),
        /* @__PURE__ */ jsx2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)", marginTop: 4 }, children: "\u7ED3\u8BBA\u57FA\u4E8E\u5747\u503C\u4E0E 2 \u500D\u5C16\u5CF0\u542F\u53D1\u5F0F\uFF0C\u5168\u90E8\u6765\u81EA\u6240\u9009 CSV \u771F\u5B9E\u5185\u5BB9\u3002" })
      ] }) : /* @__PURE__ */ jsx2("div", { className: "in-empty", children: "\u672A\u9009\u62E9\u6570\u636E\u96C6" })
    ] })
  ] });
}

// src/main.tsx
import { Fragment as Fragment2, jsx as jsx3, jsxs as jsxs3 } from "react/jsx-runtime";
function useDataset(agent, events, storage) {
  const [workdirs, setWorkdirs] = useState2([]);
  const [workdir, setWorkdir] = useState2(null);
  const [files, setFiles] = useState2([]);
  const [dataset, setDataset] = useState2(null);
  const [error, setError] = useState2(null);
  const [loading, setLoading] = useState2(false);
  const loadFiles = useCallback2(async (w) => {
    setLoading(true);
    const found = [];
    const pushCsv = (list) => {
      for (const f of list || []) {
        if (f.name.toLowerCase().endsWith(".csv") && !found.some((x) => x.path === f.path)) found.push(f);
      }
    };
    try {
      const root = await agent.listDirs(w.workingDir, { files: true });
      pushCsv(root.files);
      for (const d1 of (root.entries || []).slice(0, 10)) {
        if (found.length >= 60) break;
        try {
          const sub1 = await agent.listDirs(d1.path, { files: true });
          pushCsv(sub1.files);
          for (const d2 of (sub1.entries || []).slice(0, 4)) {
            if (found.length >= 60) break;
            try {
              const sub2 = await agent.listDirs(d2.path, { files: true });
              pushCsv(sub2.files);
            } catch {
            }
          }
        } catch {
        }
      }
      setFiles(found);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setFiles([]);
    } finally {
      setLoading(false);
    }
  }, [agent]);
  const pick = useCallback2(async (f) => {
    if (!workdir) return;
    setLoading(true);
    try {
      const res = await agent.readWorkspaceFile(f.path, workdir.sessionId);
      const text = res.text ?? "";
      const ds = { name: f.name, csv: text, parsed: parseCsv(text) };
      setDataset(ds);
      setError(null);
      const s = {
        workingDir: workdir.workingDir,
        sessionId: workdir.sessionId,
        path: f.path,
        name: f.name
      };
      await storage.set("selection", s).catch(() => {
      });
      events.emit(SELECT_EVENT, s);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [agent, workdir, events]);
  const selectWorkdir = useCallback2(async (w) => {
    setWorkdir(w);
    setDataset(null);
    await storage.set("workdir", w.workingDir).catch(() => {
    });
    await loadFiles(w);
  }, [loadFiles, storage]);
  const refresh = useCallback2(async () => {
    if (workdir) await loadFiles(workdir);
  }, [workdir, loadFiles]);
  const init = useCallback2(async () => {
    const list = await listWorkdirs(agent);
    setWorkdirs(list);
    if (list.length === 0) {
      setError("\u672A\u627E\u5230\u4F1A\u8BDD\u5DE5\u4F5C\u533A\uFF1B\u8BF7\u5148\u5728\u5BF9\u8BDD\u9875\u6253\u5F00\u4E00\u4E2A\u4F1A\u8BDD\u3002");
      return;
    }
    const saved = await storage.get("workdir").catch(() => void 0);
    const restored = saved ? list.find((w) => w.workingDir === saved) : void 0;
    await selectWorkdir(restored ?? list[0]);
  }, [agent, selectWorkdir, storage]);
  useEffect3(() => {
    void init();
  }, [init]);
  return { workdirs, workdir, files, dataset, error, loading, selectWorkdir, pick, refresh, retry: init };
}
function Main({ agent, events, storage }) {
  const { workdirs, workdir, files, dataset, error, loading, selectWorkdir, pick, refresh, retry } = useDataset(agent, events, storage);
  const ins = dataset ? computeInsights(dataset.parsed) : null;
  return /* @__PURE__ */ jsxs3("div", { className: "in-root", children: [
    /* @__PURE__ */ jsx3(Styles, {}),
    /* @__PURE__ */ jsxs3("div", { className: "in-body", children: [
      /* @__PURE__ */ jsxs3("div", { className: "in-dataset", style: { flexWrap: "wrap" }, children: [
        /* @__PURE__ */ jsx3("div", { className: "in-file", children: "CSV" }),
        /* @__PURE__ */ jsxs3("div", { style: { flex: 1, minWidth: 140 }, children: [
          /* @__PURE__ */ jsx3("div", { style: { fontWeight: 600 }, children: dataset ? dataset.name : "\u672A\u9009\u62E9\u6570\u636E\u96C6" }),
          /* @__PURE__ */ jsx3("div", { className: "in-mono", style: { color: "var(--ava-label-tertiary)", fontSize: 11 }, children: ins ? `${ins.rowCount} \u884C \xB7 ${ins.headers.length} \u5217` : loading ? "\u8BFB\u53D6\u4E2D\u2026" : "\u65E0\u6570\u636E" })
        ] }),
        /* @__PURE__ */ jsxs3(
          "select",
          {
            style: { height: 28, maxWidth: 260, borderRadius: 8, border: "0.5px solid var(--ava-border-l2)", background: "var(--ava-bg-base)", color: "var(--ava-label-primary)", fontSize: 12, padding: "0 6px" },
            value: workdir ? workdir.workingDir : "",
            onChange: (e) => {
              const w = workdirs.find((x) => x.workingDir === e.target.value);
              if (w) void selectWorkdir(w);
            },
            children: [
              workdirs.length === 0 && /* @__PURE__ */ jsx3("option", { value: "", children: "\u65E0\u53EF\u7528\u5DE5\u4F5C\u533A" }),
              workdirs.map((w) => /* @__PURE__ */ jsx3("option", { value: w.workingDir, children: w.workingDir }, w.workingDir))
            ]
          }
        ),
        /* @__PURE__ */ jsx3("button", { className: "in-btn", title: "\u91CD\u65B0\u679A\u4E3E\u5F53\u524D\u5DE5\u4F5C\u533A\u7684 CSV \u6587\u4EF6", disabled: loading || !workdir, onClick: () => void refresh(), children: "\u5237\u65B0" }),
        /* @__PURE__ */ jsxs3(
          "select",
          {
            style: { height: 28, maxWidth: 240, borderRadius: 8, border: "0.5px solid var(--ava-border-l2)", background: "var(--ava-bg-base)", color: "var(--ava-label-primary)", fontSize: 12, padding: "0 6px" },
            value: "",
            onChange: (e) => {
              const f = files.find((x) => x.path === e.target.value);
              if (f) void pick(f);
            },
            disabled: files.length === 0,
            children: [
              /* @__PURE__ */ jsx3("option", { value: "", children: files.length === 0 ? "\u8BE5\u5DE5\u4F5C\u533A\u65E0 CSV \u6587\u4EF6" : `\u9009\u62E9 CSV\uFF08${files.length}\uFF09\u2026` }),
              files.map((f) => /* @__PURE__ */ jsx3("option", { value: f.path, children: f.name }, f.path))
            ]
          }
        )
      ] }),
      error ? /* @__PURE__ */ jsxs3("div", { className: "in-err", style: { marginTop: 12, display: "flex", alignItems: "center", gap: 10 }, children: [
        /* @__PURE__ */ jsx3("span", { style: { flex: 1 }, children: error }),
        /* @__PURE__ */ jsx3("button", { className: "in-btn", onClick: () => void retry(), children: "\u91CD\u8BD5" })
      ] }) : null,
      ins ? /* @__PURE__ */ jsxs3(Fragment2, { children: [
        /* @__PURE__ */ jsxs3("div", { className: "in-insight", children: [
          /* @__PURE__ */ jsxs3("span", { className: "in-chip", children: [
            "\u7ED3\u8BBA 1 \xB7 ",
            ins.valid / Math.max(1, ins.rowCount) >= 0.95 ? "\u9AD8" : ins.valid / Math.max(1, ins.rowCount) >= 0.7 ? "\u4E2D" : "\u4F4E",
            "\u7F6E\u4FE1"
          ] }),
          /* @__PURE__ */ jsxs3("h3", { children: [
            "\u8BE5\u6570\u636E\u5171 ",
            ins.rowCount,
            " \u884C\uFF0C",
            ins.numName,
            " \u5747\u503C ",
            fmtNum(ins.avg),
            "\uFF0C\u533A\u95F4 [",
            fmtNum(ins.min),
            ", ",
            fmtNum(ins.max),
            "]"
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "in-num", children: [
            fmtNum(ins.avg),
            /* @__PURE__ */ jsxs3("small", { children: [
              ins.numName,
              " \u5747\u503C"
            ] })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "in-detail", children: [
            "\u6837\u672C ",
            ins.rowCount,
            " \u884C\uFF0C",
            ins.numName,
            " \u5217\u6709 ",
            ins.valid,
            " \u4E2A\u6709\u6548\u6570\u503C\uFF08\u8986\u76D6 ",
            Math.round(ins.valid / Math.max(1, ins.rowCount) * 100),
            "%\uFF09\uFF0C\u7A7A\u503C\u4E0E\u4E0D\u53EF\u89E3\u6790\u503C\u5DF2\u5254\u9664\u3002"
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "in-conf", children: [
            /* @__PURE__ */ jsx3("span", { className: "lbl", children: "\u6570\u503C\u8986\u76D6" }),
            /* @__PURE__ */ jsx3("div", { className: "in-bar", children: /* @__PURE__ */ jsx3("i", { style: { width: Math.round(ins.valid / Math.max(1, ins.rowCount) * 100) + "%" } }) }),
            /* @__PURE__ */ jsxs3("span", { className: "in-mono", children: [
              Math.round(ins.valid / Math.max(1, ins.rowCount) * 100),
              "%"
            ] })
          ] })
        ] }),
        /* @__PURE__ */ jsxs3("div", { className: "in-insight", children: [
          /* @__PURE__ */ jsx3("span", { className: "in-chip", style: { color: "var(--ava-state-warning)", background: "color-mix(in srgb,var(--ava-state-warning) 12%,transparent)" }, children: "\u7ED3\u8BBA 2 \xB7 \u9700\u4EBA\u5DE5\u786E\u8BA4" }),
          /* @__PURE__ */ jsxs3("h3", { children: [
            "\u68C0\u51FA ",
            ins.spikes,
            " \u6761\u7591\u4F3C\u5F02\u5E38\u5C16\u5CF0\uFF08",
            ins.numName,
            " > \u5747\u503C 2 \u500D\uFF09"
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "in-num", children: [
            ins.spikes,
            /* @__PURE__ */ jsx3("small", { children: "\u7591\u4F3C\u5F02\u5E38\u884C" })
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "in-detail", children: [
            "\u5360\u5168\u6837\u672C ",
            Math.round(ins.spikes / Math.max(1, ins.rowCount) * 100),
            "%\u3002\u5F02\u5E38\u884C\u6570\u503C\u663E\u8457\u504F\u79BB\u5747\u503C\uFF0C\u7591\u4F3C\u5F55\u5165\u5360\u4F4D\u6216\u91CD\u590D\uFF1B\u5EFA\u8BAE\u6838\u5BF9\u539F\u59CB\u8BB0\u5F55\u540E\u51B3\u5B9A\u662F\u5426\u5254\u9664\u3002"
          ] }),
          /* @__PURE__ */ jsxs3("div", { className: "in-conf", children: [
            /* @__PURE__ */ jsx3("span", { className: "lbl", children: "\u5F02\u5E38\u5360\u6BD4" }),
            /* @__PURE__ */ jsx3("div", { className: "in-bar", children: /* @__PURE__ */ jsx3("i", { style: { width: Math.min(100, Math.round(ins.spikes / Math.max(1, ins.rowCount) * 100)) + "%" } }) }),
            /* @__PURE__ */ jsxs3("span", { className: "in-mono", children: [
              ins.spikes,
              "/",
              ins.rowCount
            ] })
          ] })
        ] })
      ] }) : dataset ? /* @__PURE__ */ jsx3("div", { className: "in-empty", children: "\u65E0\u6CD5\u89E3\u6790\u8BE5 CSV\uFF0C\u8BF7\u786E\u8BA4\u9996\u884C\u4E3A\u8868\u5934\u3002" }) : /* @__PURE__ */ jsx3("div", { className: "in-empty", children: loading ? "\u6B63\u5728\u8BFB\u53D6\u5DE5\u4F5C\u533A CSV \u5217\u8868\u2026" : "\u8BF7\u9009\u62E9\u5DE5\u4F5C\u533A\u5E76\u6311\u9009\u4E00\u4E2A CSV \u6587\u4EF6\u5F00\u59CB\u5206\u6790\u3002" })
    ] })
  ] });
}
function setup(ctx) {
  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 10,
      viewId: "insight",
      title: "\u6570\u636E\u53D9\u4E8B\u53F0",
      icon: "M3 3v18h18V3H3zm16 16H5V5h14v14zM7 13h4v4H7v-4zm6-6h4v10h-4V7z"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "insight",
      title: "\u6570\u636E\u53D9\u4E8B\u53F0",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Main, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("surface.canvas", {
      viewId: "insight-charts",
      title: "\u56FE\u8868\u5899",
      description: "\u6240\u9009 CSV \u7684\u771F\u5B9E\u5206\u5E03\u4E0E\u8D70\u52BF",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(Canvas, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("panel.sidebar", {
      order: 10,
      viewId: "insight",
      title: "\u6570\u636E\u4F53\u68C0",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(SidebarPanel, { agent: ctx.agent, events: ctx.events, storage: ctx.storage }) })
    }),
    ctx.slots.inject("panel.canvas", {
      order: 10,
      viewId: "insight-charts",
      title: "\u53E3\u5F84\u8BF4\u660E",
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
