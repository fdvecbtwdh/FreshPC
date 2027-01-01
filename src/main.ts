// FreshPC 前端入口：Windows 11「设置」风格的 Fluent 界面（vanilla TS + Vite，无额外依赖）。
// 命令与事件见 docs/dev.md §12。
//
// 布局：左侧程序列表（checkbox = 勾选安装；点整行 = 选中并看右侧详情）
//      → 右侧上半：程序详情页（面向普通用户的主区域 + 默认折叠的高级信息）
//      → 右侧下半：固定区域「已勾选与安装进度」（待下载 / 下载中 / 安装中 / 失败重试）。

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";
import {
  clear,
  el,
  errText,
  formatDate,
  formatMs,
  icon,
  installerLabel,
  spinner,
  statusLine,
  strategyLabel,
} from "./dom";
import { renderDetail, renderDetailPlaceholder, type DetailContext, type ResolvedState } from "./detail";
import { QueueController } from "./queue";
import {
  SettingsView,
  type MirrorsState,
  type RefreshState,
  type SelfUpdateViewState,
} from "./settings-page";
import type {
  ApplySelfUpdateResult,
  AppDoc,
  AppSummary,
  CatalogList,
  DetectResult,
  DownloadProgress,
  MirrorRefreshResult,
  MirrorsConfig,
  RefreshResult,
  ResolvedSources,
  SelfUpdateDownload,
  SelfUpdateInfo,
  SelfUpdateProgress,
  Settings,
} from "./types";

// ---------- 应用状态 ----------

let settings: Settings = { autoUpdateCatalog: true, pinnedSources: {} };
let catalog: CatalogList | null = null;
let mirrors: MirrorsConfig | null = null;
const selected = new Set<string>();
let search = "";

// 详情页状态
let detailAppId: string | null = null;
let advancedOpen = false;
const docCache = new Map<string, AppDoc>();
const docErrors = new Map<string, string>();
const resolvedCache = new Map<string, ResolvedState>();

// 本机已安装检测状态
const detectMap = new Map<string, DetectResult>();
let detectState: "idle" | "loading" | "ok" | "error" = "idle";
let detectError: string | null = null;
let detectBusy = false;
let detectQueued: Set<string> | "all" | null = null;

let startupPending = false;
let startupTimer: number | null = null;
let catalogState: RefreshState = { kind: "idle" };
let mirrorsState: MirrorsState = { kind: "idle" };
let manualCatalogBusy = false;
let manualMirrorsBusy = false;
let selfState: SelfUpdateViewState = {
  checking: false,
  info: null,
  error: null,
  downloading: false,
  progress: null,
  result: null,
  downloadError: null,
  applying: false,
  applied: null,
  applyError: null,
};

// ---------- DOM 引用 ----------

const appRoot = document.querySelector<HTMLDivElement>("#app")!;
appRoot.innerHTML = "";

appRoot.className = "app-root";
appRoot.appendChild(document.createElement("div")).className = "mica";
const shell = el("div", { class: "app-shell" });
appRoot.appendChild(shell);

const navAppsBtn = el(
  "button",
  { class: "nav-item", id: "nav-apps", attrs: { type: "button", "data-active": "true" } },
  [icon("apps"), el("span", { class: "nav-item-text", text: "应用" })],
);
const navSelectedBadge = el("span", { class: "nav-badge" });
navAppsBtn.appendChild(navSelectedBadge);
const navSettingsBtn = el(
  "button",
  { class: "nav-item", id: "nav-settings", attrs: { type: "button", "data-active": "false" } },
  [icon("gear"), el("span", { class: "nav-item-text", text: "设置" })],
);

const searchInput = el("input", {
  class: "search-input",
  id: "search-input",
  attrs: {
    type: "search",
    placeholder: "搜索应用（名称 / id / winget）",
    autocomplete: "off",
    spellcheck: "false",
    "aria-label": "搜索应用",
  },
});
const appListEl = el("div", { class: "app-list", attrs: { role: "list" } });
const sidebarCountEl = el("span", { class: "sidebar-count" });
const sidebarMetaEl = el("div", { class: "sidebar-meta" });
const sidebarDetectEl = el("div", { class: "sidebar-detect" });

const sidebar = el("aside", { class: "sidebar" }, [
  el("div", { class: "brand" }, [
    el("div", { class: "brand-mark", text: "F" }),
    el("div", { class: "brand-text" }, [
      el("div", { class: "brand-name", text: "FreshPC" }),
      el("div", { class: "brand-sub", text: "新电脑快速装机" }),
    ]),
  ]),
  el("nav", { class: "nav", attrs: { "aria-label": "主导航" } }, [navAppsBtn, navSettingsBtn]),
  el("div", { class: "sidebar-body" }, [
    el("div", { class: "search-box" }, [icon("search", "search-icon"), searchInput]),
    el("div", { class: "sidebar-label" }, [el("span", { text: "程序列表" }), sidebarCountEl]),
    appListEl,
  ]),
  el("footer", { class: "sidebar-foot" }, [sidebarMetaEl, sidebarDetectEl]),
]);

