// 右侧「程序详情页」：面向普通用户的主区域（这是什么 / 要不要选 / 大小版本来源 / 本机是否已装）
// + 默认折叠的「高级信息 / 技术细节」面板（sources、sha256、resolver、silentArgs、mirror、notes 等）。

import {
  clear,
  el,
  formatBytes,
  formatDate,
  hostOf,
  icon,
  installerLabel,
  spinner,
  statusLine,
  strategyLabel,
} from "./dom";
import type {
  AppDoc,
  AppSummary,
  DetectResult,
  ResolvedSources,
  SourceEntry,
} from "./types";

export type ResolvedState =
  | { state: "loading" }
  | { state: "ok"; data: ResolvedSources }
  | { state: "error"; error: string };

export interface DetailContext {
  app: AppDoc;
  summary: AppSummary | undefined;
  detect: DetectResult | null;
  detectState: "idle" | "loading" | "ok" | "error";
  detectError: string | null;
  resolved: ResolvedState | null;
  selected: boolean;
  advancedOpen: boolean;
  onToggleSelect(): void;
  onRedetect(): void;
  onResolve(): void;
  onAdvancedToggle(open: boolean): void;
}

export const RECOMMENDATION_META: Record<
  string,
  { label: string; tone: "ok" | "accent" | "warn"; desc: string }
> = {
  recommended: { label: "推荐", tone: "ok", desc: "多数人装机都用得上" },
  optional: { label: "可选", tone: "accent", desc: "按需安装，用得上再装" },
  caution: { label: "谨慎", tone: "warn", desc: "安装前请留意下面的说明" },
};

export const DETECT_METHOD_LABEL: Record<string, string> = {
  registry: "系统程序列表（注册表）",
  winget: "winget 应用列表",
  path: "常见安装目录",
  none: "—",
};

export function recommendMeta(value: string | undefined | null): {
  label: string;
  tone: "ok" | "accent" | "warn";
  desc: string;
} {
  if (value && RECOMMENDATION_META[value]) return RECOMMENDATION_META[value];
  return { label: "未评级", tone: "accent", desc: "没有给出建议，按需决定" };
}

export function appSizeBytes(app: AppDoc): number | null {
  const enabled = app.sources
    .filter((s) => s.enabled !== false)
    .slice()
    .sort((a, b) => a.priority - b.priority);
  for (const s of [...enabled, ...app.sources]) {
    if (s.sizeBytes != null && s.sizeBytes > 0) return s.sizeBytes;
  }
  return null;
}

function kvRow(label: string, value: string | null | undefined, mono = false): HTMLElement {
  const text = value == null || value === "" ? "—" : value;
  return el("div", { class: "detail-kv" }, [
    el("span", { class: "detail-k", text: label }),
    el("span", { class: mono ? "detail-v mono selectable" : "detail-v selectable", text }),
  ]);
}

function block(title: string, children: HTMLElement[], extraClass = ""): HTMLElement {
  return el("section", { class: `detail-block ${extraClass}`.trim() }, [
    el("h3", { class: "detail-block-title", text: title }),
    ...children,
  ]);
}

// ---------- 主区域 ----------

