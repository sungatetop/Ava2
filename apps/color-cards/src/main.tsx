// color-cards 页面入口：6 张预设配色卡片（名称 + HEX + 色块预览），点击整页背景切换为该配色。
// 契约：setup(ctx) 只登记 slot 工厂，不碰 DOM；DOM/监听器一律由视图组件自管并在卸载时复原。
import { useEffect, useMemo, useState } from "react";
import type { AppContext } from "@ava-ai/app-sdk";

export function setup(ctx: AppContext): { dispose(): void } {
  const disposers = [
    // lucide palette：调色语义
    ctx.slots.inject("nav.sidebar", {
      order: 8,
      viewId: "color-cards",
      title: "配色卡片",
      icon: "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z M7 11h.01 M11 7h.01 M12 15h.01 M15 11h.01",
    }),
    ctx.slots.inject("surface.main", {
      viewId: "color-cards",
      title: "配色卡片",
      component: async () => ({ default: () => <ColorCardsView storage={ctx.storage} /> }),
    }),
  ];
  return {
    dispose() {
      for (const d of disposers) d.dispose();
    },
  };
}

/** 6 个预设单色（数据即唯一硬编码 hex 来源） */
const PALETTES = [
  { name: "晨雾蓝", hex: "#5b8def" },
  { name: "松烟绿", hex: "#2e8f6a" },
  { name: "琥珀橙", hex: "#d97706" },
  { name: "胭脂粉", hex: "#e11d48" },
  { name: "暮山紫", hex: "#8b5cf6" },
  { name: "月石灰", hex: "#64748b" },
];

/**
 * 「整页」覆盖：宿主只有 html/:root（--ava-bg-base）、.app-root、.sidebar 三层有底色，
 * 选中时把 --cc-page-bg 写到 documentElement，三处同时吃该变量；复位时 removeProperty 回令牌。
 * 规则注入 <head>（样式随卸载移除，setup 不碰 DOM）。
 */
const OVERRIDE_CSS = `
:root[style*="--cc-page-bg"] { background-color: var(--cc-page-bg); }
:root[style*="--cc-page-bg"] .app-root { background-color: var(--cc-page-bg); }
:root[style*="--cc-page-bg"] .sidebar { background-color: var(--cc-page-bg); }
`;

function applyPageBackground(hex: string | null) {
  const el = document.documentElement;
  if (hex) el.style.setProperty("--cc-page-bg", hex);
  else el.style.removeProperty("--cc-page-bg");
}

/** #rgb / #rrggbb → #rrggbbAa（用于浅色底上的徽标描边） */
function withAlpha(hex: string, alphaHex: string): string {
  let h = hex.replace("#", "");
  if (h.length === 3) h = h.split("").map((c) => c + c).join("");
  return `#${h.slice(0, 6)}${alphaHex}`;
}

type StorageApi = {
  get<T>(key: string): Promise<T | undefined>;
  set<T>(key: string, value: T): Promise<void>;
};

function ColorCardsView({ storage }: { storage: StorageApi }) {
  const [active, setActive] = useState<string | null>(null);
  const [ready, setReady] = useState(false);

  const activePalette = useMemo(
    () => PALETTES.find((p) => p.hex === active) ?? null,
    [active],
  );

  // 挂载：自有样式注入 + 恢复上次选中；卸载：移除覆写与样式（复原壳外观）
  useEffect(() => {
    const styleEl = document.createElement("style");
    styleEl.setAttribute("data-cc-style", "1");
    styleEl.textContent = OVERRIDE_CSS;
    document.head.appendChild(styleEl);

    let disposed = false;
    void storage
      .get<string>("activePalette")
      .then((saved) => {
        if (disposed) return;
        const valid = typeof saved === "string" && PALETTES.some((p) => p.hex === saved);
        if (valid) {
          setActive(saved);
          applyPageBackground(saved);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (!disposed) setReady(true);
      });

    return () => {
      disposed = true;
      styleEl.remove();
      applyPageBackground(null);
    };
  }, [storage]);

  const pick = (hex: string) => {
    setActive(hex);
    applyPageBackground(hex);
    void storage.set("activePalette", hex).catch(() => {});
  };

  const reset = () => {
    setActive(null);
    applyPageBackground(null);
    void storage.set("activePalette", null).catch(() => {}); // null 复原：恢复时非 string 即视为未选
  };

  const selectedHex = activePalette?.hex;
  const swatchBorder = selectedHex ? withAlpha(selectedHex, "8C") : "transparent";

  return (
    <div className="cc-root">
      <style>{CSS}</style>
      <header className="cc-header">
        <h2 className="cc-title">配色卡片</h2>
        <p className="cc-sub">6 个预设单色 · 点击卡片把整页背景切换为该配色</p>
      </header>

      <div className="cc-grid" role="list" aria-label="预设配色">
        {PALETTES.map((p) => {
          const on = p.hex === active;
          return (
            <button
              key={p.hex}
              type="button"
              role="listitem"
              className={"cc-card" + (on ? " cc-on" : "")}
              onClick={() => pick(p.hex)}
              aria-pressed={on}
            >
              <span className="cc-swatch" style={{ background: p.hex }} aria-hidden="true">
                {on && (
                  <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="#ffffff" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                    <path d="M20 6 9 17l-5-5" />
                  </svg>
                )}
              </span>
              <span className="cc-meta">
                <span className="cc-name">{p.name}</span>
                <span className="cc-hex">{p.hex.toUpperCase()}</span>
              </span>
              {on && (
                <span className="cc-badge" style={{ borderColor: swatchBorder }}>
                  使用中
                </span>
              )}
            </button>
          );
        })}
      </div>

      <footer className="cc-footer">
        {ready ? (
          activePalette ? (
            <>
              当前整页背景：
              <span className="cc-footer-hex">{activePalette.hex.toUpperCase()}</span>（
              {activePalette.name}）
              <button type="button" className="cc-reset" onClick={reset}>
                恢复默认背景
              </button>
            </>
          ) : (
            "尚未选择配色 · 页面保持宿主默认背景"
          )
        ) : (
          "加载配置中…"
        )}
      </footer>
    </div>
  );
}

/* 自有样式：全部 .cc-* 作用域，仅消费 --ava-* 令牌（preset hex 为数据，不算样式硬编码） */
const CSS = `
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