//! 解析候选下载 URL：按 `apps/<id>.json` 的 `latest.resolver` 生成候选源列表。
//!
//! 已实现：`fixed` / `redirect` / `github_latest_asset` / `vendor_api`（sunlogin）/
//! `scrape_page`（radmin-vpn / pdfgear / audiorelay / nvidia-app）/
//! `winget_manifest`（epic-games）；`manual`（dragonkms）不产生候选，只给 note。
//!
//! 解析失败（网络错误 / 页面没匹配到 / API 限流等）时一律回退到清单里观测到的
//! `sources[]`，并在 `ResolvedSources.note` 里写明原因。
//!
//! 对 GitHub 源（kind=github_release 或镜像策略 ghProxyApplicable）会额外生成
//! `mirrors.json` 里的前缀镜像变体（`<mirror>/<完整 GitHub URL>`），不在数据里列举。

use crate::catalog::{AppDoc, SourceEntry};
use crate::mirrors::{self, MirrorsConfig};
use crate::net;
use regex_lite::Regex;
use serde::Serialize;
use std::cmp::Ordering;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateSource {
    /// 候选唯一 id：`<source id>` 或 `<source id>@<mirror id>`（设置里手动指定源用这个）。
    pub id: String,
    pub source_id: String,
    pub mirror_id: Option<String>,
    pub url: String,
    /// 来源类别：official / official_api / github_release / resolver / manual_netdisk ...
    pub kind: String,
    pub via_mirror: bool,
    pub sha256: Option<String>,
    pub size_bytes: Option<u64>,
    pub priority: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedSources {
    pub app_id: String,
    pub app_name: String,
    pub resolver_kind: String,
    /// 解析出的最新版本（没有则为清单观测版本）。
    pub version: Option<String>,
    /// resolver.kind 是否已实现。true 也可能因为网络/解析失败而回退到清单 sources，
    /// 此时 note 里写明原因；false 表示该 kind 本来就不自动解析（manual）。
    pub supported: bool,
    pub note: Option<String>,
    pub candidates: Vec<CandidateSource>,
}

pub fn supported_kind(kind: &str) -> bool {
    matches!(
        kind,
        "fixed"
            | "redirect"
            | "github_latest_asset"
            | "vendor_api"
            | "scrape_page"
            | "winget_manifest"
    )
}

fn is_github_release_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.starts_with("https://github.com/") || u.starts_with("http://github.com/")
}

fn mirrorable(app: &AppDoc, source: &SourceEntry, url: &str) -> bool {
    if !mirrors::is_github_url(url) {
        return false;
    }
    app.mirror.gh_proxy_applicable
        || source.kind == "github_release"
        || is_github_release_url(url)
}

fn expand_source_url(source: &SourceEntry, resolved_version: Option<&str>, observed: Option<&str>) -> String {
    let mut url = source.url.clone().unwrap_or_default();
    if let Some(tpl) = source.template.as_deref() {
        if tpl.contains("{VERSION}") {
            let v = resolved_version.or(observed);
            if let Some(v) = v {
                // 只在「源是版本化 URL」或「解析出了新版本」时用模板覆盖 url
                if source.versioned || resolved_version.is_some() {
                    let filled = tpl.replace("{VERSION}", v);
                    if !filled.contains('{') {
                        url = filled;
                    }
                }
            }
        } else if url.is_empty() && !tpl.contains('{') {
            url = tpl.to_string();
        }
    }
    url
}

fn push_unique(out: &mut Vec<CandidateSource>, cand: CandidateSource) {
    if cand.url.is_empty() {
        return;
    }
    if let Some(existing) = out.iter_mut().find(|c| c.url == cand.url) {
        if cand.priority < existing.priority {
            *existing = cand;
        }
        return;
    }
    out.push(cand);
}

fn add_with_mirrors(
    out: &mut Vec<CandidateSource>,
    cfg: &MirrorsConfig,
    app: &AppDoc,
    source: &SourceEntry,
    url: &str,
    kind: &str,
    base_priority: u32,
    sha256: Option<String>,
    size_bytes: Option<u64>,
) {
    if url.is_empty() {
        return;
    }
    push_unique(
        out,
        CandidateSource {
            id: source.id.clone(),
            source_id: source.id.clone(),
            mirror_id: None,
            url: url.to_string(),
            kind: kind.to_string(),
            via_mirror: false,
            sha256: sha256.clone(),
            size_bytes,
            priority: base_priority,
        },
    );
    if mirrorable(app, source, url) {
        for (i, (mirror_id, murl)) in mirrors::prefix_variants(cfg, url).into_iter().enumerate() {
            push_unique(
                out,
                CandidateSource {
                    id: format!("{}@{}", source.id, mirror_id),
                    source_id: source.id.clone(),
                    mirror_id: Some(mirror_id),
                    url: murl,
                    kind: kind.to_string(),
                    via_mirror: true,
                    sha256: sha256.clone(),
                    size_bytes,
                    priority: base_priority.saturating_add(i as u32 + 1),
                },
            );
        }
    }
}

fn add_resolver_candidate(
    out: &mut Vec<CandidateSource>,
    cfg: &MirrorsConfig,
    app: &AppDoc,
    resolver_kind: &str,
    url: &str,
    sha256: Option<&str>,
) {
    let source = SourceEntry {
        id: format!("resolver-{}", resolver_kind),
        kind: "official".to_string(),
        url: Some(url.to_string()),
        template: None,
        versioned: false,
        sha256: None,
        size_bytes: None,
        priority: 0,
        enabled: true,
    };
    add_with_mirrors(
        out,
        cfg,
        app,
        &source,
        url,
        "resolver",
        0,
        sha256.map(|s| s.to_string()),
        None,
    );
}

/// 异步解析（vendor_api / scrape_page / winget_manifest / github_latest_asset）的结果。
#[derive(Debug, Clone, Default)]
pub struct ResolvedLatest {
    pub version: Option<String>,
    /// 解析出的最新版直接下载 URL（优先于清单 sources）
    pub url: Option<String>,
    pub sha256: Option<String>,
    /// 解析过程说明（如「页面抓取失败，回退 winget manifest」）；失败时为错误信息
    pub note: Option<String>,
}

