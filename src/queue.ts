// 安装队列：对选中的每个 app 串行执行 resolve_sources → download_app → install_app，
// 监听 download://progress 更新进度卡片；失败标红并支持单项重试。

import { invoke } from "@tauri-apps/api/core";
import {
  clear,
  el,
  errText,
  formatBytes,
  formatSpeed,
  icon,
  installerLabel,
} from "./dom";
import type {
  DownloadProgress,
  DownloadResult,
  InstallResult,
  ResolvedSources,
} from "./types";

export type QueueStatus =
  | "queued"
  | "resolving"
  | "downloading"
  | "installing"
  | "done"
  | "manual"
  | "error";

export interface QueueItem {
  appId: string;
  name: string;
  installerType: string;
  status: QueueStatus;
  progress: DownloadProgress | null;
  candidateCount: number | null;
  resolvedVersion: string | null;
  resolveSupported: boolean | null;
  resolveNote: string | null;
  download: DownloadResult | null;
  install: InstallResult | null;
  error: string | null;
}

interface ItemView {
  root: HTMLElement;
  update(): void;
}

export interface QueueHost {
  appInfo(id: string): { name: string; installerType: string };
  /** 队列 running 状态变化（用于禁用「安装所选」/重试按钮等）。 */
  onRunningChange(running: boolean): void;
  /** 队列条目集合变化（增删）或状态变化，用于刷新「清除已完成」等外围控件。 */
  onItemsChange(): void;
}

type Tone = "neutral" | "accent" | "ok" | "warn" | "err";

const STATUS_META: Record<QueueStatus, { label: string; tone: Tone; icon: string }> = {
  queued: { label: "等待中", tone: "neutral", icon: "apps" },
  resolving: { label: "解析下载源", tone: "accent", icon: "search" },
  downloading: { label: "下载中", tone: "accent", icon: "download" },
  installing: { label: "安装中", tone: "accent", icon: "play" },
  done: { label: "已安装", tone: "ok", icon: "check" },
  manual: { label: "需手动安装", tone: "warn", icon: "warning" },
  error: { label: "失败", tone: "err", icon: "error" },
};

const STAGE_LABEL: Record<string, string> = {
  probing: "测速选源中…",
  downloading: "下载中",
  switching: "速度过低，切换下一个源…",
  verifying: "校验 sha256…",
  done: "下载完成",
  error: "下载出错",
};

const ATTEMPT_LABEL: Record<string, string> = {
  ok: "成功",
  http_error: "HTTP 错误",
  network_error: "网络错误",
  timeout: "超时",
  low_speed: "速度过低",
  sha256_mismatch: "sha256 不匹配",
  io_error: "写入失败",
};

function clampPercent(n: number): number {
  if (!isFinite(n)) return 0;
  return Math.max(0, Math.min(100, n));
}

function setIcon(host: HTMLElement, name: string): void {
  clear(host);
  host.appendChild(icon(name));
}

export class QueueController {
  readonly items = new Map<string, QueueItem>();
  private views = new Map<string, ItemView>();
  private _running = false;

  constructor(
    private readonly root: HTMLElement,
    private readonly host: QueueHost,
  ) {}

  get running(): boolean {
    return this._running;
  }

  get hasFinished(): boolean {
    for (const item of this.items.values()) {
      if (item.status === "done" || item.status === "manual") return true;
    }
    return false;
  }

  /** 批量安装（串行）。已在队列里的条目会被重置后重新执行。 */
  async start(ids: string[]): Promise<void> {
    if (this._running || ids.length === 0) return;
    this.setRunning(true);
    const batch: QueueItem[] = [];
    try {
      for (const id of ids) {
        let item = this.items.get(id);
        if (!item) {
          const info = this.host.appInfo(id);
          item = this.newItem(id, info.name, info.installerType);
          this.items.set(id, item);
        }
        batch.push(item);
      }
      // 先把这批条目重置成 queued：否则重装一个已完成（done）的 app 时，
      // host 在第一次 onItemsChange 里看到的还是旧的 done 状态，会漏掉「安装完成 → 重新检测」。
      for (const item of batch) this.resetItem(item);
      this.syncViews();
      this.host.onItemsChange();
      for (const item of batch) {
        if (!this.items.has(item.appId)) continue;
        await this.runItem(item);
        this.host.onItemsChange();
      }
    } finally {
      this.setRunning(false);
      this.host.onItemsChange();
    }
  }

