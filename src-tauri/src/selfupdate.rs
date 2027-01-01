//! 程序自身更新：
//! - `check_self_update`：读 `fdvecbtwdh/FreshPC` 的 releases/latest（走镜像回退）→ 返回版本信息；
//! - `download_self_update`：把新 exe 下到 `%APPDATA%\FreshPC\cache\updates\`（雏形，走镜像回退）；
//! - 替换自身：**TODO**（Windows 下运行中的 exe 不能自覆盖，需要助手中转：把新 exe 拷到
//!   `%TEMP%`，起一个 `cmd /c ping ... && move /y new old && start old` 之类的更新器；
//!   或下一轮用 `self_replace` 类做法实现）。

use crate::mirrors::{self, MirrorsConfig};
use crate::net;
use crate::paths;
use futures_util::StreamExt;
use serde::Serialize;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const EVENT_PROGRESS: &str = "selfupdate://progress";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: Option<u64>,
    /// GitHub 资产摘要（形如 `sha256:<hex>`，有就用来校验下载结果）
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfUpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub release_name: Option<String>,
    pub published_at: Option<String>,
    pub notes: Option<String>,
    pub assets: Vec<ReleaseAsset>,
    /// 实际命中的地址（含镜像标记）
    pub checked_via: Option<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfUpdateDownload {
    pub current_version: String,
    pub latest_version: String,
    pub asset_name: String,
    pub url: String,
    pub file_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub sha256_expected: Option<String>,
    /// Some(true)=与 release 的 digest 一致；None=release 没给摘要（未校验）
    pub verified: Option<bool>,
    /// 说明「已下载但替换自身还没做（TODO）」
    pub todo: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfUpdateProgress {
    pub stage: String,
    pub url: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed_bps: u64,
    pub percent: Option<f64>,
    pub message: Option<String>,
}

/// 简单的版本号比较（`v0.2.0` > `0.1.0`）；返回 true 表示 a 比 b 新。
pub fn version_newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        let core = v.trim().trim_start_matches(['v', 'V']);
        let core = core.split(['-', '+']).next().unwrap_or(core);
        core.split('.')
            .map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    }
    let (pa, pb) = (parts(a), parts(b));
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn official_repo(cfg: &MirrorsConfig) -> (String, String) {
    let gh = if cfg.official_repo.github.is_empty() {
        "fdvecbtwdh/FreshPC".to_string()
    } else {
        cfg.official_repo.github.clone()
    };
    match gh.split_once('/') {
        Some((o, r)) => (o.to_string(), r.to_string()),
        None => ("fdvecbtwdh".to_string(), "FreshPC".to_string()),
    }
}

fn releases_api_url(cfg: &MirrorsConfig) -> String {
    if !cfg.official_repo.releases_api.is_empty() {
        return cfg.official_repo.releases_api.clone();
    }
    let (o, r) = official_repo(cfg);
    format!("https://api.github.com/repos/{}/{}/releases/latest", o, r)
}

fn releases_page_url(cfg: &MirrorsConfig) -> String {
    if !cfg.official_repo.releases_latest_page.is_empty() {
        return cfg.official_repo.releases_latest_page.clone();
    }
    let (o, r) = official_repo(cfg);
    format!("https://github.com/{}/{}/releases/latest", o, r)
}

