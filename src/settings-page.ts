// 设置页：常规（自动更新列表开关）、列表与镜像、每个程序的下载源、自身更新。

import { invoke } from "@tauri-apps/api/core";
import {
  clear,
  el,
  errText,
  formatBytes,
  formatDate,
  formatMs,
  formatSpeed,
  hostOf,
  icon,
  installerLabel,
  strategyLabel,
} from "./dom";
import type {
  ApplySelfUpdateResult,
  AppSummary,
  CandidateSource,
  CatalogList,
  MirrorRefreshResult,
  MirrorsConfig,
  RefreshResult,
  ResolvedSources,
  SelfUpdateDownload,
  SelfUpdateInfo,
  SelfUpdateProgress,
  Settings,
} from "./types";

export type RefreshState =
  | { kind: "idle" }
  | { kind: "pending" }
  | { kind: "ok"; result: RefreshResult }
  | { kind: "failed"; error: string };

export type MirrorsState =
  | { kind: "idle" }
  | { kind: "pending" }
  | { kind: "ok"; result: MirrorRefreshResult }
  | { kind: "failed"; error: string };

export interface SelfUpdateViewState {
  checking: boolean;
  info: SelfUpdateInfo | null;
  error: string | null;
  downloading: boolean;
  progress: SelfUpdateProgress | null;
  result: SelfUpdateDownload | null;
  downloadError: string | null;
  /** 正在调用 `apply_self_update`（应用随后退出/重启） */
  applying: boolean;
  /** `apply_self_update` 已受理：更新助手已拉起，应用即将退出并重启 */
  applied: ApplySelfUpdateResult | null;
  applyError: string | null;
}

export interface SettingsHost {
  settings(): Settings;
  saveSettings(next: Settings): Promise<Settings>;
  refreshCatalog(): void;
  refreshMirrors(): void;
  checkSelfUpdate(): void;
  downloadSelfUpdate(asset: string | null): void;
  applySelfUpdate(): void;
  toast(message: string): void;
}

interface SourceRow {
  app: AppSummary;
  root: HTMLElement;
  current: HTMLElement;
  toggleBtn: HTMLButtonElement;
  picker: HTMLElement;
  select: HTMLSelectElement | null;
}

type Tone = "neutral" | "accent" | "ok" | "warn" | "err";

function toneAttr(tone: Tone): string {
  return tone;
}

function spinner(extraClass = ""): HTMLElement {
  return el("span", { class: `spinner ${extraClass}`.trim(), attrs: { "aria-hidden": "true" } });
}

function section(title: string, desc: string | null, children: HTMLElement[]): HTMLElement {
  return el("section", { class: "settings-section" }, [
    el("div", { class: "settings-section-head" }, [
      el("h2", { class: "settings-section-title", text: title }),
      desc ? el("p", { class: "settings-section-desc", text: desc }) : null,
    ]),
    el("div", { class: "card settings-card" }, children),
  ]);
}

export class SettingsView {
  readonly root: HTMLElement;

  private readonly host: SettingsHost;

  // 常规
  private readonly sw: HTMLButtonElement;
  private settingsRef: Settings = { autoUpdateCatalog: true, pinnedSources: {} };

  // 列表与镜像
  private readonly catalogMetaEl: HTMLElement;
  private readonly catalogStatusEl: HTMLElement;
  private readonly mirrorsStatusEl: HTMLElement;
  private readonly btnRefreshCatalog: HTMLButtonElement;
  private readonly btnRefreshMirrors: HTMLButtonElement;
  private readonly mirrorsInfoEl: HTMLElement;
  private readonly mirrorsListEl: HTMLElement;

  // 下载源
  private readonly sourceListEl: HTMLElement;
  private readonly resetPinsBtn: HTMLButtonElement;
  private readonly rows = new Map<string, SourceRow>();
  private readonly expanded = new Set<string>();
  private readonly candidateCache = new Map<string, { resolved?: ResolvedSources; error?: string }>();
  private readonly loading = new Set<string>();

  // 自身更新
  private readonly selfCurrentEl: HTMLElement;
  private readonly selfLatestEl: HTMLElement;
  private readonly selfBadgeEl: HTMLElement;
  private readonly selfCheckBtn: HTMLButtonElement;
  private readonly selfDownloadBtn: HTMLButtonElement;
  private readonly selfApplyBtn: HTMLButtonElement;
  private readonly selfAssetSelect: HTMLSelectElement;
  private readonly selfInfoEl: HTMLElement;
  private readonly selfProgressEl: HTMLElement;
  private readonly selfProgressFill: HTMLElement;
  private readonly selfProgressStage: HTMLElement;
  private readonly selfProgressPct: HTMLElement;
  private readonly selfProgressMeta: HTMLElement;
  private readonly selfResultEl: HTMLElement;
  private selfAssetSignature = "";
  private selfAsset = "";

