// 极简 DOM 工具 + 内联 SVG 图标 + 格式化函数（无任何第三方依赖）。

export type Child = Node | string | number | null | undefined | false;

export interface ElOptions {
  class?: string;
  id?: string;
  text?: string;
  title?: string;
  /** 仅用于本文件内的静态 SVG 字符串，不要传入后端/用户数据。 */
  html?: string;
  attrs?: Record<string, string | number | boolean | null | undefined>;
  on?: Record<string, (ev: Event) => void>;
}

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  opts: ElOptions = {},
  children: Child[] = [],
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (opts.class) node.className = opts.class;
  if (opts.id) node.id = opts.id;
  if (opts.text != null) node.textContent = opts.text;
  if (opts.title) node.title = opts.title;
  if (opts.html != null) node.innerHTML = opts.html; // eslint-disable-line -- 仅静态图标
  if (opts.attrs) {
    for (const [k, v] of Object.entries(opts.attrs)) {
      if (v === null || v === undefined || v === false) continue;
      node.setAttribute(k, v === true ? "" : String(v));
    }
  }
  if (opts.on) {
    for (const [k, fn] of Object.entries(opts.on)) node.addEventListener(k, fn);
  }
  for (const child of children) append(node, child);
  return node;
}

export function append(parent: Node, child: Child): void {
  if (child === null || child === undefined || child === false) return;
  if (child instanceof Node) parent.appendChild(child);
  else parent.appendChild(document.createTextNode(String(child)));
}

export function clear(node: Node): void {
  while (node.firstChild) node.removeChild(node.firstChild);
}

// ---------- 图标（16×16，stroke=currentColor） ----------

const ICONS: Record<string, string> = {
  search:
    '<circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2 14 14"/>',
  gear:
    '<circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M12.4 3.6l-1.2 1.2M4.8 11.2l-1.2 1.2"/>',
  apps:
    '<rect x="2.2" y="2.2" width="4.8" height="4.8" rx="1.1"/><rect x="9" y="2.2" width="4.8" height="4.8" rx="1.1"/><rect x="2.2" y="9" width="4.8" height="4.8" rx="1.1"/><rect x="9" y="9" width="4.8" height="4.8" rx="1.1"/>',
  download:
    '<path d="M8 2.2v7.5M4.7 6.9 8 10.2l3.3-3.3M2.4 13.8h11.2"/>',
  refresh:
    '<path d="M13.4 8a5.4 5.4 0 1 1-1.58-3.82"/><path d="M13.7 2.1v2.9h-2.9"/>',
  check: '<path d="M3 8.5l3.1 3.1L13 4.6"/>',
  warning:
    '<path d="M8 2.2 14.3 13.4H1.7L8 2.2Z"/><path d="M8 6.1v3.4M8 11.4v.2"/>',
  error:
    '<circle cx="8" cy="8" r="6"/><path d="M5.9 5.9l4.2 4.2M10.1 5.9 5.9 10.1"/>',
  info:
    '<circle cx="8" cy="8" r="6"/><path d="M8 7.2v3.7M8 4.8v.1"/>',
  chevron: '<path d="M3.8 6 8 10.2 12.2 6"/>',
  close: '<path d="M3.6 3.6l8.8 8.8M12.4 3.6l-8.8 8.8"/>',
  play: '<path d="M5 3.2 12.6 8 5 12.8V3.2Z"/>',
  folder:
    '<path d="M1.8 4.2c0-.66.54-1.2 1.2-1.2h3.1l1.5 1.6h5.4c.66 0 1.2.54 1.2 1.2v6.4c0 .66-.54 1.2-1.2 1.2H3c-.66 0-1.2-.54-1.2-1.2V4.2Z"/>',
};

export function icon(name: keyof typeof ICONS | string, cls = ""): HTMLSpanElement {
  const svg = ICONS[name] ?? ICONS.info;
  return el("span", {
    class: `icon ${cls}`.trim(),
    attrs: { "aria-hidden": "true" },
    html: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${svg}</svg>`,
  });
}

// ---------- 格式化 ----------

export function formatBytes(n: number | null | undefined): string {
  if (n == null || !isFinite(n) || n < 0) return "—";
  if (n < 1024) return `${Math.round(n)} B`;
  const kb = n / 1024;
  if (kb < 1024) return `${kb.toFixed(kb < 10 ? 2 : 1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(mb < 10 ? 2 : 1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatSpeed(bps: number | null | undefined): string {
  if (bps == null || !isFinite(bps) || bps <= 0) return "—";
  return `${formatBytes(bps)}/s`;
}

export function formatMs(ms: number | null | undefined): string {
  if (ms == null || !isFinite(ms)) return "—";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(ms < 10000 ? 2 : 1)} s`;
}

export function hostOf(url: string | null | undefined): string {
  if (!url) return "";
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

export function formatDate(raw: string | null | undefined): string {
  if (!raw) return "—";
  const s = raw.trim();
  if (!s) return "—";
  // 大多数值是 2027-01-01 或 ISO 时间；这里只做简单可读化，不依赖时区解析。
  return s.replace("T", " ").replace(/\.\d+Z?$/, "").replace(/Z$/, "");
}

export function spinner(extraClass = ""): HTMLElement {
  return el("span", { class: `spinner ${extraClass}`.trim(), attrs: { "aria-hidden": "true" } });
}

export function statusLine(
  tone: "neutral" | "accent" | "ok" | "warn" | "err",
  text: string,
  leading: HTMLElement,
): HTMLElement {
  const iconHost = el("span", { class: "status-icon" }, [leading]);
  return el("div", { class: "status-line", attrs: { "data-tone": tone } }, [
    iconHost,
    el("div", { class: "status-text", text }),
  ]);
}

export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

export const INSTALLER_LABEL: Record<string, string> = {
  inno: "Inno Setup",
  nullsoft: "NSIS",
  nsis: "NSIS",
  msi: "MSI",
  wix: "MSI (WiX)",
  msix: "MSIX",
  zip: "ZIP 压缩包",
  exe: "EXE",
};

export function installerLabel(type: string): string {
  return INSTALLER_LABEL[type] ?? (type || "未知类型");
}

export const STRATEGY_LABEL: Record<string, string> = {
  upstream_mirror: "上游镜像",
  official_direct: "官方直链",
  own_backup_required: "需自建备份",
};

export function strategyLabel(s: string): string {
  return STRATEGY_LABEL[s] ?? s;
}