  /** 单项重试（失败后）。 */
  async retry(appId: string): Promise<void> {
    if (this._running) return;
    const item = this.items.get(appId);
    if (!item) return;
    this.setRunning(true);
    try {
      // 把该项移到队尾再跑，避免看起来像还在旧位置卡住；保持其它条目顺序。
      this.items.delete(appId);
      this.items.set(appId, item);
      this.syncViews();
      await this.runItem(item);
    } finally {
      this.setRunning(false);
      this.host.onItemsChange();
    }
  }

  clearFinished(): void {
    for (const [id, item] of [...this.items]) {
      if (item.status === "done" || item.status === "manual") this.items.delete(id);
    }
    this.syncViews();
    this.host.onItemsChange();
  }

  /** 收到 download://progress 事件。 */
  handleProgress(p: DownloadProgress): void {
    const item = this.items.get(p.appId);
    if (!item) return;
    // 只在「下载中」阶段接受进度；下载 Promise 结束后（installing/done/error）的残留事件忽略。
    if (item.status !== "downloading") return;
    item.progress = p;
    this.views.get(p.appId)?.update();
  }

  private newItem(appId: string, name: string, installerType: string): QueueItem {
    return {
      appId,
      name,
      installerType,
      status: "queued",
      progress: null,
      candidateCount: null,
      resolvedVersion: null,
      resolveSupported: null,
      resolveNote: null,
      download: null,
      install: null,
      error: null,
    };
  }

  private resetItem(item: QueueItem): void {
    item.status = "queued";
    item.progress = null;
    item.candidateCount = null;
    item.resolvedVersion = null;
    item.resolveSupported = null;
    item.resolveNote = null;
    item.download = null;
    item.install = null;
    item.error = null;
  }

  private async runItem(item: QueueItem): Promise<void> {
    const touch = (): void => {
      this.views.get(item.appId)?.update();
    };

    this.resetItem(item);
    item.status = "resolving";
    touch();

    try {
      const resolved = await invoke<ResolvedSources>("resolve_sources", { id: item.appId });
      item.candidateCount = resolved.candidates.length;
      item.resolvedVersion = resolved.version;
      item.resolveSupported = resolved.supported;
      item.resolveNote =
        resolved.note ??
        (resolved.supported ? null : "该程序尚不支持自动解析最新版，将使用清单里记录的下载源。");
    } catch (e) {
      item.resolveNote = `解析候选源失败：${errText(e)}`;
    }
    touch();

    item.status = "downloading";
    item.error = null;
    touch();

    let dl: DownloadResult;
    try {
      dl = await invoke<DownloadResult>("download_app", { id: item.appId });
    } catch (e) {
      item.status = "error";
      item.error = `下载失败：${errText(e)}`;
      touch();
      return;
    }
    item.download = dl;
    item.progress = null;
    item.status = "installing";
    touch();

    let inst: InstallResult;
    try {
      inst = await invoke<InstallResult>("install_app", { id: item.appId });
    } catch (e) {
      item.status = "error";
      item.error = `安装失败：${errText(e)}`;
      touch();
      return;
    }
    item.install = inst;
    if (inst.status === "installed") {
      item.status = "done";
    } else if (inst.status === "manual") {
      item.status = "manual";
    } else {
      item.status = "error";
      item.error = inst.message || `安装失败（status=${inst.status}）`;
    }
    touch();
  }

  private setRunning(running: boolean): void {
    this._running = running;
    this.host.onRunningChange(running);
    for (const view of this.views.values()) view.update();
  }