  constructor(host: SettingsHost) {
    this.host = host;

    // ---------- 常规 ----------
    this.sw = el(
      "button",
      {
        class: "switch",
        id: "switch-auto-update",
        attrs: {
          type: "button",
          role: "switch",
          "aria-checked": "false",
          "aria-label": "启动时自动更新列表",
        },
      },
      [el("span", { class: "switch-thumb" })],
    );
    this.sw.addEventListener("click", () => {
      void this.toggleAutoUpdate();
    });
    const generalRow = el("div", { class: "setting-row" }, [
      el("span", { class: "setting-icon" }, [icon("refresh")]),
      el("div", { class: "setting-text" }, [
        el("div", { class: "setting-title", text: "启动时自动更新列表" }),
        el("div", {
          class: "setting-desc",
          text: "每次打开 FreshPC 时在后台拉取最新的程序列表与 mirrors.json；拉取失败会保留本地缓存。关掉后启动不联网，只用本地缓存。",
        }),
      ]),
      this.sw,
    ]);

    // ---------- 列表与镜像 ----------
    this.catalogMetaEl = el("div", { class: "kv-line" });
    this.catalogStatusEl = el("div", { class: "status-slot" });
    this.btnRefreshCatalog = el(
      "button",
      { class: "btn", id: "btn-refresh-catalog", attrs: { type: "button" } },
      [icon("refresh"), "刷新列表"],
    );
    this.btnRefreshCatalog.addEventListener("click", () => this.host.refreshCatalog());
    this.mirrorsStatusEl = el("div", { class: "status-slot" });
    this.btnRefreshMirrors = el(
      "button",
      { class: "btn", id: "btn-refresh-mirrors", attrs: { type: "button" } },
      [icon("refresh"), "刷新镜像"],
    );
    this.btnRefreshMirrors.addEventListener("click", () => this.host.refreshMirrors());
    this.mirrorsInfoEl = el("div", { class: "kv-line" });
    this.mirrorsListEl = el("div", { class: "mirrors-list" });

    const refreshRow = el("div", { class: "setting-block" }, [
      el("div", { class: "setting-block-head" }, [
        el("div", { class: "setting-text" }, [
          el("div", { class: "setting-title", text: "程序列表与镜像配置" }),
          el("div", {
            class: "setting-desc",
            text: "列表（apps/index.json）与 mirrors.json 都从仓库 main 拉取；按 raw → jsDelivr → gh-proxy 顺序回退。",
          }),
        ]),
        el("div", { class: "btn-row" }, [this.btnRefreshCatalog, this.btnRefreshMirrors]),
      ]),
      this.catalogMetaEl,
      this.catalogStatusEl,
      this.mirrorsStatusEl,
      el("div", { class: "divider" }),
      this.mirrorsInfoEl,
      this.mirrorsListEl,
    ]);

    // ---------- 下载源 ----------
    this.sourceListEl = el("div", { class: "source-list" });
    this.resetPinsBtn = el(
      "button",
      { class: "btn subtle small", attrs: { type: "button" }, title: "清除所有手动指定的下载源" },
      ["全部恢复自动"],
    );
    this.resetPinsBtn.hidden = true;
    this.resetPinsBtn.addEventListener("click", () => {
      void this.resetAllPins();
    });
    const sourcesBlock = el("div", { class: "setting-block" }, [
      el("div", { class: "setting-block-head" }, [
        el("div", { class: "setting-text" }, [
          el("div", { class: "setting-title", text: "每个程序的下载源" }),
          el("div", {
            class: "setting-desc",
            text: "默认「自动」：先并发测速，再按优先级依次尝试（含镜像变体 @mirror）。手动固定某个源后会跳过测速直接用，失败仍会回退到其它源。",
          }),
        ]),
        this.resetPinsBtn,
      ]),
      this.sourceListEl,
    ]);

    // ---------- 自身更新 ----------
    this.selfCurrentEl = el("span", { class: "value-strong", text: "—" });
    this.selfLatestEl = el("span", { class: "value-strong", text: "—" });
    this.selfBadgeEl = el("span", { class: "badge", text: "未检查" });
    this.selfCheckBtn = el(
      "button",
      { class: "btn", id: "btn-self-check", attrs: { type: "button" } },
      [icon("refresh"), "检查更新"],
    );
    this.selfCheckBtn.addEventListener("click", () => this.host.checkSelfUpdate());
    this.selfDownloadBtn = el(
      "button",
      { class: "btn primary", id: "btn-self-download", attrs: { type: "button" } },
      [icon("download"), "下载更新"],
    );
    this.selfDownloadBtn.disabled = true;
    this.selfDownloadBtn.addEventListener("click", () => {
      this.host.downloadSelfUpdate(this.selfAsset || null);
    });
    this.selfApplyBtn = el(
      "button",
      { class: "btn primary", id: "btn-self-apply", attrs: { type: "button" } },
      [icon("play"), "安装并重启"],
    );
    this.selfApplyBtn.disabled = true;
    this.selfApplyBtn.addEventListener("click", () => {
      this.host.applySelfUpdate();
    });
    this.selfAssetSelect = el("select", { class: "select", id: "self-asset-select", attrs: { "aria-label": "更新资产" } });
    this.selfAssetSelect.hidden = true;
    this.selfAssetSelect.addEventListener("change", () => {
      this.selfAsset = this.selfAssetSelect.value;
    });
    this.selfInfoEl = el("div", { class: "self-info" });
    this.selfProgressFill = el("div", { class: "progress-fill" });
    this.selfProgressStage = el("span", { class: "queue-stage" });
    this.selfProgressPct = el("span", { class: "queue-pct" });
    this.selfProgressMeta = el("div", { class: "queue-meta" });
    this.selfProgressEl = el("div", { class: "queue-progress self-progress" }, [
      el("div", { class: "queue-progress-top" }, [this.selfProgressStage, this.selfProgressPct]),
      el("div", { class: "progress-track" }, [this.selfProgressFill]),
      this.selfProgressMeta,
    ]);
    this.selfProgressEl.hidden = true;
    this.selfResultEl = el("div", { class: "self-result" });

    const selfBlock = el("div", { class: "setting-block" }, [
      el("div", { class: "setting-block-head" }, [
        el("div", { class: "setting-text" }, [
          el("div", { class: "setting-title", text: "FreshPC 自身更新" }),
          el("div", {
            class: "setting-desc",
            text: "检查 fdvecbtwdh/FreshPC 的 GitHub Release。下载会走直连 + 前缀镜像回退；下完点「安装并重启」，更新助手会在应用退出后替换程序本体并重新启动（失败自动回滚到旧版本）。",
          }),
        ]),
        el("div", { class: "btn-row" }, [this.selfCheckBtn]),
      ]),
      el("div", { class: "self-versions" }, [
        el("div", { class: "self-version" }, [el("span", { class: "kv-label", text: "当前版本" }), this.selfCurrentEl]),
        el("div", { class: "self-version" }, [el("span", { class: "kv-label", text: "最新版本" }), this.selfLatestEl]),
        this.selfBadgeEl,
      ]),
      this.selfInfoEl,
      this.selfProgressEl,
      el("div", { class: "btn-row self-download-row" }, [this.selfAssetSelect, this.selfDownloadBtn, this.selfApplyBtn]),
      this.selfResultEl,
    ]);

    this.root = el("div", { class: "settings-page" }, [
      el("header", { class: "page-head" }, [
        el("div", {}, [
          el("h1", { text: "设置" }),
          el("p", { class: "page-desc", text: "更新列表与镜像、指定下载源、检查 FreshPC 自身更新。" }),
        ]),
      ]),
      section("常规", null, [generalRow]),
      section("列表与镜像", null, [refreshRow]),
      section("下载源", null, [sourcesBlock]),
      section("关于", null, [selfBlock]),
    ]);
  }

