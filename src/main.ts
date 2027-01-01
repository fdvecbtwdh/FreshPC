// FreshPC 前端入口：Windows 11「设置」风格的 Fluent 界面（vanilla TS + Vite，无额外依赖）。
// 命令与事件见 docs/dev.md §12。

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
import { QueueController } from "./queue";
import {
  SettingsView,
  type MirrorsState,
  type RefreshState,
  type SelfUpdateViewState,
} from "./settings-page";
import type {
  AppSummary,
  CatalogList,
  DownloadProgress,
  MirrorRefreshResult,
  MirrorsConfig,
  RefreshResult,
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
  el("footer", { class: "sidebar-foot" }, [sidebarMetaEl]),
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
const clearFinishedBtn = el(
  "button",
  { class: "btn subtle small", id: "btn-clear-finished", attrs: { type: "button" } },
  ["清除已完成"],
);
clearFinishedBtn.hidden = true;
const queueRootEl = el("div", { class: "queue-list" });
const queueEmptyEl = el("div", { class: "card empty-state" }, [
  el("div", { class: "empty-icon" }, [icon("download")]),
  el("div", { class: "empty-title", text: "还没有安装任务" }),
  el("div", {
    class: "empty-desc",
    text: "在左侧勾选需要的程序，然后点击右上角「安装所选 (N)」。安装时会显示每个程序的下载进度、当前下载源与速度；失败的项目会标红并可单独重试。",
  }),
  el("div", {
    class: "empty-desc subtle",
    text: "在「设置」里可以关闭启动自动更新列表、手动指定某个程序的下载源、刷新镜像/列表，以及检查 FreshPC 自身更新。",
  }),
]);

const pageApps = el("section", { class: "page", id: "page-apps" }, [
  el("header", { class: "page-head" }, [
    el("div", {}, [
      el("h1", { text: "应用" }),
      el("p", {
        class: "page-desc",
        text: "勾选左侧的程序，FreshPC 会依次解析下载源、下载并静默安装。下载走官方源 / 镜像自动测速切换。",
      }),
    ]),
    el("div", { class: "head-actions" }, [clearSelectionBtn, installBtn]),
  ]),
  catalogMetaEl,
  catalogBannerEl,
  el("div", { class: "section-head" }, [el("h2", { text: "安装队列" }), clearFinishedBtn]),
  queueRootEl,
  queueEmptyEl,
]);

// 设置页
const pageSettings = el("section", { class: "page", id: "page-settings" });
pageSettings.hidden = true;

shell.appendChild(sidebar);
shell.appendChild(el("main", { class: "content" }, [pageApps, pageSettings]));

const toastRootEl = el("div", { class: "toast-root", attrs: { "aria-live": "polite" } });
appRoot.appendChild(toastRootEl);

// ---------- 小工具 ----------

function appName(app: AppSummary): string {
  return app.nameZh || app.name || app.id;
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
  return [
    app.nameZh || app.name,
    app.name !== app.nameZh ? app.name : null,
    `id: ${app.id}`,
    app.observedVersion ? `观测版本: ${app.observedVersion}` : null,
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
  },
});

function updateQueueUi(): void {
  clearFinishedBtn.hidden = !(queue.hasFinished && !queue.running);
  queueEmptyEl.hidden = queue.items.size > 0;
}

// ---------- 设置页 ----------

const settingsView = new SettingsView({
  settings: () => settings,
  saveSettings: (next) => saveSettings(next),
  refreshCatalog: () => void doRefreshCatalog(),
  refreshMirrors: () => void doRefreshMirrors(),
  checkSelfUpdate: () => void doCheckSelfUpdate(),
  downloadSelfUpdate: (asset) => void doDownloadSelfUpdate(asset),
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
  document.querySelector(".content")?.scrollTo({ top: 0 });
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
}

// ---------- 侧栏应用列表 ----------

function renderSidebar(): void {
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
    const checkbox = el("input", {
      class: "checkbox",
      attrs: { type: "checkbox", "aria-label": `选择 ${appName(app)}` },
    });
    checkbox.checked = checked;
    const row = el(
      "label",
      {
        class: "app-item",
        title: sidebarTitle(app),
        attrs: { "data-id": app.id, "data-selected": String(checked), role: "listitem" },
      },
      [
        checkbox,
        el("span", { class: "app-item-text" }, [
          el("span", { class: "app-item-name", text: appName(app) }),
          el("span", { class: "app-item-sub", text: sidebarSub(app) }),
        ]),
      ],
    );
    checkbox.addEventListener("change", () => {
      if (checkbox.checked) selected.add(app.id);
      else selected.delete(app.id);
      row.dataset.selected = String(checkbox.checked);
      updateSelectionUi();
    });
    appListEl.appendChild(row);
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
}

async function reloadCatalog(): Promise<void> {
  catalog = await invoke<CatalogList>("list_apps");
  pruneSelection();
  settingsView.setApps(catalog.apps);
  renderSidebar();
  updateSelectionUi();
  renderCatalogUi();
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
  if (selfState.checking || selfState.downloading) return;
  selfState = {
    ...selfState,
    checking: true,
    error: null,
    downloadError: null,
    progress: null,
    result: null,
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
  if (selfState.downloading) return;
  selfState = {
    ...selfState,
    downloading: true,
    progress: null,
    downloadError: null,
    result: null,
  };
  settingsView.setSelfUpdate(selfState);
  try {
    const res = await invoke<SelfUpdateDownload>("download_self_update", { asset });
    selfState = { ...selfState, downloading: false, result: res };
    settingsView.setSelfUpdate(selfState);
    toast("更新已下载到缓存目录（替换自身仍为 TODO）");
  } catch (e) {
    selfState = { ...selfState, downloading: false, downloadError: errText(e) };
    settingsView.setSelfUpdate(selfState);
    toast(`下载更新失败：${errText(e)}`, "err");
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
  settingsView.setCatalog(catalog, catalogState, manualCatalogBusy);

  if (mirrorRes.status === "fulfilled") {
    mirrors = mirrorRes.value;
  } else {
    toast(`加载镜像配置失败：${errText(mirrorRes.reason)}`, "err");
  }
  settingsView.setMirrors(mirrors, mirrorsState, manualMirrorsBusy);
  settingsView.setSelfUpdate(selfState);

  updateQueueUi();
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
});

clearFinishedBtn.addEventListener("click", () => {
  queue.clearFinished();
});

void boot();