/// 同步部分：把 `app` + 已解析出的版本号组装成候选列表。`resolved_version` 为 None 时
/// 表示没解析到新版本，沿用清单里观测到的 sources。
pub fn build_candidates(
    app: &AppDoc,
    cfg: &MirrorsConfig,
    resolved_version: Option<&str>,
    extra_url: Option<&str>,
    resolver_note: Option<String>,
) -> ResolvedSources {
    build_candidates_ex(
        app,
        cfg,
        &ResolvedLatest {
            version: resolved_version.map(|s| s.to_string()),
            url: extra_url.map(|s| s.to_string()),
            sha256: None,
            note: resolver_note,
        },
    )
}

/// 同 `build_candidates`，但带上解析出的 sha256 与解析说明。
pub fn build_candidates_ex(
    app: &AppDoc,
    cfg: &MirrorsConfig,
    resolved: &ResolvedLatest,
) -> ResolvedSources {
    let resolved_version = resolved.version.as_deref();
    let kind = app.latest.resolver.kind.clone();
    let observed = app.latest.observed_version.clone();
    let supported = supported_kind(&kind);
    let effective_version = resolved_version
        .map(|s| s.to_string())
        .or_else(|| observed.clone());
    let version_is_observed = match (resolved_version, observed.as_deref()) {
        (None, _) => true,
        (Some(v), Some(o)) => v == o,
        (Some(_), None) => false,
    };

    let mut out: Vec<CandidateSource> = Vec::new();
    let mut note = resolved.note.clone();

    if kind == "manual" {
        note = Some(
            "resolver.kind=manual：没有可自动下载的直链，需人工下载后放到我们自己的 Release/GitLab 备份（见 apps/<id>.json 的 backup）。"
                .to_string(),
        );
    } else {
        // 清单里的 sources（按 priority）
        let mut sources: Vec<&SourceEntry> = app
            .sources
            .iter()
            .filter(|s| s.enabled)
            .filter(|s| s.kind != "manual_netdisk" && s.kind != "manual")
            .collect();
        sources.sort_by_key(|s| s.priority);

        for source in sources {
            let url = expand_source_url(source, resolved_version, observed.as_deref());
            if url.is_empty() {
                continue;
            }
            let sha = if source.versioned && !version_is_observed {
                None
            } else {
                source.sha256.clone()
            };
            let size = if source.versioned && !version_is_observed {
                None
            } else {
                source.size_bytes
            };
            add_with_mirrors(
                &mut out,
                cfg,
                app,
                source,
                &url,
                &source.kind,
                source.priority.max(1).saturating_mul(100),
                sha,
                size,
            );
        }

        // resolver 自身给出的入口（fixed / redirect）：如果 sources 已经枚举了同一个 URL
        // （清单里基本都会枚举），就不再重复添加，保留 source 的 sha256/size 元数据。
        if kind == "fixed" || kind == "redirect" {
            if let Some(url) = app.latest.resolver.url.as_deref() {
                if !out.iter().any(|c| c.url == url) {
                    add_resolver_candidate(&mut out, cfg, app, &kind, url, None);
                }
            }
        }
        // resolver 解析出的直接下载 URL（sources 模板覆盖不到、或解析到了更新版本时）
        if let Some(url) = resolved.url.as_deref() {
            if !out.iter().any(|c| c.url == url) {
                let rid = if kind == "github_latest_asset" {
                    "asset"
                } else {
                    kind.as_str()
                };
                add_resolver_candidate(&mut out, cfg, app, rid, url, resolved.sha256.as_deref());
            }
        }
    }

    if !supported && kind != "manual" && note.is_none() {
        note = Some(format!(
            "resolver.kind={} 尚未实现，先用清单里观测到的 sources（版本 {}）；这些版本化直链可能滞后于官方最新版。",
            kind,
            observed.clone().unwrap_or_else(|| "unknown".to_string())
        ));
    }
    if supported
        && resolved_version.is_none()
        && kind == "github_latest_asset"
        && resolved.url.is_none()
        && note.is_none()
    {
        note = Some("未能解析最新版本，沿用清单观测版本。".to_string());
    }

    out.sort_by_key(|c| c.priority);

    ResolvedSources {
        app_id: app.id.clone(),
        app_name: app.name_zh.clone(),
        resolver_kind: kind,
        version: effective_version,
        supported,
        note,
        candidates: out,
    }
}

// ---------- github_latest_asset ----------

#[derive(Debug, Clone)]
pub struct GithubLatest {
    pub version: String,
    pub asset_url: Option<String>,
}