  // ---------- 设置 ----------

  updateSettings(settings: Settings): void {
    this.settingsRef = settings;
    const on = settings.autoUpdateCatalog;
    this.sw.dataset.checked = on ? "true" : "false";
    this.sw.setAttribute("aria-checked", on ? "true" : "false");

    for (const [id, row] of this.rows) {
      const pinned = settings.pinnedSources[id];
      row.current.textContent = pinned ? `手动：${pinned}` : "自动（测速选源）";
      row.current.dataset.pinned = pinned ? "true" : "false";
      if (row.select) {
        const want = pinned ?? "";
        row.select.value = want;
        if (row.select.value !== want) row.select.value = "";
      }
    }
    this.resetPinsBtn.hidden = Object.keys(settings.pinnedSources).length === 0;
  }

  private async toggleAutoUpdate(): Promise<void> {
    if (this.sw.disabled) return;
    const prev = this.settingsRef.autoUpdateCatalog;
    this.sw.disabled = true;
    try {
      const saved = await this.host.saveSettings({
        ...this.settingsRef,
        autoUpdateCatalog: !prev,
      });
      this.updateSettings(saved);
      this.host.toast(saved.autoUpdateCatalog ? "已开启：启动时自动更新列表" : "已关闭：启动时不再联网更新列表");
    } catch (e) {
      this.updateSettings(this.settingsRef);
      this.host.toast(`保存设置失败：${errText(e)}`);
    } finally {
      this.sw.disabled = false;
    }
  }

  private async resetAllPins(): Promise<void> {
    try {
      const saved = await this.host.saveSettings({ ...this.settingsRef, pinnedSources: {} });
      this.updateSettings(saved);
      this.host.toast("已把所有下载源恢复为自动");
    } catch (e) {
      this.host.toast(`保存设置失败：${errText(e)}`);
    }
  }

  // ---------- 列表与镜像 ----------

  setCatalog(catalog: CatalogList | null, state: RefreshState, busy: boolean): void {
    this.btnRefreshCatalog.disabled = busy;
    clear(this.btnRefreshCatalog);
    this.btnRefreshCatalog.appendChild(icon("refresh"));
    this.btnRefreshCatalog.appendChild(document.createTextNode(busy ? "刷新中…" : "刷新列表"));

    if (catalog) {
      const src = catalog.source === "bundled" ? "内置默认" : "本地缓存";
      const missing = catalog.missing.length > 0 ? ` · 缺详情 ${catalog.missing.length} 个（${catalog.missing.join(", ")}）` : "";
      this.catalogMetaEl.textContent = `当前列表：${catalog.apps.length} 个程序 · 来源 ${src} · 列表时间 ${formatDate(catalog.updatedAt)}${missing}`;
    } else {
      this.catalogMetaEl.textContent = "当前列表：加载中…";
    }

    clear(this.catalogStatusEl);
    if (state.kind === "idle") {
      // 不显示
    } else if (state.kind === "pending") {
      this.catalogStatusEl.appendChild(this.makeStatus("accent", "正在获取最新列表…", spinner()));
    } else if (state.kind === "ok") {
      const r = state.result;
      const failed = r.failed.length;
      const bits = [
        `列表已更新：${r.appsUpdated}/${r.appsCount} 个程序`,
        `经 ${r.via}`,
        `耗时 ${formatMs(r.durationMs)}`,
        `索引时间 ${formatDate(r.indexUpdatedAt)}`,
      ];
      if (r.keptCached.length > 0) bits.push(`保留旧缓存 ${r.keptCached.length} 个`);
      if (failed > 0) bits.push(`失败 ${failed} 个`);
      const node = this.makeStatus(failed > 0 ? "warn" : "ok", bits.join(" · "), icon("check"));
      if (failed > 0) {
        node.appendChild(
          el("div", {
            class: "status-sub",
            text: r.failed.map((f) => `${f.id}: ${f.error}`).join("；"),
          }),
        );
      }
      this.catalogStatusEl.appendChild(node);
    } else {
      this.catalogStatusEl.appendChild(
        this.makeStatus("err", `列表更新失败：${state.error}（继续使用本地缓存）`, icon("error")),
      );
    }
  }

