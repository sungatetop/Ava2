// src/main.tsx
import { useEffect, useMemo, useState } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
function setup(ctx) {
  const disposers = [
    // lucide palette：调色语义
    ctx.slots.inject("nav.sidebar", {
      order: 8,
      viewId: "color-cards",
      title: "\u914D\u8272\u5361\u7247",
      icon: "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z M7 11h.01 M11 7h.01 M12 15h.01 M15 11h.01"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "color-cards",
      title: "\u914D\u8272\u5361\u7247",
      component: async () => ({ default: () => /* @__PURE__ */ jsx(ColorCardsView, { storage: ctx.storage }) })
    })
  ];
  return {
    dispose() {
      for (const d of disposers) d.dispose();
    }
  };
}
var PALETTES = [
  { name: "\u6668\u96FE\u84DD", hex: "#5b8def" },
  { name: "\u677E\u70DF\u7EFF", hex: "#2e8f6a" },
  { name: "\u7425\u73C0\u6A59", hex: "#d97706" },
  { name: "\u80ED\u8102\u7C89", hex: "#e11d48" },
  { name: "\u66AE\u5C71\u7D2B", hex: "#8b5cf6" },
  { name: "\u6708\u77F3\u7070", hex: "#64748b" }
];
var OVERRIDE_CSS = `
:root[style*="--cc-page-bg"] { background-color: var(--cc-page-bg); }
:root[style*="--cc-page-bg"] .app-root { background-color: var(--cc-page-bg); }
:root[style*="--cc-page-bg"] .sidebar { background-color: var(--cc-page-bg); }
`;
function applyPageBackground(hex) {
  const el = document.documentElement;
  if (hex) el.style.setProperty("--cc-page-bg", hex);
  else el.style.removeProperty("--cc-page-bg");
}
function withAlpha(hex, alphaHex) {
  let h = hex.replace("#", "");
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  return `#${h.slice(0, 6)}${alphaHex}`;
}
function ColorCardsView({ storage }) {
  const [active, setActive] = useState(null);
  const [ready, setReady] = useState(false);
  const activePalette = useMemo(
    () => PALETTES.find((p) => p.hex === active) ?? null,
    [active]
  );
  useEffect(() => {
    const styleEl = document.createElement("style");
    styleEl.setAttribute("data-cc-style", "1");
    styleEl.textContent = OVERRIDE_CSS;
    document.head.appendChild(styleEl);
    let disposed = false;
    void storage.get("activePalette").then((saved) => {
      if (disposed) return;
      const valid = typeof saved === "string" && PALETTES.some((p) => p.hex === saved);
      if (valid) {
        setActive(saved);
        applyPageBackground(saved);
      }
    }).catch(() => {
    }).finally(() => {
      if (!disposed) setReady(true);
    });
    return () => {
      disposed = true;
      styleEl.remove();
      applyPageBackground(null);
    };
  }, [storage]);
  const pick = (hex) => {
    setActive(hex);
    applyPageBackground(hex);
    void storage.set("activePalette", hex).catch(() => {
    });
  };
  const reset = () => {
    setActive(null);
    applyPageBackground(null);
    void storage.set("activePalette", null).catch(() => {
    });
  };
  const selectedHex = activePalette?.hex;
  const swatchBorder = selectedHex ? withAlpha(selectedHex, "8C") : "transparent";
  return /* @__PURE__ */ jsxs("div", { className: "cc-root", children: [
    /* @__PURE__ */ jsx("style", { children: CSS }),
    /* @__PURE__ */ jsxs("header", { className: "cc-header", children: [
      /* @__PURE__ */ jsx("h2", { className: "cc-title", children: "\u914D\u8272\u5361\u7247" }),
      /* @__PURE__ */ jsx("p", { className: "cc-sub", children: "6 \u4E2A\u9884\u8BBE\u5355\u8272 \xB7 \u70B9\u51FB\u5361\u7247\u628A\u6574\u9875\u80CC\u666F\u5207\u6362\u4E3A\u8BE5\u914D\u8272" })
    ] }),
    /* @__PURE__ */ jsx("div", { className: "cc-grid", role: "list", "aria-label": "\u9884\u8BBE\u914D\u8272", children: PALETTES.map((p) => {
      const on = p.hex === active;
      return /* @__PURE__ */ jsxs(
        "button",
        {
          type: "button",
          role: "listitem",
          className: "cc-card" + (on ? " cc-on" : ""),
          onClick: () => pick(p.hex),
          "aria-pressed": on,
          children: [
            /* @__PURE__ */ jsx("span", { className: "cc-swatch", style: { background: p.hex }, "aria-hidden": "true", children: on && /* @__PURE__ */ jsx("svg", { viewBox: "0 0 24 24", width: "20", height: "20", fill: "none", stroke: "#ffffff", strokeWidth: "2.5", strokeLinecap: "round", strokeLinejoin: "round", "aria-hidden": "true", children: /* @__PURE__ */ jsx("path", { d: "M20 6 9 17l-5-5" }) }) }),
            /* @__PURE__ */ jsxs("span", { className: "cc-meta", children: [
              /* @__PURE__ */ jsx("span", { className: "cc-name", children: p.name }),
              /* @__PURE__ */ jsx("span", { className: "cc-hex", children: p.hex.toUpperCase() })
            ] }),
            on && /* @__PURE__ */ jsx("span", { className: "cc-badge", style: { borderColor: swatchBorder }, children: "\u4F7F\u7528\u4E2D" })
          ]
        },
        p.hex
      );
    }) }),
    /* @__PURE__ */ jsx("footer", { className: "cc-footer", children: ready ? activePalette ? /* @__PURE__ */ jsxs(Fragment, { children: [
      "\u5F53\u524D\u6574\u9875\u80CC\u666F\uFF1A",
      /* @__PURE__ */ jsx("span", { className: "cc-footer-hex", children: activePalette.hex.toUpperCase() }),
      "\uFF08",
      activePalette.name,
      "\uFF09",
      /* @__PURE__ */ jsx("button", { type: "button", className: "cc-reset", onClick: reset, children: "\u6062\u590D\u9ED8\u8BA4\u80CC\u666F" })
    ] }) : "\u5C1A\u672A\u9009\u62E9\u914D\u8272 \xB7 \u9875\u9762\u4FDD\u6301\u5BBF\u4E3B\u9ED8\u8BA4\u80CC\u666F" : "\u52A0\u8F7D\u914D\u7F6E\u4E2D\u2026" })
  ] });
}
var CSS = `
.cc-root {
  display: flex;
  flex-direction: column;
  gap: var(--ava-space-4);
  min-height: 100%;
  box-sizing: border-box;
}
.cc-root *, .cc-root *::before, .cc-root *::after { box-sizing: border-box; }
.cc-header { flex: none; display: flex; flex-direction: column; gap: var(--ava-space-1); }
.cc-title { margin: 0; font-size: 15px; font-weight: 600; line-height: 22px; color: var(--ava-label-primary); }
.cc-sub { margin: 0; font-size: 12px; line-height: 18px; color: var(--ava-label-secondary); }
.cc-grid {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: grid;
  align-content: start;
  gap: var(--ava-space-3);
  grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
  padding-bottom: var(--ava-space-2);
}
.cc-card {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--ava-space-3);
  padding: var(--ava-space-3);
  background: var(--ava-bg-layer-1);
  border: 0.5px solid var(--ava-border-l2);
  border-radius: var(--ava-radius-lg);
  cursor: pointer;
  text-align: left;
  font-family: inherit;
  transition: border-color 140ms ease, background 140ms ease, transform 140ms ease;
}
.cc-card:hover { background: var(--ava-interactive-bg-hover); border-color: var(--ava-border-l3); transform: translateY(-1px); }
.cc-card:focus-visible { outline: 2px solid var(--ava-state-business-primary); outline-offset: 2px; }
.cc-on {
  border-color: transparent;
  background: color-mix(in srgb, var(--ava-nav-active) 55%, var(--ava-bg-layer-1));
  box-shadow: inset 0 0 0 1.5px var(--ava-state-business-primary);
}
.cc-swatch {
  flex: none;
  width: 44px;
  height: 44px;
  border-radius: var(--ava-radius-md);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.12);
}
.cc-meta { display: flex; flex-direction: column; gap: var(--ava-space-0); min-width: 0; }
.cc-name { font-size: 13px; font-weight: 500; color: var(--ava-label-primary); }
.cc-hex {
  font-family: var(--ava-font-mono);
  font-variant-numeric: tabular-nums;
  font-size: 12px;
  line-height: 18px;
  color: var(--ava-label-tertiary);
  letter-spacing: 0.02em;
}
.cc-badge {
  position: absolute;
  top: -8px;
  right: 10px;
  padding: 1px 8px;
  font-size: 11px;
  line-height: 16px;
  border-radius: var(--ava-radius-pill);
  border: 1px solid transparent;
  background: var(--ava-state-business-primary);
  color: #ffffff;
}
.cc-footer {
  flex: none;
  display: flex;
  align-items: center;
  gap: var(--ava-space-1);
  min-height: 20px;
  font-size: 12px;
  line-height: 18px;
  color: var(--ava-label-tertiary);
}
.cc-footer-hex {
  font-family: var(--ava-font-mono);
  font-variant-numeric: tabular-nums;
  color: var(--ava-label-secondary);
}
.cc-reset {
  margin-left: var(--ava-space-2);
  padding: 0 var(--ava-space-2);
  font: inherit;
  font-size: 12px;
  line-height: 22px;
  color: var(--ava-state-business-primary);
  background: transparent;
  border: 0.5px solid var(--ava-border-l2);
  border-radius: var(--ava-radius-sm);
  cursor: pointer;
  transition: background 140ms ease;
}
.cc-reset:hover { background: var(--ava-interactive-bg-hover); }
`;
export {
  setup
};
