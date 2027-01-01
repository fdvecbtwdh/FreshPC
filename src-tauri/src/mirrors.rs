//! `mirrors.json`：镜像与仓库地址配置（结构照 SteamLAN manager/mirrors.json：
//! `prefix_mirrors` / `raw_cdns` / `gitlab`）。
//!
//! - 仓库里的 `mirrors.json` 是源；客户端可拉 main 上最新版（`refresh`），
//!   失败保留本地缓存（`%APPDATA%\FreshPC\mirrors.json`），再失败用 exe 内置的默认值。
//! - 前缀镜像在运行时拼：`<mirror>/<完整 GitHub URL>`，不在数据里列举 N×M 组合。

use crate::net;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Duration;

fn default_true() -> bool {
    true
}
fn default_schema_version() -> u32 {
    1
}
fn default_priority() -> u32 {
    100
}
fn default_branch() -> String {
    "main".to_string()
}
fn default_owner() -> String {
    "fdvecbtwdh".to_string()
}
fn default_repo() -> String {
    "FreshPC".to_string()
}
fn default_range_bytes() -> u64 {
    262144
}
fn default_range_header() -> String {
    "bytes=0-262143".to_string()
}
fn default_window_ms() -> u64 {
    3000
}
fn default_min_speed() -> u64 {
    102400
}
fn default_consecutive_low() -> u32 {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoInfo {
    #[serde(default = "default_owner")]
    pub owner: String,
    #[serde(default = "default_repo")]
    pub name: String,
    #[serde(default = "default_branch")]
    pub branch: String,
    #[serde(rename = "appsIndexPath", default = "default_apps_index_path")]
    pub apps_index_path: String,
    #[serde(rename = "appsDir", default = "default_apps_dir")]
    pub apps_dir: String,
    #[serde(rename = "mirrorsPath", default = "default_mirrors_path")]
    pub mirrors_path: String,
}
fn default_apps_index_path() -> String {
    "apps/index.json".to_string()
}
fn default_apps_dir() -> String {
    "apps/".to_string()
}
fn default_mirrors_path() -> String {
    "mirrors.json".to_string()
}
impl Default for RepoInfo {
    fn default() -> Self {
        Self {
            owner: default_owner(),
            name: default_repo(),
            branch: default_branch(),
            apps_index_path: default_apps_index_path(),
            apps_dir: default_apps_dir(),
            mirrors_path: default_mirrors_path(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawCdn {
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(rename = "urlTemplate", default)]
    pub url_template: String,
    /// gh_proxy_prefix 类型时，被代理的目标 URL 模板（raw_cdns 用）。
    #[serde(rename = "targetTemplate", default)]
    pub target_template: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_priority")]
    pub priority: u32,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefixMirror {
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(rename = "urlTemplate", default)]
    pub url_template: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_priority")]
    pub priority: u32,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GitlabInfo {
    #[serde(default)]
    pub enabled: bool,
    #[serde(rename = "projectId", default)]
    pub project_id: Option<String>,
    #[serde(rename = "baseUrl", default)]
    pub base_url: Option<String>,
    #[serde(rename = "urlTemplate", default)]
    pub url_template: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfficialRepo {
    #[serde(default = "default_github_repo")]
    pub github: String,
    #[serde(rename = "releasesApi", default)]
    pub releases_api: String,
    #[serde(rename = "releasesLatestPage", default)]
    pub releases_latest_page: String,
}
fn default_github_repo() -> String {
    "fdvecbtwdh/FreshPC".to_string()
}
impl Default for OfficialRepo {
    fn default() -> Self {
        Self {
            github: default_github_repo(),
            releases_api: "https://api.github.com/repos/fdvecbtwdh/FreshPC/releases/latest"
                .to_string(),
            releases_latest_page: "https://github.com/fdvecbtwdh/FreshPC/releases/latest"
                .to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedTestConfig {
    #[serde(rename = "rangeBytes", default = "default_range_bytes")]
    pub range_bytes: u64,
    #[serde(rename = "rangeHeader", default = "default_range_header")]
    pub range_header: String,
    #[serde(rename = "windowMs", default = "default_window_ms")]
    pub window_ms: u64,
    #[serde(rename = "minSpeedBytesPerSec", default = "default_min_speed")]
    pub min_speed_bytes_per_sec: u64,
    #[serde(rename = "consecutiveLowWindows", default = "default_consecutive_low")]
    pub consecutive_low_windows: u32,
    #[serde(default)]
    pub note: String,
}
impl Default for SpeedTestConfig {
    fn default() -> Self {
        Self {
            range_bytes: default_range_bytes(),
            range_header: default_range_header(),
            window_ms: default_window_ms(),
            min_speed_bytes_per_sec: default_min_speed(),
            consecutive_low_windows: default_consecutive_low(),
            note: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorsConfig {
    #[serde(rename = "schemaVersion", default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub repo: RepoInfo,
    #[serde(default)]
    pub raw_cdns: Vec<RawCdn>,
    #[serde(default)]
    pub prefix_mirrors: Vec<PrefixMirror>,
    #[serde(default)]
    pub gitlab: GitlabInfo,
    #[serde(rename = "official_repo", default)]
    pub official_repo: OfficialRepo,
    #[serde(rename = "speedTest", default)]
    pub speed_test: SpeedTestConfig,
}

impl Default for MirrorsConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            updated_at: String::new(),
            note: String::new(),
            repo: RepoInfo::default(),
            raw_cdns: Vec::new(),
            prefix_mirrors: Vec::new(),
            gitlab: GitlabInfo::default(),
            official_repo: OfficialRepo::default(),
            speed_test: SpeedTestConfig::default(),
        }
    }
}

/// exe 内置的默认配置（编译时从仓库根的 mirrors.json 拷进 OUT_DIR）。
pub fn embedded() -> MirrorsConfig {
    static EMBEDDED: OnceLock<MirrorsConfig> = OnceLock::new();
    EMBEDDED
        .get_or_init(|| {
            serde_json::from_str::<MirrorsConfig>(include_str!(concat!(
                env!("OUT_DIR"),
                "/bundled_mirrors.json"
            )))
            .unwrap_or_default()
        })
        .clone()
}

/// 读本地缓存；缓存缺失/损坏时用内置默认值。
pub fn load() -> MirrorsConfig {
    if let Some(cfg) = paths::read_json::<MirrorsConfig>(&paths::mirrors_cache_path()) {
        if !cfg.raw_cdns.is_empty() || !cfg.prefix_mirrors.is_empty() {
            return cfg;
        }
    }
    embedded()
}

pub fn save(cfg: &MirrorsConfig) -> Result<(), String> {
    paths::write_json(&paths::mirrors_cache_path(), cfg)
}

/// 简单模板替换：`{KEY}` -> value。
pub fn expand_template(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{}}}", k), v);
    }
    out
}

pub fn enabled_raw_cdns(cfg: &MirrorsConfig) -> Vec<&RawCdn> {
    let mut v: Vec<&RawCdn> = cfg.raw_cdns.iter().filter(|c| c.enabled).collect();
    v.sort_by_key(|c| c.priority);
    v
}

pub fn enabled_prefix_mirrors(cfg: &MirrorsConfig) -> Vec<&PrefixMirror> {
    let mut v: Vec<&PrefixMirror> = cfg.prefix_mirrors.iter().filter(|m| m.enabled).collect();
    v.sort_by_key(|m| m.priority);
    v
}

/// 仓库文件（如 `apps/index.json`）的候选地址，按优先级排列：raw.githubusercontent 优先，
/// 失败/慢再走 jsDelivr、gh-proxy 前缀。
pub fn raw_url_candidates(cfg: &MirrorsConfig, path: &str) -> Vec<(String, String)> {
    let clean = path.trim_start_matches('/');
    let vars = [
        ("OWNER", cfg.repo.owner.as_str()),
        ("REPO", cfg.repo.name.as_str()),
        ("BRANCH", cfg.repo.branch.as_str()),
        ("PATH", clean),
    ];
    let mut out = Vec::new();
    for cdn in enabled_raw_cdns(cfg) {
        let url = if cdn.url_template.contains("{URL}") {
            let target_tpl = cdn
                .target_template
                .clone()
                .unwrap_or_else(|| "https://raw.githubusercontent.com/{OWNER}/{REPO}/{BRANCH}/{PATH}".to_string());
            let target = expand_template(&target_tpl, &vars);
            cdn.url_template.replace("{URL}", &target)
        } else {
            expand_template(&cdn.url_template, &vars)
        };
        out.push((cdn.id.clone(), url));
    }
    out
}

/// 对任意 GitHub URL 生成前缀镜像变体：`<mirror.urlTemplate 替换 {URL}>`。
pub fn prefix_variants(cfg: &MirrorsConfig, url: &str) -> Vec<(String, String)> {
    enabled_prefix_mirrors(cfg)
        .into_iter()
        .filter(|m| !m.url_template.is_empty() && m.url_template.contains("{URL}"))
        .map(|m| (m.id.clone(), m.url_template.replace("{URL}", url)))
        .collect()
}

pub fn is_github_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.starts_with("https://github.com/")
        || u.starts_with("http://github.com/")
        || u.starts_with("https://raw.githubusercontent.com/")
        || u.starts_with("https://api.github.com/")
}

/// 从仓库 main 拉 `path`：raw CDN 优先，失败逐个回退镜像。
pub async fn fetch_repo_text(path: &str) -> Result<(String, String), String> {
    let cfg = load();
    let mut errors: Vec<String> = Vec::new();
    for (id, url) in raw_url_candidates(&cfg, path) {
        match net::get_text(&url, net::META_TIMEOUT).await {
            Ok(text) => return Ok((text, format!("{} ({})", id, url))),
            Err(e) => errors.push(format!("{}: {}", id, e)),
        }
    }
    Err(format!("拉取 {} 失败：{}", path, errors.join(" | ")))
}

/// 抓一个 URL（GitHub 的话带前缀镜像回退），用于 resolver 的元数据。
pub async fn fetch_url_text(url: &str, timeout: Duration) -> Result<(String, String), String> {
    let cfg = load();
    let mut candidates: Vec<(String, String)> = vec![("direct".to_string(), url.to_string())];
    if is_github_url(url) {
        for (mid, murl) in prefix_variants(&cfg, url) {
            candidates.push((mid, murl));
        }
    }
    let mut errors: Vec<String> = Vec::new();
    for (id, u) in candidates {
        match net::get_text(&u, timeout).await {
            Ok(text) => return Ok((text, format!("{} ({})", id, u))),
            Err(e) => errors.push(format!("{}: {}", id, e)),
        }
    }
    Err(format!("抓取 {} 失败：{}", url, errors.join(" | ")))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorRefreshResult {
    pub updated: bool,
    pub raw_cdn_count: usize,
    pub prefix_mirror_count: usize,
    pub updated_at: String,
    pub via: Option<String>,
    pub error: Option<String>,
}

/// 拉 main 上最新的 `mirrors.json`。失败保留旧缓存并返回 error。
/// 用进程内互斥锁串行化（启动后台刷新与手动刷新可能并发）。
pub async fn refresh() -> MirrorRefreshResult {
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = LOCK.lock().await;
    match fetch_repo_text("mirrors.json").await {
        Ok((text, via)) => match serde_json::from_str::<MirrorsConfig>(&text) {
            Ok(cfg) => {
                if cfg.raw_cdns.is_empty() && cfg.prefix_mirrors.is_empty() {
                    return MirrorRefreshResult {
                        updated: false,
                        raw_cdn_count: load().raw_cdns.len(),
                        prefix_mirror_count: load().prefix_mirrors.len(),
                        updated_at: load().updated_at,
                        via: Some(via),
                        error: Some("远端 mirrors.json 为空配置，已忽略".to_string()),
                    };
                }
                let save_res = save(&cfg);
                MirrorRefreshResult {
                    updated: save_res.is_ok(),
                    raw_cdn_count: cfg.raw_cdns.len(),
                    prefix_mirror_count: cfg.prefix_mirrors.len(),
                    updated_at: cfg.updated_at.clone(),
                    via: Some(via),
                    error: save_res.err(),
                }
            }
            Err(e) => {
                let cur = load();
                MirrorRefreshResult {
                    updated: false,
                    raw_cdn_count: cur.raw_cdns.len(),
                    prefix_mirror_count: cur.prefix_mirrors.len(),
                    updated_at: cur.updated_at,
                    via: Some(via),
                    error: Some(format!("解析远端 mirrors.json 失败: {}", e)),
                }
            }
        },
        Err(e) => {
            let cur = load();
            MirrorRefreshResult {
                updated: false,
                raw_cdn_count: cur.raw_cdns.len(),
                prefix_mirror_count: cur.prefix_mirrors.len(),
                updated_at: cur.updated_at,
                via: None,
                error: Some(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_mirrors_has_expected_shape() {
        let cfg = embedded();
        assert!(!cfg.raw_cdns.is_empty(), "raw_cdns 不能为空");
        assert!(!cfg.prefix_mirrors.is_empty(), "prefix_mirrors 不能为空");
        assert_eq!(cfg.repo.owner, "fdvecbtwdh");
        assert_eq!(cfg.repo.name, "FreshPC");
        assert_eq!(cfg.repo.branch, "main");
        let first = enabled_raw_cdns(&cfg)[0].id.clone();
        assert_eq!(first, "raw-github", "raw.githubusercontent 应排最前");
        assert_eq!(cfg.speed_test.range_bytes, 262144);
        assert_eq!(cfg.speed_test.min_speed_bytes_per_sec, 102400);
        assert_eq!(cfg.speed_test.consecutive_low_windows, 2);
    }

    #[test]
    fn raw_url_candidates_cover_all_mirrors() {
        let cfg = embedded();
        let urls = raw_url_candidates(&cfg, "apps/index.json");
        assert!(urls.len() >= 3);
        assert_eq!(
            urls[0].1,
            "https://raw.githubusercontent.com/fdvecbtwdh/FreshPC/main/apps/index.json"
        );
        assert!(urls
            .iter()
            .any(|(_, u)| u == "https://cdn.jsdelivr.net/gh/fdvecbtwdh/FreshPC@main/apps/index.json"));
        assert!(urls.iter().any(|(_, u)| u
            == "https://gh-proxy.com/https://raw.githubusercontent.com/fdvecbtwdh/FreshPC/main/apps/index.json"));
    }

    #[test]
    fn prefix_variants_wrap_github_urls() {
        let cfg = embedded();
        let v = prefix_variants(
            &cfg,
            "https://github.com/mihomo-party-org/clash-party/releases/download/v2.0.6/x.exe",
        );
        assert!(!v.is_empty());
        assert!(v[0].1.starts_with("https://gh-proxy.com/https://github.com/"));
        assert!(is_github_url("https://api.github.com/repos/a/b/releases/latest"));
        assert!(!is_github_url("https://cdn.akamai.steamstatic.com/x.exe"));
    }
}