// 应用页
const installBtn = el(
  "button",
  { class: "btn primary", id: "btn-install", attrs: { type: "button" } },
  ["安装所选 (0)"],
);
installBtn.disabled = true;
const clearSelectionBtn = el(
  "button",
  { class: "btn subtle", id: "btn-clear-selection", attrs: { type: "button" } },
  ["清空选择"],
);
clearSelectionBtn.hidden = true;
const catalogMetaEl = el("div", { class: "catalog-meta" });
const catalogBannerEl = el("div", { class: "catalog-banner" });
catalogBannerEl.hidden = true;

const detailRootEl = el("section", { class: "detail-panel", id: "detail-panel" });

// 底部固定区域：已勾选 + 安装队列进度
const clearFinishedBtn = el(
  "button",
  { class: "btn subtle small", id: "btn-clear-finished", attrs: { type: "button" } },
  ["清除已完成"],
);
clearFinishedBtn.hidden = true;
const dockCountEl = el("span", { class: "dock-count", id: "dock-count" });
const pendingRootEl = el("div", { class: "dock-pending", id: "dock-pending" });
pendingRootEl.hidden = true;
const queueRootEl = el("div", { class: "queue-list", id: "queue-list" });
const dockEmptyEl = el("div", {
  class: "dock-empty",
  id: "dock-empty",
  text: "还没有勾选任何程序：在左侧勾选要安装的程序，这里会显示待下载 / 下载中 / 安装中的进度与失败重试。",
});
const dockBodyEl = el("div", { class: "dock-body" }, [pendingRootEl, queueRootEl, dockEmptyEl]);
const dockEl = el(
  "section",
  {
    class: "dock card",
    id: "install-dock",
    attrs: { "aria-label": "已勾选与安装进度" },
  },
  [
    el("div", { class: "dock-head" }, [
      el("div", { class: "dock-title-wrap" }, [
        icon("download"),
        el("h2", { class: "dock-title", text: "已勾选与安装进度" }),
        dockCountEl,
      ]),
      clearFinishedBtn,
    ]),
    dockBodyEl,
  ],
);

const pageApps = el("section", { class: "page page-apps", id: "page-apps" }, [
  el("header", { class: "page-head" }, [
    el("div", {}, [
      el("h1", { text: "应用" }),
      el("p", {
        class: "page-desc",
        text: "点击左侧任意程序查看详情；勾选要装的程序，然后点「安装所选」。下载走官方源 / 镜像自动测速切换。",
      }),
    ]),
    el("div", { class: "head-actions" }, [clearSelectionBtn, installBtn]),
  ]),
  catalogMetaEl,
  catalogBannerEl,
  detailRootEl,
  dockEl,
]);

// 设置页
const pageSettings = el("section", { class: "page page-settings", id: "page-settings" });
pageSettings.hidden = true;

shell.appendChild(sidebar);
shell.appendChild(el("main", { class: "content" }, [pageApps, pageSettings]));

const toastRootEl = el("div", { class: "toast-root", attrs: { "aria-live": "polite" } });
appRoot.appendChild(toastRootEl);

// ---------- 小工具 ----------

function appName(app: AppSummary): string {
  return app.nameZh || app.name || app.id;
}

function appLabel(id: string): string {
  const app = findApp(id);
  return app ? appName(app) : id;
}

function findApp(id: string): AppSummary | undefined {
  return catalog?.apps.find((a) => a.id === id);
}

function sidebarSub(app: AppSummary): string {
  const bits: string[] = [];
  if (app.name && app.name !== app.nameZh) bits.push(app.name);
  if (app.observedVersion) bits.push(`v${app.observedVersion}`);
  else if (app.rollingUrl) bits.push("滚动链接");
  bits.push(installerLabel(app.installerType));
  return bits.join(" · ");
}

function sidebarTitle(app: AppSummary): string {
  const det = detectMap.get(app.id);
  return [
    app.nameZh || app.name,
    app.name !== app.nameZh ? app.name : null,
    `id: ${app.id}`,
    app.observedVersion ? `观测版本: ${app.observedVersion}` : null,
    det?.installed ? `本机已安装${det.version ? `: ${det.version}` : ""}` : null,
    app.wingetId ? `winget: ${app.wingetId}` : null,
    app.userInput ? `用户原话: ${app.userInput}` : null,
    app.mirrorStrategy ? `镜像策略: ${strategyLabel(app.mirrorStrategy)}` : null,
    app.resolverKind ? `解析方式: ${app.resolverKind}` : null,
    app.detailAvailable ? null : "缺少详情文件",
  ]
    .filter(Boolean)
    .join("\n");
}