export function renderDetail(container: HTMLElement, ctx: DetailContext): void {
  const scrollTop = container.scrollTop;
  clear(container);

  const { app, detect } = ctx;
  const displayName = app.nameZh || app.name || app.id;
  const secondaryName = app.name && app.name !== app.nameZh ? app.name : "";
  const rec = recommendMeta(app.recommendation);

  // 标题行
  const selectBtn = el(
    "button",
    {
      class: ctx.selected ? "btn subtle small detail-select-btn" : "btn primary small detail-select-btn",
      id: "detail-toggle-select",
      attrs: { type: "button" },
      title: ctx.selected ? "把该程序从安装列表里移除" : "勾选该程序，加入下方的安装列表",
    },
    ctx.selected
      ? [icon("check"), "已勾选 · 点击取消"]
      : [icon("download"), "勾选并加入安装列表"],
  );
  selectBtn.addEventListener("click", () => ctx.onToggleSelect());

  const headBadges = el("div", { class: "detail-head-badges" }, [
    el(
      "span",
      { class: `badge ${rec.tone}`, attrs: { "data-rec": app.recommendation || "none" } },
      [rec.label],
    ),
  ]);
  if (detect?.installed) {
    headBadges.appendChild(
      el("span", { class: "badge ok", text: detect.version ? `已安装 v${detect.version}` : "已安装" }),
    );
  }

  const head = el("div", { class: "detail-head" }, [
    el("div", { class: "detail-title-wrap" }, [
      el("h2", { class: "detail-name", text: displayName }),
      secondaryName
        ? el("span", { class: "detail-name-en", text: secondaryName })
        : null,
      el("div", { class: "detail-head-meta" }, [
        headBadges,
        el("span", { class: "detail-id selectable", text: `id: ${app.id}` }),
        app.vendor ? el("span", { class: "detail-vendor", text: app.vendor }) : null,
      ]),
    ]),
    el("div", { class: "detail-actions" }, [selectBtn]),
  ]);

  // 主卡片：这是什么 / 要不要选 / 大致情况 / 本机是否已装
  const summaryText =
    app.summary?.trim() ||
    app.notes?.trim().split(/\n+/)[0] ||
    `${displayName} 是一款常用软件。`;

  const selectedVersion =
    (ctx.resolved?.state === "ok" ? ctx.resolved.data.version : null) ||
    app.latest.observedVersion ||
    null;
  const size = appSizeBytes(app);
  const sourceHost = hostOf(app.officialSite) || hostOf(app.downloadPage) || "";

  const facts = el("div", { class: "detail-facts" }, [
    el("div", { class: "detail-fact" }, [
      el("div", { class: "detail-fact-label", text: "大概多大" }),
      el("div", { class: "detail-fact-value", text: size != null ? `约 ${formatBytes(size)}` : "—" }),
      el("div", {
        class: "detail-fact-sub",
        text: size != null ? "安装包大小，下载时以实际为准" : "清单里还没有记录大小",
      }),
    ]),
    el("div", { class: "detail-fact" }, [
      el("div", { class: "detail-fact-label", text: "当前版本" }),
      el("div", { class: "detail-fact-value", text: selectedVersion ?? "以最新下载为准" }),
      el("div", {
        class: "detail-fact-sub",
        text: app.latest.observedAt
          ? `观测日期 ${formatDate(app.latest.observedAt)}`
          : app.latest.rollingUrl
            ? "滚动链接，始终下载最新版"
            : "清单记录",
      }),
    ]),
    el("div", { class: "detail-fact" }, [
      el("div", { class: "detail-fact-label", text: "从哪下载" }),
      el("div", { class: "detail-fact-value", text: sourceHost || "官方渠道" }),
      el("div", {
        class: "detail-fact-sub selectable",
        text: app.officialSite || app.downloadPage || "—",
        title: app.officialSite || app.downloadPage || "",
      }),
    ]),
    el("div", { class: "detail-fact" }, [
      el("div", { class: "detail-fact-label", text: "安装方式" }),
      el("div", { class: "detail-fact-value", text: installerLabel(app.installer.type) }),
      el("div", {
        class: "detail-fact-sub",
        text: app.installer.silentArgs ? "勾选后自动静默安装" : "可能需要手动点几下",
      }),
    ]),
  ]);

  const recRow = el("div", { class: "detail-rec" }, [
    el("span", { class: `badge ${rec.tone}`, text: rec.label }),
    el("span", { class: "detail-rec-desc", text: rec.desc }),
    el("span", {
      class: "detail-rec-reason",
      text: app.recommendReason?.trim() || app.recommendation || "",
    }),
  ]);

  const cards = el("div", { class: "detail-cards" }, [
    el("section", { class: "detail-block" }, [
      el("h3", { class: "detail-block-title", text: "这是什么" }),
      el("p", { class: "detail-summary selectable", text: summaryText }),
    ]),
    el("section", { class: "detail-block" }, [
      el("h3", { class: "detail-block-title", text: "要不要选" }),
      recRow,
    ]),
    el("section", { class: "detail-block" }, [
      el("h3", { class: "detail-block-title", text: "版本、大小和来源" }),
      facts,
    ]),
    buildInstalledBlock(ctx),
  ]);

  // 高级信息（默认折叠）
  const advanced = buildAdvanced(ctx);

  container.appendChild(
    el("div", { class: "detail-view", attrs: { "data-app-id": app.id } }, [head, cards, advanced]),
  );
  container.scrollTop = scrollTop;
}

