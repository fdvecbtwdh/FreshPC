//! 下载：选源（手动指定 / 测速自动）、流式下载到缓存目录、进度事件、sha256 校验、
//! 连续 2 个 1s 窗口速度 < 100KB/s 就切到下一个候选源。

use crate::catalog::{self, AppDoc};
use crate::mirrors::{self, MirrorsConfig};
use crate::paths;
use crate::resolver::{self, CandidateSource};
use crate::settings;
use crate::speedtest::{self, ProbeResult};
use futures_util::StreamExt;
use reqwest::header::CONTENT_LENGTH;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const EVENT_PROGRESS: &str = "download://progress";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub app_id: String,
    pub source_id: String,
    pub url: String,
    /// "probing" | "downloading" | "switching" | "verifying" | "done" | "error"
    pub stage: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed_bps: u64,
    pub percent: Option<f64>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadAttempt {
    pub source_id: String,
    pub url: String,
    /// "ok" | "http_error" | "network_error" | "timeout" | "low_speed" |
    /// "sha256_mismatch" | "io_error"
    pub outcome: String,
    pub bytes: u64,
    pub speed_bps: u64,
    pub error: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub app_id: String,
    pub app_name: String,
    pub source_id: String,
    pub url: String,
    pub file_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub sha256_expected: Option<String>,
    /// Some(true)=校验通过；None=该源没有提供 sha256（无法校验）
    pub verified: Option<bool>,
    pub version: Option<String>,
    pub attempts: Vec<DownloadAttempt>,
    pub elapsed_ms: u64,
}

struct CompletedFile {
    path: PathBuf,
    file_name: String,
    size: u64,
    sha256: String,
    sha_expected: Option<String>,
    verified: Option<bool>,
    elapsed_ms: u64,
    avg_speed_bps: u64,
}

/// 低速窗口判定（纯函数，方便单测）：返回 (新的连续低速窗口数, 是否应该切源)。
/// 一个窗口内平均速度低于 `min_speed_bps` 记一次；连续 `low_limit` 次就切源，
/// 中间只要有一个窗口达标就清零（避免冷启动/网络抖动误判）。
pub fn next_low_windows(
    prev_low: u32,
    window_bytes: u64,
    elapsed_ms: u64,
    min_speed_bps: u64,
    low_limit: u32,
) -> (u32, bool) {
    let elapsed_ms = elapsed_ms.max(1);
    let speed = window_bytes.saturating_mul(1000) / elapsed_ms;
    let low = if speed < min_speed_bps { prev_low + 1 } else { 0 };
    (low, low >= low_limit.max(1))
}

struct AttemptFailure {
    outcome: String,
    bytes: u64,
    speed_bps: u64,
    error: Option<String>,
    elapsed_ms: u64,
}

fn download_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .user_agent(format!("FreshPC/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("download client")
    })
}

fn active_downloads() -> &'static tokio::sync::Mutex<HashSet<String>> {
    static A: OnceLock<tokio::sync::Mutex<HashSet<String>>> = OnceLock::new();
    A.get_or_init(|| tokio::sync::Mutex::new(HashSet::new()))
}

fn emit_progress(handle: Option<&AppHandle>, p: &DownloadProgress) {
    if let Some(h) = handle {
        let _ = h.emit(EVENT_PROGRESS, p);
    }
}

pub fn ext_for_installer(installer_type: &str) -> &'static str {
    match installer_type.to_ascii_lowercase().as_str() {
        "msi" | "wix" | "msix" => ".msi",
        "zip" => ".zip",
        _ => ".exe",
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = (bytes[i + 1] as char).to_digit(16);
            let l = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (h, l) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ' ' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() || trimmed == ".." {
        "download".to_string()
    } else {
        trimmed
    }
}