function filteredApps(): AppSummary[] {
  const apps = catalog?.apps ?? [];
  const q = search.trim().toLowerCase();
  if (!q) return apps;
  return apps.filter((a) =>
    [a.id, a.name, a.nameZh, a.userInput, a.wingetId ?? "", a.installerType, a.mirrorStrategy]
      .join(" ")
      .toLowerCase()
      .includes(q),
  );
}

function toast(message: string, tone: "ok" | "err" | "info" = "info"): void {
  const node = el("div", { class: "toast", attrs: { "data-tone": tone, role: "status" } }, [message]);
  toastRootEl.appendChild(node);
  while (toastRootEl.childElementCount > 4) toastRootEl.firstElementChild?.remove();
  window.setTimeout(() => node.classList.add("toast-out"), 3200);
  window.setTimeout(() => node.remove(), 3600);
}

// ---------- 队列 ----------

let queueRunning = false;

const queue = new QueueController(queueRootEl, {
  appInfo: (id) => {
    const app = findApp(id);
    return { name: app ? appName(app) : id, installerType: app?.installerType ?? "" };
  },
  onRunningChange: (running) => {
    queueRunning = running;
    updateSelectionUi();
    updateQueueUi();
  },
  onItemsChange: () => {
    updateQueueUi();
    syncDoneDetect();
  },
});

// 安装完成的程序自动重新检测一次，让「已安装」徽标立刻更新。
const doneDetectSeen = new Set<string>();
function syncDoneDetect(): void {
  // 队列里已经移除的条目（清除已完成/重试重新入队）也要从「已检测」集合里清掉，
  // 否则同一个 app 清掉后再装一次就不会自动重新检测。
  for (const id of [...doneDetectSeen]) {
    if (!queue.items.has(id)) doneDetectSeen.delete(id);
  }
  const newlyDone: string[] = [];
  for (const [id, item] of queue.items) {
    if (item.status === "done") {
      if (!doneDetectSeen.has(id)) {
        doneDetectSeen.add(id);
        newlyDone.push(id);
      }
    } else {
      doneDetectSeen.delete(id);
    }
  }
  if (newlyDone.length > 0) void detectInstalled(newlyDone);
}

function updateQueueUi(): void {
  updateDock();
}

function updateDock(): void {
  renderPending();
  const selCount = selected.size;
  const qCount = queue.items.size;
  dockCountEl.textContent = selCount === 0 && qCount === 0 ? "" : `已勾选 ${selCount} · 队列 ${qCount}`;
  dockEmptyEl.hidden = !(selCount === 0 && qCount === 0);
  clearFinishedBtn.hidden = !(queue.hasFinished && !queue.running);
}

/** 底部固定区里「已勾选但还没开始」的待下载条目。 */
function renderPending(): void {
  clear(pendingRootEl);
  const ids = (catalog?.apps ?? [])
    .filter((a) => selected.has(a.id) && !queue.items.has(a.id))
    .map((a) => a.id);
  pendingRootEl.hidden = ids.length === 0;
  for (const id of ids) {
    const name = appLabel(id);
    const removeBtn = el(
      "button",
      {
        class: "pending-remove",
        attrs: { type: "button", "aria-label": `取消勾选 ${name}`, title: "取消勾选" },
      },
      [icon("close")],
    );
    removeBtn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      selected.delete(id);
      renderSidebar();
      updateSelectionUi();
      if (detailAppId === id) renderDetailPanel();
    });
    const chip = el(
      "div",
      {
        class: "pending-chip",
        title: "已勾选，点击「安装所选」后开始下载；点击可查看详情",
        attrs: { "data-id": id, "data-status": "pending", role: "button", tabindex: 0 },
      },
      [
        el("span", { class: "pending-dot" }),
        el("span", { class: "pending-name", text: name }),
        el("span", { class: "pending-status", text: "待下载" }),
        removeBtn,
      ],
    );
    chip.addEventListener("click", () => selectApp(id));
    chip.addEventListener("keydown", (ev) => {
      if (ev.target !== chip) return; // 让 × 按钮自己处理键盘
      const key = (ev as KeyboardEvent).key;
      if (key === "Enter" || key === " ") {
        ev.preventDefault();
        selectApp(id);
      }
    });
    pendingRootEl.appendChild(chip);
  }
}

// ---------- 详情页 ----------

function selectApp(id: string | null): void {
  if (detailAppId === id) return;
  detailAppId = id;
  detailRootEl.scrollTop = 0; // 换了一个程序：详情从顶部看起
  syncSidebarActive();
  renderDetailPanel();
  if (id) void loadDetailDoc(id);
}

