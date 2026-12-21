// src/skills-view.tsx
import { useCallback as useCallback2, useEffect as useEffect2, useMemo, useState as useState2 } from "react";

// src/skill-hub-view.tsx
import { useCallback, useEffect, useRef, useState } from "react";

// src/styles.ts
var BTN = {
  height: 26,
  padding: "0 12px",
  border: "0.5px solid var(--ava-border-l3)",
  borderRadius: "var(--ava-radius-sm, 10px)",
  background: "transparent",
  fontSize: 12,
  color: "var(--ava-label-primary)",
  cursor: "pointer",
  whiteSpace: "nowrap"
};
var INPUT = {
  height: 28,
  padding: "0 8px",
  border: "0.5px solid var(--ava-border-l3)",
  borderRadius: "var(--ava-radius-sm, 10px)",
  background: "var(--ava-bg-layer-1)",
  color: "var(--ava-label-primary)",
  fontSize: 12,
  outline: "none",
  width: 200,
  fontFamily: "var(--ava-font-ui)"
};
var BTN_PRIMARY = {
  height: 26,
  padding: "0 14px",
  border: "none",
  borderRadius: "var(--ava-radius-sm, 10px)",
  background: "var(--ava-state-business-primary)",
  color: "#ffffff",
  fontSize: 12,
  fontWeight: 600,
  cursor: "pointer",
  whiteSpace: "nowrap"
};
var GRID_STYLE = {
  display: "grid",
  gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))",
  gap: "var(--ava-space-4, 16px)"
};
var CHIP = (accent) => ({
  display: "inline-flex",
  alignItems: "center",
  padding: "1px 8px",
  borderRadius: "var(--ava-radius-pill)",
  fontSize: 11,
  whiteSpace: "nowrap",
  background: "var(--ava-nav-active)",
  color: accent || "var(--ava-label-secondary)"
});