fn yml_top_level_value(text: &str, key: &str) -> Option<String> {
    // 找 top-level（不缩进）的 `key: value`，取第一个非空值。
    for line in text.lines() {
        if line.starts_with(|c: char| c == ' ' || c == '\t') {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        if k.trim() != key {
            continue;
        }
        let v = v.trim().trim_matches(['\'', '"']).trim();
        if !v.is_empty() {
            return Some(v.to_string());
        }
    }
    None
}

pub fn parse_latest_yml_version(text: &str) -> Option<String> {
    yml_top_level_value(text, "version")
}

pub fn parse_latest_yml_path(text: &str) -> Option<String> {
    yml_top_level_value(text, "path")
}

/// 在 assetPattern 里填 {VERSION}；填不了的占位符保留。
pub fn fill_asset_pattern(pattern: &str, version: &str) -> String {
    pattern.replace("{VERSION}", version)
}

fn strip_v(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

/// 解析 `github_latest_asset`：返回最新版本 + （可选）直接资产 URL。
/// 支持两种写法（清单里实际用到的）：
/// - `resolver.url` = `.../releases/latest/download/latest.yml`（electron-builder 的 latest.yml）
/// - `resolver.url` = `https://api.github.com/repos/<o>/<r>/releases/latest`
pub async fn resolve_github_latest(app: &AppDoc) -> Result<GithubLatest, String> {
    let url = app
        .latest
        .resolver
        .url
        .clone()
        .ok_or_else(|| "resolver.url 为空".to_string())?;
    let lower = url.to_ascii_lowercase();

    if lower.contains("api.github.com") {
        let (text, _via) = mirrors::fetch_url_text(&url, net::API_TIMEOUT).await?;
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("GitHub API JSON 解析失败: {}", e))?;
        let tag = json
            .get("tag_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "GitHub API 响应里没有 tag_name".to_string())?;
        let version = strip_v(tag);
        let mut asset_url = None;
        if let Some(pattern) = app.latest.resolver.asset_pattern.as_deref() {
            let want = fill_asset_pattern(pattern, &version);
            if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
                for a in assets {
                    let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if name.eq_ignore_ascii_case(&want) {
                        asset_url = a
                            .get("browser_download_url")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        break;
                    }
                }
            }
        }
        return Ok(GithubLatest { version, asset_url });
    }

    if lower.ends_with(".yml") || lower.ends_with(".yaml") {
        let (text, _via) = mirrors::fetch_url_text(&url, net::META_TIMEOUT).await?;
        let version = parse_latest_yml_version(&text)
            .ok_or_else(|| "latest.yml 里找不到 version 字段".to_string())?;
        let version = strip_v(&version);
        let asset_url = parse_latest_yml_path(&text).map(|file| {
            let base = url.trim_end_matches("latest.yml").trim_end_matches("latest.yaml");
            let base = base.trim_end_matches('/');
            let _ = base;
            url.rsplit_once('/')
                .map(|(dir, _)| format!("{}/{}", dir, file))
                .unwrap_or_else(|| file.clone())
        });
        return Ok(GithubLatest { version, asset_url });
    }

    // 其它写法：先当文本抓，尝试 latest.yml 的 version；再当 JSON 抓 tag_name。
    let (text, _via) = mirrors::fetch_url_text(&url, net::META_TIMEOUT).await?;
    if let Some(v) = parse_latest_yml_version(&text) {
        return Ok(GithubLatest {
            version: strip_v(&v),
            asset_url: None,
        });
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(tag) = json.get("tag_name").and_then(|v| v.as_str()) {
            return Ok(GithubLatest {
                version: strip_v(tag),
                asset_url: None,
            });
        }
    }
    Err(format!("无法从 {} 解析最新版本", url))
}

// ---------- vendor_api ----------

/// 按 JSON 字段名取值（支持 `a.b` 点号路径；值是字符串或数字都行）。
fn json_field_value(json: &serde_json::Value, field: &str) -> Option<String> {
    let mut cur = json;
    for part in field.split('.') {
        cur = cur.get(part)?;
    }
    match cur {
        serde_json::Value::String(s) => {
            let t = s.trim().to_string();
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// 先按原样查，找不到再对顶层 key 做一次大小写不敏感匹配。
fn json_field_value_ci(json: &serde_json::Value, field: &str) -> Option<String> {
    if let Some(v) = json_field_value(json, field) {
        return Some(v);
    }
    if let serde_json::Value::Object(map) = json {
        let want = field.to_ascii_lowercase();
        for (k, v) in map {
            if k.to_ascii_lowercase() == want {
                match v {
                    serde_json::Value::String(s) => {
                        let t = s.trim().to_string();
                        if !t.is_empty() {
                            return Some(t);
                        }
                    }
                    serde_json::Value::Number(n) => return Some(n.to_string()),
                    _ => {}
                }
            }
        }
    }
    None
}

/// 解析 `vendor_api` 返回的 JSON：`json_field` 是下载直链，`version_field` 是版本号。
pub fn parse_vendor_api_json(
    text: &str,
    json_field: &str,
    version_field: &str,
) -> Result<(String, Option<String>), String> {
    let json: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("vendor_api JSON 解析失败: {}", e))?;
    let url = json_field_value_ci(&json, json_field)
        .ok_or_else(|| format!("vendor_api 响应里没有字段 {}", json_field))?;
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!(
            "vendor_api 字段 {} 不是 http(s) 直链: {}",
            json_field, url
        ));
    }
    let version = if version_field.trim().is_empty() {
        None
    } else {
        json_field_value_ci(&json, version_field)
    };
    Ok((url, version))
}

async fn resolve_vendor_api(app: &AppDoc) -> Result<ResolvedLatest, String> {
    let resolver = &app.latest.resolver;
    let url = resolver
        .url
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "vendor_api 缺少 resolver.url".to_string())?;
    let json_field = resolver
        .json_field
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "downloadurl".to_string());
    let version_field = resolver
        .version_field
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "versionno".to_string());
    let (text, _via) = mirrors::fetch_url_text(&url, net::API_TIMEOUT)
        .await
        .map_err(|e| format!("vendor_api 抓取失败: {}", e))?;
    let (dl_url, version) = parse_vendor_api_json(&text, &json_field, &version_field)?;
    Ok(ResolvedLatest {
        version,
        url: Some(dl_url),
        sha256: None,
        note: None,
    })
}

// ---------- scrape_page ----------

#[derive(Debug, Clone, PartialEq)]
pub struct ScrapeMatch {
    pub url: String,
    pub version: Option<String>,
}

/// HTML 里常见的转义（JSON 里的 `\/`、属性里的 `&amp;`）先还原，再跑 `resolver.match`。
fn normalize_html_for_match(html: &str) -> String {
    html.replace("\\/", "/").replace("&amp;", "&")
}