function syncSidebarActive(): void {
  for (const node of Array.from(appListEl.querySelectorAll<HTMLElement>(".app-item"))) {
    node.dataset.active = String(node.dataset.id === detailAppId);
  }
}

function toggleSelected(id: string): void {
  if (selected.has(id)) selected.delete(id);
  else selected.add(id);
  renderSidebar();
  updateSelectionUi();
  renderDetailPanel();
}

async function loadDetailDoc(id: string): Promise<void> {
  if (!docCache.has(id)) {
    docErrors.delete(id);
    renderDetailPanel(); // 显示「正在读取详情…」
    try {
      const doc = await invoke<AppDoc>("get_app", { id });
      docCache.set(id, doc);
    } catch (e) {
      docErrors.set(id, errText(e));
    }
    if (detailAppId === id) renderDetailPanel();
  }
  if (detailAppId === id) void requestResolve(id);
}

async function requestResolve(id: string, force = false): Promise<void> {
  if (!force && resolvedCache.has(id)) return;
  resolvedCache.set(id, { state: "loading" });
  if (detailAppId === id) renderDetailPanel();
  try {
    const data = await invoke<ResolvedSources>("resolve_sources", { id });
    resolvedCache.set(id, { state: "ok", data });
  } catch (e) {
    resolvedCache.set(id, { state: "error", error: errText(e) });
  }
  if (detailAppId === id) renderDetailPanel();
}

function renderDetailPanel(): void {
  const id = detailAppId;
  if (!id) {
    renderDetailPlaceholder(detailRootEl, {
      detectState,
      installedCount: [...detectMap.values()].filter((r) => r.installed).length,
      total: catalog?.apps.length ?? 0,
      onRedetect: () => void detectInstalled(),
    });
    return;
  }
  const doc = docCache.get(id);
  const err = docErrors.get(id);
  if (!doc) {
    clear(detailRootEl);
    if (err) {
      detailRootEl.appendChild(
        statusLine("err", `读取「${appLabel(id)}」详情失败：${err}`, icon("error")),
      );
    } else {
      detailRootEl.appendChild(
        el("div", { class: "card detail-placeholder" }, [
          spinner(),
          el("div", { class: "empty-title", text: `正在读取「${appLabel(id)}」的详情…` }),
        ]),
      );
    }
    return;
  }
  const ctx: DetailContext = {
    app: doc,
    summary: findApp(id),
    detect: detectMap.get(id) ?? null,
    detectState,
    detectError,
    resolved: resolvedCache.get(id) ?? null,
    selected: selected.has(id),
    advancedOpen,
    onToggleSelect: () => toggleSelected(id),
    onRedetect: () => void detectInstalled(),
    onResolve: () => void requestResolve(id, true),
    onAdvancedToggle: (open) => {
      advancedOpen = open;
    },
  };
  renderDetail(detailRootEl, ctx);
}

// ---------- 本机已安装检测 ----------

async function detectInstalled(ids?: string[]): Promise<void> {
  if (detectBusy) {
    if (!ids || ids.length === 0) {
      detectQueued = "all";
    } else if (detectQueued !== "all") {
      const set = detectQueued ?? new Set<string>();
      for (const id of ids) set.add(id);
      detectQueued = set;
    }
    return;
  }
  detectBusy = true;
  let nextIds: string[] | undefined = ids && ids.length > 0 ? ids : undefined;
  try {
    for (;;) {
      // 子集刷新（如安装完成后只重查那几个 app）不翻成全局 loading，避免界面闪一下「正在检测」。
      const subset = Boolean(nextIds && nextIds.length > 0);
      if (!subset) {
        detectState = "loading";
        detectError = null;
        renderCatalogUi();
        renderDetailPanel();
      }
      try {
        const res = await invoke<DetectResult[]>("detect_installed", {
          ids: nextIds ?? null,
        });
        for (const r of res) detectMap.set(r.appId, r);
        detectState = "ok";
        detectError = null;
      } catch (e) {
        if (subset) {
          toast(`刷新本机已安装状态失败：${errText(e)}`, "err");
        } else {
          detectError = errText(e);
          detectState = "error";
          toast(`检测本机已安装失败：${errText(e)}`, "err");
        }
      }
      renderSidebar();
      renderCatalogUi();
      renderDetailPanel();

      const queued = detectQueued;
      detectQueued = null;
      if (queued === "all") {
        nextIds = undefined;
        continue;
      }
      if (queued && queued.size > 0) {
        nextIds = [...queued];
        continue;
      }
      break;
    }
  } finally {
    detectBusy = false;
  }
}

// ---------- 设置页 ----------

