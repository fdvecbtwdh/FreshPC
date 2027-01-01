//! 程序自身更新：
//! - `check_self_update`：读 `fdvecbtwdh/FreshPC` 的 releases/latest（走镜像回退）→ 返回版本信息；
//! - `download_self_update`：把新 exe 下到 `%APPDATA%\FreshPC\cache\updates\`（走镜像回退）；
//! - `apply_self_update`：替换自身 + 重启（Windows 下运行中的 exe 不能自覆盖）：
//!   1) 以新 exe 自身为「更新助手」再起一个进程：`<new.exe> --freshpc-apply-update <pid> <target> <source>`；
//!   2) 当前进程延迟几百毫秒后退出；
//!   3) 助手等旧进程结束（`OpenProcess` + `WaitForSingleObject`），把 target 改名为 `<target>.old` 备份，
//!      再把新 exe 复制成 `<target>.new` 后改名到位；任一步失败都回滚（把 `.old` 改回 target），
//!      最后重新拉起 target。全过程写 `%APPDATA%\FreshPC\cache\updates\apply.log`。
//!   路径用 `OsStr` 直接传给 `Command`（不经过 shell），带空格/中文的路径不受影响。

use crate::mirrors::{self, MirrorsConfig};
use crate::net;
use crate::paths;
use futures_util::StreamExt;
use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// 更新助手模式参数：`<exe> --freshpc-apply-update <oldPid> <targetExe> <sourceExe>`
pub const UPDATE_HELPER_ARG: &str = "--freshpc-apply-update";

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
    /// 下一步提示：已下载到 `file_path`，在设置→关于点「安装并重启」即调用 `apply_self_update`
    /// （传该 filePath）替换自身并重启。（字段名保留 `todo` 兼容旧前端，已不是 TODO。）
    pub todo: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplySelfUpdateResult {
    /// 当前（即将退出的）进程 pid
    pub pid: u32,
    /// 被替换的目标 exe（当前运行的程序）
    pub target_exe: String,
    /// 用来替换的新 exe
    pub source_exe: String,
    pub log_path: String,
    pub message: String,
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

/// 本 exe 内嵌的「真实构建版本」。
/// - CI 发版构建：workflow 在 `tauri build` 前注入 `FRESHPC_BUILD_VERSION`（= tag 去掉前导 v，
///   如 `0.1.0.7`），由 `option_env!` 在编译期写进 exe，与 release tag 一致；
/// - 本地 dev 构建：没有该环境变量，回退到 Cargo 包版本（`CARGO_PKG_VERSION`，如 `0.1.0`）。
pub fn current_version() -> &'static str {
    match option_env!("FRESHPC_BUILD_VERSION") {
        Some(v) => {
            let v = v.trim();
            if v.is_empty() {
                env!("CARGO_PKG_VERSION")
            } else {
                v
            }
        }
        None => env!("CARGO_PKG_VERSION"),
    }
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
    let current = current_version().to_string();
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
            .user_agent(format!("FreshPC/{}", current_version()))
            .build()
            .expect("selfupdate client")
    })
}

fn emit(handle: &AppHandle, p: &SelfUpdateProgress) {
    let _ = handle.emit(EVENT_PROGRESS, p);
}

/// 下载新版本 exe 到 `%APPDATA%\FreshPC\cache\updates\`（镜像回退）。
/// 下载完成后由前端「安装并重启」调用 `apply_self_update(filePath)` 完成替换 + 重启。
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
                "已下载到 {}；点「安装并重启」即调用 apply_self_update（传该 filePath）替换自身并重启。",
                final_path.display()
            ),
        });
    }

    Err(format!("下载自身更新失败：{}", errors.join(" | ")))
}

// ---------- 替换自身 + 重启（Windows 助手中转） ----------

fn update_log_path() -> PathBuf {
    paths::updates_dir().join("apply.log")
}

fn append_log(dir: &Path, line: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("apply.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "[{}] [pid {}] {}", ts, std::process::id(), line);
    }
}