// src/skill-hub-view.tsx
import { jsx, jsxs } from "react/jsx-runtime";
var SEARCH_URL = "https://api.skillhub.cn/api/v1/search";
var RESOLVE_URL = "https://api.skillhub.cn/api/v1/skills/resolve";
var PAGE_SIZE = 24;
var CATEGORY_LABEL = {
  "dev-programming": "\u5F00\u53D1\u7F16\u7A0B",
  "office-efficiency": "\u529E\u516C\u6548\u7387",
  "data-analysis": "\u6570\u636E\u5206\u6790",
  "design-creation": "\u8BBE\u8BA1\u521B\u4F5C",
  "design-media": "\u8BBE\u8BA1\u5A92\u4F53",
  "education-learning": "\u6559\u80B2\u5B66\u4E60",
  education: "\u6559\u80B2\u5B66\u4E60",
  "life-entertainment": "\u751F\u6D3B\u5A31\u4E50",
  "life-service": "\u751F\u6D3B\u670D\u52A1",
  "professional-industry": "\u4E13\u4E1A\u884C\u4E1A",
  professional: "\u4E13\u4E1A\u884C\u4E1A",
  "ai-agent": "\u667A\u80FD\u4F53",
  "it-ops-security": "\u8FD0\u7EF4\u5B89\u5168",
  "content-creation": "\u5185\u5BB9\u521B\u4F5C",
  "knowledge-management": "\u77E5\u8BC6\u7BA1\u7406",
  "business-ops": "\u5546\u4E1A\u8FD0\u8425"
};
var ACCENT = "var(--ava-state-business-primary)";
function SvgIcon({ children, size = 14 }) {
  return /* @__PURE__ */ jsx(
    "svg",
    {
      width: size,
      height: size,
      viewBox: "0 0 24 24",
      fill: "none",
      stroke: "currentColor",
      strokeWidth: 2,
      strokeLinecap: "round",
      strokeLinejoin: "round",
      "aria-hidden": "true",
      style: { flexShrink: 0 },
      children
    }
  );
}
function GlobeIcon({ size }) {
  return /* @__PURE__ */ jsxs(SvgIcon, { size, children: [
    /* @__PURE__ */ jsx("circle", { cx: "12", cy: "12", r: "10" }),
    /* @__PURE__ */ jsx("path", { d: "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" }),
    /* @__PURE__ */ jsx("path", { d: "M2 12h20" })
  ] });
}
function PackageIcon({ size }) {
  return /* @__PURE__ */ jsxs(SvgIcon, { size, children: [
    /* @__PURE__ */ jsx("path", { d: "M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z" }),
    /* @__PURE__ */ jsx("path", { d: "m3.3 7 8.7 5 8.7-5" }),
    /* @__PURE__ */ jsx("path", { d: "M12 22V12" })
  ] });
}
function UserIcon() {
  return /* @__PURE__ */ jsxs(SvgIcon, { children: [
    /* @__PURE__ */ jsx("path", { d: "M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" }),
    /* @__PURE__ */ jsx("circle", { cx: "12", cy: "7", r: "4" })
  ] });
}
function DownloadIcon() {
  return /* @__PURE__ */ jsxs(SvgIcon, { children: [
    /* @__PURE__ */ jsx("path", { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }),
    /* @__PURE__ */ jsx("polyline", { points: "7 10 12 15 17 10" }),
    /* @__PURE__ */ jsx("line", { x1: "12", x2: "12", y1: "15", y2: "3" })
  ] });
}
function StarIcon() {
  return /* @__PURE__ */ jsx(SvgIcon, { children: /* @__PURE__ */ jsx("polygon", { points: "12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26" }) });
}
function ExternalLinkIcon() {
  return /* @__PURE__ */ jsxs(SvgIcon, { size: 13, children: [
    /* @__PURE__ */ jsx("path", { d: "M15 3h6v6" }),
    /* @__PURE__ */ jsx("path", { d: "M10 14 21 3" }),
    /* @__PURE__ */ jsx("path", { d: "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" })
  ] });
}
async function fetchJson(net, url) {
  const result = await net.fetch({ url });
  if (result.status !== 200) {
    throw new Error(`\u4E0A\u6E38\u8FD4\u56DE HTTP ${result.status}`);
  }
  return JSON.parse(result.body);
}
function toCard(item) {
  const slug = typeof item.slug === "string" ? item.slug.trim() : "";
  if (!slug) return null;
  const str = (key) => {
    const value = item[key];
    return typeof value === "string" ? value.trim() : "";
  };
  const namespace = item.namespace;
  return {
    slug,
    name: str("displayName") || str("name") || slug,
    summary: str("summary") || str("description"),
    version: str("version"),
    source: str("source"),
    downloads: typeof item.downloads === "number" ? item.downloads : 0,
    stars: typeof item.stars === "number" ? item.stars : 0,
    tags: Array.isArray(item.tags) ? item.tags.filter((t) => typeof t === "string" && t.trim() !== "") : [],
    category: str("category"),
    publisher: typeof item.publisher === "object" && item.publisher !== null ? (() => {
      const name = item.publisher.name;
      return typeof name === "string" && name.trim() !== "" ? name.trim() : void 0;
    })() : void 0,
    verified: typeof item.publisher === "object" && item.publisher !== null && item.publisher.verified === true,
    iconUrl: str("icon_url") || void 0,
    homepage: str("homepage") || void 0,
    namespace: typeof namespace === "object" && namespace !== null ? namespace.canonicalName : void 0
  };
}
function toDetail(raw) {
  const skill = raw.skill;
  if (typeof skill !== "object" || skill === null) return null;
  const s = skill;
  const str = (source, key) => {
    const value = source[key];
    return typeof value === "string" ? value.trim() : "";
  };
  const slug = str(s, "slug") || str(raw, "slug");
  if (!slug) return null;
  const stats = typeof s.stats === "object" && s.stats !== null ? s.stats : {};
  const num = (source, key) => typeof source[key] === "number" ? source[key] : 0;
  const latestVersion = raw.latestVersion;
  const owner = raw.owner;
  const namespace = raw.namespace;
  return {
    slug,
    name: str(s, "displayName") || slug,
    summary: str(s, "summary") || str(s, "summary_zh"),
    version: typeof latestVersion === "object" && latestVersion !== null ? str(latestVersion, "version") : "",
    source: str(s, "source"),
    downloads: num(stats, "downloads"),
    installs: num(stats, "installs"),
    stars: num(stats, "stars"),
    owner: typeof owner === "object" && owner !== null ? str(owner, "displayName") || void 0 : void 0,
    namespace: typeof namespace === "object" && namespace !== null ? str(namespace, "canonicalName") || void 0 : void 0,
    sourceUrl: str(s, "sourceUrl") || void 0,
    iconUrl: str(s, "iconUrl") || void 0,
    verified: s.verified === true,
    updatedAt: typeof s.updatedAt === "number" ? s.updatedAt : void 0
  };
}
function formatCount(n) {
  if (n >= 1e4) return `${(n / 1e4).toFixed(1)}w`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(1)}k`;
  return String(n);
}
function SkeletonGrid() {
  return /* @__PURE__ */ jsxs("div", { style: GRID_STYLE, children: [
    Array.from({ length: 8 }, (_, i) => /* @__PURE__ */ jsx(
      "div",
      {
        style: {
          height: 176,
          borderRadius: "var(--ava-radius-panel, 28px)",
          background: "var(--ava-nav-active)",
          animation: "ava-sk-pulse 1.2s ease-in-out infinite"
        }
      },
      i
    )),
    /* @__PURE__ */ jsx("style", { children: `@keyframes ava-sk-pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.45; } }` })
  ] });
}
function SkillHubView({ agent, net, sessionId, onInstalled }) {
  const [results, setResults] = useState(null);
  const [query, setQuery] = useState("");
  const [searching, setSearching] = useState(false);
  const [installingSlug, setInstallingSlug] = useState("");
  const [installedSlugs, setInstalledSlugs] = useState(/* @__PURE__ */ new Set());
  const [detail, setDetail] = useState(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [err, setErr] = useState("");
  const [page, setPage] = useState(1);
  const searchSeq = useRef(0);
  const load = useCallback(
    async (q, p) => {
      const seq = ++searchSeq.current;
      setSearching(true);
      setErr("");
      setDetail(null);
      try {
        const url = `${SEARCH_URL}?q=${encodeURIComponent(q.trim())}&page=${p}&page_size=${PAGE_SIZE}`;
        const raw = await fetchJson(net, url);
        const found = (raw.results ?? []).filter((item) => typeof item === "object" && item !== null).map(toCard).filter((skill) => skill !== null);
        if (seq === searchSeq.current) setResults(found);
      } catch (e) {
        if (seq === searchSeq.current) {
          setResults([]);
          setErr(e instanceof Error ? e.message : String(e));
        }
      } finally {
        if (seq === searchSeq.current) setSearching(false);
      }
    },
    [net]
  );
  useEffect(() => {
    void load("", 1);
  }, [load]);
  const search = () => {
    setPage(1);
    void load(query, 1);
  };
  const openDetail = async (skill) => {
    if (!skill.namespace) return;
    setDetailLoading(true);
    setErr("");
    try {
      const handle = skill.namespace.replace(/^@/, "");
      const coordinate = handle.includes("/") ? handle : `${handle}/${skill.slug}`;
      const url = `${RESOLVE_URL}?coordinate=${encodeURIComponent(`@${coordinate}`)}`;
      const raw = await fetchJson(net, url);
      const parsed = toDetail(raw);
      if (!parsed) throw new Error("\u4E0A\u6E38\u8BE6\u60C5\u6570\u636E\u65E0\u6CD5\u89E3\u6790");
      setDetail(parsed);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setDetailLoading(false);
    }
  };
  const install = async (skill) => {
    if (!sessionId || installingSlug) return;
    setInstallingSlug(skill.slug);
    setErr("");
    try {
      const result = await agent.installSkillHub(skill.slug, sessionId);
      setInstalledSlugs((prev) => new Set(prev).add(skill.slug));
      onInstalled(result.name);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setInstallingSlug("");
    }
  };
  const hasMore = (results?.length ?? 0) >= PAGE_SIZE;
  const gotoPage = (next) => {
    setPage(next);
    void load(query, next);
  };
  return /* @__PURE__ */ jsxs("div", { style: { display: "flex", flexDirection: "column", gap: "var(--ava-space-4, 16px)" }, children: [
    /* @__PURE__ */ jsxs(
      "div",
      {
        style: {
          display: "flex",
          alignItems: "center",
          gap: "var(--ava-space-3, 10px)",
          flexWrap: "wrap",
          padding: "var(--ava-space-3, 10px) var(--ava-space-4, 16px)",
          border: "0.5px solid var(--ava-border-l2)",
          borderRadius: "var(--ava-radius-xl, 20px)",
          background: "var(--ava-bg-layer-1)"
        },
        children: [
          /* @__PURE__ */ jsx(
            "div",
            {
              style: {
                width: 32,
                height: 32,
                borderRadius: "var(--ava-radius-md, 12px)",
                background: "var(--ava-nav-active)",
                color: ACCENT,
                display: "flex",
                alignItems: "center",
                justifyContent: "center"
              },
              children: /* @__PURE__ */ jsx(GlobeIcon, { size: 16 })
            }
          ),
          /* @__PURE__ */ jsxs("div", { style: { display: "flex", flexDirection: "column" }, children: [
            /* @__PURE__ */ jsx("b", { style: { fontSize: 13 }, children: "\u6280\u80FD\u5E7F\u573A \xB7 \u817E\u8BAF SkillHub\uFF08\u5F00\u6E90\uFF09" }),
            /* @__PURE__ */ jsx("span", { style: { fontSize: 11, color: "var(--ava-label-tertiary)" }, children: searching ? "\u52A0\u8F7D\u4E2D\u2026" : results !== null ? `\u672C\u9875 ${results.length} \u4E2A\u6280\u80FD \xB7 \u641C\u7D22\u540E\u4E00\u952E\u5B89\u88C5\u5230\u9879\u76EE .onion/skills` : "\u8FDE\u63A5\u5F00\u6E90\u6280\u80FD\u5E02\u573A\u2026" })
          ] }),
          /* @__PURE__ */ jsx("span", { style: { flex: 1 } }),
          /* @__PURE__ */ jsx(
            "input",
            {
              style: { ...INPUT, width: 260 },
              placeholder: "\u641C\u7D22\u793E\u533A\u6280\u80FD\uFF0C\u5982 pdf\u3001excel\u2026",
              value: query,
              onChange: (e) => setQuery(e.target.value),
              onKeyDown: (e) => {
                if (e.key === "Enter") search();
              }
            }
          ),
          /* @__PURE__ */ jsx("button", { style: BTN, disabled: searching, onClick: search, children: "\u641C\u7D22" })
        ]
      }
    ),
    err ? /* @__PURE__ */ jsx("div", { style: { fontSize: 12, color: "var(--ava-state-danger)" }, children: err }) : null,
    detailLoading ? /* @__PURE__ */ jsx("div", { style: { fontSize: 12, color: "var(--ava-label-tertiary)" }, children: "\u52A0\u8F7D\u8BE6\u60C5\u4E2D\u2026" }) : null,
    detail ? /* @__PURE__ */ jsxs(
      "div",
      {
        style: {
          border: "0.5px solid var(--ava-border-l2)",
          borderRadius: "var(--ava-radius-xl, 20px)",
          padding: "var(--ava-space-3, 12px) var(--ava-space-4, 16px)",
          background: "var(--ava-bg-layer-1)",
          display: "flex",
          flexDirection: "column",
          gap: 6,
          fontSize: 12
        },
        children: [
          /* @__PURE__ */ jsxs("div", { style: { display: "flex", alignItems: "center", gap: "var(--ava-space-2, 8px)", flexWrap: "wrap" }, children: [
            /* @__PURE__ */ jsx("b", { style: { fontSize: 13 }, children: detail.name || detail.slug }),
            /* @__PURE__ */ jsx("span", { style: { fontFamily: "var(--ava-font-mono, monospace)", color: "var(--ava-label-tertiary)" }, children: detail.namespace ?? `@${detail.slug}` }),
            /* @__PURE__ */ jsxs("span", { style: CHIP(), children: [
              "v",
              detail.version || "?"
            ] }),
            detail.verified ? /* @__PURE__ */ jsx("span", { style: CHIP("var(--ava-state-success)"), children: "\u5DF2\u8BA4\u8BC1" }) : null,
            /* @__PURE__ */ jsx("span", { style: { flex: 1 } }),
            /* @__PURE__ */ jsx("button", { style: BTN, onClick: () => setDetail(null), children: "\u6536\u8D77" })
          ] }),
          /* @__PURE__ */ jsx("div", { style: { color: "var(--ava-label-secondary)", whiteSpace: "pre-wrap" }, children: detail.summary }),
          /* @__PURE__ */ jsxs("div", { style: { color: "var(--ava-label-tertiary)", display: "flex", gap: 12, flexWrap: "wrap" }, children: [
            /* @__PURE__ */ jsxs("span", { children: [
              "\u4E0B\u8F7D ",
              formatCount(detail.downloads)
            ] }),
            /* @__PURE__ */ jsxs("span", { children: [
              "\u5B89\u88C5 ",
              formatCount(detail.installs)
            ] }),
            /* @__PURE__ */ jsxs("span", { children: [
              "\u661F\u6807 ",
              detail.stars
            ] }),
            detail.owner ? /* @__PURE__ */ jsxs("span", { children: [
              "\u4F5C\u8005 ",
              detail.owner
            ] }) : null,
            detail.sourceUrl ? /* @__PURE__ */ jsx("a", { href: detail.sourceUrl, target: "_blank", rel: "noreferrer", style: { color: ACCENT }, children: "\u4E0A\u6E38\u4E3B\u9875" }) : null
          ] })
        ]
      }
    ) : null,
    searching ? /* @__PURE__ */ jsx(SkeletonGrid, {}) : results !== null && results.length === 0 ? /* @__PURE__ */ jsxs(
      "div",
      {
        style: {
          textAlign: "center",
          padding: "48px 0",
          border: "1px dashed var(--ava-border-l2)",
          borderRadius: "var(--ava-radius-panel, 28px)",
          color: "var(--ava-label-tertiary)",
          fontSize: 12
        },
        children: [
          /* @__PURE__ */ jsx(PackageIcon, { size: 40 }),
          /* @__PURE__ */ jsx("div", { style: { marginTop: 12, fontWeight: 600 }, children: "\u672A\u627E\u5230\u5339\u914D\u7684\u5F00\u6E90\u6280\u80FD" })
        ]
      }
    ) : /* @__PURE__ */ jsx("div", { style: GRID_STYLE, children: (results ?? []).map((skill) => /* @__PURE__ */ jsx(
      SkillCard,
      {
        skill,
        installed: installedSlugs.has(skill.slug),
        installing: installingSlug === skill.slug,
        installDisabled: !sessionId || installingSlug !== "",
        onDetail: () => void openDetail(skill),
        onInstall: () => void install(skill)
      },
      skill.slug
    )) }),
    (page > 1 || hasMore) && !searching ? /* @__PURE__ */ jsxs("div", { style: { display: "flex", alignItems: "center", justifyContent: "center", gap: 12 }, children: [
      /* @__PURE__ */ jsx("button", { style: BTN, disabled: page <= 1 || searching, onClick: () => gotoPage(page - 1), children: "\u4E0A\u4E00\u9875" }),
      /* @__PURE__ */ jsxs("span", { style: { fontSize: 12, color: "var(--ava-label-secondary)" }, children: [
        "\u7B2C ",
        page,
        " \u9875"
      ] }),
      /* @__PURE__ */ jsx("button", { style: BTN, disabled: !hasMore || searching, onClick: () => gotoPage(page + 1), children: "\u4E0B\u4E00\u9875" })
    ] }) : null
  ] });
}
function SkillCard(props) {
  const { skill, installed, installing, installDisabled, onDetail, onInstall } = props;
  const [hover, setHover] = useState(false);
  const [iconBroken, setIconBroken] = useState(false);
  const actionStyle = {
    opacity: hover ? 1 : 0,
    visibility: hover ? "visible" : "hidden",
    transition: "opacity 0.15s ease"
  };
  const cardStyle = {
    border: "0.5px solid var(--ava-border-l2)",
    borderRadius: "var(--ava-radius-panel, 28px)",
    padding: "var(--ava-space-5, 24px)",
    background: "var(--ava-bg-layer-1)",
    display: "flex",
    flexDirection: "column",
    gap: 10,
    minWidth: 0,
    transform: hover ? "translateY(-2px)" : "none",
    boxShadow: hover ? "var(--ava-shadow-panel)" : "none",
    transition: "transform 0.15s ease, box-shadow 0.15s ease"
  };
  return /* @__PURE__ */ jsxs("div", { style: cardStyle, onMouseEnter: () => setHover(true), onMouseLeave: () => setHover(false), children: [
    /* @__PURE__ */ jsxs("div", { style: { display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 8 }, children: [
      skill.iconUrl && !iconBroken ? /* @__PURE__ */ jsx(
        "img",
        {
          src: skill.iconUrl,
          alt: "",
          width: 40,
          height: 40,
          loading: "lazy",
          onError: () => setIconBroken(true),
          style: {
            borderRadius: "var(--ava-radius-xl, 20px)",
            objectFit: "cover",
            flexShrink: 0,
            transform: hover ? "scale(1.08)" : "none",
            transition: "transform 0.15s ease"
          }
        }
      ) : /* @__PURE__ */ jsx(
        "div",
        {
          style: {
            width: 40,
            height: 40,
            borderRadius: "var(--ava-radius-xl, 20px)",
            background: "var(--ava-nav-active)",
            color: ACCENT,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            transform: hover ? "scale(1.08)" : "none",
            transition: "transform 0.15s ease"
          },
          children: /* @__PURE__ */ jsx(PackageIcon, { size: 20 })
        }
      ),
      /* @__PURE__ */ jsxs("div", { style: { display: "flex", gap: 4, flexWrap: "wrap", justifyContent: "flex-end" }, children: [
        skill.category ? /* @__PURE__ */ jsx("span", { style: CHIP(), children: CATEGORY_LABEL[skill.category] ?? skill.category }) : null,
        skill.version ? /* @__PURE__ */ jsxs("span", { style: CHIP(), children: [
          "v",
          skill.version
        ] }) : null,
        skill.verified ? /* @__PURE__ */ jsx("span", { style: CHIP("var(--ava-state-success)"), children: "\u5DF2\u8BA4\u8BC1" }) : null
      ] })
    ] }),
    /* @__PURE__ */ jsx(
      "b",
      {
        style: {
          fontSize: 14,
          color: hover ? ACCENT : "var(--ava-label-primary)",
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
          transition: "color 0.15s ease"
        },
        title: skill.name,
        children: skill.name
      }
    ),
    /* @__PURE__ */ jsx(
      "div",
      {
        style: {
          fontSize: 12,
          color: "var(--ava-label-secondary)",
          lineHeight: 1.5,
          minHeight: 36,
          display: "-webkit-box",
          WebkitLineClamp: 2,
          WebkitBoxOrient: "vertical",
          overflow: "hidden"
        },
        title: skill.summary || "\uFF08\u65E0\u63CF\u8FF0\uFF09",
        children: skill.summary || "\uFF08\u65E0\u63CF\u8FF0\uFF09"
      }
    ),
    /* @__PURE__ */ jsxs(
      "div",
      {
        style: {
          display: "flex",
          alignItems: "center",
          gap: 12,
          fontSize: 11,
          fontWeight: 600,
          color: "var(--ava-label-tertiary)",
          marginTop: "auto"
        },
        children: [
          skill.publisher ? /* @__PURE__ */ jsxs(
            "span",
            {
              style: { display: "inline-flex", alignItems: "center", gap: 4, minWidth: 0, maxWidth: "45%" },
              title: skill.publisher,
              children: [
                /* @__PURE__ */ jsx(UserIcon, {}),
                /* @__PURE__ */ jsx("span", { style: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }, children: skill.publisher })
              ]
            }
          ) : null,
          /* @__PURE__ */ jsxs("span", { style: { display: "inline-flex", alignItems: "center", gap: 4, whiteSpace: "nowrap" }, children: [
            /* @__PURE__ */ jsx(DownloadIcon, {}),
            " ",
            formatCount(skill.downloads)
          ] }),
          skill.stars > 0 ? /* @__PURE__ */ jsxs(
            "span",
            {
              style: {
                display: "inline-flex",
                alignItems: "center",
                gap: 4,
                whiteSpace: "nowrap",
                color: "var(--ava-state-warning)"
              },
              children: [
                /* @__PURE__ */ jsx(StarIcon, {}),
                " ",
                formatCount(skill.stars)
              ]
            }
          ) : null
        ]
      }
    ),
    /* @__PURE__ */ jsxs(
      "div",
      {
        style: {
          display: "flex",
          alignItems: "center",
          gap: 8,
          paddingTop: "var(--ava-space-3, 10px)",
          borderTop: "0.5px solid var(--ava-border-l2)"
        },
        children: [
          skill.homepage ? /* @__PURE__ */ jsxs(
            "a",
            {
              href: skill.homepage,
              target: "_blank",
              rel: "noreferrer",
              onClick: (e) => e.stopPropagation(),
              style: {
                display: "inline-flex",
                alignItems: "center",
                gap: 4,
                fontSize: 11,
                fontWeight: 600,
                color: hover ? ACCENT : "var(--ava-label-tertiary)",
                textDecoration: "none",
                whiteSpace: "nowrap",
                transition: "color 0.15s ease"
              },
              children: [
                /* @__PURE__ */ jsx(ExternalLinkIcon, {}),
                " \u5728 SkillHub \u67E5\u770B"
              ]
            }
          ) : /* @__PURE__ */ jsx("span", {}),
          /* @__PURE__ */ jsx("span", { style: { flex: 1 } }),
          skill.namespace ? /* @__PURE__ */ jsx("button", { style: { ...BTN, ...actionStyle }, onClick: onDetail, children: "\u8BE6\u60C5" }) : null,
          installed ? /* @__PURE__ */ jsx("span", { style: CHIP("var(--ava-state-success)"), children: "\u5DF2\u5B89\u88C5" }) : /* @__PURE__ */ jsx(
            "button",
            {
              style: { ...BTN_PRIMARY, ...actionStyle },
              disabled: installing || installDisabled,
              title: "\u5B89\u88C5\u5230\u9879\u76EE .onion/skills",
              onClick: onInstall,
              children: installing ? "\u5B89\u88C5\u4E2D\u2026" : "\u5B89\u88C5"
            }
          )
        ]
      }
    )
  ] });
}

// src/skills-view.tsx
import { Fragment, jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
var SOURCE_ORDER = [
  "project-onion",
  "project-claude",
  "project-dsh",
  "project-agents",
  "runtime",
  "custom",
  "user-onion",
  "user-claude",
  "user-dsh",
  "user-agents",
  "bundled"
];
var SOURCE_LABEL = {
  "project-onion": "\u9879\u76EE .onion",
  "project-claude": "\u9879\u76EE .claude",
  "project-dsh": "\u9879\u76EE .dsh",
  "project-agents": "\u9879\u76EE .agents",
  runtime: "\u8FD0\u884C\u65F6\u6CE8\u518C",
  custom: "\u5BBF\u4E3B\u6302\u8F7D",
  "user-onion": "\u7528\u6237 .onion",
  "user-claude": "\u7528\u6237 .claude",
  "user-dsh": "\u7528\u6237 .dsh",
  "user-agents": "\u7528\u6237 .agents",
  bundled: "\u5185\u7F6E"
};
async function resolveSession(agent) {
  const sessions = await agent.listSessions();
  return sessions[0]?.id ?? "";
}
var TAB_LABEL = { local: "\u672C\u5730\u6280\u80FD", hub: "\u6280\u80FD\u5E7F\u573A" };
function SkillsView({ agent, net }) {
  const [skills, setSkills] = useState2(null);
  const [manager, setManager] = useState2(null);
  const [err, setErr] = useState2("");
  const [note, setNote] = useState2("");
  const [query, setQuery] = useState2("");
  const [busyName, setBusyName] = useState2("");
  const [tab, setTab] = useState2("local");
  const [sessionId, setSessionId] = useState2("");
  const load = useCallback2(async () => {
    try {
      const id = await resolveSession(agent);
      setSessionId(id);
      if (!id) {
        setErr("");
        setSkills([]);
        setManager(null);
        return;
      }
      const [list, info] = await Promise.all([
        agent.listSkills(id),
        agent.getSkillManager(id)
      ]);
      setErr("");
      setSkills(list);
      setManager(info);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  }, [agent]);
  useEffect2(() => {
    void load();
  }, [load]);
  const toggle = async (skill) => {
    if (!manager || busyName || !sessionId) return;
    const nextDisabled = skill.enabled ? [...manager.disabled, skill.name].sort() : manager.disabled.filter((n) => n !== skill.name);
    const prev = manager;
    setBusyName(skill.name);
    setErr("");
    setNote("");
    setManager({ ...prev, disabled: nextDisabled });
    setSkills(
      (list) => (list ?? []).map((s) => s.name === skill.name ? { ...s, enabled: !s.enabled } : s)
    );
    try {
      const saved = await agent.putSkillManager(nextDisabled, sessionId);
      setManager(saved);
      setNote(skill.enabled ? `\u5DF2\u7981\u7528\u300C${skill.name}\u300D\uFF0C\u4E0B\u4E00\u8F6E\u5BF9\u8BDD\u751F\u6548` : `\u5DF2\u542F\u7528\u300C${skill.name}\u300D`);
    } catch (e) {
      setManager(prev);
      setSkills(
        (list) => (list ?? []).map((s) => s.name === skill.name ? { ...s, enabled: skill.enabled } : s)
      );
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyName("");
    }
  };
  const groups = useMemo(() => {
    const filtered = (skills ?? []).filter((s) => {
      const q = query.trim().toLowerCase();
      if (!q) return true;
      return s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q);
    });
    const bySource = /* @__PURE__ */ new Map();
    for (const skill of filtered) {
      const bucket = bySource.get(skill.source) ?? [];
      bucket.push(skill);
      bySource.set(skill.source, bucket);
    }
    return [...bySource.entries()].sort(
      (a, b) => SOURCE_ORDER.indexOf(a[0]) - SOURCE_ORDER.indexOf(b[0]) || a[0].localeCompare(b[0])
    ).map(([source, items]) => ({
      source,
      items: items.sort((a, b) => a.name.localeCompare(b.name))
    }));
  }, [skills, query]);
  const disabledCount = manager?.disabled.length ?? 0;
  if (err && skills === null) {
    return /* @__PURE__ */ jsxs2("div", { style: { padding: "var(--ava-space-5, 24px)", color: "var(--ava-state-danger)", fontSize: 13 }, children: [
      "\u52A0\u8F7D\u5931\u8D25\uFF1A",
      err,
      /* @__PURE__ */ jsx2("button", { style: { ...BTN, marginLeft: 12 }, onClick: () => void load(), children: "\u91CD\u8BD5" })
    ] });
  }
  return /* @__PURE__ */ jsxs2(
    "div",
    {
      style: {
        padding: "var(--ava-space-5, 24px)",
        overflow: "auto",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        gap: "var(--ava-space-4, 16px)"
      },
      children: [
        /* @__PURE__ */ jsxs2("div", { style: { display: "flex", alignItems: "center", gap: "var(--ava-space-3, 10px)", flexWrap: "wrap" }, children: [
          /* @__PURE__ */ jsx2("h2", { style: { margin: 0, fontSize: 16 }, children: "\u6280\u80FD\u7BA1\u7406" }),
          /* @__PURE__ */ jsxs2("span", { style: { fontSize: 12, color: "var(--ava-label-tertiary)" }, children: [
            skills?.length ?? 0,
            " \u4E2A\u6280\u80FD \xB7 ",
            disabledCount,
            " \u4E2A\u5DF2\u7981\u7528"
          ] }),
          /* @__PURE__ */ jsx2("span", { style: { flex: 1 } }),
          ["local", "hub"].map((key) => /* @__PURE__ */ jsx2(
            "button",
            {
              style: {
                ...BTN,
                ...tab === key ? { background: "var(--ava-nav-active)", fontWeight: 600 } : {}
              },
              onClick: () => setTab(key),
              children: TAB_LABEL[key]
            },
            key
          ))
        ] }),
        note || err ? /* @__PURE__ */ jsx2("div", { style: { fontSize: 12, color: err ? "var(--ava-state-danger)" : "var(--ava-state-success)" }, children: err || note }) : null,
        tab === "hub" ? /* @__PURE__ */ jsx2(
          SkillHubView,
          {
            agent,
            net,
            sessionId,
            onInstalled: (name) => {
              setNote(`\u5DF2\u5B89\u88C5\u300C${name}\u300D\u5230\u9879\u76EE .onion/skills\uFF0C\u4E0B\u4E00\u8F6E\u5BF9\u8BDD\u751F\u6548`);
              void load();
            }
          }
        ) : /* @__PURE__ */ jsxs2(Fragment, { children: [
          /* @__PURE__ */ jsxs2("div", { style: { display: "flex", alignItems: "center", gap: "var(--ava-space-2, 8px)", flexWrap: "wrap" }, children: [
            /* @__PURE__ */ jsx2(
              "input",
              {
                style: INPUT,
                placeholder: "\u641C\u7D22\u540D\u79F0\u6216\u63CF\u8FF0\u2026",
                value: query,
                onChange: (e) => setQuery(e.target.value)
              }
            ),
            /* @__PURE__ */ jsx2("button", { style: BTN, onClick: () => void load(), children: "\u5237\u65B0" })
          ] }),
          manager?.file ? /* @__PURE__ */ jsxs2("div", { style: { fontSize: 11, color: "var(--ava-label-tertiary)" }, children: [
            "\u7981\u7528\u6E05\u5355\uFF1A",
            /* @__PURE__ */ jsx2("span", { style: { fontFamily: "var(--ava-font-mono, monospace)" }, children: manager.file })
          ] }) : null,
          skills !== null && skills.length === 0 ? /* @__PURE__ */ jsx2("div", { style: { padding: "var(--ava-space-5, 24px)", textAlign: "center", color: "var(--ava-label-tertiary)", fontSize: 13 }, children: "\u5C1A\u65E0\u53EF\u7528\u4F1A\u8BDD\u6216\u6280\u80FD\u2014\u2014\u5148\u521B\u5EFA\u4F1A\u8BDD\uFF08\u7981\u7528\u6E05\u5355\u6309\u4F1A\u8BDD\u5DE5\u4F5C\u533A\u89E3\u6790\uFF09\uFF0C\u6216\u5728\u9879\u76EE `.onion/skills` \u7B49\u76EE\u5F55\u653E\u7F6E\u6280\u80FD\u3002" }) : null,
          groups.map((group) => /* @__PURE__ */ jsxs2("div", { style: { display: "flex", flexDirection: "column", gap: "var(--ava-space-3, 10px)" }, children: [
            /* @__PURE__ */ jsxs2("div", { style: { fontSize: 12, color: "var(--ava-label-secondary)", fontWeight: 600 }, children: [
              SOURCE_LABEL[group.source] ?? group.source,
              /* @__PURE__ */ jsx2("span", { style: { marginLeft: 8, fontWeight: 400, color: "var(--ava-label-tertiary)" }, children: group.items.length })
            ] }),
            /* @__PURE__ */ jsx2("div", { style: GRID_STYLE, children: group.items.map((skill) => /* @__PURE__ */ jsx2(
              LocalSkillCard,
              {
                skill,
                busy: busyName === skill.name,
                onToggle: () => void toggle(skill)
              },
              `${skill.provider}:${skill.name}`
            )) })
          ] }, group.source))
        ] })
      ]
    }
  );
}
function LocalSkillCard(props) {
  const { skill, busy, onToggle } = props;
  const [hover, setHover] = useState2(false);
  const actionStyle = {
    opacity: hover ? 1 : 0,
    visibility: hover ? "visible" : "hidden",
    transition: "opacity 0.15s ease"
  };
  const cardStyle = {
    border: "0.5px solid var(--ava-border-l2)",
    borderRadius: "var(--ava-radius-panel, 28px)",
    padding: "var(--ava-space-5, 24px)",
    background: "var(--ava-bg-layer-1)",
    display: "flex",
    flexDirection: "column",
    gap: 10,
    minWidth: 0,
    opacity: skill.enabled ? 1 : 0.55,
    transform: hover ? "translateY(-2px)" : "none",
    boxShadow: hover ? "var(--ava-shadow-panel)" : "none",
    transition: "transform 0.15s ease, box-shadow 0.15s ease, opacity 0.15s ease"
  };
  const description = skill.description || "\uFF08\u65E0\u63CF\u8FF0\uFF09";
  return /* @__PURE__ */ jsxs2("div", { style: cardStyle, onMouseEnter: () => setHover(true), onMouseLeave: () => setHover(false), children: [
    /* @__PURE__ */ jsxs2("div", { style: { display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 8 }, children: [
      /* @__PURE__ */ jsx2(
        "div",
        {
          style: {
            width: 40,
            height: 40,
            borderRadius: "var(--ava-radius-xl, 20px)",
            background: "var(--ava-nav-active)",
            color: "var(--ava-state-business-primary)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: 16,
            fontWeight: 700,
            flexShrink: 0,
            transform: hover ? "scale(1.08)" : "none",
            transition: "transform 0.15s ease"
          },
          children: skill.name.slice(0, 1).toUpperCase()
        }
      ),
      /* @__PURE__ */ jsxs2("div", { style: { display: "flex", gap: 4, flexWrap: "wrap", justifyContent: "flex-end" }, children: [
        /* @__PURE__ */ jsx2("span", { style: CHIP(), children: SOURCE_LABEL[skill.source] ?? skill.source }),
        !skill.modelInvocable ? /* @__PURE__ */ jsx2("span", { style: CHIP(), children: "\u6A21\u578B\u4E0D\u53EF\u8C03" }) : null,
        !skill.userInvocable ? /* @__PURE__ */ jsx2("span", { style: CHIP(), children: "\u624B\u52BF\u4E0D\u53EF\u8C03" }) : null
      ] })
    ] }),
    /* @__PURE__ */ jsx2(
      "b",
      {
        style: {
          fontSize: 14,
          color: hover ? "var(--ava-state-business-primary)" : "var(--ava-label-primary)",
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
          transition: "color 0.15s ease"
        },
        title: skill.path ?? skill.name,
        children: skill.name
      }
    ),
    /* @__PURE__ */ jsx2(
      "div",
      {
        style: {
          fontSize: 12,
          color: "var(--ava-label-secondary)",
          lineHeight: 1.5,
          minHeight: 36,
          display: "-webkit-box",
          WebkitLineClamp: 2,
          WebkitBoxOrient: "vertical",
          overflow: "hidden"
        },
        title: skill.whenToUse ? `${description}