  setMirrors(mirrors: MirrorsConfig | null, state: MirrorsState, busy: boolean): void {
    this.btnRefreshMirrors.disabled = busy;
    clear(this.btnRefreshMirrors);
    this.btnRefreshMirrors.appendChild(icon("refresh"));
    this.btnRefreshMirrors.appendChild(document.createTextNode(busy ? "刷新中…" : "刷新镜像"));

    clear(this.mirrorsStatusEl);
    if (state.kind === "idle") {
      // 不显示
    } else if (state.kind === "pending") {
      this.mirrorsStatusEl.appendChild(this.makeStatus("accent", "正在刷新镜像配置…", spinner()));
    } else if (state.kind === "ok") {
      const r = state.result;
      if (r.error) {
        this.mirrorsStatusEl.appendChild(
          this.makeStatus("err", `镜像刷新失败：${r.error}（保留现有配置）`, icon("error")),
        );
      } else {
        const bits = [
          r.updated ? "镜像已更新" : "镜像已是最新",
          `文件源 ${r.rawCdnCount} 个`,
          `前缀镜像 ${r.prefixMirrorCount} 个`,
          `经 ${r.via ?? "—"}`,
          `更新时间 ${formatDate(r.updatedAt)}`,
        ];
        this.mirrorsStatusEl.appendChild(this.makeStatus("ok", bits.join(" · "), icon("check")));
      }
    } else {
      this.mirrorsStatusEl.appendChild(this.makeStatus("err", `刷新镜像失败：${state.error}`, icon("error")));
    }

    this.renderMirrors(mirrors);
  }

  private renderMirrors(mirrors: MirrorsConfig | null): void {
    clear(this.mirrorsInfoEl);
    clear(this.mirrorsListEl);
    if (!mirrors) {
      this.mirrorsInfoEl.textContent = "镜像配置：加载中…";
      return;
    }
    this.mirrorsInfoEl.textContent =
      `镜像配置 v${mirrors.schemaVersion} · 更新于 ${formatDate(mirrors.updatedAt)} · ` +
      `仓库 ${mirrors.repo.owner}/${mirrors.repo.name}@${mirrors.repo.branch} · ` +
      `测速抽样 ${formatBytes(mirrors.speedTest.rangeBytes)} / 阈值 ${formatBytes(mirrors.speedTest.minSpeedBytesPerSec)}/s / 窗口 ${mirrors.speedTest.windowMs}ms × ${mirrors.speedTest.consecutiveLowWindows}`;

    this.mirrorsListEl.appendChild(el("div", { class: "mirror-group-title", text: `文件拉取源 raw_cdns（${mirrors.raw_cdns.length}）` }));
    const rawSorted = [...mirrors.raw_cdns].sort((a, b) => a.priority - b.priority);
    for (const r of rawSorted) {
      this.mirrorsListEl.appendChild(
        el("div", { class: "mirror-row", attrs: { "data-enabled": String(r.enabled) } }, [
          el("span", { class: "mirror-dot", title: r.enabled ? "启用" : "停用" }),
          el("div", { class: "mirror-body" }, [
            el("div", { class: "mirror-head" }, [
              el("span", { class: "mirror-id", text: r.id }),
              el("span", { class: "badge muted", text: r.kind }),
              el("span", { class: "mirror-priority", text: `优先级 ${r.priority}` }),
              !r.enabled ? el("span", { class: "badge warn", text: "已停用" }) : null,
            ]),
            el("div", { class: "mirror-url", text: r.urlTemplate }),
            r.note ? el("div", { class: "mirror-note", text: r.note }) : null,
          ]),
        ]),
      );
    }
    if (rawSorted.length === 0) this.mirrorsListEl.appendChild(el("div", { class: "empty-inline", text: "（无）" }));

    this.mirrorsListEl.appendChild(el("div", { class: "mirror-group-title", text: `下载前缀镜像 prefix_mirrors（${mirrors.prefix_mirrors.length}）` }));
    const prefixSorted = [...mirrors.prefix_mirrors].sort((a, b) => a.priority - b.priority);
    for (const m of prefixSorted) {
      this.mirrorsListEl.appendChild(
        el("div", { class: "mirror-row", attrs: { "data-enabled": String(m.enabled) } }, [
          el("span", { class: "mirror-dot", title: m.enabled ? "启用" : "停用" }),
          el("div", { class: "mirror-body" }, [
            el("div", { class: "mirror-head" }, [
              el("span", { class: "mirror-id", text: m.id }),
              el("span", { class: "badge muted", text: m.kind }),
              el("span", { class: "mirror-priority", text: `优先级 ${m.priority}` }),
              !m.enabled ? el("span", { class: "badge warn", text: "已停用" }) : null,
            ]),
            el("div", { class: "mirror-url", text: m.urlTemplate }),
            m.note ? el("div", { class: "mirror-note", text: m.note }) : null,
          ]),
        ]),
      );
    }
    if (prefixSorted.length === 0) this.mirrorsListEl.appendChild(el("div", { class: "empty-inline", text: "（无）" }));

    this.mirrorsListEl.appendChild(
      el("div", { class: "mirror-foot", text: mirrors.gitlab.enabled ? `GitLab 兜底：已启用（${mirrors.gitlab.baseUrl ?? "—"}）` : `GitLab 兜底：未启用${mirrors.gitlab.note ? " · " + mirrors.gitlab.note : ""}` }),
    );
  }