const settingsView = new SettingsView({
  settings: () => settings,
  saveSettings: (next) => saveSettings(next),
  refreshCatalog: () => void doRefreshCatalog(),
  refreshMirrors: () => void doRefreshMirrors(),
  checkSelfUpdate: () => void doCheckSelfUpdate(),
  downloadSelfUpdate: (asset) => void doDownloadSelfUpdate(asset),
  applySelfUpdate: () => void doApplySelfUpdate(),
  toast: (msg) => toast(msg),
});
pageSettings.appendChild(settingsView.root);

async function saveSettings(next: Settings): Promise<Settings> {
  const saved = await invoke<Settings>("set_settings", { settings: next });
  settings = saved;
  settingsView.updateSettings(saved);
  return saved;
}

// ---------- 页面切换 / 选中态 ----------

function setPage(next: "apps" | "settings"): void {
  pageApps.hidden = next !== "apps";
  pageSettings.hidden = next !== "settings";
  navAppsBtn.dataset.active = String(next === "apps");
  navSettingsBtn.dataset.active = String(next === "settings");
  navAppsBtn.setAttribute("aria-current", next === "apps" ? "page" : "false");
  navSettingsBtn.setAttribute("aria-current", next === "settings" ? "page" : "false");
  if (next === "settings") pageSettings.scrollTo({ top: 0 });
}

navAppsBtn.addEventListener("click", () => setPage("apps"));
navSettingsBtn.addEventListener("click", () => setPage("settings"));

function updateSelectionUi(): void {
  const count = selected.size;
  installBtn.disabled = count === 0 || queueRunning;
  clear(installBtn);
  if (queueRunning) {
    installBtn.appendChild(spinner("small"));
    installBtn.appendChild(document.createTextNode("正在安装…"));
  } else {
    installBtn.appendChild(icon("download"));
    installBtn.appendChild(document.createTextNode(`安装所选 (${count})`));
  }
  clearSelectionBtn.hidden = count === 0 || queueRunning;
  navSelectedBadge.textContent = count > 0 ? String(count) : "";
  navSelectedBadge.hidden = count === 0;
  updateDock();
}

// ---------- 侧栏应用列表 ----------

function renderSidebar(): void {
  const keepScroll = appListEl.scrollTop;
  // 整表重建时保留键盘焦点（例如刚勾完 checkbox 就赶上检测结果回来触发重绘）
  const focused = document.activeElement as HTMLElement | null;
  const focusRow = focused?.closest?.(".app-item") as HTMLElement | null;
  const focusId = focusRow?.dataset.id ?? null;
  const focusCheckbox = Boolean(focused && focused.classList.contains("checkbox"));
  clear(appListEl);
  const apps = filteredApps();
  const total = catalog?.apps.length ?? 0;
  sidebarCountEl.textContent = catalog ? `${apps.length}/${total}` : "";

  if (!catalog) {
    appListEl.appendChild(el("div", { class: "empty-inline", text: "正在加载程序列表…" }));
    return;
  }
  if (apps.length === 0) {
    appListEl.appendChild(el("div", { class: "empty-inline", text: "没有匹配的程序" }));
    return;
  }
  for (const app of apps) {
    const checked = selected.has(app.id);
    const active = detailAppId === app.id;
    const det = detectMap.get(app.id);

    const checkbox = el("input", {
      class: "checkbox",
      attrs: { type: "checkbox", "aria-label": `选择 ${appName(app)}` },
    });
    checkbox.checked = checked;
    // 点 checkbox = 勾选（不切换右侧详情）；点整行 = 选中并看详情
    checkbox.addEventListener("click", (ev) => ev.stopPropagation());
    checkbox.addEventListener("change", () => {
      if (checkbox.checked) selected.add(app.id);
      else selected.delete(app.id);
      row.dataset.selected = String(checkbox.checked);
      updateSelectionUi();
      if (detailAppId === app.id) renderDetailPanel();
    });

    const nameLine = el("span", { class: "app-item-name-line" }, [
      el("span", { class: "app-item-name", text: appName(app) }),
      det?.installed
        ? el("span", {
            class: "installed-badge",
            text: det.version ? `已安装 v${det.version}` : "已安装",
            title: `本机已安装${det.version ? ` ${det.version}` : ""}${det.matchedName ? `（${det.matchedName}）` : ""}；勾选后可重新安装或升级`,
          })
        : null,
    ]);

    const row = el(
      "div",
      {
        class: "app-item",
        title: sidebarTitle(app),
        attrs: {
          "data-id": app.id,
          "data-selected": String(checked),
          "data-active": String(active),
          "data-installed": String(Boolean(det?.installed)),
          role: "listitem",
          tabindex: 0,
        },
      },
      [
        checkbox,
        el("span", { class: "app-item-text" }, [
          nameLine,
          el("span", { class: "app-item-sub", text: sidebarSub(app) }),
        ]),
      ],
    );
    row.addEventListener("click", () => selectApp(app.id));
    row.addEventListener("keydown", (ev) => {
      // checkbox 自己处理空格/回车切换勾选，不抢它的键盘事件
      if (ev.target === checkbox) return;
      const key = (ev as KeyboardEvent).key;
      if (key === "Enter" || key === " ") {
        ev.preventDefault();
        selectApp(app.id);
      }
    });
    appListEl.appendChild(row);
  }
  appListEl.scrollTop = keepScroll;
  if (focusId) {
    const row = appListEl.querySelector<HTMLElement>(
      `.app-item[data-id="${focusId}"]`,
    );
    const target = focusCheckbox ? row?.querySelector<HTMLElement>("input.checkbox") : row;
    target?.focus();
  }
}