fn parse_api_release(json: &serde_json::Value, current: &str) -> Option<SelfUpdateInfo> {
    let tag = json.get("tag_name").and_then(|v| v.as_str())?;
    let latest = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let assets = json
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let name = a.get("name").and_then(|v| v.as_str())?.to_string();
                    let url = a
                        .get("browser_download_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let size = a.get("size").and_then(|v| v.as_u64());
                    let digest = a
                        .get("digest")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    Some(ReleaseAsset {
                        name,
                        url,
                        size,
                        digest,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(SelfUpdateInfo {
        current_version: current.to_string(),
        update_available: version_newer(&latest, current),
        latest_version: Some(latest),
        release_url: json.get("html_url").and_then(|v| v.as_str()).map(String::from),
        release_name: json.get("name").and_then(|v| v.as_str()).map(String::from),
        published_at: json
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(String::from),
        notes: json.get("body").and_then(|v| v.as_str()).map(String::from),
        assets,
        checked_via: None,
        errors: Vec::new(),
    })
}

fn parse_tag_from_url(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("/releases/tag/")?;
    let tag: String = rest
        .chars()
        .take_while(|c| !matches!(c, '/' | '?' | '#' | '"' | '\'' | ' ') && !c.is_whitespace())
        .collect();
    if tag.is_empty() {
        None
    } else {
        Some(tag)
    }
}

async fn check_inner() -> Result<SelfUpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let cfg = mirrors::load();
    let api = releases_api_url(&cfg);
    let mut errors: Vec<String> = Vec::new();

    // 1) GitHub API releases/latest（直连 + gh-proxy 前缀回退）
    let mut api_urls: Vec<String> = vec![api.clone()];
    if mirrors::is_github_url(&api) {
        for (_, u) in mirrors::prefix_variants(&cfg, &api) {
            api_urls.push(u);
        }
    }
    for url in &api_urls {
        match net::get_text(url, net::API_TIMEOUT).await {
            Ok(text) => match serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|j| parse_api_release(&j, &current))
            {
                Some(mut info) => {
                    info.checked_via = Some(format!("releases_api: {}", url));
                    return Ok(info);
                }
                None => errors.push(format!("{}: 响应里没有 tag_name", url)),
            },
            Err(e) => errors.push(format!("{}: {}", url, e)),
        }
    }

    // 2) 回退：`releases/latest` 页面（跟重定向拿 tag），同样走镜像回退
    let page = releases_page_url(&cfg);
    let mut page_urls: Vec<(String, String)> = vec![("direct".to_string(), page.clone())];
    for (mid, u) in mirrors::prefix_variants(&cfg, &page) {
        page_urls.push((mid, u));
    }
    for (mid, url) in page_urls {
        match net::get_text_final(&url, Duration::from_secs(8)).await {
            Ok((_html, final_url)) => {
                if let Some(tag) = parse_tag_from_url(&final_url) {
                    let latest = tag.trim().trim_start_matches(['v', 'V']).to_string();
                    let mut info = SelfUpdateInfo {
                        current_version: current.clone(),
                        update_available: version_newer(&latest, &current),
                        latest_version: Some(latest),
                        release_url: Some(final_url.clone()),
                        release_name: None,
                        published_at: None,
                        notes: None,
                        assets: Vec::new(),
                        checked_via: Some(format!("releases_latest_page:{} {}", mid, url)),
                        errors: errors.clone(),
                    };
                    info.errors.push(
                        "只拿到 tag（无资产列表）：GitHub API 不可用时回退到 releases/latest 页面"
                            .to_string(),
                    );
                    return Ok(info);
                }
                errors.push(format!("{}: 没能从 {} 解析 tag", mid, final_url));
            }
            Err(e) => errors.push(format!("{}: {}", mid, e)),
        }
    }

    Err(format!("检查自身更新失败：{}", errors.join(" | ")))
}

pub async fn check_self_update() -> Result<SelfUpdateInfo, String> {
    check_inner().await
}

fn download_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .user_agent(format!("FreshPC/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("selfupdate client")
    })
}

fn emit(handle: &AppHandle, p: &SelfUpdateProgress) {
    let _ = handle.emit(EVENT_PROGRESS, p);
}