function buildInstalledBlock(ctx: DetailContext): HTMLElement {
  const { detect } = ctx;
  const children: HTMLElement[] = [];
  const redetectBtn = el(
    "button",
    {
      class: "btn subtle small",
      attrs: { type: "button" },
      title: "重新检查本机是否已安装该程序",
    },
    [icon("refresh"), ctx.detectState === "loading" ? "正在检测…" : "重新检测"],
  );
  (redetectBtn as HTMLButtonElement).disabled = ctx.detectState === "loading";
  redetectBtn.addEventListener("click", () => ctx.onRedetect());

  if (ctx.detectState === "loading") {
    children.push(
      el("div", { class: "detail-installed-row" }, [
        spinner("small"),
        el("span", { class: "detail-installed-text", text: "正在检查本机是否已安装…" }),
        redetectBtn,
      ]),
    );
  } else if (detect?.installed) {
    const method = DETECT_METHOD_LABEL[detect.method] ?? detect.method;
    const namePart = detect.matchedName ? ` · ${detect.matchedName}` : "";
    children.push(
      el("div", { class: "detail-installed-row" }, [
        el("span", { class: "badge ok", text: "已安装" }),
        el("span", {
          class: "detail-installed-text",
          text: detect.version ? `版本 v${detect.version}` : "已安装（版本未知）",
        }),
        redetectBtn,
      ]),
      el("div", { class: "detail-installed-sub", text: `检测方式：${method}${namePart}` }),
      el("div", { class: "detail-warn", attrs: { role: "note" } }, [
        el("span", { class: "status-icon" }, [icon("warning")]),
        el("span", {
          class: "detail-warn-text",
          text: "本机已经安装了这个程序。仍然可以勾选它重新安装或升级（可能会覆盖当前版本）；不想动它就别勾选。",
        }),
      ]),
    );
  } else if (ctx.detectState === "error") {
    children.push(
      statusLine("err", `检测失败：${ctx.detectError ?? "未知错误"}`, icon("error")),
      el("div", { class: "detail-installed-row" }, [redetectBtn]),
    );
  } else if (ctx.detectState === "ok") {
    children.push(
      el("div", { class: "detail-installed-row" }, [
        el("span", { class: "badge muted", text: "未检测到" }),
        el("span", {
          class: "detail-installed-text",
          text: "没有在系统程序列表或常见安装位置找到它。",
        }),
        redetectBtn,
      ]),
    );
  } else {
    children.push(el("div", { class: "detail-installed-row" }, [redetectBtn]));
  }
  return block("本机是否已装", children, "detail-block-installed");
}