searchInput.addEventListener("input", () => {
  search = searchInput.value;
  renderSidebar();
});

// ---------- 目录 / 镜像状态渲染 ----------

function renderCatalogUi(): void {
  const meta = catalog
    ? `${catalog.apps.length} 个程序 · ${catalog.source === "bundled" ? "内置默认列表" : "本地缓存"} · 列表时间 ${formatDate(catalog.updatedAt)}`
    : "正在加载程序列表…";
  catalogMetaEl.textContent = meta;
  sidebarMetaEl.textContent = catalog
    ? `${catalog.apps.length} 个程序 · ${formatDate(catalog.updatedAt)}`
    : "加载中…";

  if (detectState === "loading") {
    sidebarDetectEl.textContent = "正在检测本机已安装…";
  } else if (detectState === "error") {
    sidebarDetectEl.textContent = "本机已安装检测失败";
  } else if (detectState === "ok") {
    const installedCount = [...detectMap.values()].filter((r) => r.installed).length;
    sidebarDetectEl.textContent = `已安装 ${installedCount} / ${catalog?.apps.length ?? 0} 个`;
  } else {
    sidebarDetectEl.textContent = "";
  }

  clear(catalogBannerEl);
  const nodes: HTMLElement[] = [];
  if (startupPending) {
    nodes.push(statusLine("accent", "正在后台更新程序列表与镜像配置…", spinner()));
  }
  if (catalogState.kind === "ok") {
    const r = catalogState.result;
    const bits = [
      `列表已更新：${r.appsUpdated}/${r.appsCount} 个程序`,
      `经 ${r.via}`,
      `耗时 ${formatMs(r.durationMs)}`,
    ];
    if (r.keptCached.length > 0) bits.push(`保留旧缓存 ${r.keptCached.length} 个`);
    if (r.failed.length > 0) bits.push(`失败 ${r.failed.length} 个`);
    const node = statusLine(r.failed.length > 0 ? "warn" : "ok", bits.join(" · "), icon("check"));
    if (r.failed.length > 0) {
      node.appendChild(
        el("div", {
          class: "status-sub",
          text: r.failed.map((f) => `${f.id}: ${f.error}`).join("；"),
        }),
      );
    }
    nodes.push(node);
  } else if (catalogState.kind === "failed") {
    nodes.push(
      statusLine(
        "err",
        `列表更新失败：${catalogState.error}（继续使用本地缓存）`,
        icon("error"),
      ),
    );
  }
  if (catalog && catalog.missing.length > 0) {
    nodes.push(
      statusLine(
        "warn",
        `以下程序缺少详情文件，安装时可能失败：${catalog.missing.join(", ")}`,
        icon("warning"),
      ),
    );
  }
  if (catalogState.kind === "pending") {
    nodes.push(statusLine("accent", "正在手动刷新列表…", spinner()));
  }
  for (const n of nodes) catalogBannerEl.appendChild(n);
  catalogBannerEl.hidden = nodes.length === 0;
}

// ---------- 数据加载 ----------

function pruneSelection(): void {
  if (!catalog) return;
  const ids = new Set(catalog.apps.map((a) => a.id));
  for (const id of [...selected]) {
    if (!ids.has(id)) selected.delete(id);
  }
  if (detailAppId && !ids.has(detailAppId)) detailAppId = null;
  // 目录里已经没有的程序：清掉检测结果与详情缓存，避免计数对不上 / 残留旧徽标
  for (const id of [...detectMap.keys()]) if (!ids.has(id)) detectMap.delete(id);
  for (const id of [...docCache.keys()]) if (!ids.has(id)) docCache.delete(id);
  for (const id of [...docErrors.keys()]) if (!ids.has(id)) docErrors.delete(id);
  for (const id of [...resolvedCache.keys()]) if (!ids.has(id)) resolvedCache.delete(id);
}

async function reloadCatalog(): Promise<void> {
  catalog = await invoke<CatalogList>("list_apps");
  // 列表（可能来自远端刷新）变了：清掉详情/解析缓存，重新拉当前详情。
  docCache.clear();
  docErrors.clear();
  resolvedCache.clear();
  pruneSelection();
  settingsView.setApps(catalog.apps);
  renderSidebar();
  updateSelectionUi();
  renderCatalogUi();
  renderDetailPanel();
  if (detailAppId) void loadDetailDoc(detailAppId);
  void detectInstalled();
}

