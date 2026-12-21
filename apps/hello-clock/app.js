// hello-clock App：简洁优雅的数字时钟页面——问候语 + 大号等宽时间（秒位小字号品牌色）
// + 发丝线分隔 + 中文日期 / 星期徽标 + 时区页脚。
// 裸 ESM 形态，react 由宿主 import map 供给（单实例）；颜色 / 字号 / 间距一律消费壳令牌
// var(--ava-*)，唯显示级大数字无对应令牌，按 DESIGN.md「App 业务专有值」放根类本地令牌
// （--hc-time，clamp 流式取值）。主题由 documentElement[data-theme] 翻转后自动继承，亮暗两态天然成立。
import * as React from "react";

const { createElement: h, useEffect, useState } = React;

const hcCss = `
.hc-root {
  /* 业务专有值：展示级时间字号（壳令牌未覆盖显示级排版），仅此一处本地扩展 */
  --hc-time: clamp(64px, 11vw, 128px);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  min-height: 100%;
  padding: var(--ava-space-5, 24px);
  background: var(--ava-bg-base);
  color: var(--ava-label-primary);
  font-family: var(--ava-font-ui);
  text-align: center;
  user-select: none;
}
.hc-eyebrow {
  margin: 0 0 var(--ava-space-4, 16px);
  font-size: 11px;
  line-height: 18px;
  font-weight: 500;
  letter-spacing: 0.24em;
  text-indent: 0.24em; /* 抵消末字符字距，保持视觉居中 */
  color: var(--ava-label-tertiary);
}
.hc-time {
  display: flex;
  align-items: baseline;
  margin: 0;
  font-family: var(--ava-font-mono);
  font-variant-numeric: tabular-nums;
  font-weight: 600;
  letter-spacing: -0.01em;
  line-height: 1;
  color: var(--ava-label-primary);
}
.hc-time-hm {
  font-size: var(--hc-time);
}
.hc-time-colon {
  font-size: var(--hc-time);
  padding: 0 0.04em;
  color: var(--ava-label-tertiary);
  animation: hc-breathe 2s ease-in-out infinite;
}
.hc-time-sec {
  font-size: calc(var(--hc-time) * 0.34);
  font-weight: 500;
  color: var(--ava-state-business-primary);
  transform: translateY(calc(var(--hc-time) * -0.02));
}
.hc-divider {
  width: 56px;
  height: 0;
  border-top: 0.5px solid var(--ava-border-l2);
  margin: var(--ava-space-5, 24px) 0 var(--ava-space-4, 16px);
}
.hc-date-row {
  display: flex;
  align-items: center;
  gap: var(--ava-space-2, 8px);
}
.hc-date {
  margin: 0;
  font-size: 16px;
  line-height: 24px;
  font-weight: 500;
  color: var(--ava-label-secondary);
  font-variant-numeric: tabular-nums;
}
.hc-weekday {
  font-size: 11px;
  line-height: 18px;
  padding: 0 var(--ava-space-2, 8px);
  border: 0.5px solid var(--ava-border-l2);
  border-radius: var(--ava-radius-pill, 999px);
  color: var(--ava-label-tertiary);
}
.hc-footer {
  margin: var(--ava-space-5, 24px) 0 0;
  font-size: 12px;
  line-height: 18px;
  letter-spacing: 0.04em;
  color: var(--ava-label-tertiary);
  font-variant-numeric: tabular-nums;
}
@keyframes hc-breathe {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.35; }
}
@media (prefers-reduced-motion: reduce) {
  .hc-time-colon { animation: none; }
}`;

const WEEKDAYS = ["日", "一", "二", "三", "四", "五", "六"];

function pad2(n) {
  return String(n).padStart(2, "0");
}

function greetingFor(hour) {
  if (hour >= 5 && hour < 11) return "早上好";
  if (hour >= 11 && hour < 13) return "中午好";
  if (hour >= 13 && hour < 18) return "下午好";
  if (hour >= 18 && hour < 23) return "晚上好";
  return "夜深了";
}

function gmtLabel(d) {
  const off = -d.getTimezoneOffset();
  const sign = off >= 0 ? "+" : "-";
  const ah = Math.floor(Math.abs(off) / 60);
  const am = Math.abs(off) % 60;
  return `GMT${sign}${ah}${am ? ":" + pad2(am) : ""}`;
}

function formatNow(d) {
  const y = d.getFullYear();
  const m = d.getMonth() + 1;
  const day = d.getDate();
  return {
    hm: `${pad2(d.getHours())}:${pad2(d.getMinutes())}`,
    ss: pad2(d.getSeconds()),
    date: `${y} 年 ${pad2(m)} 月 ${pad2(day)} 日`,
    weekday: `星期${WEEKDAYS[d.getDay()]}`,
    greeting: greetingFor(d.getHours()),
    timezone: new Intl.DateTimeFormat().resolvedOptions().timeZone || "本地时间",
    gmt: gmtLabel(d),
  };
}

export function setup(ctx) {
  function Main() {
    const [now, setNow] = useState(() => new Date());

    useEffect(() => {
      let alive = true;
      let timer;
      // 对齐整秒边界刷新（留 20ms 余量），避免 setInterval 漂移导致跳秒
      const tick = () => {
        if (!alive) return;
        setNow(new Date());
        timer = setTimeout(tick, 1000 - (Date.now() % 1000) + 20);
      };
      tick();
      return () => {
        alive = false;
        clearTimeout(timer);
      };
    }, []);

    const t = formatNow(now);

    return h(
      "div",
      { className: "hc-root" },
      h("style", null, hcCss),
      h("p", { className: "hc-eyebrow" }, t.greeting),
      h(
        "div",
        { className: "hc-time", role: "timer", "aria-label": `${t.date} ${t.weekday} ${t.hm}:${t.ss}` },
        h("span", { className: "hc-time-hm" }, t.hm),
        h("span", { className: "hc-time-colon" }, ":"),
        h("span", { className: "hc-time-sec" }, t.ss),
      ),
      h("div", { className: "hc-divider" }),
      h(
        "div",
        { className: "hc-date-row" },
        h("p", { className: "hc-date" }, t.date),
        h("span", { className: "hc-weekday" }, t.weekday),
      ),
      h("p", { className: "hc-footer" }, `${t.timezone} · ${t.gmt}`),
    );
  }

  const clockIcon = { d: ["M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20", "M12 6v6l4 2"] };

  const disposers = [
    ctx.slots.inject("nav.sidebar", {
      order: 60,
      viewId: "hello-clock",
      title: "Hello Clock",
      icon: clockIcon,
    }),
    ctx.slots.inject("surface.main", {
      viewId: "hello-clock",
      title: "Hello Clock",
      description: "当前时间与日期，深色画布居中排版",
      component: async () => ({ default: Main }),
    }),
  ];

  return {
    dispose() {
      disposers.forEach((d) => d.dispose());
    },
  };
}