/// 简单校验一个文件像 PE 可执行文件（MZ 头 + e_lfanew 指向 `PE\0\0`）。
pub fn verify_pe_header(path: &Path) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("读取文件信息失败 {}: {}", path.display(), e))?;
    if !meta.is_file() {
        return Err(format!("不是文件: {}", path.display()));
    }
    if meta.len() < 1024 {
        return Err(format!(
            "文件太小（{} 字节），不像 FreshPC 的 exe: {}",
            meta.len(),
            path.display()
        ));
    }
    let mut f = std::fs::File::open(path).map_err(|e| format!("打开失败 {}: {}", path.display(), e))?;
    let mut mz = [0u8; 2];
    f.read_exact(&mut mz).map_err(|e| format!("读文件头失败: {}", e))?;
    if &mz != b"MZ" {
        return Err(format!("不是 PE 可执行文件（缺少 MZ 头）: {}", path.display()));
    }
    f.seek(SeekFrom::Start(0x3c)).map_err(|e| e.to_string())?;
    let mut off = [0u8; 4];
    f.read_exact(&mut off).map_err(|e| e.to_string())?;
    let pe_off = u32::from_le_bytes(off) as u64;
    if pe_off == 0 || pe_off + 4 > meta.len() {
        return Err(format!("PE 头偏移不合法: {}", path.display()));
    }
    f.seek(SeekFrom::Start(pe_off)).map_err(|e| e.to_string())?;
    let mut sig = [0u8; 4];
    f.read_exact(&mut sig).map_err(|e| e.to_string())?;
    if &sig != b"PE\0\0" {
        return Err(format!("PE 签名不对: {}", path.display()));
    }
    Ok(())
}

/// 在 `dir` 里挑最近修改的 `.exe`（忽略 `.part` / 非 exe）；优先文件名含 `FreshPC` 的。
pub fn pick_latest_update_exe(dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut best_freshpc: Option<(std::time::SystemTime, String, PathBuf)> = None;
    let mut best_any: Option<(std::time::SystemTime, String, PathBuf)> = None;
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".exe") || lower.ends_with(".old") || lower.ends_with(".tmp") {
            continue;
        }
        let mt = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        let newer = |best: &Option<(std::time::SystemTime, String, PathBuf)>,
                     cand: &(std::time::SystemTime, String, PathBuf)| {
            match best {
                None => true,
                Some((bt, bn, _)) => cand.0 > *bt || (cand.0 == *bt && cand.1 > *bn),
            }
        };
        let cand = (mt, name, p);
        if newer(&best_any, &cand) {
            best_any = Some(cand.clone());
        }
        if lower.contains("freshpc") && newer(&best_freshpc, &cand) {
            best_freshpc = Some(cand);
        }
    }
    best_freshpc.or(best_any).map(|(_, _, p)| p)
}