/// 从 URL 里推文件名（取最后一段 path；有查询参数且是已知附件名也认）。
pub fn filename_from_url(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    // 查询参数里直接给了文件名（Epic 的 ?launcherfilename=EpicInstaller-x.msi）
    for (k, v) in u.query_pairs() {
        if k.to_ascii_lowercase().contains("filename") && v.contains('.') {
            let name = sanitize_file_name(&v);
            if name.contains('.') {
                return Some(name);
            }
        }
    }
    let seg = u.path_segments()?.last()?;
    let decoded = percent_decode(seg);
    if decoded.is_empty() || !decoded.contains('.') || decoded.starts_with('.') {
        return None;
    }
    Some(sanitize_file_name(&decoded))
}

fn resolve_file_name(url: &str, final_url: &str, installer_type: &str, app_id: &str) -> String {
    if let Some(n) = filename_from_url(final_url) {
        return n;
    }
    if let Some(n) = filename_from_url(url) {
        return n;
    }
    format!("{}-setup{}", app_id, ext_for_installer(installer_type))
}

async fn try_candidate(
    handle: Option<&AppHandle>,
    app: &AppDoc,
    cand: &CandidateSource,
    cfg: &MirrorsConfig,
    dest_dir: &Path,
) -> Result<CompletedFile, AttemptFailure> {
    let started = Instant::now();
    let min_speed = cfg.speed_test.min_speed_bytes_per_sec;
    let low_limit = cfg.speed_test.consecutive_low_windows.max(1);
    let window_ms = cfg.speed_test.window_ms.max(500);

    let fail = |outcome: &str, error: String, bytes: u64, speed: u64| AttemptFailure {
        outcome: outcome.to_string(),
        bytes,
        speed_bps: speed,
        error: Some(error),
        elapsed_ms: started.elapsed().as_millis() as u64,
    };

    let resp = match download_client().get(&cand.url).send().await {
        Ok(r) => r,
        Err(e) => return Err(fail("network_error", e.to_string(), 0, 0)),
    };
    let status = resp.status().as_u16();
    if !(status == 200 || status == 206) {
        return Err(fail("http_error", format!("HTTP {}", status), 0, 0));
    }
    let total: Option<u64> = if status == 200 {
        resp.headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
    } else {
        None
    };

    let final_url = resp.url().to_string();
    let file_name = resolve_file_name(&cand.url, &final_url, &app.installer.kind, &app.id);
    if let Err(e) = tokio::fs::create_dir_all(dest_dir).await {
        return Err(fail("io_error", format!("创建缓存目录失败: {}", e), 0, 0));
    }
    let part_path = dest_dir.join(format!("{}.part", file_name));
    let final_path = dest_dir.join(&file_name);

    let mut file = match tokio::fs::File::create(&part_path).await {
        Ok(f) => f,
        Err(e) => return Err(fail("io_error", format!("创建文件失败: {}", e), 0, 0)),
    };

    emit_progress(
        handle,
        &DownloadProgress {
            app_id: app.id.clone(),
            source_id: cand.id.clone(),
            url: cand.url.clone(),
            stage: "downloading".to_string(),
            downloaded: 0,
            total,
            speed_bps: 0,
            percent: total.map(|_| 0.0),
            message: None,
        },
    );

    use tokio::io::AsyncWriteExt;
    let mut stream = resp.bytes_stream();
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut window_start = Instant::now();
    let mut window_bytes: u64 = 0;
    let mut low_windows: u32 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_emit_bytes: u64 = 0;
    let mut last_speed: u64 = 0;

    loop {
        let next = tokio::time::timeout(Duration::from_secs(15), stream.next()).await;
        let chunk = match next {
            Ok(Some(Ok(c))) => c,
            Ok(Some(Err(e))) => {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(fail("network_error", e.to_string(), downloaded, last_speed));
            }
            Ok(None) => break,
            Err(_) => {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(fail(
                    "timeout",
                    "15 秒没有收到数据，判定卡死".to_string(),
                    downloaded,
                    last_speed,
                ));
            }
        };
        if let Err(e) = file.write_all(&chunk).await {
            drop(file);
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(fail("io_error", format!("写文件失败: {}", e), downloaded, last_speed));
        }
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        window_bytes += chunk.len() as u64;

        // 速度窗口（配置的 windowMs，默认 3s）：连续 N 次低于阈值就切源
        let win_elapsed = window_start.elapsed();
        if win_elapsed >= Duration::from_millis(window_ms) {
            let ms = win_elapsed.as_millis().max(1) as u64;
            last_speed = window_bytes.saturating_mul(1000) / ms;
            let (next_low, should_switch) =
                next_low_windows(low_windows, window_bytes, ms, min_speed, low_limit);
            low_windows = next_low;
            window_start = Instant::now();
            window_bytes = 0;
            if should_switch {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(fail(
                    "low_speed",
                    format!(
                        "连续 {} 个窗口速度低于 {} B/s（最近 {} B/s），切换下一个源",
                        low_limit, min_speed, last_speed
                    ),
                    downloaded,
                    last_speed,
                ));
            }
        }

        if last_emit.elapsed() >= Duration::from_millis(250) {
            let emit_ms = last_emit.elapsed().as_millis().max(1) as u64;
            last_speed = downloaded.saturating_sub(last_emit_bytes).saturating_mul(1000) / emit_ms;
            last_emit_bytes = downloaded;
            emit_progress(
                handle,
                &DownloadProgress {
                    app_id: app.id.clone(),
                    source_id: cand.id.clone(),
                    url: cand.url.clone(),
                    stage: "downloading".to_string(),
                    downloaded,
                    total,
                    speed_bps: last_speed,
                    percent: total.map(|t| {
                        if t == 0 {
                            100.0
                        } else {
                            (downloaded as f64) * 100.0 / (t as f64)
                        }
                    }),
                    message: None,
                },
            );
            last_emit = Instant::now();
        }
    }

    if let Err(e) = file.flush().await {
        drop(file);
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(fail("io_error", format!("flush 失败: {}", e), downloaded, last_speed));
    }
    drop(file);

    // 校验 sha256（有就校验）
    let sha256 = hex::encode(hasher.finalize());
    let sha_expected = cand.sha256.clone();
    let verified = match sha_expected.as_deref() {
        Some(exp) => {
            emit_progress(
                handle,
                &DownloadProgress {
                    app_id: app.id.clone(),
                    source_id: cand.id.clone(),
                    url: cand.url.clone(),
                    stage: "verifying".to_string(),
                    downloaded,
                    total,
                    speed_bps: last_speed,
                    percent: Some(100.0),
                    message: Some(format!("校验 sha256 期望 {}", exp)),
                },
            );
            if !exp.eq_ignore_ascii_case(&sha256) {
                let _ = tokio::fs::remove_file(&part_path).await;
                return Err(fail(
                    "sha256_mismatch",
                    format!("sha256 不匹配：期望 {} 实际 {}", exp, sha256),
                    downloaded,
                    last_speed,
                ));
            }
            Some(true)
        }
        None => None,
    };

    if let Err(e) = paths::replace_file(&part_path, &final_path) {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(fail("io_error", format!("重命名失败: {}", e), downloaded, last_speed));
    }

    let elapsed_ms = (started.elapsed().as_millis() as u64).max(1);
    Ok(CompletedFile {
        path: final_path,
        file_name,
        size: downloaded,
        sha256,
        sha_expected,
        verified,
        elapsed_ms,
        avg_speed_bps: downloaded.saturating_mul(1000) / elapsed_ms,
    })
}