\u89E6\u53D1\u65F6\u673A\uFF1A${skill.whenToUse}` : description,
        children: description
      }
    ),
    /* @__PURE__ */ jsx2(
      "div",
      {
        style: {
          display: "flex",
          alignItems: "center",
          gap: 12,
          fontSize: 11,
          fontWeight: 600,
          color: "var(--ava-label-tertiary)",
          marginTop: "auto"
        },
        children: /* @__PURE__ */ jsx2("span", { style: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }, title: skill.provider, children: skill.provider })
      }
    ),
    /* @__PURE__ */ jsxs2(
      "div",
      {
        style: {
          display: "flex",
          alignItems: "center",
          gap: 8,
          paddingTop: "var(--ava-space-3, 10px)",
          borderTop: "0.5px solid var(--ava-border-l2)"
        },
        children: [
          /* @__PURE__ */ jsx2("span", { style: CHIP(skill.enabled ? "var(--ava-state-success)" : "var(--ava-state-danger)"), children: skill.enabled ? "\u542F\u7528\u4E2D" : "\u5DF2\u7981\u7528" }),
          /* @__PURE__ */ jsx2("span", { style: { flex: 1 } }),
          /* @__PURE__ */ jsx2(
            "button",
            {
              style: { ...BTN_PRIMARY, ...actionStyle },
              disabled: busy,
              title: skill.enabled ? "\u7981\u7528\u540E\u4E0B\u4E00\u8F6E\u5BF9\u8BDD\u751F\u6548" : "\u542F\u7528\u540E\u4E0B\u4E00\u8F6E\u5BF9\u8BDD\u751F\u6548",
              onClick: onToggle,
              children: busy ? "\u4FDD\u5B58\u4E2D\u2026" : skill.enabled ? "\u7981\u7528" : "\u542F\u7528"
            }
          )
        ]
      }
    )
  ] });
}

// src/main.tsx
import { jsx as jsx3 } from "react/jsx-runtime";
function setup(ctx) {
  const disposers = [
    // lucide sliders-horizontal：启停语义
    ctx.slots.inject("nav.sidebar", {
      order: 12,
      viewId: "skills-manager",
      title: "\u6280\u80FD\u7BA1\u7406",
      icon: "M4 5h7 M4 10h9 M4 15h6 M17 4v6 M17 14v6 M14 7h6 M14 17h6"
    }),
    ctx.slots.inject("surface.main", {
      viewId: "skills-manager",
      title: "\u6280\u80FD\u7BA1\u7406",
      component: async () => ({ default: () => /* @__PURE__ */ jsx3(SkillsView, { agent: ctx.agent, net: ctx.net }) })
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