  /** 让 views 与 items 一一对应（新增/删除 DOM），并刷新全部内容。 */
  private syncViews(): void {
    for (const [id, view] of [...this.views]) {
      if (!this.items.has(id)) {
        view.root.remove();
        this.views.delete(id);
      }
    }
    for (const [id, item] of this.items) {
      let view = this.views.get(id);
      if (!view) {
        view = this.createView(item);
        this.views.set(id, view);
        this.root.appendChild(view.root);
      }
      view.update();
    }
    // 保持 DOM 顺序与 Map 顺序一致（重试会改变顺序）
    for (const item of this.items.values()) {
      const view = this.views.get(item.appId);
      if (view) this.root.appendChild(view.root);
    }
  }

  private createView(item: QueueItem): ItemView {
    const controller = this;
    const iconHost = el("span", { class: "queue-icon" });
    const nameEl = el("div", { class: "queue-name" });
    const subEl = el("div", { class: "queue-sub" });
    const badgeEl = el("span", { class: "badge queue-badge" });
    const retryBtn = el(
      "button",
      { class: "btn subtle small", attrs: { type: "button" }, title: "重新下载并安装该程序" },
      [icon("refresh"), "重试"],
    );
    retryBtn.addEventListener("click", () => {
      void controller.retry(item.appId);
    });
    const head = el("div", { class: "queue-head" }, [
      iconHost,
      el("div", { class: "queue-titles" }, [nameEl, subEl]),
      el("div", { class: "queue-actions" }, [badgeEl, retryBtn]),
    ]);

    const fill = el("div", { class: "progress-fill" });
    const track = el("div", { class: "progress-track" }, [fill]);
    const stageEl = el("span", { class: "queue-stage" });
    const pctEl = el("span", { class: "queue-pct" });
    const metaEl = el("div", { class: "queue-meta" });
    const progressRow = el("div", { class: "queue-progress" }, [
      el("div", { class: "queue-progress-top" }, [stageEl, pctEl]),
      track,
      metaEl,
    ]);
    const detailEl = el("div", { class: "queue-detail" });
    const root = el("div", { class: "queue-card" }, [head, progressRow, detailEl]);

    const update = (): void => {
      const meta = STATUS_META[item.status];
      const p = item.progress;
      const lines: { text: string; tone: Tone }[] = [];

      let indeterminate = false;
      let width = 0;
      let pctText = "";
      let stageText = "";
      let metaText = "";
      let tone: Tone = meta.tone;

      if (item.status === "queued") {
        stageText = "排队中";
      } else if (item.status === "resolving") {
        indeterminate = true;
        stageText = "解析候选下载源…";
      } else if (item.status === "downloading") {
        stageText = p ? (STAGE_LABEL[p.stage] ?? meta.label) : "准备下载…";
        if (p) {
          if (p.stage === "probing" || (p.percent == null && !p.total)) {
            indeterminate = true;
          } else if (p.percent != null) {
            width = clampPercent(p.percent);
            pctText = `${width.toFixed(width < 10 ? 1 : 0)}%`;
          } else if (p.total && p.total > 0) {
            width = clampPercent((p.downloaded / p.total) * 100);
            pctText = `${width.toFixed(0)}%`;
          }
          const bits: string[] = [];
          if (p.sourceId) bits.push(`来源 ${p.sourceId}`);
          if (p.speedBps > 0) bits.push(formatSpeed(p.speedBps));
          if (p.downloaded > 0) {
            bits.push(
              p.total ? `${formatBytes(p.downloaded)} / ${formatBytes(p.total)}` : formatBytes(p.downloaded),
            );
          }
          metaText = bits.join(" · ");
          if (p.stage === "switching") {
            tone = "warn";
            if (p.message) lines.push({ text: p.message, tone: "warn" });
          } else if (p.stage === "error" && p.message) {
            lines.push({ text: p.message, tone: "err" });
          }
        }
      } else if (item.status === "installing") {
        indeterminate = true;
        stageText = "静默安装中…（提权时可能弹出 UAC 确认）";
        if (item.download) {
          metaText = `来源 ${item.download.sourceId} · ${item.download.fileName}（${formatBytes(item.download.sizeBytes)}）`;
        }
      } else if (item.status === "done") {
        width = 100;
        pctText = "100%";
        stageText = "安装完成";
        if (item.install) {
          metaText = `${item.install.installerType} · 退出码 ${item.install.exitCode ?? "—"}`;
        }
      } else if (item.status === "manual") {
        width = 100;
        stageText = "已下载，需要手动安装";
      } else if (item.status === "error") {
        tone = "err";
        stageText = "下载 / 安装失败";
        if (p) {
          if (p.percent != null) {
            width = clampPercent(p.percent);
            pctText = `${width.toFixed(0)}%`;
          } else if (p.total && p.total > 0) {
            width = clampPercent((p.downloaded / p.total) * 100);
            pctText = `${width.toFixed(0)}%`;
          }
          const bits: string[] = [];
          if (p.sourceId) bits.push(`来源 ${p.sourceId}`);
          if (p.speedBps > 0) bits.push(formatSpeed(p.speedBps));
          if (p.downloaded > 0) bits.push(formatBytes(p.downloaded));
          metaText = bits.join(" · ");
        } else if (item.download) {
          metaText = `来源 ${item.download.sourceId} · ${item.download.fileName}`;
        }
      }

      if (item.status === "error") {
        lines.push({ text: item.error ?? "未知错误", tone: "err" });
      }
      if (item.status === "manual") {
        if (item.install?.message) lines.push({ text: item.install.message, tone: "warn" });
        if (item.install?.filePath) lines.push({ text: `文件：${item.install.filePath}`, tone: "neutral" });
      }
      if (item.download && (item.status === "done" || item.status === "error")) {
        const d = item.download;
        if (item.status === "done") {
          const verified =
            d.verified === true
              ? "sha256 校验通过"
              : d.verified === false
                ? "sha256 不匹配"
                : "源未提供 sha256";
          lines.push({
            text: `${d.fileName}（${formatBytes(d.sizeBytes)}）· 来源 ${d.sourceId} · ${verified}`,
            tone: d.verified === false ? "warn" : "neutral",
          });
          if (d.attempts.length > 1) {
            lines.push({
              text:
                "尝试记录：" +
                d.attempts
                  .map((a) => `${a.sourceId}（${ATTEMPT_LABEL[a.outcome] ?? a.outcome}）`)
                  .join(" → "),
              tone: "neutral",
            });
          }
          if (item.install?.message) lines.push({ text: item.install.message, tone: "neutral" });
        } else {
          lines.push({
            text: `已缓存 ${d.fileName}（${formatBytes(d.sizeBytes)}）· 来源 ${d.sourceId}`,
            tone: "neutral",
          });
        }
      }
      if (
        item.resolveNote &&
        (item.status === "downloading" ||
          item.status === "error" ||
          item.status === "manual" ||
          item.status === "done")
      ) {
        lines.push({ text: item.resolveNote, tone: "neutral" });
      }

      // 应用状态到 DOM
      root.dataset.status = item.status;
      root.dataset.tone = tone;
      setIcon(iconHost, meta.icon);
      nameEl.textContent = item.name;

      const subBits: string[] = [];
      if (item.candidateCount != null) subBits.push(`候选源 ${item.candidateCount} 个`);
      if (item.resolvedVersion) subBits.push(`版本 ${item.resolvedVersion}`);
      subBits.push(installerLabel(item.installerType));
      subEl.textContent = subBits.join(" · ");

      badgeEl.textContent = meta.label;
      retryBtn.hidden = !(item.status === "error" && !controller._running);

      progressRow.hidden = item.status === "queued";
      progressRow.dataset.indeterminate = indeterminate ? "true" : "false";
      progressRow.dataset.tone = tone;
      fill.style.width = `${width}%`;
      stageEl.textContent = stageText;
      pctEl.textContent = pctText;
      metaEl.textContent = metaText;
      metaEl.hidden = !metaText;

      clear(detailEl);
      if (lines.length === 0) {
        detailEl.hidden = true;
      } else {
        detailEl.hidden = false;
        for (const line of lines) {
          detailEl.appendChild(
            el("div", { class: "queue-line", text: line.text, attrs: { "data-tone": line.tone } }),
          );
        }
      }
    };

    return { root, update };
  }
}