async function onCatalogUpdated(result: RefreshResult): Promise<void> {
  catalogState = { kind: "ok", result };
  try {
    await reloadCatalog();
  } catch (e) {
    catalogState = { kind: "failed", error: errText(e) };
  }
  renderCatalogUi();
  settingsView.setCatalog(catalog, catalogState, manualCatalogBusy);
}

async function onMirrorsUpdated(result: MirrorRefreshResult): Promise<void> {
  mirrorsState = { kind: "ok", result };
  if (result.updated) {
    try {
      mirrors = await invoke<MirrorsConfig>("get_mirrors");
    } catch {
      // 保留旧值，下次再取
    }
  }
  settingsView.setMirrors(mirrors, mirrorsState, manualMirrorsBusy);
}

async function doRefreshCatalog(): Promise<void> {
  if (manualCatalogBusy) return;
  manualCatalogBusy = true;
  settingsView.setCatalog(catalog, { kind: "pending" }, true);
  try {
    const res = await invoke<RefreshResult>("refresh_catalog");
    manualCatalogBusy = false;
    await onCatalogUpdated(res);
    toast(res.failed.length > 0 ? `列表已更新，${res.failed.length} 个程序失败` : "列表已更新", res.failed.length > 0 ? "err" : "ok");
  } catch (e) {
    manualCatalogBusy = false;
    catalogState = { kind: "failed", error: errText(e) };
    settingsView.setCatalog(catalog, catalogState, false);
    renderCatalogUi();
    toast(`列表更新失败：${errText(e)}`, "err");
  }
}

async function doRefreshMirrors(): Promise<void> {
  if (manualMirrorsBusy) return;
  manualMirrorsBusy = true;
  settingsView.setMirrors(mirrors, { kind: "pending" }, true);
  try {
    const res = await invoke<MirrorRefreshResult>("refresh_mirrors");
    manualMirrorsBusy = false;
    await onMirrorsUpdated(res);
    if (res.error) toast(`镜像刷新失败：${res.error}`, "err");
    else toast("镜像配置已刷新");
  } catch (e) {
    manualMirrorsBusy = false;
    mirrorsState = { kind: "failed", error: errText(e) };
    settingsView.setMirrors(mirrors, mirrorsState, false);
    toast(`镜像刷新失败：${errText(e)}`, "err");
  }
}

// ---------- 自身更新 ----------

async function doCheckSelfUpdate(): Promise<void> {
  if (selfState.checking || selfState.downloading || selfState.applying) return;
  selfState = {
    ...selfState,
    checking: true,
    error: null,
    downloadError: null,
    progress: null,
    result: null,
    applied: null,
    applyError: null,
  };
  settingsView.setSelfUpdate(selfState);
  try {
    const info = await invoke<SelfUpdateInfo>("check_self_update");
    selfState = { ...selfState, checking: false, info, error: null };
    if (info.updateAvailable) {
      toast(`发现新版本 ${info.latestVersion ?? ""}（当前 ${info.currentVersion}）`);
    } else {
      toast(`已是最新版本（${info.currentVersion}）`);
    }
  } catch (e) {
    selfState = { ...selfState, checking: false, info: null, error: errText(e) };
    toast(`检查更新失败：${errText(e)}`, "err");
  }
  settingsView.setSelfUpdate(selfState);
}

async function doDownloadSelfUpdate(asset: string | null): Promise<void> {
  if (selfState.downloading || selfState.applying) return;
  selfState = {
    ...selfState,
    downloading: true,
    progress: null,
    downloadError: null,
    result: null,
    applied: null,
    applyError: null,
  };
  settingsView.setSelfUpdate(selfState);
  try {
    const res = await invoke<SelfUpdateDownload>("download_self_update", { asset });
    selfState = { ...selfState, downloading: false, result: res };
    settingsView.setSelfUpdate(selfState);
    toast("更新已下载完成，可以点「安装并重启」应用更新");
  } catch (e) {
    selfState = { ...selfState, downloading: false, downloadError: errText(e) };
    settingsView.setSelfUpdate(selfState);
    toast(`下载更新失败：${errText(e)}`, "err");
  }
}

/** 安装并重启：调用后端 apply_self_update（传刚下载的 filePath）；返回后应用约 0.6s 退出，由更新助手替换并重启。 */
async function doApplySelfUpdate(): Promise<void> {
  if (selfState.applying || selfState.downloading || selfState.applied) return;
  const dl = selfState.result;
  if (!dl) return;
  selfState = { ...selfState, applying: true, applyError: null, applied: null };
  settingsView.setSelfUpdate(selfState);
  try {
    const applied = await invoke<ApplySelfUpdateResult>("apply_self_update", { filePath: dl.filePath });
    selfState = { ...selfState, applying: false, applied };
    settingsView.setSelfUpdate(selfState);
    toast("正在重启… 应用即将退出并重新打开");
  } catch (e) {
    selfState = { ...selfState, applying: false, applyError: errText(e) };
    settingsView.setSelfUpdate(selfState);
    toast(`安装更新失败：${errText(e)}`, "err");
  }
}