/// 用 `resolver.match` 正则在一段文本里抽第一个匹配：
/// 整段匹配 = 最新版直链；第一个非空捕获组 = 版本号（没有捕获组时为 None）。
pub fn extract_scrape_match(text: &str, pattern: &str) -> Result<Option<ScrapeMatch>, String> {
    let re = Regex::new(pattern).map_err(|e| format!("resolver.match 正则无效: {}", e))?;
    let normalized = normalize_html_for_match(text);
    let Some(caps) = re.captures(&normalized) else {
        return Ok(None);
    };
    let Some(full) = caps.get(0) else {
        return Ok(None);
    };
    let url = full.as_str().trim().trim_matches(['\'', '"']).to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("resolver.match 匹配到的不是 http(s) 直链: {}", url));
    }
    let mut version = None;
    for i in 1..caps.len() {
        if let Some(m) = caps.get(i) {
            let v = m.as_str().trim().trim_start_matches(['v', 'V']);
            if !v.is_empty() {
                version = Some(v.to_string());
                break;
            }
        }
    }
    Ok(Some(ScrapeMatch { url, version }))
}

/// 抓取页面的候选地址：resolver.url → 下载页 → 官网；NVIDIA 中英文下载页互相回退。
fn scrape_page_urls(app: &AppDoc) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    let mut push = |u: &str| {
        let t = u.trim();
        if !t.is_empty() && !urls.iter().any(|x| x == t) {
            urls.push(t.to_string());
        }
    };
    let resolver_url = app.latest.resolver.url.clone().unwrap_or_default();
    push(&resolver_url);
    push(&app.download_page);
    push(&app.official_site);
    let nvidia = resolver_url.contains("nvidia.cn")
        || resolver_url.contains("nvidia.com")
        || app.download_page.contains("nvidia.cn")
        || app.download_page.contains("nvidia.com")
        || app.official_site.contains("nvidia.cn")
        || app.official_site.contains("nvidia.com");
    if nvidia {
        push("https://www.nvidia.cn/software/nvidia-app/");
        push("https://www.nvidia.com/en-us/software/nvidia-app/");
    }
    urls
}

async fn resolve_scrape_page(app: &AppDoc) -> Result<ResolvedLatest, String> {
    let pattern = app
        .latest
        .resolver
        .r#match
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "scrape_page 缺少 resolver.match".to_string())?;
    // 提前校验正则，别等抓完页面才报格式错
    Regex::new(&pattern).map_err(|e| format!("resolver.match 正则无效: {}", e))?;

    let mut errors: Vec<String> = Vec::new();
    for page in scrape_page_urls(app) {
        match mirrors::fetch_url_text(&page, net::META_TIMEOUT).await {
            Ok((html, via)) => match extract_scrape_match(&html, &pattern) {
                Ok(Some(found)) => {
                    return Ok(ResolvedLatest {
                        version: found.version,
                        url: Some(found.url),
                        sha256: None,
                        note: None,
                    });
                }
                Ok(None) => {
                    errors.push(format!("{}: 页面里没匹配到 resolver.match（via {}）", page, via))
                }
                Err(e) => errors.push(format!("{}: {}", page, e)),
            },
            Err(e) => errors.push(e),
        }
    }

    // 页面抓不到 / 没匹配到：有 wingetId 的 app 回退读 winget manifest
    if let Some(winget_id) = app.winget_id.clone().filter(|s| !s.trim().is_empty()) {
        match resolve_winget_manifest(app, Some(&winget_id)).await {
            Ok(mut resolved) => {
                resolved.note = Some(format!(
                    "页面抓取失败，已回退 winget manifest（{}）：{}",
                    winget_id,
                    errors.join(" | ")
                ));
                return Ok(resolved);
            }
            Err(e) => errors.push(format!("winget manifest 回退（{}）也失败: {}", winget_id, e)),
        }
    }
    Err(errors.join(" | "))
}

// ---------- winget_manifest ----------

/// `Publisher.Package` → `manifests/<首字母小写>/<Publisher>/<Package>`。
pub fn winget_manifest_dir(winget_id: &str) -> Result<String, String> {
    let id = winget_id.trim();
    let (publisher, package) = id
        .split_once('.')
        .ok_or_else(|| format!("wingetId 格式不对（应为 Publisher.Package）: {}", id))?;
    if publisher.is_empty() || package.is_empty() {
        return Err(format!("wingetId 格式不对（应为 Publisher.Package）: {}", id));
    }
    let safe = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    };
    if !safe(publisher) || !safe(package) {
        return Err(format!("wingetId 含有不合法字符: {}", id));
    }
    let first = publisher
        .chars()
        .next()
        .map(|c| c.to_ascii_lowercase())
        .unwrap_or('a');
    if !first.is_ascii_alphanumeric() {
        return Err(format!("wingetId Publisher 首字符不合法: {}", id));
    }
    Ok(format!("manifests/{}/{}/{}", first, publisher, package))
}

/// 版本号比较（按数字段；数字相同再按字符串兜底）。
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn nums(v: &str) -> Vec<u64> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split(|c: char| !c.is_ascii_alphanumeric())
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
            })
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    }
    let (na, nb) = (nums(a), nums(b));
    let n = na.len().max(nb.len());
    for i in 0..n {
        let x = na.get(i).copied().unwrap_or(0);
        let y = nb.get(i).copied().unwrap_or(0);
        if x != y {
            return x.cmp(&y);
        }
    }
    a.cmp(b)
}

/// 解析 GitHub `contents` API 返回的版本目录列表（只收目录名）。
pub fn parse_winget_versions_api(json_text: &str) -> Result<Vec<String>, String> {
    let json: serde_json::Value = serde_json::from_str(json_text)
        .map_err(|e| format!("GitHub contents JSON 解析失败: {}", e))?;
    let arr = json
        .as_array()
        .ok_or_else(|| "GitHub contents 响应不是数组（仓库/路径不对或 API 限流）".to_string())?;
    let mut out: Vec<String> = Vec::new();
    for item in arr {
        let ty = item.get("type").and_then(|v| v.as_str()).unwrap_or("dir");
        if ty != "dir" {
            continue;
        }
        if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
            let ok = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'));
            if ok {
                out.push(name.to_string());
            }
        }
    }
    if out.is_empty() {
        return Err("winget manifest 目录里没有版本子目录".to_string());
    }
    Ok(out)
}