function buildAdvanced(ctx: DetailContext): HTMLElement {
  const { app } = ctx;
  const details = el("details", { class: "detail-advanced", attrs: { id: "detail-advanced" } });
  if (ctx.advancedOpen) details.setAttribute("open", "");
  details.addEventListener("toggle", () => ctx.onAdvancedToggle(details.open));
  details.appendChild(
    el("summary", { class: "detail-advanced-summary" }, [
      icon("gear"),
      el("span", { text: "高级信息 / 技术细节" }),
      el("span", { class: "detail-advanced-hint", text: "下载源、校验值、解析方式、静默参数等（排查用，一般不用看）" }),
    ]),
  );

  const body = el("div", { class: "detail-advanced-body" });

  // 基本信息
  body.appendChild(
    block("基本信息", [
      el("div", { class: "detail-kv-grid" }, [
        kvRow("名称", app.name || app.nameZh),
        kvRow("中文名", app.nameZh),
        kvRow("id", app.id, true),
        kvRow("厂商", app.vendor),
        kvRow("wingetId", app.wingetId, true),
        kvRow("msstoreId", app.msstoreId, true),
        kvRow("用户原话", app.userInput),
        kvRow("官网", app.officialSite, true),
        kvRow("下载页", app.downloadPage, true),
        kvRow("本机已装版本 localVersion", app.localVersion, true),
        kvRow("观测版本 observedVersion", app.latest.observedVersion, true),
        kvRow("观测日期 observedAt", app.latest.observedAt, true),
        kvRow("滚动链接 rollingUrl", app.latest.rollingUrl ? "是" : "否"),
      ]),
    ]),
  );

  // 检测线索
  const rule = app.detect;
  const detectBlockChildren: HTMLElement[] = [
    el("div", { class: "detail-kv-grid" }, [
      kvRow("进程名匹配（DisplayName 子串）", rule?.displayNamePatterns?.join(" / ") || "—", true),
      kvRow("发布者匹配（Publisher 子串）", rule?.publisher || "—", true),
      kvRow("常见安装路径", rule?.exePaths?.length ? rule.exePaths.join("\n") : "—", true),
    ]),
  ];
  if (ctx.detect?.installed) {
    detectBlockChildren.push(
      el("div", {
        class: "detail-note",
        text: `本次检测命中：${ctx.detect.matchedName ?? "—"}（${ctx.detect.method}）`,
      }),
    );
  }
  body.appendChild(block("已安装检测线索（detect）", detectBlockChildren));

  // 解析（resolver）
  const resolver = app.latest.resolver;
  const resolveChildren: HTMLElement[] = [
    el("div", { class: "detail-kv-grid" }, [
      kvRow("resolver.kind", resolver.kind || "—", true),
      kvRow("howToResolve", app.latest.howToResolve || "—"),
    ]),
  ];
  if (resolver.url) resolveChildren.push(kvRow("resolver.url", resolver.url, true));
  if (resolver.assetPattern) resolveChildren.push(kvRow("assetPattern", resolver.assetPattern, true));
  if (resolver.finalUrl) resolveChildren.push(kvRow("finalUrl", resolver.finalUrl, true));
  if (resolver.jsonField) resolveChildren.push(kvRow("jsonField", resolver.jsonField, true));
  if (resolver.versionField) resolveChildren.push(kvRow("versionField", resolver.versionField, true));
  if (resolver.match) resolveChildren.push(kvRow("match", resolver.match, true));
  if (resolver.wingetId) resolveChildren.push(kvRow("resolver.wingetId", resolver.wingetId, true));

  const resolveBtn = el(
    "button",
    { class: "btn subtle small", attrs: { type: "button" }, title: "重新调用 resolve_sources 解析最新版本与候选下载源" },
    [icon("refresh"), "重新解析"],
  );
  (resolveBtn as HTMLButtonElement).disabled = ctx.resolved?.state === "loading";
  resolveBtn.addEventListener("click", () => ctx.onResolve());

  const resolveResult = el("div", { class: "detail-resolve-result" });
  if (!ctx.resolved) {
    resolveResult.appendChild(el("div", { class: "detail-note", text: "尚未解析" }));
  } else if (ctx.resolved.state === "loading") {
    resolveResult.appendChild(
      el("div", { class: "detail-installed-row" }, [spinner("small"), el("span", { text: "正在解析候选下载源…" })]),
    );
  } else if (ctx.resolved.state === "error") {
    resolveResult.appendChild(
      statusLine("warn", `解析候选源失败：${ctx.resolved.error}`, icon("warning")),
    );
  } else {
    const r = ctx.resolved.data;
    resolveResult.appendChild(
      el("div", { class: "detail-kv-grid" }, [
        kvRow("解析到的版本", r.version ?? "—", true),
        kvRow("是否支持自动解析", r.supported ? "是" : "否（使用清单里记录的下载源）"),
        kvRow("候选源数量", String(r.candidates.length)),
        kvRow("note", r.note ?? "—"),
      ]),
    );
    if (r.candidates.length > 0) {
      const list = el("div", { class: "detail-candidate-list" });
      for (const c of r.candidates) {
        list.appendChild(
          el("div", { class: "detail-candidate" }, [
            el("div", { class: "detail-candidate-head" }, [
              el("span", { class: "detail-candidate-id", text: c.id }),
              el("span", { class: "badge muted", text: c.kind }),
              c.viaMirror ? el("span", { class: "badge accent", text: "镜像" }) : null,
              c.mirrorId ? el("span", { class: "badge muted", text: `mirror ${c.mirrorId}` }) : null,
              el("span", { class: "detail-candidate-prio", text: `priority ${c.priority}` }),
            ]),
            el("div", { class: "detail-mono-line selectable", text: c.url }),
            el("div", {
              class: "detail-candidate-meta",
              text: [
                `sourceId ${c.sourceId}`,
                c.sizeBytes != null ? formatBytes(c.sizeBytes) : null,
                c.sha256 ? `sha256 ${c.sha256}` : "无 sha256",
              ]
                .filter(Boolean)
                .join(" · "),
            }),
          ]),
        );
      }
      resolveResult.appendChild(el("div", { class: "detail-sub-title", text: "解析出的候选源" }));
      resolveResult.appendChild(list);
    }
  }
  resolveChildren.push(resolveResult, el("div", { class: "detail-row-actions" }, [resolveBtn]));
  body.appendChild(block("解析（resolver）", resolveChildren));

  // 安装器
  body.appendChild(
    block("安装器（installer）", [
      el("div", { class: "detail-kv-grid" }, [
        kvRow("installer.type", `${app.installer.type}（${installerLabel(app.installer.type)}）`, true),
        kvRow("silentArgs", app.installer.silentArgs ?? "—", true),
        kvRow("silentArgsVerified", app.installer.silentArgsVerified ? "已验证" : "未验证"),
      ]),
    ]),
  );

  // 镜像 / 备份
  body.appendChild(
    block("镜像与备份（mirror / backup）", [
      el("div", { class: "detail-kv-grid" }, [
        kvRow("mirror.strategy", `${app.mirror.strategy}（${strategyLabel(app.mirror.strategy)}）`, true),
        kvRow("ghProxyApplicable", app.mirror.ghProxyApplicable ? "是" : "否"),
        kvRow("mirror.note", app.mirror.note || "—"),
        kvRow("backup.required", app.backup.required ? "需要自建备份" : "不强制"),
        kvRow("backup.why", app.backup.why || "—"),
        kvRow("backup.targets", app.backup.targets?.length ? app.backup.targets.join(", ") : "—", true),
      ]),
    ]),
  );

  // sources
  body.appendChild(
    block(`清单下载源（sources · ${app.sources.length} 个）`, [
      buildSourcesTable(app.sources),
    ]),
  );

  // notes / ambiguities
  body.appendChild(
    block("notes", [
      el("p", { class: "detail-notes selectable", text: app.notes || "—" }),
    ]),
  );
  body.appendChild(
    block("ambiguities", [
      app.ambiguities.length === 0
        ? el("div", { class: "detail-note", text: "无" })
        : el(
            "ul",
            { class: "detail-ambiguities selectable" },
            app.ambiguities.map((a) => el("li", { text: a })),
          ),
    ]),
  );

  details.appendChild(body);
  return details;
}