/// 下载新版本 exe 到 `%APPDATA%\FreshPC\cache\updates\`（镜像回退）。
/// 替换自身 TODO：见模块注释。
pub async fn download_self_update(
    handle: &AppHandle,
    asset: Option<&str>,
) -> Result<SelfUpdateDownload, String> {
    // 同一时间只允许一个自身更新下载
    static DOWNLOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    struct FlagGuard(&'static std::sync::atomic::AtomicBool);
    impl Drop for FlagGuard {
        fn drop(&mut self) {
            self.0.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    if DOWNLOADING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("自身更新正在下载中".to_string());
    }
    let _guard = FlagGuard(&DOWNLOADING);

    let info = check_inner().await?;
    let latest = info
        .latest_version
        .clone()
        .ok_or_else(|| "没有拿到最新版本号".to_string())?;
    let chosen: ReleaseAsset = if let Some(want) = asset {
        info.assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(want))
            .cloned()
            .ok_or_else(|| format!("release 里没有资产 {}", want))?
    } else {
        info.assets
            .iter()
            .filter(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            .max_by_key(|a| {
                let n = a.name.to_ascii_lowercase();
                (
                    n.contains("freshpc"),
                    n.contains("portable"),
                    a.size.unwrap_or(0),
                )
            })
            .cloned()
            .ok_or_else(|| {
                "release 里没有找到 exe 资产（CI 可能还没发布；或需要手动从 release 页面下载）".to_string()
            })?
    };

    let cfg = mirrors::load();
    let mut urls: Vec<(String, String)> = vec![("direct".to_string(), chosen.url.clone())];
    if mirrors::is_github_url(&chosen.url) {
        for (mid, u) in mirrors::prefix_variants(&cfg, &chosen.url) {
            urls.push((mid, u));
        }
    }

    let dir = paths::updates_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建更新目录失败: {}", e))?;
    let safe_name: String = chosen
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let final_path = dir.join(&safe_name);
    let part_path = dir.join(format!("{}.part", safe_name));

    let mut errors: Vec<String> = Vec::new();
    for (via, url) in &urls {
        let resp = match download_client().get(url).send().await {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("{}: {}", via, e));
                continue;
            }
        };
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            errors.push(format!("{}: HTTP {}", via, status));
            continue;
        }
        let total = resp.content_length();
        let mut file = match tokio::fs::File::create(&part_path).await {
            Ok(f) => f,
            Err(e) => return Err(format!("创建文件失败: {}", e)),
        };
        use tokio::io::AsyncWriteExt;
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut stream = resp.bytes_stream();
        let mut downloaded: u64 = 0;
        let started = Instant::now();
        let mut last_emit = started - Duration::from_secs(1);
        let mut last_emit_bytes: u64 = 0;
        let mut ok = true;
        loop {
            match tokio::time::timeout(Duration::from_secs(15), stream.next()).await {
                Ok(Some(Ok(chunk))) => {
                    if let Err(e) = file.write_all(&chunk).await {
                        errors.push(format!("{}: 写文件失败 {}", via, e));
                        ok = false;
                        break;
                    }
                    hasher.update(&chunk);
                    downloaded += chunk.len() as u64;
                    if last_emit.elapsed() >= Duration::from_millis(250) {
                        let ms = last_emit.elapsed().as_millis().max(1) as u64;
                        let speed = downloaded.saturating_sub(last_emit_bytes) * 1000 / ms;
                        last_emit_bytes = downloaded;
                        last_emit = Instant::now();
                        emit(
                            handle,
                            &SelfUpdateProgress {
                                stage: "downloading".to_string(),
                                url: url.clone(),
                                downloaded,
                                total,
                                speed_bps: speed,
                                percent: total.map(|t| {
                                    if t == 0 {
                                        100.0
                                    } else {
                                        downloaded as f64 * 100.0 / t as f64
                                    }
                                }),
                                message: Some(format!("via {}", via)),
                            },
                        );
                    }
                }
                Ok(Some(Err(e))) => {
                    errors.push(format!("{}: {}", via, e));
                    ok = false;
                    break;
                }
                Ok(None) => break,
                Err(_) => {
                    errors.push(format!("{}: 15 秒无数据（超时）", via));
                    ok = false;
                    break;
                }
            }
        }
        drop(file);
        if !ok {
            let _ = tokio::fs::remove_file(&part_path).await;
            continue;
        }
        let sha256 = hex::encode(hasher.finalize());
        let expected = chosen
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|s| s.trim().to_ascii_lowercase());
        if let Some(exp) = expected.as_deref() {
            if !exp.eq_ignore_ascii_case(&sha256) {
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(format!(
                    "更新包 sha256 不匹配（期望 {}，实际 {}），已丢弃",
                    exp, sha256
                ));
            }
        }
        if let Err(e) = paths::replace_file(&part_path, &final_path) {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(format!("重命名更新文件失败: {}", e));
        }
        let verified = expected.as_ref().map(|_| true);
        emit(
            handle,
            &SelfUpdateProgress {
                stage: "done".to_string(),
                url: url.clone(),
                downloaded,
                total: Some(downloaded),
                speed_bps: 0,
                percent: Some(100.0),
                message: Some(final_path.to_string_lossy().to_string()),
            },
        );
        return Ok(SelfUpdateDownload {
            current_version: info.current_version.clone(),
            latest_version: latest.clone(),
            asset_name: chosen.name.clone(),
            url: url.clone(),
            file_path: final_path.to_string_lossy().to_string(),
            size_bytes: downloaded,
            sha256,
            sha256_expected: expected,
            verified,
            todo: format!(
                "已下载到 {}。替换自身本轮留 TODO：Windows 下运行中的 exe 不能自覆盖，需要助手中转（退出后替换并重启），下一轮实现。",
                final_path.display()
            ),
        });
    }

    Err(format!("下载自身更新失败：{}", errors.join(" | ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison() {
        assert!(version_newer("0.2.0", "0.1.0"));
        assert!(version_newer("v0.2.0", "0.1.9"));
        assert!(version_newer("1.0.0", "0.9.9"));
        assert!(version_newer("0.1.10", "0.1.9"));
        assert!(!version_newer("0.1.0", "0.1.0"));
        assert!(!version_newer("v0.1.0", "0.1.0"));
        assert!(!version_newer("0.1.0", "0.1.1"));
        assert!(!version_newer("0.1.0-rc.1", "0.1.0"));
        assert!(version_newer("0.1.0", "0.0.9"));
        assert!(!version_newer("", "0.1.0"));
        assert!(version_newer("0.1.0", ""));
    }

    #[test]
    fn tag_from_release_url() {
        assert_eq!(
            parse_tag_from_url("https://github.com/fdvecbtwdh/FreshPC/releases/tag/v0.2.0").as_deref(),
            Some("v0.2.0")
        );
        assert_eq!(
            parse_tag_from_url("https://github.com/a/b/releases/tag/v1.2.3-rc.1?x=1").as_deref(),
            Some("v1.2.3-rc.1")
        );
        assert_eq!(parse_tag_from_url("https://github.com/a/b/releases"), None);
    }

    #[test]
    fn parse_release_json() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{
              "tag_name": "v0.2.0",
              "name": "FreshPC v0.2.0",
              "html_url": "https://github.com/fdvecbtwdh/FreshPC/releases/tag/v0.2.0",
              "published_at": "2027-01-02T00:00:00Z",
              "body": "notes",
              "assets": [
                {"name": "FreshPC_0.2.0_x64.exe", "browser_download_url": "https://github.com/fdvecbtwdh/FreshPC/releases/download/v0.2.0/FreshPC_0.2.0_x64.exe", "size": 2500000}
              ]
            }"#,
        )
        .unwrap();
        let info = parse_api_release(&json, "0.1.0").unwrap();
        assert_eq!(info.latest_version.as_deref(), Some("0.2.0"));
        assert!(info.update_available);
        assert_eq!(info.assets.len(), 1);
        assert_eq!(info.assets[0].size, Some(2500000));
        let info = parse_api_release(&json, "0.2.0").unwrap();
        assert!(!info.update_available);
    }

    #[test]
    fn repo_urls_default_from_mirrors() {
        let cfg = mirrors::load();
        let (o, r) = official_repo(&cfg);
        assert_eq!(o, "fdvecbtwdh");
        assert_eq!(r, "FreshPC");
        assert!(releases_api_url(&cfg).contains("fdvecbtwdh/FreshPC/releases/latest"));
        assert!(releases_page_url(&cfg).contains("github.com/fdvecbtwdh/FreshPC/releases/latest"));
    }
}