#[derive(Debug, Clone, Default)]
struct WingetInstallerBlock {
    arch: String,
    url: Option<String>,
    sha256: Option<String>,
}

/// 从 winget 的 `*.installer.yaml` 里取 `InstallerUrl` / `InstallerSha256`。
/// 按 installer 块（`- Architecture:` 开头）解析，同一块的 URL 与 sha256 必须成对；
/// 多架构时优先 `x64`，其次无架构/`neutral`，再退第一个有 URL 的块。
pub fn parse_installer_yaml(text: &str) -> Result<(String, Option<String>), String> {
    let mut blocks: Vec<WingetInstallerBlock> = Vec::new();
    let mut cur = WingetInstallerBlock::default();
    let flush = |cur: &mut WingetInstallerBlock, blocks: &mut Vec<WingetInstallerBlock>| {
        if cur.url.is_some() || !cur.arch.is_empty() {
            blocks.push(std::mem::take(cur));
        }
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = if let Some(rest) = trimmed.strip_prefix('-') {
            // 新 installer 块开始
            flush(&mut cur, &mut blocks);
            rest.trim()
        } else {
            trimmed
        };
        if body.is_empty() {
            continue;
        }
        let Some((k, v)) = body.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches(['\'', '"']).trim().to_string();
        if val.is_empty() {
            continue;
        }
        if key.eq_ignore_ascii_case("Architecture") {
            cur.arch = val.to_ascii_lowercase();
        } else if key.eq_ignore_ascii_case("InstallerUrl") && cur.url.is_none() {
            cur.url = Some(val);
        } else if key.eq_ignore_ascii_case("InstallerSha256") && cur.sha256.is_none() {
            cur.sha256 = Some(val.to_ascii_lowercase());
        }
    }
    flush(&mut cur, &mut blocks);

    let with_url: Vec<&WingetInstallerBlock> =
        blocks.iter().filter(|b| b.url.is_some()).collect();
    if with_url.is_empty() {
        return Err("installer.yaml 里没有 InstallerUrl".to_string());
    }
    let pick = with_url
        .iter()
        .find(|b| matches!(b.arch.as_str(), "x64" | "x86_64" | "amd64"))
        .or_else(|| with_url.iter().find(|b| b.arch.is_empty() || b.arch == "neutral"))
        .unwrap_or(&with_url[0]);
    let url = pick.url.clone().unwrap_or_default();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("InstallerUrl 不是 http(s) 直链: {}", url));
    }
    Ok((url, pick.sha256.clone()))
}

/// 拉 winget-pkgs 里的一个 raw 文件：raw.githubusercontent → jsDelivr → gh-proxy 前缀镜像。
async fn fetch_winget_raw(
    cfg: &MirrorsConfig,
    path: &str,
    timeout: Duration,
) -> Result<(String, String), String> {
    let raw = format!(
        "https://raw.githubusercontent.com/microsoft/winget-pkgs/master/{}",
        path
    );
    let mut urls: Vec<(String, String)> = vec![
        ("raw-github".to_string(), raw.clone()),
        (
            "jsdelivr".to_string(),
            format!("https://cdn.jsdelivr.net/gh/microsoft/winget-pkgs@master/{}", path),
        ),
    ];
    for (mid, murl) in mirrors::prefix_variants(cfg, &raw) {
        urls.push((mid, murl));
    }
    let mut errors: Vec<String> = Vec::new();
    for (id, u) in urls {
        match net::get_text(&u, timeout).await {
            Ok(text) => return Ok((text, format!("{} ({})", id, u))),
            Err(e) => errors.push(format!("{}: {}", id, e)),
        }
    }
    Err(format!("拉取 {} 失败：{}", path, errors.join(" | ")))
}

pub async fn resolve_winget_manifest(
    app: &AppDoc,
    winget_id_override: Option<&str>,
) -> Result<ResolvedLatest, String> {
    let winget_id = winget_id_override
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| app.latest.resolver.winget_id.clone())
        .or_else(|| app.winget_id.clone())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "winget_manifest 没有 wingetId".to_string())?;
    let dir = winget_manifest_dir(&winget_id)?;
    let cfg = mirrors::load();
    let mut errors: Vec<String> = Vec::new();

    // 1) GitHub contents API 列版本目录（fetch_url_text 自带前缀镜像回退）
    let mut versions: Vec<String> = Vec::new();
    let api_url = format!(
        "https://api.github.com/repos/microsoft/winget-pkgs/contents/{}",
        dir
    );
    match mirrors::fetch_url_text(&api_url, net::API_TIMEOUT).await {
        Ok((text, _via)) => match parse_winget_versions_api(&text) {
            Ok(v) => versions = v,
            Err(e) => errors.push(format!("winget 版本目录解析失败: {}", e)),
        },
        Err(e) => errors.push(format!("winget 版本目录 API 失败: {}", e)),
    }

    // 2) API 不可用（限流/被墙）：退回清单观测版本目录，installer.yaml 仍走 raw+镜像回退
    let mut from_observed = false;
    if versions.is_empty() {
        if let Some(obs) = app
            .latest
            .observed_version
            .clone()
            .filter(|s| !s.trim().is_empty())
        {
            versions.push(obs);
            from_observed = true;
        }
    }
    if versions.is_empty() {
        return Err(errors.join(" | "));
    }
    versions.sort_by(|a, b| compare_versions(b, a));
    versions.dedup();

    let mut last_err = String::new();
    for (i, version) in versions.iter().enumerate() {
        let path = format!("{}/{}/{}.installer.yaml", dir, version, winget_id);
        match fetch_winget_raw(&cfg, &path, net::META_TIMEOUT).await {
            Ok((text, via)) => match parse_installer_yaml(&text) {
                Ok((url, sha256)) => {
                    let note = if errors.is_empty() {
                        if from_observed {
                            Some(format!(
                                "GitHub API 不可用，按清单观测版本 {} 读 winget manifest（{}）",
                                version, via
                            ))
                        } else {
                            None
                        }
                    } else {
                        Some(format!(
                            "winget manifest 走回退（{}）；先前错误: {}",
                            via,
                            errors.join(" | ")
                        ))
                    };
                    return Ok(ResolvedLatest {
                        version: Some(version.clone()),
                        url: Some(url),
                        sha256,
                        note,
                    });
                }
                Err(e) => last_err = format!("{}@{}: {}", winget_id, version, e),
            },
            Err(e) => last_err = format!("{}@{}: {}", winget_id, version, e),
        }
        // 最多试最新的 3 个版本目录，避免极端情况下疯狂请求
        if i + 1 >= 3 {
            break;
        }
    }
    if errors.is_empty() {
        Err(last_err)
    } else {
        Err(format!("{} | {}", last_err, errors.join(" | ")))
    }
}