function buildSourcesTable(sources: SourceEntry[]): HTMLElement {
  if (sources.length === 0) return el("div", { class: "detail-note", text: "没有记录下载源" });
  const wrap = el("div", { class: "detail-sources" });
  for (const s of [...sources].sort((a, b) => a.priority - b.priority)) {
    wrap.appendChild(
      el("div", { class: "detail-source-row", attrs: { "data-enabled": String(s.enabled !== false) } }, [
        el("div", { class: "detail-source-head" }, [
          el("span", { class: "detail-source-id", text: s.id }),
          el("span", { class: "badge muted", text: s.kind || "—" }),
          s.enabled === false ? el("span", { class: "badge warn", text: "已停用" }) : null,
          s.versioned ? el("span", { class: "badge accent", text: "版本化" }) : null,
          el("span", { class: "detail-source-prio", text: `priority ${s.priority}` }),
        ]),
        el("div", { class: "detail-mono-line selectable", text: s.url || s.template || "—" }),
        el("div", {
          class: "detail-source-meta",
          text: [
            `sha256 ${s.sha256 ?? "—"}`,
            `size ${s.sizeBytes != null ? `${s.sizeBytes} B（${formatBytes(s.sizeBytes)}）` : "—"}`,
          ].join(" · "),
        }),
      ]),
    );
  }
  return wrap;
}

// ---------- 占位 ----------

export function renderDetailPlaceholder(
  container: HTMLElement,
  opts: {
    detectState: "idle" | "loading" | "ok" | "error";
    installedCount: number;
    total: number;
    onRedetect(): void;
  },
): void {
  clear(container);
  const redetectBtn = el(
    "button",
    { class: "btn subtle small", attrs: { type: "button" } },
    [icon("refresh"), opts.detectState === "loading" ? "正在检测…" : "重新检测本机已安装"],
  );
  (redetectBtn as HTMLButtonElement).disabled = opts.detectState === "loading";
  redetectBtn.addEventListener("click", () => opts.onRedetect());

  const detectText =
    opts.detectState === "loading"
      ? "正在检查本机已安装的程序…"
      : opts.detectState === "ok"
        ? `本机检测：已安装 ${opts.installedCount} / ${opts.total} 个程序（左侧列表带「已安装」徽标）`
        : opts.detectState === "error"
          ? "本机已安装检测失败，可点右边重试"
          : "";

  container.appendChild(
    el("div", { class: "card detail-placeholder" }, [
      el("div", { class: "empty-icon" }, [icon("apps")]),
      el("div", { class: "empty-title", text: "点击左侧的任意程序查看详情" }),
      el("div", {
        class: "empty-desc",
        text: "这里会显示这个程序是什么、值不值得装、大概多大、从哪下载，以及本机是否已经安装。左侧的复选框才是「勾选安装」，勾选后的程序会出现在下方的「已勾选与安装进度」区域。",
      }),
      el("div", { class: "detail-placeholder-foot" }, [
        el("span", { class: "detail-note", text: detectText }),
        redetectBtn,
      ]),
    ]),
  );
}