  private makeStatus(tone: Tone, text: string, iconOrSpinner: HTMLElement): HTMLElement {
    const ic = el("span", { class: "status-icon" });
    ic.appendChild(iconOrSpinner);
    return el("div", { class: "status-line", attrs: { "data-tone": toneAttr(tone) } }, [
      ic,
      el("div", { class: "status-text", text }),
    ]);
  }

  // ---------- 下载源 ----------

  setApps(apps: AppSummary[]): void {
    this.rows.clear();
    clear(this.sourceListEl);
    // 清理已不在列表里的缓存/展开状态（应用被移除时）
    const ids = new Set(apps.map((a) => a.id));
    for (const id of [...this.expanded]) {
      if (!ids.has(id)) this.expanded.delete(id);
    }
    if (apps.length === 0) {
      this.sourceListEl.appendChild(el("div", { class: "empty-inline", text: "还没有加载到应用列表。" }));
      return;
    }
    for (const app of apps) {
      const row = this.buildSourceRow(app);
      this.rows.set(app.id, row);
      this.sourceListEl.appendChild(row.root);
    }
    this.updateSettings(this.settingsRef);
    for (const id of this.expanded) {
      const row = this.rows.get(id);
      if (row) this.openRow(row, false);
    }
  }

  private pinnedLabel(appId: string): string {
    const pinned = this.settingsRef.pinnedSources[appId];
    return pinned ? `手动：${pinned}` : "自动（测速选源）";
  }

  private buildSourceRow(app: AppSummary): SourceRow {
    const current = el("span", { class: "pinned-pill" });
    const toggleBtn = el(
      "button",
      { class: "btn subtle small", attrs: { type: "button" } },
      ["选择下载源"],
    );
    const picker = el("div", { class: "source-picker" });
    picker.hidden = true;

    const subBits = [installerLabel(app.installerType)];
    if (app.observedVersion) subBits.push(`观测版本 ${app.observedVersion}`);
    if (app.resolverKind) subBits.push(`解析 ${app.resolverKind}`);
    if (app.mirrorStrategy) subBits.push(strategyLabel(app.mirrorStrategy));

    const root = el("div", { class: "source-row", attrs: { "data-app": app.id } }, [
      el("div", { class: "source-row-head" }, [
        el("div", { class: "source-title" }, [
          el("div", { class: "source-name", text: app.nameZh || app.name || app.id }),
          el("div", { class: "source-sub", text: `${app.id} · ${subBits.join(" · ")}` }),
        ]),
        current,
        toggleBtn,
      ]),
      picker,
    ]);

    const row: SourceRow = { app, root, current, toggleBtn, picker, select: null };
    toggleBtn.addEventListener("click", () => {
      if (this.expanded.has(app.id)) {
        this.expanded.delete(app.id);
        toggleBtn.textContent = "选择下载源";
        picker.hidden = true;
      } else {
        this.openRow(row, true);
      }
    });
    current.textContent = this.pinnedLabel(app.id);
    const pinned = this.settingsRef.pinnedSources[app.id];
    current.dataset.pinned = pinned ? "true" : "false";
    return row;
  }

  private openRow(row: SourceRow, loadIfNeeded: boolean): void {
    const id = row.app.id;
    this.expanded.add(id);
    row.toggleBtn.textContent = "收起";
    row.picker.hidden = false;
    const cache = this.candidateCache.get(id);
    if (cache && (cache.resolved || cache.error)) {
      this.renderPicker(row);
    } else if (loadIfNeeded || !this.loading.has(id)) {
      void this.loadCandidates(row, false);
    }
  }

  private async loadCandidates(row: SourceRow, force: boolean): Promise<void> {
    const id = row.app.id;
    if (this.loading.has(id)) return;
    if (!force && this.candidateCache.has(id)) {
      this.renderPicker(row);
      return;
    }
    if (force) this.candidateCache.delete(id);
    this.loading.add(id);
    this.renderPicker(row);
    try {
      const resolved = await invoke<ResolvedSources>("resolve_sources", { id });
      this.candidateCache.set(id, { resolved });
    } catch (e) {
      this.candidateCache.set(id, { error: errText(e) });
    } finally {
      this.loading.delete(id);
      const current = this.rows.get(id);
      if (current && this.expanded.has(id)) this.renderPicker(current);
    }
  }