/// 对外：解析某个 app 的候选下载源。
pub async fn resolve_doc(app: &AppDoc, cfg: &MirrorsConfig) -> ResolvedSources {
    let kind = app.latest.resolver.kind.as_str();
    let outcome: Option<Result<ResolvedLatest, String>> = match kind {
        "github_latest_asset" => Some(resolve_github_latest(app).await.map(|latest| ResolvedLatest {
            version: Some(latest.version),
            url: latest.asset_url,
            sha256: None,
            note: None,
        })),
        "vendor_api" => Some(resolve_vendor_api(app).await),
        "scrape_page" => Some(resolve_scrape_page(app).await),
        "winget_manifest" => Some(resolve_winget_manifest(app, None).await),
        _ => None,
    };
    match outcome {
        Some(Ok(resolved)) => build_candidates_ex(app, cfg, &resolved),
        Some(Err(e)) => build_candidates_ex(
            app,
            cfg,
            &ResolvedLatest {
                note: Some(format!("解析最新版本失败，沿用清单观测版本: {}", e)),
                ..Default::default()
            },
        ),
        None => build_candidates(app, cfg, None, None, None),
    }
}

pub async fn resolve_sources(app_id: &str) -> Result<ResolvedSources, String> {
    let (app, _origin) = crate::catalog::load_app(app_id)?;
    let cfg = mirrors::load();
    Ok(resolve_doc(&app, &cfg).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_app;

    fn app(id: &str) -> AppDoc {
        load_app(id).unwrap().0
    }

    #[test]
    fn fixed_steam_generates_candidates_without_mirrors() {
        let cfg = mirrors::embedded();
        let r = build_candidates(&app("steam"), &cfg, None, None, None);
        assert!(r.supported);
        assert_eq!(r.resolver_kind, "fixed");
        assert_eq!(r.version.as_deref(), Some("2.10.91.91"));
        // 4 个官方 CDN，非 GitHub，不生成前缀镜像变体
        assert_eq!(r.candidates.len(), 4);
        assert!(r.candidates.iter().all(|c| !c.via_mirror));
        assert_eq!(r.candidates[0].id, "official-akamai");
        assert_eq!(r.candidates[0].url, "https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe");
        assert_eq!(r.candidates[0].sha256.as_deref(), Some("7d3654531c32d941b8cae81c4137fc542172bfa9635f169cb392f245a0a12bcb"));
    }

    #[test]
    fn redirect_huorong_has_entry_url() {
        let cfg = mirrors::embedded();
        let r = build_candidates(&app("huorong"), &cfg, None, None, None);
        assert_eq!(r.resolver_kind, "redirect");
        assert!(r.candidates.iter().any(|c| c.url.contains("downloadHr60.php")));
    }

    #[test]
    fn github_latest_asset_expands_version_template_and_mirrors() {
        let cfg = mirrors::embedded();
        let doc = app("clash-party");
        let r = build_candidates(&doc, &cfg, Some("2.1.0"), None, None);
        assert!(r.supported);
        assert_eq!(r.version.as_deref(), Some("2.1.0"));
        let base = r
            .candidates
            .iter()
            .find(|c| c.id == "github-release")
            .expect("github-release 候选");
        assert_eq!(
            base.url,
            "https://github.com/mihomo-party-org/clash-party/releases/download/v2.1.0/clash-party-windows-2.1.0-x64-setup.exe"
        );
        // 新版本 != 观测版本 → 不能再拿旧 sha256 去校验
        assert!(base.sha256.is_none());
        assert!(r.candidates.iter().any(|c| c.id == "github-release@gh-proxy"));
        assert!(r
            .candidates
            .iter()
            .any(|c| c.url.starts_with("https://gh-proxy.com/https://github.com/")));
        // 禁用的便携版不该出现
        assert!(!r.candidates.iter().any(|c| c.source_id == "github-portable"));
    }

    #[test]
    fn same_version_keeps_sha256_and_observed_url() {
        let cfg = mirrors::embedded();
        let doc = app("clash-party");
        let r = build_candidates(&doc, &cfg, None, None, None);
        let base = r
            .candidates
            .iter()
            .find(|c| c.id == "github-release")
            .unwrap();
        assert_eq!(
            base.url,
            "https://github.com/mihomo-party-org/clash-party/releases/download/v2.0.6/clash-party-windows-2.0.6-x64-setup.exe"
        );
        assert!(base.sha256.is_some());
    }

    #[test]
    fn manual_dragonkms_has_no_candidates() {
        let cfg = mirrors::embedded();
        let r = build_candidates(&app("dragonkms"), &cfg, None, None, None);
        assert_eq!(r.resolver_kind, "manual");
        assert!(!r.supported);
        assert!(r.candidates.is_empty());
        assert!(r.note.unwrap().contains("manual"));
    }

    #[test]
    fn resolver_kinds_are_supported_and_keep_fallback_sources() {
        let cfg = mirrors::embedded();
        for id in [
            "sunlogin",
            "pdfgear",
            "audiorelay",
            "epic-games",
            "radmin-vpn",
            "nvidia-app",
        ] {
            let doc = app(id);
            let r = build_candidates(&doc, &cfg, None, None, None);
            assert!(r.supported, "{} 的 resolver.kind 应已实现", id);
            assert!(!r.candidates.is_empty(), "{} 应有兜底候选", id);
            // 兜底候选不能用未填充的占位符
            assert!(r.candidates.iter().all(|c| !c.url.contains('{')), "{}", id);
        }
        // 解析失败也要保留清单 sources 并写明原因
        let doc = app("nvidia-app");
        let r = build_candidates(
            &doc,
            &cfg,
            None,
            None,
            Some("解析最新版本失败，沿用清单观测版本: HTTP 403".to_string()),
        );
        assert!(r.supported);
        assert!(r.note.unwrap().contains("403"));
        assert!(r.candidates.iter().any(|c| c.url.contains("11.0.9.603")));
    }

    #[test]
    fn vendor_api_parses_sunlogin_json() {
        let json = r#"{
          "versionid": 3488,
          "versionno": "16.8.0.34767",
          "md5": "841C123810222F1443E02C2DAF997E55",
          "downloadurl": "https:\/\/dw.oray.com\/sl\/windows\/AweSun_16.8.0.34767_x64.exe"
        }"#;
        let (url, version) = parse_vendor_api_json(json, "downloadurl", "versionno").unwrap();
        assert_eq!(url, "https://dw.oray.com/sl/windows/AweSun_16.8.0.34767_x64.exe");
        assert_eq!(version.as_deref(), Some("16.8.0.34767"));
        // 字段大小写不敏感；缺字段/非 http 直链要报错
        let (url2, _) = parse_vendor_api_json(json, "DownloadUrl", "VersionNo").unwrap();
        assert_eq!(url2, url);
        assert!(parse_vendor_api_json(json, "nope", "versionno").is_err());
        assert!(parse_vendor_api_json(r#"{"downloadurl":"ftp://x"}"#, "downloadurl", "versionno").is_err());
        // 用真实 app 的 resolver 字段
        let doc = app("sunlogin");
        assert_eq!(doc.latest.resolver.json_field.as_deref(), Some("downloadurl"));
        assert_eq!(doc.latest.resolver.version_field.as_deref(), Some("versionno"));
    }

    #[test]
    fn scrape_page_extracts_matches_for_all_scrape_apps() {
        let cfg = mirrors::embedded();
        for id in ["radmin-vpn", "pdfgear", "audiorelay", "nvidia-app"] {
            let doc = app(id);
            assert_eq!(doc.latest.resolver.kind, "scrape_page");
            let pattern = doc.latest.resolver.r#match.clone().expect("resolver.match");
            let observed = doc.latest.observed_version.clone().unwrap();
            // 用清单里观测到的各源 URL 拼一段 HTML；至少有一个能被该 app 的正则匹配
            let mut html = String::from("<html><body>");
            for s in &doc.sources {
                if let Some(u) = s.template.as_deref() {
                    let filled = u
                        .replace("{VERSION}", &observed)
                        .replace("{BUILD}", &observed);
                    if !filled.contains('{') {
                        html.push_str(&format!("<a href=\"{}\">dl</a>", filled));
                    }
                }
            }
            html.push_str("</body></html>");
            let found = extract_scrape_match(&html, &pattern)
                .unwrap()
                .unwrap_or_else(|| panic!("{} 的正则没匹配到观测 URL", id));
            assert_eq!(found.version.as_deref(), Some(observed.as_str()), "{}", id);
            assert!(found.url.starts_with("https://"), "{}", id);
            // 再套上 build_candidates：解析成功 → 候选带版本、排在 sources 前面
            let r = build_candidates_ex(
                &doc,
                &cfg,
                &ResolvedLatest {
                    version: found.version.clone(),
                    url: Some(found.url.clone()),
                    sha256: None,
                    note: None,
                },
            );
            assert!(r.supported, "{}", id);
            assert_eq!(r.version.as_deref(), Some(observed.as_str()), "{}", id);
            // 解析出的直链与清单观测 URL 相同时按 URL 去重（保留 source 的元数据），
            // 只要该 URL 在候选里即可。
            assert!(
                r.candidates.iter().any(|c| c.url == found.url),
                "{} 解析出的直链应在候选里",
                id
            );
        }
        // 解析出更新版本：pdfgear 的 sources 有 {VERSION} 模板 → 直接用新版本号展开，
        // 新 URL 与解析结果一致时按 URL 去重，保留 source 元数据但丢掉旧 sha256。
        let pdf = app("pdfgear");
        let new_url = "https://downloadfiles.pdfgear.com/releases/windows/pdfgear_setup_v3.1.0.exe";
        let r = build_candidates_ex(
            &pdf,
            &cfg,
            &ResolvedLatest {
                version: Some("3.1.0".to_string()),
                url: Some(new_url.to_string()),
                sha256: None,
                note: None,
            },
        );
        assert_eq!(r.version.as_deref(), Some("3.1.0"));
        let top = &r.candidates[0];
        assert_eq!(top.url, new_url);
        assert!(top.sha256.is_none());
        assert!(!r.candidates.iter().any(|c| c.url.contains("3.0.2")));
        // 解析出的 URL 与 sources 展开结果不同（如厂商 API 给了另一个域名的直链）→
        // 额外加一个 priority 0 的 `resolver-<kind>` 候选。
        let r = build_candidates_ex(
            &pdf,
            &cfg,
            &ResolvedLatest {
                version: Some("3.1.0".to_string()),
                url: Some("https://mirror.example.com/pdfgear_setup_v3.1.0.exe".to_string()),
                sha256: None,
                note: None,
            },
        );
        assert_eq!(r.candidates[0].id, "resolver-scrape_page");
        assert_eq!(r.candidates[0].priority, 0);
    }

    #[test]
    fn scrape_match_normalizes_json_escapes() {
        let pattern = r"https://dl\.audiorelay\.net/setups/windows/audiorelay-([0-9.]+)\.exe";
        let html = r#"{"url":"https:\/\/dl.audiorelay.net\/setups\/windows\/audiorelay-0.27.5.exe"}"#;
        let found = extract_scrape_match(html, pattern).unwrap().unwrap();
        assert_eq!(found.url, "https://dl.audiorelay.net/setups/windows/audiorelay-0.27.5.exe");
        assert_eq!(found.version.as_deref(), Some("0.27.5"));
        assert!(extract_scrape_match("<html>nothing</html>", pattern).unwrap().is_none());
        assert!(extract_scrape_match("<html/>", "([").is_err());
    }

    #[test]
    fn winget_manifest_path_and_yaml() {
        assert_eq!(
            winget_manifest_dir("EpicGames.EpicGamesLauncher").unwrap(),
            "manifests/e/EpicGames/EpicGamesLauncher"
        );
        assert_eq!(
            winget_manifest_dir("Microsoft.VisualStudio.2022.Community").unwrap(),
            "manifests/m/Microsoft/VisualStudio.2022.Community"
        );
        assert!(winget_manifest_dir("NoDot").is_err());
        assert!(winget_manifest_dir("Bad.Pkg/../x").is_err());

        let yaml = "# comment\nPackageIdentifier: EpicGames.EpicGamesLauncher\nPackageVersion: 1.3.210.0\nInstallers:\n- Architecture: x64\n  InstallerUrl: https://epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/Windows/EpicInstaller-20.3.3.msi?launcherfilename=EpicInstaller-20.3.3.msi\n  InstallerSha256: D55D79710EDFEAA107A62F2EA007BEC1EEEAC8B715A43C2BA3858EEC7BC60337\n";
        let (url, sha) = parse_installer_yaml(yaml).unwrap();
        assert_eq!(
            url,
            "https://epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/Windows/EpicInstaller-20.3.3.msi?launcherfilename=EpicInstaller-20.3.3.msi"
        );
        assert_eq!(
            sha.as_deref(),
            Some("d55d79710edfeaa107a62f2ea007bec1eeeac8b715a43c2ba3858eec7bc60337")
        );
        assert!(parse_installer_yaml("PackageVersion: 1.0").is_err());
        // 多架构：按块配对 URL/SHA256，优先 x64（哪怕 x86 排前面）
        let multi = "PackageIdentifier: X.Y\nInstallers:\n- Architecture: x86\n  InstallerUrl: https://example.com/x86.msi\n  InstallerSha256: AAAA\n- Architecture: arm64\n  InstallerUrl: https://example.com/arm64.exe\n  InstallerSha256: CCCC\n- Architecture: x64\n  InstallerUrl: https://example.com/x64.exe\n  InstallerSha256: BBBB\n";
        let (u64url, sha64) = parse_installer_yaml(multi).unwrap();
        assert_eq!(u64url, "https://example.com/x64.exe");
        assert_eq!(sha64.as_deref(), Some("bbbb"));
        let neutral = "Installers:\n- Architecture: x86\n  InstallerUrl: https://example.com/x86.msi\n- Architecture: neutral\n  InstallerUrl: https://example.com/neutral.exe\n";
        assert_eq!(
            parse_installer_yaml(neutral).unwrap().0,
            "https://example.com/neutral.exe"
        );
        let single_top = "InstallerUrl: https://example.com/only.exe\nInstallerSha256: DDDD\n";
        assert_eq!(
            parse_installer_yaml(single_top).unwrap(),
            ("https://example.com/only.exe".to_string(), Some("dddd".to_string()))
        );
        let doc = app("epic-games");
        assert_eq!(
            doc.latest.resolver.winget_id.as_deref(),
            Some("EpicGames.EpicGamesLauncher")
        );
    }

    #[test]
    fn winget_versions_pick_latest() {
        let api = r#"[
          {"name":"1.3.0.0","type":"dir"},
          {"name":"1.3.149.0","type":"dir"},
          {"name":"1.3.210.0","type":"dir"},
          {"name":"README.md","type":"file"}
        ]"#;
        let mut v = parse_winget_versions_api(api).unwrap();
        v.sort_by(|a, b| compare_versions(b, a));
        assert_eq!(v[0], "1.3.210.0");
        assert!(!v.contains(&"README.md".to_string()));
        assert!(parse_winget_versions_api(r#"{"message":"API rate limit exceeded"}"#).is_err());
    }

    #[test]
    fn winget_manifest_candidate_wins_over_stale_source() {
        let cfg = mirrors::embedded();
        let doc = app("epic-games");
        let new_url = "https://epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/Windows/EpicInstaller-20.4.0.msi?launcherfilename=EpicInstaller-20.4.0.msi";
        let r = build_candidates_ex(
            &doc,
            &cfg,
            &ResolvedLatest {
                version: Some("1.3.211.0".to_string()),
                url: Some(new_url.to_string()),
                sha256: Some("abc123".to_string()),
                note: None,
            },
        );
        assert!(r.supported);
        assert_eq!(r.version.as_deref(), Some("1.3.211.0"));
        let top = &r.candidates[0];
        assert_eq!(top.id, "resolver-winget_manifest");
        assert_eq!(top.url, new_url);
        assert_eq!(top.priority, 0);
        assert_eq!(top.sha256.as_deref(), Some("abc123"));
        // 旧的观测 sources 仍保留作兜底，但版本变了不能再带旧 sha256
        let stale = r
            .candidates
            .iter()
            .find(|c| c.source_id == "official-akamai")
            .expect("保留旧观测源兜底");
        assert!(stale.url.contains("EpicInstaller-20.3.3.msi"));
        assert!(stale.sha256.is_none());
    }

    #[test]
    fn parse_latest_yml() {
        let yml = "version: 2.0.6\nfiles:\n  - url: clash-party-windows-2.0.6-x64-setup.exe\npath: clash-party-windows-2.0.6-x64-setup.exe\n";
        assert_eq!(parse_latest_yml_version(yml).as_deref(), Some("2.0.6"));
        assert_eq!(
            parse_latest_yml_path(yml).as_deref(),
            Some("clash-party-windows-2.0.6-x64-setup.exe")
        );
        assert_eq!(strip_v("v0.6.1"), "0.6.1");
    }
}