fn retry_io<T, F: FnMut() -> std::io::Result<T>>(
    mut op: F,
    attempts: u32,
    delay: Duration,
) -> std::io::Result<T> {
    let mut last: Option<std::io::Error> = None;
    for i in 0..attempts.max(1) {
        match op() {
            Ok(v) => return Ok(v),
            Err(e) => {
                last = Some(e);
                if i + 1 < attempts {
                    std::thread::sleep(delay);
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("retry failed")))
}

/// 把 `source` 换到 `target` 位置：先备份旧文件为 `<target>.old`，再拷成 `<target>.new` 后改名到位；
/// 任一步失败都回滚（`.old` 改回 `target`）。只动文件，不涉及进程/重启（便于单测）。
pub fn swap_in_new_exe(source: &Path, target: &Path) -> Result<(), String> {
    if source == target {
        return Err("source 与 target 是同一个文件".to_string());
    }
    let source_meta = std::fs::metadata(source)
        .map_err(|e| format!("新版本文件不可用 {}: {}", source.display(), e))?;
    if !source_meta.is_file() {
        return Err(format!("新版本不是文件: {}", source.display()));
    }
    let expected_len = source_meta.len();
    let file_name = target
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("target 文件名不合法: {}", target.display()))?;
    let backup = target.with_file_name(format!("{}.old", file_name));
    let tmp = target.with_file_name(format!("{}.new", file_name));

    let _ = std::fs::remove_file(&tmp);
    if backup.exists() {
        let _ = std::fs::remove_file(&backup);
    }

    // 1) 旧 exe 改名备份（老进程刚退出，杀软/索引器可能还短暂占用 → 重试）
    let had_target = target.exists();
    if had_target {
        retry_io(
            || std::fs::rename(target, &backup),
            40,
            Duration::from_millis(250),
        )
        .map_err(|e| {
            format!(
                "备份旧 exe 失败（{} → {}）: {}",
                target.display(),
                backup.display(),
                e
            )
        })?;
    }

    // 2) 新 exe 拷到同目录临时文件，再改名到位
    let place = || -> Result<(), String> {
        let copied = std::fs::copy(source, &tmp).map_err(|e| format!("复制新 exe 失败: {}", e))?;
        if copied != expected_len {
            return Err(format!(
                "复制字节数不一致（{} != {}）",
                copied, expected_len
            ));
        }
        retry_io(
            || std::fs::rename(&tmp, target),
            40,
            Duration::from_millis(250),
        )
        .map_err(|e| format!("新 exe 改名到位失败: {}", e))?;
        let landed = std::fs::metadata(target).map(|m| m.len()).unwrap_or(0);
        if landed != expected_len {
            return Err(format!(
                "落地文件大小不对（{} != {}）",
                landed, expected_len
            ));
        }
        Ok(())
    };
    if let Err(e) = place() {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(target);
        if had_target && backup.exists() {
            return match retry_io(
                || std::fs::rename(&backup, target),
                40,
                Duration::from_millis(250),
            ) {
                Ok(()) => Err(format!("{}；已回滚到旧版本", e)),
                Err(re) => Err(format!(
                    "{}；回滚也失败（{}），旧 exe 备份在 {}",
                    e,
                    re,
                    backup.display()
                )),
            };
        }
        return Err(e);
    }
    let _ = std::fs::remove_file(&backup);
    Ok(())
}

#[cfg(windows)]
fn wait_for_pid_exit(pid: u32, timeout: Duration) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    let deadline = Instant::now() + timeout;
    loop {
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let ms = remaining.as_millis().min(u32::MAX as u128) as u32;
                let r = WaitForSingleObject(h, ms);
                CloseHandle(h);
                return r == WAIT_OBJECT_0;
            }
            // ERROR_INVALID_PARAMETER = pid 不存在（已经退出）
            if GetLastError() == ERROR_INVALID_PARAMETER {
                return true;
            }
            // 其它错误（如 ERROR_ACCESS_DENIED）：不能断定已退出 → 轮询到超时
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

#[cfg(not(windows))]
fn wait_for_pid_exit(_pid: u32, _timeout: Duration) -> bool {
    true
}

fn spawn_detached(
    exe: &Path,
    args: &[OsString],
    cwd: Option<&Path>,
) -> std::io::Result<std::process::Child> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

#[derive(Debug, Clone, PartialEq)]
pub struct HelperArgs {
    pub pid: u32,
    pub target: PathBuf,
    pub source: PathBuf,
}

pub fn parse_helper_args(args: &[String]) -> Result<HelperArgs, String> {
    if args.len() < 3 {
        return Err(format!(
            "参数不足（需要 <pid> <target> <source>，实际 {} 个）",
            args.len()
        ));
    }
    let pid: u32 = args[0]
        .parse()
        .map_err(|_| format!("pid 不合法: {}", args[0]))?;
    if args[1].trim().is_empty() || args[2].trim().is_empty() {
        return Err("target/source 不能为空".to_string());
    }
    Ok(HelperArgs {
        pid,
        target: PathBuf::from(&args[1]),
        source: PathBuf::from(&args[2]),
    })
}

fn launch_target(target: &Path) -> std::io::Result<std::process::Child> {
    spawn_detached(target, &[], target.parent())
}

/// 跨进程互斥锁：`%APPDATA%\FreshPC\cache\updates\apply.lock`（`create_new` 原子创建，Drop 删除）。
struct HelperLock {
    path: PathBuf,
}

impl Drop for HelperLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn acquire_helper_lock(dir: &Path) -> Result<HelperLock, String> {
    use std::io::Write;
    let path = dir.join("apply.lock");
    let _ = std::fs::create_dir_all(dir);
    for i in 0..15 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                let _ = write!(f, "{}", std::process::id());
                return Ok(HelperLock { path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // 陈旧锁（>10 分钟，比如上一个助手被杀）直接清掉
                let stale = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d > Duration::from_secs(600))
                    .unwrap_or(false);
                if stale {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                if i == 14 {
                    return Err("另一个更新助手正在运行（apply.lock 存在）".to_string());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Err(format!("创建 apply.lock 失败: {}", e)),
        }
    }
    Err("获取更新锁失败".to_string())
}

/// 更新助手主流程（由 `maybe_run_update_helper` 在 main 里调用）：等旧进程退出 → 替换 → 重启；
/// 失败回滚并重新拉起旧版本。返回退出码（0 成功）。
pub fn run_update_helper(args: &[String]) -> i32 {
    let dir = paths::updates_dir();
    let log = |m: &str| append_log(&dir, m);
    let parsed = match parse_helper_args(args) {
        Ok(p) => p,
        Err(e) => {
            log(&format!("helper: 参数错误: {}", e));
            return 2;
        }
    };
    // 同时只允许一个更新助手动 exe（防重复触发/多实例并发替换）
    let _lock = match acquire_helper_lock(&dir) {
        Ok(l) => l,
        Err(e) => {
            log(&format!("helper: {}，放弃本次替换", e));
            return 8;
        }
    };
    log(&format!(
        "helper: 开始等待旧进程退出 old_pid={} target={} source={}",
        parsed.pid,
        parsed.target.display(),
        parsed.source.display()
    ));
    if let Err(e) = verify_pe_header(&parsed.source) {
        log(&format!("helper: 新 exe 校验失败: {}", e));
        let _ = launch_target(&parsed.target);
        return 3;
    }
    if !wait_for_pid_exit(parsed.pid, Duration::from_secs(60)) {
        log("helper: 等旧进程退出超时（60s），放弃替换（未改动任何文件）");
        return 4;
    }
    // 给系统一点时间释放 exe 的文件句柄/映射
    std::thread::sleep(Duration::from_millis(400));
    match swap_in_new_exe(&parsed.source, &parsed.target) {
        Ok(()) => {
            log("helper: 替换成功，重启新版本");
            match launch_target(&parsed.target) {
                Ok(_) => 0,
                Err(e) => {
                    log(&format!("helper: 新版本已就位但启动失败: {}", e));
                    6
                }
            }
        }
        Err(e) => {
            log(&format!("helper: 替换失败: {}", e));
            // swap_in_new_exe 失败时已回滚旧 exe；尝试重新拉起旧版本
            match launch_target(&parsed.target) {
                Ok(_) => 5,
                Err(e2) => {
                    log(&format!("helper: 回滚后重启旧版本也失败: {}", e2));
                    7
                }
            }
        }
    }
}

/// main() 入口检查：带 `--freshpc-apply-update` 参数时以更新助手模式运行并返回退出码。
pub fn maybe_run_update_helper() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let idx = args.iter().position(|a| a == UPDATE_HELPER_ARG)?;
    Some(run_update_helper(&args[idx + 1..]))
}

/// 替换自身并重启：起一个「更新助手」进程（用新 exe 自身带参数运行），当前进程稍后退出。
/// 只接受 `%APPDATA%\FreshPC\cache\updates\` 下由 `download_self_update` 下载的 exe。
pub fn apply_self_update(
    app: &AppHandle,
    file_path: Option<&str>,
) -> Result<ApplySelfUpdateResult, String> {
    static APPLYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if APPLYING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("自身更新替换已在启动中".to_string());
    }
    let res = apply_self_update_inner(app, file_path);
    if res.is_err() {
        APPLYING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    res
}

fn apply_self_update_inner(
    app: &AppHandle,
    file_path: Option<&str>,
) -> Result<ApplySelfUpdateResult, String> {
    let target = std::env::current_exe().map_err(|e| format!("取当前 exe 路径失败: {}", e))?;
    let dir = paths::updates_dir();
    let source = match file_path.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => pick_latest_update_exe(&dir).ok_or_else(|| {
            format!(
                "{} 里没有可用的更新 exe，请先调用 download_self_update",
                dir.display()
            )
        })?,
    };
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    // 只允许 updates 目录下的文件（防止被传入任意 exe 当助手/覆盖自己）
    let source_canon = std::fs::canonicalize(&source)
        .map_err(|e| format!("新版本文件不可用 {}: {}", source.display(), e))?;
    let dir_canon = std::fs::canonicalize(&dir).map_err(|e| {
        format!(
            "更新目录不可用 {}: {}（请先调用 download_self_update）",
            dir.display(),
            e
        )
    })?;
    if source_canon.parent() != Some(dir_canon.as_path()) {
        return Err(format!(
            "只允许使用 {} 下已下载的更新文件（收到 {}）",
            dir.display(),
            source.display()
        ));
    }
    let source = source_canon;
    if canon(&source) == canon(&target) {
        return Err("更新文件就是当前运行的程序，无需替换".to_string());
    }
    verify_pe_header(&source)?;

    let pid = std::process::id();
    let args: Vec<OsString> = vec![
        OsString::from(UPDATE_HELPER_ARG),
        OsString::from(pid.to_string()),
        target.as_os_str().to_os_string(),
        source.as_os_str().to_os_string(),
    ];
    let child = spawn_detached(&source, &args, target.parent()).map_err(|e| {
        format!(
            "启动更新助手失败（{}）: {}",
            source.display(),
            e
        )
    })?;
    // 不 wait 它：让它独立运行；本地 Child 句柄直接丢弃
    let helper_pid = child.id();
    drop(child);

    append_log(
        &dir,
        &format!(
            "apply: 请求更新 helper_pid={} target={} source={}",
            helper_pid,
            target.display(),
            source.display()
        ),
    );

    // 先把命令结果返回给前端，再退出当前进程（助手会等我们退出后替换并重启）
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(600)).await;
        handle.exit(0);
    });

    let log_path = update_log_path();
    Ok(ApplySelfUpdateResult {
        pid,
        target_exe: target.to_string_lossy().to_string(),
        source_exe: source.to_string_lossy().to_string(),
        log_path: log_path.to_string_lossy().to_string(),
        message: format!(
            "已启动更新助手（pid {}）：当前进程约 0.6 秒后退出，助手会替换 exe 并重启；失败会自动回滚到旧版本（日志 {}）。",
            helper_pid,
            log_path.display()
        ),
    })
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

    /// CI 的 4 段版本号（`<tauri.conf.json version>.<GITHUB_RUN_NUMBER>`）比较规则。
    #[test]
    fn version_comparison_four_segments() {
        // 本地 dev 的 exe（0.1.0）看到 CI 发布的 v0.1.0.N → 有更新
        assert!(version_newer("0.1.0.1", "0.1.0"));
        assert!(version_newer("v0.1.0.7", "0.1.0"));
        // CI 的 exe（内嵌 0.1.0.N）看到自己这一版 → 不算有更新
        assert!(!version_newer("0.1.0.7", "0.1.0.7"));
        assert!(!version_newer("v0.1.0.7", "0.1.0.7"));
        // 看到更新的 build 号 → 有更新（按数字比，不是字符串比）
        assert!(version_newer("0.1.0.8", "0.1.0.7"));
        assert!(version_newer("0.1.0.100", "0.1.0.99"));
        assert!(!version_newer("0.1.0.99", "0.1.0.100"));
        // 4 段与 3 段补齐比较（缺的段按 0）
        assert!(!version_newer("0.1.0", "0.1.0.0"));
        assert!(!version_newer("0.1.0.0", "0.1.0"));
        // 提升语义版本后比所有旧 build 新
        assert!(version_newer("0.2.0.1", "0.1.0.999"));
        assert!(!version_newer("0.1.0.999", "0.2.0.1"));
    }

    /// exe 内嵌的当前版本：格式合法；有 `FRESHPC_BUILD_VERSION` 时等于它，否则回退 `CARGO_PKG_VERSION`。
    #[test]
    fn current_version_matches_build_env_or_cargo_pkg_version() {
        let cur = current_version();
        let parts: Vec<&str> = cur.split('.').collect();
        assert!(
            (parts.len() == 3 || parts.len() == 4)
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())),
            "current_version() = {:?} 应为 X.Y.Z 或 X.Y.Z.N",
            cur
        );
        match option_env!("FRESHPC_BUILD_VERSION") {
            Some(v) if !v.trim().is_empty() => assert_eq!(cur, v.trim()),
            _ => assert_eq!(cur, env!("CARGO_PKG_VERSION")),
        }
        // 自检：同一版本不算更新；补零后的同版本也不算；下一个 build 号才算
        assert!(!version_newer(cur, cur));
        assert!(!version_newer(&format!("v{}", cur), cur));
        let mut next: Vec<u64> = parts.iter().map(|p| p.parse().unwrap()).collect();
        while next.len() < 4 {
            next.push(0);
        }
        next[3] += 1;
        let next_s = format!("{}.{}.{}.{}", next[0], next[1], next[2], next[3]);
        assert!(version_newer(&next_s, cur), "{} 应比 {} 新", next_s, cur);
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

    fn test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "freshpc-selfupdate-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 造一个最小可被 verify_pe_header 接受的假 exe（2KB）。
    fn fake_pe(tag: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 2048];
        buf[0] = b'M';
        buf[1] = b'Z';
        buf[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        buf[0x40..0x44].copy_from_slice(b"PE\0\0");
        buf[0x100] = tag;
        buf
    }

    #[test]
    fn pe_header_validation() {
        let dir = test_dir("pe");
        let good = dir.join("good.exe");
        std::fs::write(&good, fake_pe(1)).unwrap();
        assert!(verify_pe_header(&good).is_ok());

        let bad = dir.join("bad.exe");
        std::fs::write(&bad, vec![0u8; 2048]).unwrap();
        assert!(verify_pe_header(&bad).is_err());

        let small = dir.join("small.exe");
        std::fs::write(&small, b"MZ").unwrap();
        assert!(verify_pe_header(&small).is_err());

        assert!(verify_pe_header(&dir.join("missing.exe")).is_err());
        assert!(verify_pe_header(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_in_new_exe_replaces_and_removes_backup() {
        let dir = test_dir("swap-ok");
        let target = dir.join("FreshPC 测试 带空格.exe");
        let source = dir.join("FreshPC_0.2.0_x64.exe");
        std::fs::write(&target, fake_pe(1)).unwrap();
        std::fs::write(&source, fake_pe(2)).unwrap();
        swap_in_new_exe(&source, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), fake_pe(2));
        assert!(!dir.join("FreshPC 测试 带空格.exe.old").exists());
        assert!(!dir.join("FreshPC 测试 带空格.exe.new").exists());
        // 源文件仍在 updates 目录（下次清理/覆盖）
        assert!(source.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_in_new_exe_rolls_back_on_failure() {
        let dir = test_dir("swap-fail");
        let target = dir.join("freshpc.exe");
        let source = dir.join("new.exe");
        std::fs::write(&target, fake_pe(1)).unwrap();
        std::fs::write(&source, fake_pe(2)).unwrap();
        // 预先用同名目录占住临时落脚点 `<target>.new`，让「备份旧 exe 之后」的复制/改名失败，
        // 强制走回滚路径：旧 target 内容必须原样恢复，且不残留 .old。
        std::fs::create_dir_all(dir.join("freshpc.exe.new")).unwrap();
        let err = swap_in_new_exe(&source, &target).unwrap_err();
        assert!(err.contains("回滚"), "错误里应说明已回滚: {}", err);
        assert_eq!(std::fs::read(&target).unwrap(), fake_pe(1));
        assert!(!dir.join("freshpc.exe.old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_in_new_exe_rejects_directory_source() {
        let dir = test_dir("swap-dir");
        let target = dir.join("freshpc.exe");
        std::fs::write(&target, fake_pe(1)).unwrap();
        let bad_source = dir.join("not-a-file");
        std::fs::create_dir_all(&bad_source).unwrap();
        assert!(swap_in_new_exe(&bad_source, &target).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), fake_pe(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_in_new_exe_same_path_rejected() {
        let dir = test_dir("swap-same");
        let target = dir.join("freshpc.exe");
        std::fs::write(&target, fake_pe(1)).unwrap();
        assert!(swap_in_new_exe(&target, &target).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pick_latest_update_exe_ignores_part_and_old() {
        let dir = test_dir("pick");
        std::fs::write(dir.join("FreshPC_0.2.0_x64.exe.part"), fake_pe(1)).unwrap();
        std::fs::write(dir.join("FreshPC_0.2.0_x64.exe.old"), fake_pe(1)).unwrap();
        std::fs::write(dir.join("notes.txt"), b"hi").unwrap();
        assert!(pick_latest_update_exe(&dir).is_none());
        let exe = dir.join("FreshPC_0.2.0_x64.exe");
        std::fs::write(&exe, fake_pe(1)).unwrap();
        assert_eq!(pick_latest_update_exe(&dir).unwrap(), exe);

        // 就算别的 .exe 更新，也优先名字含 FreshPC 的更新包
        let other = dir.join("unrelated.exe");
        std::fs::write(&other, fake_pe(2)).unwrap();
        let newer = std::time::SystemTime::now() + Duration::from_secs(60);
        let set_mtime = |p: &Path, t: std::time::SystemTime| {
            let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
            f.set_modified(t).unwrap();
        };
        let older = std::time::SystemTime::now() - Duration::from_secs(60);
        set_mtime(&exe, older);
        set_mtime(&other, newer);
        assert_eq!(pick_latest_update_exe(&dir).unwrap(), exe);
        // 没有 FreshPC 名字的候选时退而求其次
        std::fs::remove_file(&exe).unwrap();
        assert_eq!(pick_latest_update_exe(&dir).unwrap(), other);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn helper_lock_is_exclusive_and_released_on_drop() {
        let dir = test_dir("lock");
        let lock = acquire_helper_lock(&dir).unwrap();
        assert!(dir.join("apply.lock").exists());
        // 同名锁还在：第二次获取（短等 3s）应失败
        let _ = std::fs::write(dir.join("apply.lock"), b"x");
        assert!(acquire_helper_lock(&dir).is_err());
        drop(lock);
        assert!(!dir.join("apply.lock").exists());
        let again = acquire_helper_lock(&dir).unwrap();
        drop(again);
        assert!(!dir.join("apply.lock").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn helper_args_parsing() {
        let ok = parse_helper_args(&[
            "1234".to_string(),
            "C:\\Program Files\\Fresh PC\\freshpc 中文.exe".to_string(),
            "C:\\Users\\我\\AppData\\Roaming\\FreshPC\\cache\\updates\\FreshPC_0.2.0_x64.exe"
                .to_string(),
        ])
        .unwrap();
        assert_eq!(ok.pid, 1234);
        assert_eq!(ok.target, PathBuf::from("C:\\Program Files\\Fresh PC\\freshpc 中文.exe"));
        assert!(ok.source.ends_with("FreshPC_0.2.0_x64.exe"));

        assert!(parse_helper_args(&[]).is_err());
        assert!(parse_helper_args(&["x".to_string(), "a".to_string(), "b".to_string()]).is_err());
        assert!(parse_helper_args(&["1".to_string(), "".to_string(), "b".to_string()]).is_err());
    }
}