// ---------- 事件 ----------

async function setupEvents(): Promise<void> {
  await listen<DownloadProgress>("download://progress", (ev) => {
    queue.handleProgress(ev.payload);
  });

  await listen<SelfUpdateProgress>("selfupdate://progress", (ev) => {
    if (!selfState.downloading) return;
    selfState = { ...selfState, progress: ev.payload };
    settingsView.setSelfUpdate(selfState);
  });

  await listen<MirrorRefreshResult>("mirrors://updated", (ev) => {
    void onMirrorsUpdated(ev.payload);
    if (ev.payload.error) toast(`后台刷新镜像失败：${ev.payload.error}`, "err");
  });

  await listen<RefreshResult>("catalog://updated", (ev) => {
    startupPending = false;
    if (startupTimer != null) {
      window.clearTimeout(startupTimer);
      startupTimer = null;
    }
    void onCatalogUpdated(ev.payload);
  });

  await listen<string>("catalog://update-failed", (ev) => {
    startupPending = false;
    if (startupTimer != null) {
      window.clearTimeout(startupTimer);
      startupTimer = null;
    }
    catalogState = { kind: "failed", error: ev.payload };
    renderCatalogUi();
    settingsView.setCatalog(catalog, catalogState, manualCatalogBusy);
    toast(`后台更新列表失败：${ev.payload}`, "err");
  });
}

// ---------- 启动 ----------

async function boot(): Promise<void> {
  // 先挂监听，再加载数据：后端 setup 钩子在后台刷新，完成时会发事件。
  try {
    await setupEvents();
  } catch (e) {
    toast(`注册事件监听失败：${errText(e)}`, "err");
  }

  try {
    settings = await invoke<Settings>("get_settings");
  } catch (e) {
    toast(`读取设置失败：${errText(e)}`, "err");
  }
  settingsView.updateSettings(settings);

  if (settings.autoUpdateCatalog) {
    startupPending = true;
    renderCatalogUi();
    // 后端刷新完成会发 catalog://updated / catalog://update-failed；迟迟没有事件就收起提示。
    startupTimer = window.setTimeout(() => {
      startupTimer = null;
      if (startupPending) {
        startupPending = false;
        renderCatalogUi();
      }
    }, 30000);
  }

  const [catRes, mirrorRes] = await Promise.allSettled([
    invoke<CatalogList>("list_apps"),
    invoke<MirrorsConfig>("get_mirrors"),
  ]);

  if (catRes.status === "fulfilled") {
    catalog = catRes.value;
    pruneSelection();
    settingsView.setApps(catalog.apps);
  } else {
    toast(`加载程序列表失败：${errText(catRes.reason)}`, "err");
  }
  renderSidebar();
  updateSelectionUi();
  renderCatalogUi();
  renderDetailPanel();
  settingsView.setCatalog(catalog, catalogState, manualCatalogBusy);

  if (mirrorRes.status === "fulfilled") {
    mirrors = mirrorRes.value;
  } else {
    toast(`加载镜像配置失败：${errText(mirrorRes.reason)}`, "err");
  }
  settingsView.setMirrors(mirrors, mirrorsState, manualMirrorsBusy);
  settingsView.setSelfUpdate(selfState);

  updateQueueUi();

  // 列表就绪后检测本机已安装（winget list 可能要几秒到几十秒，后台跑、不阻塞界面；有 loading 状态）。
  void detectInstalled();
}

// ---------- 事件绑定（按钮） ----------

installBtn.addEventListener("click", () => {
  if (queue.running) return;
  const apps = catalog?.apps ?? [];
  const ids = apps.filter((a) => selected.has(a.id)).map((a) => a.id);
  if (ids.length === 0) return;
  setPage("apps");
  void queue.start(ids);
});

clearSelectionBtn.addEventListener("click", () => {
  if (queue.running) return;
  selected.clear();
  renderSidebar();
  updateSelectionUi();
  renderDetailPanel();
});

clearFinishedBtn.addEventListener("click", () => {
  const cleared: string[] = [];
  for (const [id, item] of queue.items) {
    if (item.status === "done" || item.status === "manual") {
      cleared.push(id);
    }
  }
  queue.clearFinished();
  for (const id of cleared) selected.delete(id);
  renderSidebar();
  updateSelectionUi();
  if (detailAppId) renderDetailPanel();
});

void boot();