  private renderPicker(row: SourceRow): void {
    const id = row.app.id;
    clear(row.picker);
    row.select = null;

    if (this.loading.has(id)) {
      row.picker.appendChild(
        el("div", { class: "picker-loading" }, [spinner(), el("span", { text: "正在解析候选下载源…（部分程序需要联网解析最新版本）" })]),
      );
      return;
    }

    const cache = this.candidateCache.get(id);
    if (!cache) return;

    if (cache.error) {
      row.picker.appendChild(
        el("div", { class: "status-line", attrs: { "data-tone": "err" } }, [
          el("span", { class: "status-icon" }, [icon("error")]),
          el("div", { class: "status-text", text: `解析候选源失败：${cache.error}` }),
        ]),
      );
      const retry = el("button", { class: "btn subtle small", attrs: { type: "button" } }, [icon("refresh"), "重试"]);
      retry.addEventListener("click", () => void this.loadCandidates(row, true));
      row.picker.appendChild(el("div", { class: "btn-row picker-actions" }, [retry]));
      return;
    }

    const resolved = cache.resolved!;
    const headingBits = [
      `解析方式 ${resolved.resolverKind || "—"}${resolved.supported ? "" : "（尚未实现自动解析，使用清单兜底的源）"}`,
      `版本 ${resolved.version ?? "未知"}`,
      `候选源 ${resolved.candidates.length} 个`,
    ];
    row.picker.appendChild(el("div", { class: "picker-meta", text: headingBits.join(" · ") }));
    if (resolved.note) {
      row.picker.appendChild(el("div", { class: "picker-note", text: resolved.note }));
    }

    const pinned = this.settingsRef.pinnedSources[id] ?? "";
    const candidates = [...resolved.candidates].sort((a, b) => a.priority - b.priority);

    const select = el("select", { class: "select picker-select", attrs: { "aria-label": `${row.app.nameZh || id} 的下载源` } });
    select.appendChild(el("option", { text: "自动（测速选择最快的源）", attrs: { value: "" } }));
    for (const c of candidates) {
      select.appendChild(
        el("option", {
          text: `${c.id}${c.viaMirror ? "（镜像）" : ""} · 优先级 ${c.priority}`,
          attrs: { value: c.id },
        }),
      );
    }
    if (pinned && !candidates.some((c) => c.id === pinned)) {
      select.appendChild(
        el("option", { text: `${pinned}（当前设置，不在本次候选中）`, attrs: { value: pinned } }),
      );
    }
    select.value = pinned;
    select.addEventListener("change", () => {
      void this.setPinned(row, select.value);
    });
    row.select = select;
    row.picker.appendChild(
      el("div", { class: "picker-select-row" }, [
        el("span", { class: "kv-label", text: "下载源" }),
        select,
      ]),
    );

    if (candidates.length === 0) {
      row.picker.appendChild(
        el("div", { class: "empty-inline", text: "没有可用的候选下载源（请查看上面的说明）。" }),
      );
    } else {
      const list = el("div", { class: "candidate-list" });
      for (const c of candidates) {
        list.appendChild(this.buildCandidate(c, c.id === pinned));
      }
      row.picker.appendChild(list);
    }

    const refresh = el("button", { class: "btn subtle small", attrs: { type: "button" } }, [icon("refresh"), "重新解析"]);
    refresh.addEventListener("click", () => void this.loadCandidates(row, true));
    row.picker.appendChild(el("div", { class: "btn-row picker-actions" }, [refresh]));
  }

  private buildCandidate(c: CandidateSource, active: boolean): HTMLElement {
    const badges: HTMLElement[] = [];
    if (c.viaMirror) badges.push(el("span", { class: "badge accent", text: "镜像" }));
    if (!c.viaMirror) badges.push(el("span", { class: "badge muted", text: "直连" }));
    badges.push(el("span", { class: "badge muted", text: c.kind || "source" }));
    if (c.sha256) badges.push(el("span", { class: "badge ok", text: "sha256" }));
    return el("div", { class: "candidate", attrs: { "data-active": String(active) } }, [
      el("div", { class: "candidate-head" }, [
        el("span", { class: "candidate-id", text: c.id }),
        ...badges,
        el("span", { class: "candidate-prio", text: `优先级 ${c.priority}` }),
      ]),
      el("div", { class: "candidate-url", text: c.url, title: c.url }),
      el("div", {
        class: "candidate-meta",
        text: [
          hostOf(c.url),
          c.sizeBytes != null ? formatBytes(c.sizeBytes) : null,
          c.mirrorId ? `镜像 ${c.mirrorId}` : null,
          c.sourceId !== c.id ? `源 ${c.sourceId}` : null,
        ]
          .filter(Boolean)
          .join(" · "),
      }),
    ]);
  }

  private async setPinned(row: SourceRow, value: string): Promise<void> {
    const id = row.app.id;
    const settings = this.settingsRef;
    const pinnedSources = { ...settings.pinnedSources };
    if (value) pinnedSources[id] = value;
    else delete pinnedSources[id];
    try {
      const saved = await this.host.saveSettings({ ...settings, pinnedSources });
      this.updateSettings(saved);
      this.renderPicker(row);
      this.host.toast(value ? `已把 ${row.app.nameZh || row.app.name || id} 的下载源固定为 ${value}` : `${row.app.nameZh || row.app.name || id} 的下载源已恢复自动`);
    } catch (e) {
      this.updateSettings(settings);
      this.host.toast(`保存设置失败：${errText(e)}`);
    }
  }

