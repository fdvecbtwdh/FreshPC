//! 解析候选下载 URL：按 `apps/<id>.json` 的 `latest.resolver` 生成候选源列表。
//!
//! 已实现：`fixed` / `redirect` / `github_latest_asset`
//! TODO（本轮只做「沿用清单里观测到的 sources」兜底，不主动解析）：
//! `vendor_api`（sunlogin 等）、`scrape_page`（radmin-vpn / pdfgear / audiorelay /
//! nvidia-app / huorong 页面）、`winget_manifest`（epic-games）、`manual`（dragonkms）。
//!
//! 对 GitHub 源（kind=github_release 或镜像策略 ghProxyApplicable）会额外生成
//! `mirrors.json` 里的前缀镜像变体（`<mirror>/<完整 GitHub URL>`），不在数据里列举。

use crate::catalog::{AppDoc, SourceEntry};
use crate::mirrors::{self, MirrorsConfig};
use crate::net;
use serde::Serialize;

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
    /// resolver.kind 是否已实现（false = 兜底到清单 sources，详见 note）。
    pub supported: bool,
    pub note: Option<String>,
    pub candidates: Vec<CandidateSource>,
}

pub fn supported_kind(kind: &str) -> bool {
    matches!(kind, "fixed" | "redirect" | "github_latest_asset")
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
    add_with_mirrors(out, cfg, app, &source, url, "resolver", 0, None, None);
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
    let mut note = resolver_note;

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
                    add_resolver_candidate(&mut out, cfg, app, &kind, url);
                }
            }
        }
        // github_latest_asset 从 API / latest.yml 拿到的直接资产 URL（sources 模板覆盖不到时）
        if let Some(url) = extra_url {
            if !out.iter().any(|c| c.url == url) {
                add_resolver_candidate(&mut out, cfg, app, "asset", url);
            }
        }
    }

    if !supported && kind != "manual" && note.is_none() {
        note = Some(format!(
            "resolver.kind={} 尚未实现（TODO），先用清单里观测到的 sources（版本 {}）；这些版本化直链可能滞后于官方最新版。",
            kind,
            observed.clone().unwrap_or_else(|| "unknown".to_string())
        ));
    }
    if supported && resolved_version.is_none() && kind == "github_latest_asset" && note.is_none() {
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

/// 对外：解析某个 app 的候选下载源。
pub async fn resolve_doc(app: &AppDoc, cfg: &MirrorsConfig) -> ResolvedSources {
    let kind = app.latest.resolver.kind.as_str();
    if kind == "github_latest_asset" {
        match resolve_github_latest(app).await {
            Ok(latest) => build_candidates(
                app,
                cfg,
                Some(&latest.version),
                latest.asset_url.as_deref(),
                None,
            ),
            Err(e) => build_candidates(
                app,
                cfg,
                None,
                None,
                Some(format!("解析最新版本失败，沿用清单观测版本: {}", e)),
            ),
        }
    } else {
        build_candidates(app, cfg, None, None, None)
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
    fn unsupported_kinds_fall_back_to_observed_sources() {
        let cfg = mirrors::embedded();
        for id in ["sunlogin", "pdfgear", "epic-games", "radmin-vpn", "nvidia-app"] {
            let doc = app(id);
            let r = build_candidates(&doc, &cfg, None, None, None);
            assert!(!r.supported, "{} 的 resolver 应标 unsupported", id);
            assert!(!r.candidates.is_empty(), "{} 应有兜底候选", id);
            assert!(r.note.is_some(), "{} 应有 note 说明 TODO", id);
            // 兜底候选不能用未填充的占位符
            assert!(r.candidates.iter().all(|c| !c.url.contains('{')), "{}", id);
        }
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