async fn download_inner(handle: Option<&AppHandle>, app_id: &str) -> Result<DownloadResult, String> {
    let started = Instant::now();
    let (app, _origin) = catalog::load_app(app_id)?;
    let cfg: MirrorsConfig = mirrors::load();
    let settings = settings::load();

    let resolved = resolver::resolve_doc(&app, &cfg).await;
    if resolved.candidates.is_empty() {
        return Err(format!(
            "{} 没有可自动下载的候选源{}",
            app_id,
            resolved
                .note
                .as_deref()
                .map(|n| format!("（{}）", n))
                .unwrap_or_default()
        ));
    }

    let pinned = settings.pinned_sources.get(app_id).cloned();
    let pinned_matches = pinned
        .as_deref()
        .map(|p| {
            resolved
                .candidates
                .iter()
                .any(|c| c.id == p || c.source_id == p)
        })
        .unwrap_or(false);

    let probes: Vec<ProbeResult> = if pinned_matches {
        Vec::new()
    } else {
        emit_progress(
            handle,
            &DownloadProgress {
                app_id: app_id.to_string(),
                source_id: String::new(),
                url: String::new(),
                stage: "probing".to_string(),
                downloaded: 0,
                total: None,
                speed_bps: 0,
                percent: None,
                message: Some(format!("测速 {} 个候选源…", resolved.candidates.len())),
            },
        );
        speedtest::probe_candidates(&resolved.candidates, &cfg.speed_test).await
    };

    let ordered = speedtest::order_candidates(
        &resolved.candidates,
        &probes,
        if pinned_matches { pinned.as_deref() } else { None },
    );

    let dest_dir = paths::app_download_dir(app_id);
    let mut attempts: Vec<DownloadAttempt> = Vec::new();

    for cand in &ordered {
        match try_candidate(handle, &app, cand, &cfg, &dest_dir).await {
            Ok(done) => {
                emit_progress(
                    handle,
                    &DownloadProgress {
                        app_id: app_id.to_string(),
                        source_id: cand.id.clone(),
                        url: cand.url.clone(),
                        stage: "done".to_string(),
                        downloaded: done.size,
                        total: Some(done.size),
                        speed_bps: 0,
                        percent: Some(100.0),
                        message: Some(format!("已保存到 {}", done.path.display())),
                    },
                );
                attempts.push(DownloadAttempt {
                    source_id: cand.id.clone(),
                    url: cand.url.clone(),
                    outcome: "ok".to_string(),
                    bytes: done.size,
                    speed_bps: done.avg_speed_bps,
                    error: None,
                    elapsed_ms: done.elapsed_ms,
                });
                return Ok(DownloadResult {
                    app_id: app_id.to_string(),
                    app_name: app.name_zh.clone(),
                    source_id: cand.id.clone(),
                    url: cand.url.clone(),
                    file_path: done.path.to_string_lossy().to_string(),
                    file_name: done.file_name,
                    size_bytes: done.size,
                    sha256: done.sha256,
                    sha256_expected: done.sha_expected,
                    verified: done.verified,
                    version: resolved.version.clone(),
                    attempts,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                });
            }
            Err(f) => {
                emit_progress(
                    handle,
                    &DownloadProgress {
                        app_id: app_id.to_string(),
                        source_id: cand.id.clone(),
                        url: cand.url.clone(),
                        stage: "switching".to_string(),
                        downloaded: f.bytes,
                        total: None,
                        speed_bps: f.speed_bps,
                        percent: None,
                        message: f.error.clone(),
                    },
                );
                attempts.push(DownloadAttempt {
                    source_id: cand.id.clone(),
                    url: cand.url.clone(),
                    outcome: f.outcome,
                    bytes: f.bytes,
                    speed_bps: f.speed_bps,
                    error: f.error,
                    elapsed_ms: f.elapsed_ms,
                });
            }
        }
    }

    emit_progress(
        handle,
        &DownloadProgress {
            app_id: app_id.to_string(),
            source_id: String::new(),
            url: String::new(),
            stage: "error".to_string(),
            downloaded: 0,
            total: None,
            speed_bps: 0,
            percent: None,
            message: Some("所有候选源都失败了".to_string()),
        },
    );
    Err(format!(
        "所有候选源都失败（共 {} 个）：{}",
        attempts.len(),
        attempts
            .iter()
            .map(|a| format!("{}={}", a.source_id, a.outcome))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// Tauri command：下载某个程序到 `%APPDATA%\FreshPC\cache\downloads\<id>\`。
pub async fn download_app(handle: AppHandle, app_id: &str) -> Result<DownloadResult, String> {
    if !paths::is_safe_id(app_id) {
        return Err(format!("非法 id: {}", app_id));
    }
    {
        let mut active = active_downloads().lock().await;
        if !active.insert(app_id.to_string()) {
            return Err(format!("{} 正在下载中", app_id));
        }
    }
    let res = download_inner(Some(&handle), app_id).await;
    active_downloads().lock().await.remove(app_id);
    res
}

/// 测试用：不带 AppHandle（不发进度事件）。
#[cfg(test)]
pub async fn download_app_headless(app_id: &str) -> Result<DownloadResult, String> {
    download_inner(None, app_id).await
}

/// 缓存里最近下载好的安装包（install 用）。
pub fn latest_downloaded_file(app_id: &str) -> Option<PathBuf> {
    let dir = paths::app_download_dir(app_id);
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        if p.extension().and_then(|s| s.to_str()) == Some("part") {
            continue;
        }
        let modified = e
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        match &best {
            Some((t, _)) if *t >= modified => {}
            _ => best = Some((modified, p)),
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_from_plain_url() {
        assert_eq!(
            filename_from_url("https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe")
                .as_deref(),
            Some("SteamSetup.exe")
        );
        assert_eq!(
            filename_from_url("https://github.com/a/b/releases/download/v1/My%20App-1.0.exe")
                .as_deref(),
            Some("My App-1.0.exe")
        );
        assert_eq!(
            filename_from_url("https://dl.dl/S/setup_x64.exe?token=abc").as_deref(),
            Some("setup_x64.exe")
        );
        assert_eq!(filename_from_url("https://example.com/"), None);
        assert_eq!(filename_from_url("https://example.com/download"), None);
    }

    #[test]
    fn filename_from_epic_query_param() {
        let u = "https://epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/Windows/EpicInstaller-20.3.3.msi?launcherfilename=EpicInstaller-20.3.3.msi";
        assert_eq!(filename_from_url(u).as_deref(), Some("EpicInstaller-20.3.3.msi"));
    }

    #[test]
    fn filename_fallback_by_installer_type() {
        assert_eq!(
            resolve_file_name("https://example.com/download", "https://example.com/download", "wix", "epic-games"),
            "epic-games-setup.msi"
        );
        assert_eq!(
            resolve_file_name("https://example.com/download", "https://example.com/download", "inno", "pdfgear"),
            "pdfgear-setup.exe"
        );
        assert_eq!(
            resolve_file_name("https://example.com/x", "https://example.com/x", "zip", "dragonkms"),
            "dragonkms-setup.zip"
        );
    }

    #[test]
    fn sanitize_blocks_traversal() {
        assert_eq!(sanitize_file_name("../../evil.exe"), "_.._evil.exe");
        assert_eq!(sanitize_file_name("a/b\\c.exe"), "a_b_c.exe");
        assert!(!sanitize_file_name("..").contains(".."));
    }

    #[test]
    fn low_speed_window_requires_consecutive_low_windows() {
        let min = 102400;
        // 1 个窗口 3s 内 200KB → ~66KB/s < 100KB/s → 记一次，不切
        let (low, switch) = next_low_windows(0, 200_000, 3000, min, 2);
        assert_eq!(low, 1);
        assert!(!switch);
        // 连续第二个窗口仍低 → 切源
        let (low, switch) = next_low_windows(low, 150_000, 3000, min, 2);
        assert_eq!(low, 2);
        assert!(switch);
        // 中间达标一次就清零：100KB/s 以上（3s 内 400KB）→ 0
        let (low, switch) = next_low_windows(1, 400_000, 3000, min, 2);
        assert_eq!(low, 0);
        assert!(!switch);
        // 达标后再次低速 → 重新从 1 开始
        let (low, switch) = next_low_windows(low, 100_000, 3000, min, 2);
        assert_eq!(low, 1);
        assert!(!switch);
        // 阈值边界：刚好 102400 B/s → 达标
        let (low, _) = next_low_windows(1, 307_200, 3000, min, 2);
        assert_eq!(low, 0);
    }

    #[test]
    fn percent_decode_works() {
        assert_eq!(percent_decode("My%20App%2D1.exe"), "My App-1.exe");
        assert_eq!(percent_decode("plain.exe"), "plain.exe");
        assert_eq!(percent_decode("bad%zz.exe"), "bad%zz.exe");
    }
}