  // ---------- 自身更新 ----------

  setSelfUpdate(state: SelfUpdateViewState): void {
    const info = state.info;

    this.selfCurrentEl.textContent = info?.currentVersion ?? "—";
    this.selfLatestEl.textContent = info?.latestVersion ?? (state.checking ? "检查中…" : "—");

    // 状态徽标
    let badgeText = "未检查";
    let badgeTone = "muted";
    if (state.checking) {
      badgeText = "检查中…";
      badgeTone = "accent";
    } else if (state.error) {
      badgeText = "检查失败";
      badgeTone = "err";
    } else if (info) {
      badgeText = info.updateAvailable ? "有新版本" : "已是最新";
      badgeTone = info.updateAvailable ? "accent" : "ok";
    }
    this.selfBadgeEl.textContent = badgeText;
    this.selfBadgeEl.className = `badge ${badgeTone}`;

    const applying = state.applying;
    const applied = state.applied != null;
    // 「正在重启」期间所有操作禁用（后端已拉起更新助手，应用马上退出）
    const busy = state.checking || state.downloading || applying || applied;

    // 按钮
    this.selfCheckBtn.disabled = busy;
    clear(this.selfCheckBtn);
    this.selfCheckBtn.appendChild(state.checking ? spinner("small") : icon("refresh"));
    this.selfCheckBtn.appendChild(document.createTextNode(state.checking ? "检查中…" : "检查更新"));

    const canDownload =
      !!info && info.updateAvailable && info.assets.length > 0 && !state.downloading && !applying && !applied;
    this.selfDownloadBtn.disabled = !canDownload;
    clear(this.selfDownloadBtn);
    this.selfDownloadBtn.appendChild(state.downloading ? spinner("small") : icon("download"));
    this.selfDownloadBtn.appendChild(
      document.createTextNode(state.downloading ? "下载中…" : state.result ? "重新下载" : "下载更新"),
    );
    this.selfDownloadBtn.title = state.downloading
      ? "正在下载更新"
      : applied
        ? "更新助手正在替换程序本体，应用即将重启"
        : applying
          ? "正在启动更新助手…"
          : !info
            ? "请先检查更新"
            : !info.updateAvailable
              ? "已是最新版本"
              : info.assets.length === 0
                ? "该 Release 没有可下载的资产（可能只解析到版本号）"
                : "下载新版本 exe 到缓存目录（下完可点「安装并重启」）";

    // 「安装并重启」：下载完成后可点 → 前端调用 apply_self_update(filePath)
    const canApply = !!state.result && !state.downloading && !applying && !applied;
    this.selfApplyBtn.disabled = !canApply;
    clear(this.selfApplyBtn);
    this.selfApplyBtn.appendChild(applying ? spinner("small") : applied ? icon("check") : icon("play"));
    this.selfApplyBtn.appendChild(
      document.createTextNode(applying ? "正在安装并重启…" : applied ? "正在重启…" : "安装并重启"),
    );
    this.selfApplyBtn.title = applied
      ? "更新助手已启动：应用即将退出，替换程序本体后自动重新打开"
      : applying
        ? "正在调用 apply_self_update"
        : !state.result
          ? "请先下载更新"
          : "调用 apply_self_update：应用退出后由更新助手替换程序本体并重启（失败自动回滚）";

    // 资产选择
    const assets = info?.assets ?? [];
    const signature = assets.map((a) => `${a.name}:${a.size ?? ""}`).join("|");
    if (signature !== this.selfAssetSignature) {
      this.selfAssetSignature = signature;
      clear(this.selfAssetSelect);
      if (signature) {
        for (const a of assets) {
          this.selfAssetSelect.appendChild(
            el("option", {
              text: `${a.name}${a.size != null ? `（${formatBytes(a.size)}）` : ""}`,
              attrs: { value: a.name },
            }),
          );
        }
        if (!assets.some((a) => a.name === this.selfAsset)) {
          const preferred =
            assets.find((a) => /freshpc/i.test(a.name) && /\.exe$/i.test(a.name)) ??
            assets.find((a) => /\.exe$/i.test(a.name)) ??
            assets[0];
          this.selfAsset = preferred?.name ?? "";
        }
        this.selfAssetSelect.value = this.selfAsset;
      } else {
        this.selfAsset = "";
      }
    }
    this.selfAssetSelect.hidden = assets.length === 0;
    this.selfAssetSelect.disabled = busy || applied;

    // 详情
    clear(this.selfInfoEl);
    const lines: { text: string; tone: Tone }[] = [];
    if (state.error) lines.push({ text: `检查更新失败：${state.error}`, tone: "err" });
    if (info) {
      if (info.releaseName) lines.push({ text: `Release：${info.releaseName}${info.publishedAt ? ` · 发布于 ${formatDate(info.publishedAt)}` : ""}`, tone: "neutral" });
      if (info.releaseUrl) lines.push({ text: `地址：${info.releaseUrl}`, tone: "neutral" });
      if (info.checkedVia) lines.push({ text: `检查来源：${info.checkedVia}`, tone: "neutral" });
      if (info.notes) lines.push({ text: info.notes.trim(), tone: "neutral" });
      if (info.assets.length > 0) {
        lines.push({ text: `Release 资产：${info.assets.map((a) => `${a.name}${a.size != null ? `（${formatBytes(a.size)}）` : ""}`).join("、")}`, tone: "neutral" });
      } else if (info.updateAvailable) {
        lines.push({ text: "该 Release 没有列出可下载的资产（可能只从 releases 页面解析到了版本号）。", tone: "warn" });
      }
      for (const e of info.errors) lines.push({ text: `回退记录：${e}`, tone: "warn" });
    }
    if (lines.length === 0) {
      this.selfInfoEl.hidden = true;
    } else {
      this.selfInfoEl.hidden = false;
      for (const line of lines) {
        this.selfInfoEl.appendChild(
          el("div", { class: "queue-line", text: line.text, attrs: { "data-tone": line.tone } }),
        );
      }
    }

    // 下载进度
    const p = state.progress;
    if (state.downloading || p) {
      this.selfProgressEl.hidden = false;
      let width = 0;
      let indeterminate = false;
      let stageText = "准备下载…";
      let pctText = "";
      let metaText = "";
      if (state.downloading && !p) indeterminate = true;
      if (p) {
        const stageMap: Record<string, string> = {
          downloading: "下载中",
          verifying: "校验中",
          done: "下载完成",
          error: "下载出错",
        };
        stageText = stageMap[p.stage] ?? p.stage;
        if (p.stage === "done") {
          width = 100;
          pctText = "100%";
        } else if (p.percent != null) {
          width = Math.max(0, Math.min(100, p.percent));
          pctText = `${width.toFixed(width < 10 ? 1 : 0)}%`;
        } else if (p.total && p.total > 0) {
          width = Math.max(0, Math.min(100, (p.downloaded / p.total) * 100));
          pctText = `${width.toFixed(0)}%`;
        } else {
          indeterminate = true;
        }
        const bits: string[] = [];
        if (p.url) bits.push(hostOf(p.url));
        if (p.speedBps > 0) bits.push(formatSpeed(p.speedBps));
        if (p.downloaded > 0) bits.push(p.total ? `${formatBytes(p.downloaded)} / ${formatBytes(p.total)}` : formatBytes(p.downloaded));
        if (p.message) bits.push(p.message);
        metaText = bits.join(" · ");
      }
      this.selfProgressEl.dataset.indeterminate = indeterminate ? "true" : "false";
      this.selfProgressEl.dataset.tone = state.downloadError ? "err" : p?.stage === "done" ? "ok" : "accent";
      this.selfProgressFill.style.width = `${width}%`;
      this.selfProgressStage.textContent = stageText;
      this.selfProgressPct.textContent = pctText;
      this.selfProgressMeta.textContent = metaText;
    } else {
      this.selfProgressEl.hidden = true;
    }

    // 结果
    clear(this.selfResultEl);
    if (state.downloadError) {
      this.selfResultEl.appendChild(
        el("div", { class: "status-line", attrs: { "data-tone": "err" } }, [
          el("span", { class: "status-icon" }, [icon("error")]),
          el("div", { class: "status-text", text: `下载更新失败：${state.downloadError}` }),
        ]),
      );
    }
    if (state.result) {
      const r = state.result;
      const verified =
        r.verified === true ? "sha256 校验通过" : r.verified === false ? "sha256 不匹配" : "release 未提供摘要（未校验）";
      this.selfResultEl.appendChild(
        el("div", { class: "status-line", attrs: { "data-tone": "ok" } }, [
          el("span", { class: "status-icon" }, [icon("check")]),
          el("div", { class: "status-text" }, [
            el("div", { text: `更新已下载：${r.assetName}（${formatBytes(r.sizeBytes)}） · ${r.currentVersion} → ${r.latestVersion} · ${verified}` }),
            el("div", { class: "status-sub", text: `文件：${r.filePath}` }),
            el("div", { class: "status-sub", text: `说明：${r.todo}` }),
          ]),
        ]),
      );
    }
    if (state.applying && !state.applied) {
      this.selfResultEl.appendChild(
        el("div", { class: "status-line", attrs: { "data-tone": "accent" } }, [
          el("span", { class: "status-icon" }, [spinner()]),
          el("div", { class: "status-text", text: "正在启动更新助手并重启…" }),
        ]),
      );
    }
    if (state.applyError) {
      this.selfResultEl.appendChild(
        el("div", { class: "status-line", attrs: { "data-tone": "err" } }, [
          el("span", { class: "status-icon" }, [icon("error")]),
          el("div", { class: "status-text", text: `安装更新失败：${state.applyError}` }),
        ]),
      );
    }
    if (state.applied) {
      const a = state.applied;
      this.selfResultEl.appendChild(
        el("div", { class: "status-line", attrs: { "data-tone": "ok" } }, [
          el("span", { class: "status-icon" }, [icon("check")]),
          el("div", { class: "status-text" }, [
            el("div", { text: "正在重启… 本应用即将退出，更新助手会替换程序本体并自动重新打开 FreshPC。" }),
            el("div", { class: "status-sub", text: a.message }),
            el("div", { class: "status-sub", text: `替换：${a.sourceExe} → ${a.targetExe}` }),
            el("div", { class: "status-sub", text: `日志：${a.logPath}` }),
          ]),
        ]),
      );
    }
  }
}
