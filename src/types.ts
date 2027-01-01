// 后端（src-tauri）命令与事件的 TypeScript 类型镜像。
// 字段名与 Rust 的 serde 序列化保持一致（见 docs/dev.md §12）。

export interface Settings {
  autoUpdateCatalog: boolean;
  pinnedSources: Record<string, string>;
}

export interface AppSummary {
  id: string;
  name: string;
  nameZh: string;
  userInput: string;
  wingetId: string | null;
  installerType: string;
  mirrorStrategy: string;
  backupRequired: boolean;
  rollingUrl: boolean;
  observedVersion: string | null;
  resolverKind: string | null;
  detailAvailable: boolean;
}

export interface CatalogList {
  source: string;
  updatedAt: string;
  apps: AppSummary[];
  missing: string[];
}

export interface FailedApp {
  id: string;
  error: string;
}

export interface RefreshResult {
  updated: boolean;
  appsCount: number;
  appsUpdated: number;
  keptCached: string[];
  failed: FailedApp[];
  indexUpdatedAt: string;
  via: string;
  durationMs: number;
}

export interface RawCdn {
  id: string;
  kind: string;
  urlTemplate: string;
  targetTemplate: string | null;
  enabled: boolean;
  priority: number;
  note: string;
}

export interface PrefixMirror {
  id: string;
  kind: string;
  urlTemplate: string;
  enabled: boolean;
  priority: number;
  note: string;
}

export interface RepoInfo {
  owner: string;
  name: string;
  branch: string;
  appsIndexPath: string;
  appsDir: string;
  mirrorsPath: string;
}

export interface GitlabInfo {
  enabled: boolean;
  projectId: string | null;
  baseUrl: string | null;
  urlTemplate: string | null;
  note: string;
}

export interface OfficialRepo {
  github: string;
  releasesApi: string;
  releasesLatestPage: string;
}

export interface SpeedTestConfig {
  rangeBytes: number;
  rangeHeader: string;
  windowMs: number;
  minSpeedBytesPerSec: number;
  consecutiveLowWindows: number;
  note: string;
}

export interface MirrorsConfig {
  schemaVersion: number;
  updatedAt: string;
  note: string;
  repo: RepoInfo;
  raw_cdns: RawCdn[];
  prefix_mirrors: PrefixMirror[];
  gitlab: GitlabInfo;
  official_repo: OfficialRepo;
  speedTest: SpeedTestConfig;
}

export interface MirrorRefreshResult {
  updated: boolean;
  rawCdnCount: number;
  prefixMirrorCount: number;
  updatedAt: string;
  via: string | null;
  error: string | null;
}

export interface CandidateSource {
  id: string;
  sourceId: string;
  mirrorId: string | null;
  url: string;
  kind: string;
  viaMirror: boolean;
  sha256: string | null;
  sizeBytes: number | null;
  priority: number;
}

export interface ResolvedSources {
  appId: string;
  appName: string;
  resolverKind: string;
  version: string | null;
  supported: boolean;
  note: string | null;
  candidates: CandidateSource[];
}

export interface DownloadProgress {
  appId: string;
  sourceId: string;
  url: string;
  stage: string;
  downloaded: number;
  total: number | null;
  speedBps: number;
  percent: number | null;
  message: string | null;
}

export interface DownloadAttempt {
  sourceId: string;
  url: string;
  outcome: string;
  bytes: number;
  speedBps: number;
  error: string | null;
  elapsedMs: number;
}

export interface DownloadResult {
  appId: string;
  appName: string;
  sourceId: string;
  url: string;
  filePath: string;
  fileName: string;
  sizeBytes: number;
  sha256: string;
  sha256Expected: string | null;
  verified: boolean | null;
  version: string | null;
  attempts: DownloadAttempt[];
  elapsedMs: number;
}

export interface InstallResult {
  appId: string;
  appName: string;
  installerType: string;
  filePath: string | null;
  status: string;
  exitCode: number | null;
  command: string | null;
  args: string[];
  message: string;
}

export interface ReleaseAsset {
  name: string;
  url: string;
  size: number | null;
  digest: string | null;
}

export interface SelfUpdateInfo {
  currentVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  releaseUrl: string | null;
  releaseName: string | null;
  publishedAt: string | null;
  notes: string | null;
  assets: ReleaseAsset[];
  checkedVia: string | null;
  errors: string[];
}

export interface SelfUpdateDownload {
  currentVersion: string;
  latestVersion: string;
  assetName: string;
  url: string;
  filePath: string;
  sizeBytes: number;
  sha256: string;
  sha256Expected: string | null;
  verified: boolean | null;
  todo: string;
}

export interface SelfUpdateProgress {
  stage: string;
  url: string;
  downloaded: number;
  total: number | null;
  speedBps: number;
  percent: number | null;
  message: string | null;
}
