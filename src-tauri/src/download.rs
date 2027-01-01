//! 下载：选源（手动指定 / 测速自动）、aria2 风格多线程分段下载（Range 并发写同一 `.part`）、
//! 进度事件、sha256 校验、连续 2 个 1s 窗口速度 < 100KB/s 就切到下一个候选源。
//!
//! 分段下载流程（每个候选源）：
//! 1. 探测：`GET Range: bytes=0-0` → `206` + `Content-Range: bytes 0-0/<total>` 说明支持 Range
//!    且拿到总大小；`200` = 服务器忽略 Range（该响应的 body 就是完整文件，直接走单连接）。
//! 2. 切分：总大小 / 连接数（settings.json 的 `downloadConnections`，默认 16，上限 32；每段最小 1MB），
//!    拿不到总大小或切不出 ≥2 段就回落单连接。
//! 3. 并发：每段一条独立 `GET Range: bytes=a-b`，各自打开同一个 `.part` 文件、seek 到自己的偏移写；
//!    每段内部失败（网络/超时/5xx）从已写偏移续传重试；整段重试仍失败就「重新切分剩余部分」塞回队列；
//!    任一连接收到 `200`（服务器其实忽略 Range）→ 丢掉 `.part` 退回单连接重下。
//! 4. 汇总：`downloaded` = 各连接已写字节之和（`AtomicU64`），速度 = 总字节增量 / 时间；
//!    低速窗口判定用的是所有连接的**总速度**。完成后流式读 `.part` 算 sha256，再原子替换目标文件。

use crate::catalog::{self, AppDoc};
use crate::mirrors::{self, MirrorsConfig};
use crate::paths;
use crate::resolver::{self, CandidateSource};
use crate::settings;
use crate::speedtest::{self, ProbeResult};
use futures_util::StreamExt;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

pub const EVENT_PROGRESS: &str = "download://progress";

/// 并发连接数上限（aria2 的 `--max-connection-per-server` 思路；与 settings 的上限同源）。
pub const MAX_CONNECTIONS: usize = settings::MAX_DOWNLOAD_CONNECTIONS;
/// 每段最小大小（aria2 `--min-split-size` 思路）：小于 1MB 的剩余不再切分。
pub const MIN_SPLIT_SIZE: u64 = 1024 * 1024;
/// 段失败后重新切分剩余部分的最小剩余字节数；再小就直接判该段失败。
pub const RESPLIT_MIN_REMAINING: u64 = 256 * 1024;
/// 同一段最多被重新切分几次（0 = 原始切分）。
pub const MAX_RESPLIT_DEPTH: u32 = 3;
/// 单个范围请求的网络重试次数（每次都从已写偏移续传）。
pub const PER_RANGE_ATTEMPTS: u32 = 3;
/// 单个 chunk / 请求的卡死超时（沿用原来的 15s）。
const CHUNK_TIMEOUT: Duration = Duration::from_secs(15);
/// 探测请求超时。
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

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
    /// "segmented"（多连接分段）| "single"（单连接流式，含服务器不支持 Range 的回落）
    pub mode: String,
    /// 实际使用的并发连接数（单连接为 1）
    pub connections: u32,
    /// 计划分段数（单连接为 0）
    pub segments: u32,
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
    mode: &'static str,
    connections: u32,
    segments: u32,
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

// ---------------------------------------------------------------------------
// 分段计划 / 调度（纯逻辑，单测覆盖）
// ---------------------------------------------------------------------------

/// 半开区间 `[start, end)`，单位字节。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start: u64,
    pub end: u64,
}

impl Segment {
    #[allow(dead_code)] // 生产代码里用 `end - start` 直接算；单测用该方法断言段大小
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }
}

/// 规范化连接数：0 → 1，超过上限 → 32。
pub fn clamp_connections(conns: usize) -> usize {
    if conns == 0 {
        1
    } else {
        conns.min(MAX_CONNECTIONS)
    }
}

/// 把 `total` 字节切成并发段：
/// - `total == 0`、连接数 ≤ 1、或切不出 ≥ 2 段（总大小 < 2×`MIN_SPLIT_SIZE`）→ 返回空（走单连接）；
/// - 段数 = `min(连接数, total / MIN_SPLIT_SIZE)`，每段大小尽量均分（余数分给前几段），都 ≥ `MIN_SPLIT_SIZE`。
pub fn plan_segments(total: u64, connections: usize) -> Vec<Segment> {
    let conns = clamp_connections(connections);
    if total == 0 || conns <= 1 {
        return Vec::new();
    }
    let by_size = (total / MIN_SPLIT_SIZE) as usize;
    let n = conns.min(by_size);
    if n <= 1 {
        return Vec::new();
    }
    let n64 = n as u64;
    let base = total / n64;
    let rem = total % n64;
    let mut segs = Vec::with_capacity(n);
    let mut start = 0u64;
    for i in 0..n {
        let len = base + if (i as u64) < rem { 1 } else { 0 };
        segs.push(Segment {
            start,
            end: start + len,
        });
        start += len;
    }
    segs
}

/// 解析后的 `Content-Range: bytes <start>-<end>/<total>`（end 为闭区间；total 允许 `*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRange {
    pub start: u64,
    pub end: u64,
    pub total: Option<u64>,
}

/// 解析 `Content-Range: bytes 0-0/2380800`；缺 `bytes ` 前缀 / 畸形返回 None。
pub fn parse_content_range(v: &str) -> Option<ContentRange> {
    let rest = v.trim().strip_prefix("bytes ")?.trim();
    let (range, total) = rest.split_once('/')?;
    let (s, e) = range.split_once('-')?;
    let start = s.trim().parse::<u64>().ok()?;
    let end = e.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    let total = match total.trim() {
        "*" => None,
        t if t.is_empty() => return None,
        t => Some(t.parse::<u64>().ok()?),
    };
    Some(ContentRange { start, end, total })
}

/// 解析 `Content-Range: bytes 0-0/2380800` 的总长度；`*` / 畸形返回 None。
pub fn parse_content_range_total(v: &str) -> Option<u64> {
    parse_content_range(v).and_then(|c| c.total)
}

/// 校验分段 206 响应的 `Content-Range`：起点必须正好是我们请求的 `expected_start`，
/// 总大小必须与探测到的 `expected_total` 一致（否则响应内容会和本地偏移错位，宁可不写）。
/// 没有该头、解析不了、`*` 总大小都算不匹配。
pub fn content_range_matches(
    header: Option<&str>,
    expected_start: u64,
    expected_total: u64,
) -> bool {
    let Some(h) = header else { return false };
    match parse_content_range(h) {
        Some(cr) => cr.start == expected_start && cr.total == Some(expected_total),
        None => false,
    }
}

/// 探测结果里与「能不能分段」相关的字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeInfo {
    pub status: u16,
    /// `Content-Range` 里的总大小（仅 206 时有意义）。
    pub range_total: Option<u64>,
    pub content_length: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanDecision {
    Segmented { total: u64, segments: Vec<Segment> },
    Single,
}

/// 根据探测响应决定走分段还是单连接：
/// - 206 且拿到总大小，且能切出 ≥ 2 段 → 分段；
/// - 其余（200 = 服务器忽略 Range、206 但没有总大小、文件太小、连接数 = 1）→ 单连接。
pub fn decide_plan(info: &ProbeInfo, connections: usize) -> PlanDecision {
    if info.status == 206 {
        if let Some(total) = info.range_total {
            let segments = plan_segments(total, connections);
            if !segments.is_empty() {
                return PlanDecision::Segmented { total, segments };
            }
        }
    }
    PlanDecision::Single
}

/// Range 请求状态码的处理方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeStatusAction {
    /// 206：可以流式读取。
    Stream,
    /// 200：服务器忽略 Range，整个分段方案作废，回落单连接。
    FallbackSingle,
    /// 408/429/5xx 等：值得重试。
    Retry,
    /// 其它 4xx：这次 Range 请求直接失败（交给重新切分剩余部分 / 整体失败）。
    Fail,
}

pub fn range_status_action(status: u16) -> RangeStatusAction {
    match status {
        206 => RangeStatusAction::Stream,
        200 => RangeStatusAction::FallbackSingle,
        408 | 429 => RangeStatusAction::Retry,
        s if s >= 500 => RangeStatusAction::Retry,
        s if (400..500).contains(&s) => RangeStatusAction::Fail,
        _ => RangeStatusAction::Retry,
    }
}

/// 第 `attempt` 次（从 1 开始）范围请求失败后的退避：还有机会返回等待时长，用尽返回 None。
pub fn retry_backoff(attempt: u32) -> Option<Duration> {
    if attempt >= PER_RANGE_ATTEMPTS {
        None
    } else {
        Some(Duration::from_millis(150 * attempt as u64))
    }
}

/// 一个分段任务；`depth` 是被重新切分的次数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItem {
    pub seg: Segment,
    pub depth: u32,
}

/// 分段调度器（纯数据结构）：队列里的每一段由某个连接领走；
/// 领走后失败、且已写了 part 字节，就 `requeue_failed` 把剩余部分重新切两半塞回队首。
pub struct SegScheduler {
    queue: VecDeque<WorkItem>,
}

impl SegScheduler {
    pub fn new(plan: &[Segment]) -> Self {
        Self {
            queue: plan
                .iter()
                .map(|s| WorkItem {
                    seg: *s,
                    depth: 0,
                })
                .collect(),
        }
    }

    /// 取下一条待下载的范围。
    pub fn next(&mut self) -> Option<WorkItem> {
        self.queue.pop_front()
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// 某个范围重试 `PER_RANGE_ATTEMPTS` 次后仍失败：剩余 `[done_upto, item.seg.end)` 还够大且
    /// 重新切分次数未到上限 → 切成两半塞回队首（返回剩余字节数）；
    /// 否则返回 Err（该段无法再救，整个候选源失败）。
    pub fn requeue_failed(
        &mut self,
        item: &WorkItem,
        done_upto: u64,
        reason: &str,
    ) -> Result<u64, String> {
        let done_upto = done_upto.min(item.seg.end).max(item.seg.start);
        let remaining = item.seg.end - done_upto;
        if remaining == 0 {
            return Ok(0);
        }
        if item.depth >= MAX_RESPLIT_DEPTH || remaining < RESPLIT_MIN_REMAINING {
            return Err(format!(
                "范围 [{}, {}) 剩余 {} 字节重试 {} 次仍失败（重切 {} 次后放弃）: {}",
                done_upto,
                item.seg.end,
                remaining,
                PER_RANGE_ATTEMPTS,
                item.depth,
                reason
            ));
        }
        let mid = done_upto + remaining / 2;
        let a = WorkItem {
            seg: Segment {
                start: done_upto,
                end: mid,
            },
            depth: item.depth + 1,
        };
        let b = WorkItem {
            seg: Segment {
                start: mid,
                end: item.seg.end,
            },
            depth: item.depth + 1,
        };
        // 先下前半，再下后半
        self.queue.push_front(b);
        self.queue.push_front(a);
        Ok(remaining)
    }
}

// ---------------------------------------------------------------------------
// 客户端 / 并发锁 / 进度事件
// ---------------------------------------------------------------------------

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

fn header_u64(resp: &reqwest::Response, name: reqwest::header::HeaderName) -> Option<u64> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

/// 删除 `.part`：任务被中止时底层阻塞写可能还没完全放手（Windows 上句柄没关掉删不掉），
/// 短暂重试几次；找不到文件也算成功。
async fn remove_part(path: &Path) {
    for i in 0..5u64 {
        match tokio::fs::remove_file(path).await {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => tokio::time::sleep(Duration::from_millis(50 * (i + 1))).await,
        }
    }
}

fn percent_of(downloaded: u64, total: Option<u64>) -> Option<f64> {
    total.map(|t| {
        if t == 0 {
            100.0
        } else {
            (downloaded as f64) * 100.0 / (t as f64)
        }
    })
}

// ---------------------------------------------------------------------------
// 单连接流式下载（原逻辑，保留作为不支持 Range / 分段太小时的回落）
// ---------------------------------------------------------------------------

struct TransferDone {
    bytes: u64,
    total: Option<u64>,
    last_speed: u64,
    sha256: String,
    mode: &'static str,
    connections: u32,
    segments: u32,
}

async fn download_single(
    handle: Option<&AppHandle>,
    app: &AppDoc,
    cand: &CandidateSource,
    part_path: &Path,
    prefetched: Option<reqwest::Response>,
    started: Instant,
    cfg: &MirrorsConfig,
) -> Result<TransferDone, AttemptFailure> {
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

    let resp = match prefetched {
        Some(r) => r,
        None => match download_client().get(&cand.url).send().await {
            Ok(r) => r,
            Err(e) => return Err(fail("network_error", e.to_string(), 0, 0)),
        },
    };
    let status = resp.status().as_u16();
    if !(status == 200 || status == 206) {
        return Err(fail("http_error", format!("HTTP {}", status), 0, 0));
    }
    let total: Option<u64> = if status == 200 {
        header_u64(&resp, CONTENT_LENGTH)
    } else {
        None
    };

    let mut file = match tokio::fs::File::create(part_path).await {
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
            percent: percent_of(0, total),
            message: None,
        },
    );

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
        let next = tokio::time::timeout(CHUNK_TIMEOUT, stream.next()).await;
        let chunk = match next {
            Ok(Some(Ok(c))) => c,
            Ok(Some(Err(e))) => {
                drop(file);
                remove_part(part_path).await;
                return Err(fail("network_error", e.to_string(), downloaded, last_speed));
            }
            Ok(None) => break,
            Err(_) => {
                drop(file);
                remove_part(part_path).await;
                return Err(fail(
                    "timeout",
                    format!("{} 秒没有收到数据，判定卡死", CHUNK_TIMEOUT.as_secs()),
                    downloaded,
                    last_speed,
                ));
            }
        };
        if let Err(e) = file.write_all(&chunk).await {
            drop(file);
            remove_part(part_path).await;
            return Err(fail(
                "io_error",
                format!("写文件失败: {}", e),
                downloaded,
                last_speed,
            ));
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
                remove_part(part_path).await;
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
            last_speed = downloaded
                .saturating_sub(last_emit_bytes)
                .saturating_mul(1000)
                / emit_ms;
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
                    percent: percent_of(downloaded, total),
                    message: None,
                },
            );
            last_emit = Instant::now();
        }
    }

    if let Err(e) = file.flush().await {
        drop(file);
        remove_part(part_path).await;
        return Err(fail(
            "io_error",
            format!("flush 失败: {}", e),
            downloaded,
            last_speed,
        ));
    }
    drop(file);

    let sha256 = hex::encode(hasher.finalize());
    Ok(TransferDone {
        bytes: downloaded,
        total,
        last_speed,
        sha256,
        mode: "single",
        connections: 1,
        segments: 0,
    })
}

// ---------------------------------------------------------------------------
// 多连接分段下载
// ---------------------------------------------------------------------------

enum WorkerMsg {
    Done,
    /// 服务器对某段返回 200（忽略 Range）→ 整个分段方案作废，回退单连接
    FallbackSingle,
    SegmentFailed {
        item: WorkItem,
        done_upto: u64,
        reason: String,
    },
    Fatal(String),
}

/// 一条连接：下载 `item.seg` 这一范围到 `.part` 的对应偏移。
/// 内部最多 `PER_RANGE_ATTEMPTS` 次，每次都从已写偏移 `cursor` 续传；
/// 用尽后把 `done_upto = cursor` 交给调度器决定重新切分剩余部分。
async fn segment_worker(
    url: String,
    item: WorkItem,
    part_path: PathBuf,
    downloaded: Arc<AtomicU64>,
    expected_total: u64,
) -> WorkerMsg {
    let end = item.seg.end;
    let mut cursor = item.seg.start;
    if cursor >= end {
        return WorkerMsg::Done;
    }

    let mut file = match tokio::fs::OpenOptions::new()
        .write(true)
        .open(&part_path)
        .await
    {
        Ok(f) => f,
        Err(e) => return WorkerMsg::Fatal(format!("打开 .part 失败: {}", e)),
    };
    if let Err(e) = file.seek(SeekFrom::Start(cursor)).await {
        return WorkerMsg::Fatal(format!("seek 到 {} 失败: {}", cursor, e));
    }

    let mut attempt: u32 = 0;
    let mut last_reason = String::from("未知错误");
    while attempt < PER_RANGE_ATTEMPTS {
        attempt += 1;
        if cursor >= end {
            break;
        }
        let range = format!("bytes={}-{}", cursor, end - 1);
        let req = download_client()
            .get(&url)
            .header(RANGE, range.as_str());
        let resp = match tokio::time::timeout(CHUNK_TIMEOUT, req.send()).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                last_reason = format!("请求失败: {}", e);
                if let Some(d) = retry_backoff(attempt) {
                    tokio::time::sleep(d).await;
                }
                continue;
            }
            Err(_) => {
                last_reason = format!("请求超时({}s)", CHUNK_TIMEOUT.as_secs());
                if let Some(d) = retry_backoff(attempt) {
                    tokio::time::sleep(d).await;
                }
                continue;
            }
        };
        let status = resp.status().as_u16();
        match range_status_action(status) {
            RangeStatusAction::FallbackSingle => return WorkerMsg::FallbackSingle,
            RangeStatusAction::Fail => {
                last_reason = format!("HTTP {}", status);
                break;
            }
            RangeStatusAction::Retry => {
                last_reason = format!("HTTP {}", status);
                if let Some(d) = retry_backoff(attempt) {
                    tokio::time::sleep(d).await;
                }
                continue;
            }
            RangeStatusAction::Stream => {}
        }

        // 206 的 Content-Range 必须对得上我们请求的起点与总大小；
        // 对不上就别写（否则错误区间会被写进本地 cursor 偏移，产出内容错位但“下完”的文件）
        let cr_header = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok());
        if !content_range_matches(cr_header, cursor, expected_total) {
            last_reason = format!(
                "206 的 Content-Range 与请求不符（期望 bytes {}-…/{}, 实际 {:?}）",
                cursor, expected_total, cr_header
            );
            break;
        }

        // 206：流式写到本段的偏移，直到写满 [cursor, end)
        let mut stream = resp.bytes_stream();
        let mut retry_later = false;
        loop {
            if cursor >= end {
                break;
            }
            match tokio::time::timeout(CHUNK_TIMEOUT, stream.next()).await {
                Ok(Some(Ok(chunk))) => {
                    let remain = (end - cursor) as usize;
                    let take = chunk.len().min(remain);
                    if let Err(e) = file.write_all(&chunk[..take]).await {
                        return WorkerMsg::Fatal(format!("写 .part 失败: {}", e));
                    }
                    cursor += take as u64;
                    downloaded.fetch_add(take as u64, Ordering::Relaxed);
                }
                Ok(Some(Err(e))) => {
                    last_reason = format!("数据流中断: {}", e);
                    retry_later = true;
                    break;
                }
                Ok(None) => {
                    if cursor < end {
                        last_reason = format!("连接提前结束（还差 {} 字节）", end - cursor);
                        retry_later = true;
                    }
                    break;
                }
                Err(_) => {
                    last_reason = format!("{} 秒没有收到数据", CHUNK_TIMEOUT.as_secs());
                    retry_later = true;
                    break;
                }
            }
        }
        if cursor >= end {
            if let Err(e) = file.flush().await {
                return WorkerMsg::Fatal(format!("flush 失败: {}", e));
            }
            return WorkerMsg::Done;
        }
        if !retry_later && last_reason.is_empty() {
            last_reason = String::from("流提前结束");
        }
        // 流没写满：下一轮从 cursor 续传（退避一点再请求）
        if let Some(d) = retry_backoff(attempt) {
            tokio::time::sleep(d).await;
        }
    }

    if cursor >= end {
        if let Err(e) = file.flush().await {
            return WorkerMsg::Fatal(format!("flush 失败: {}", e));
        }
        return WorkerMsg::Done;
    }
    WorkerMsg::SegmentFailed {
        item,
        done_upto: cursor,
        reason: last_reason,
    }
}

struct SegSuccess {
    downloaded: u64,
    last_speed: u64,
}

enum SegResult {
    Done(SegSuccess),
    FallbackSingle,
    Failed(AttemptFailure),
}

async fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

async fn download_segmented(
    handle: Option<&AppHandle>,
    app: &AppDoc,
    cand: &CandidateSource,
    part_path: &Path,
    total: u64,
    plan: &[Segment],
    connections: usize,
    started: Instant,
    cfg: &MirrorsConfig,
) -> SegResult {
    let min_speed = cfg.speed_test.min_speed_bytes_per_sec;
    let low_limit = cfg.speed_test.consecutive_low_windows.max(1);
    let window_ms = cfg.speed_test.window_ms.max(500);
    let max_workers = connections.max(1).min(plan.len().max(1));

    let fail = |outcome: &str, error: String, bytes: u64, speed: u64| -> SegResult {
        SegResult::Failed(AttemptFailure {
            outcome: outcome.to_string(),
            bytes,
            speed_bps: speed,
            error: Some(error),
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    };

    // 预分配 `.part` 为总大小；各连接按自己的偏移写，互不覆盖
    let prep = async {
        let f = tokio::fs::File::create(part_path).await?;
        f.set_len(total).await?;
        Ok::<(), std::io::Error>(())
    }
    .await;
    if let Err(e) = prep {
        return fail(
            "io_error",
            format!("创建/预分配 .part 失败: {}", e),
            0,
            0,
        );
    }

    emit_progress(
        handle,
        &DownloadProgress {
            app_id: app.id.clone(),
            source_id: cand.id.clone(),
            url: cand.url.clone(),
            stage: "downloading".to_string(),
            downloaded: 0,
            total: Some(total),
            speed_bps: 0,
            percent: Some(0.0),
            message: Some(format!(
                "分段下载：{} 段 / {} 连接",
                plan.len(),
                max_workers
            )),
        },
    );

    let downloaded = Arc::new(AtomicU64::new(0));
    let mut scheduler = SegScheduler::new(plan);
    let mut set: tokio::task::JoinSet<WorkerMsg> = tokio::task::JoinSet::new();

    let spawn_more = |scheduler: &mut SegScheduler,
                          set: &mut tokio::task::JoinSet<WorkerMsg>| {
        while set.len() < max_workers {
            match scheduler.next() {
                Some(item) => {
                    let url = cand.url.clone();
                    let path = part_path.to_path_buf();
                    let counter = downloaded.clone();
                    set.spawn(async move {
                        segment_worker(url, item, path, counter, total).await
                    });
                }
                None => break,
            }
        }
    };
    spawn_more(&mut scheduler, &mut set);

    let mut last_emit = Instant::now();
    let mut last_emit_bytes: u64 = 0;
    let mut last_speed: u64 = 0;
    let mut window_start = Instant::now();
    let mut window_base: u64 = 0;
    let mut low_windows: u32 = 0;
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let mut final_result: Option<SegResult> = None;

    loop {
        if set.is_empty() && scheduler.pending() == 0 {
            break;
        }
        tokio::select! {
            joined = set.join_next(), if !set.is_empty() => {
                match joined {
                    Some(Ok(WorkerMsg::Done)) => {}
                    Some(Ok(WorkerMsg::FallbackSingle)) => {
                        final_result = Some(SegResult::FallbackSingle);
                        break;
                    }
                    Some(Ok(WorkerMsg::Fatal(e))) => {
                        let b = downloaded.load(Ordering::Relaxed);
                        final_result = Some(fail("io_error", e, b, last_speed));
                        break;
                    }
                    Some(Ok(WorkerMsg::SegmentFailed { item, done_upto, reason })) => {
                        match scheduler.requeue_failed(&item, done_upto, &reason) {
                            Ok(_requeued) => {}
                            Err(e) => {
                                let b = downloaded.load(Ordering::Relaxed);
                                final_result = Some(fail("network_error", e, b, last_speed));
                                break;
                            }
                        }
                    }
                    Some(Err(join_err)) => {
                        let b = downloaded.load(Ordering::Relaxed);
                        final_result = Some(fail(
                            "network_error",
                            format!("分段任务异常退出: {}", join_err),
                            b,
                            last_speed,
                        ));
                        break;
                    }
                    None => {}
                }
                spawn_more(&mut scheduler, &mut set);
            }
            _ = ticker.tick() => {
                let now_downloaded = downloaded.load(Ordering::Relaxed);
                // 低速窗口：所有连接的总速度，连续 N 个窗口低于阈值就换源。
                // 一个 body 字节都还没到时（建连 / TLS / TTFB / 重试退避）不计窗口并把起点往后推，
                // 否则慢建连会被误判成 low_speed（单连接路径的窗口也是从收到 data 起才累计）。
                let win_elapsed = window_start.elapsed();
                if now_downloaded == 0 {
                    window_start = Instant::now();
                    window_base = 0;
                } else if win_elapsed >= Duration::from_millis(window_ms) {
                    let ms = win_elapsed.as_millis().max(1) as u64;
                    let win_bytes = now_downloaded.saturating_sub(window_base);
                    let win_speed = win_bytes.saturating_mul(1000) / ms;
                    let (next_low, should_switch) =
                        next_low_windows(low_windows, win_bytes, ms, min_speed, low_limit);
                    low_windows = next_low;
                    last_speed = win_speed;
                    window_start = Instant::now();
                    window_base = now_downloaded;
                    if should_switch {
                        final_result = Some(fail(
                            "low_speed",
                            format!(
                                "连续 {} 个窗口总速度低于 {} B/s（最近 {} B/s），切换下一个源",
                                low_limit, min_speed, win_speed
                            ),
                            now_downloaded,
                            win_speed,
                        ));
                        break;
                    }
                }
                if last_emit.elapsed() >= Duration::from_millis(250) {
                    let emit_ms = last_emit.elapsed().as_millis().max(1) as u64;
                    last_speed = now_downloaded
                        .saturating_sub(last_emit_bytes)
                        .saturating_mul(1000)
                        / emit_ms;
                    last_emit_bytes = now_downloaded;
                    last_emit = Instant::now();
                    emit_progress(
                        handle,
                        &DownloadProgress {
                            app_id: app.id.clone(),
                            source_id: cand.id.clone(),
                            url: cand.url.clone(),
                            stage: "downloading".to_string(),
                            downloaded: now_downloaded,
                            total: Some(total),
                            speed_bps: last_speed,
                            percent: percent_of(now_downloaded, Some(total)),
                            message: None,
                        },
                    );
                }
            }
        }
    }

    // 中止剩余连接并等它们释放 `.part` 文件句柄（Windows 上句柄没关掉删不掉/改不了名）
    set.shutdown().await;

    if let Some(r) = final_result {
        return r;
    }
    let bytes_done = downloaded.load(Ordering::Relaxed);
    if bytes_done != total {
        return fail(
            "io_error",
            format!("分段下载字节数不符：期望 {} 实际 {}", total, bytes_done),
            bytes_done,
            last_speed,
        );
    }
    SegResult::Done(SegSuccess {
        downloaded: bytes_done,
        last_speed,
    })
}

// ---------------------------------------------------------------------------
// 单个候选源：探测 → 分段 / 单连接 → sha256 校验 → 原子替换
// ---------------------------------------------------------------------------

async fn try_candidate(
    handle: Option<&AppHandle>,
    app: &AppDoc,
    cand: &CandidateSource,
    cfg: &MirrorsConfig,
    dest_dir: &Path,
    connections: usize,
) -> Result<CompletedFile, AttemptFailure> {
    let started = Instant::now();
    let fail = |outcome: &str, error: String, bytes: u64, speed: u64| AttemptFailure {
        outcome: outcome.to_string(),
        bytes,
        speed_bps: speed,
        error: Some(error),
        elapsed_ms: started.elapsed().as_millis() as u64,
    };

    if let Err(e) = tokio::fs::create_dir_all(dest_dir).await {
        return Err(fail("io_error", format!("创建缓存目录失败: {}", e), 0, 0));
    }

    // 1) 探测：Range: bytes=0-0
    //    - 206 + Content-Range: bytes 0-0/<total> → 支持 Range，拿到总大小；
    //    - 200 → 服务器忽略 Range，这个响应的 body 就是完整文件，直接复用走单连接；
    //    - 其它状态 → 当作不支持/未知，走单连接再试（单连接自己报 HTTP 错误）。
    let probe_req = download_client()
        .get(&cand.url)
        .header(RANGE, "bytes=0-0");
    let probe = match tokio::time::timeout(PROBE_TIMEOUT, probe_req.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => return Err(fail("network_error", e.to_string(), 0, 0)),
        Err(_) => {
            return Err(fail(
                "timeout",
                format!("{} 秒内没有响应下载探测请求", PROBE_TIMEOUT.as_secs()),
                0,
                0,
            ))
        }
    };
    let status = probe.status().as_u16();
    let info = ProbeInfo {
        status,
        range_total: probe
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total),
        content_length: header_u64(&probe, CONTENT_LENGTH),
    };
    let final_url = probe.url().to_string();
    let file_name = resolve_file_name(&cand.url, &final_url, &app.installer.kind, &app.id);
    let part_path = dest_dir.join(format!("{}.part", file_name));
    let final_path = dest_dir.join(&file_name);

    let done: TransferDone = match decide_plan(&info, connections) {
        PlanDecision::Segmented { total, segments } => {
            drop(probe); // 探测响应体只有 1 字节
            match download_segmented(
                handle,
                app,
                cand,
                &part_path,
                total,
                &segments,
                connections,
                started,
                cfg,
            )
            .await
            {
                SegResult::Done(s) => match hash_file(&part_path).await {
                    Ok(sha256) => {
                        let used = segments.len().min(connections.max(1)) as u32;
                        TransferDone {
                            bytes: s.downloaded,
                            total: Some(total),
                            last_speed: s.last_speed,
                            sha256,
                            mode: "segmented",
                            connections: used.max(1),
                            segments: segments.len() as u32,
                        }
                    }
                    Err(e) => {
                        remove_part(&part_path).await;
                        return Err(fail(
                            "io_error",
                            format!("读取 .part 计算 sha256 失败: {}", e),
                            s.downloaded,
                            s.last_speed,
                        ));
                    }
                },
                SegResult::FallbackSingle => {
                    // 服务器忽略了 Range（返回 200）：丢掉分段文件，单连接重头下
                    remove_part(&part_path).await;
                    match download_single(handle, app, cand, &part_path, None, started, cfg).await {
                        Ok(d) => d,
                        Err(f) => {
                            remove_part(&part_path).await;
                            return Err(f);
                        }
                    }
                }
                SegResult::Failed(f) => {
                    remove_part(&part_path).await;
                    return Err(f);
                }
            }
        }
        PlanDecision::Single => {
            let prefetched = if status == 200 {
                Some(probe)
            } else {
                drop(probe);
                None
            };
            match download_single(handle, app, cand, &part_path, prefetched, started, cfg).await {
                Ok(d) => d,
                Err(f) => {
                    remove_part(&part_path).await;
                    return Err(f);
                }
            }
        }
    };

    // 校验 sha256（有就校验）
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
                    downloaded: done.bytes,
                    total: done.total,
                    speed_bps: done.last_speed,
                    percent: Some(100.0),
                    message: Some(format!("校验 sha256 期望 {}", exp)),
                },
            );
            if !exp.eq_ignore_ascii_case(&done.sha256) {
                remove_part(&part_path).await;
                return Err(fail(
                    "sha256_mismatch",
                    format!("sha256 不匹配：期望 {} 实际 {}", exp, done.sha256),
                    done.bytes,
                    done.last_speed,
                ));
            }
            Some(true)
        }
        None => None,
    };

    if let Err(e) = paths::replace_file(&part_path, &final_path) {
        remove_part(&part_path).await;
        return Err(fail(
            "io_error",
            format!("重命名失败: {}", e),
            done.bytes,
            done.last_speed,
        ));
    }

    let elapsed_ms = (started.elapsed().as_millis() as u64).max(1);
    Ok(CompletedFile {
        path: final_path,
        file_name,
        size: done.bytes,
        sha256: done.sha256,
        sha_expected,
        verified,
        elapsed_ms,
        avg_speed_bps: done.bytes.saturating_mul(1000) / elapsed_ms,
        mode: done.mode,
        connections: done.connections,
        segments: done.segments,
    })
}

async fn download_inner(
    handle: Option<&AppHandle>,
    app_id: &str,
    connections_override: Option<usize>,
) -> Result<DownloadResult, String> {
    let started = Instant::now();
    let (app, _origin) = catalog::load_app(app_id)?;
    let cfg: MirrorsConfig = mirrors::load();
    let settings = settings::load();
    let connections = clamp_connections(
        connections_override.unwrap_or(settings.download_connections),
    );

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
        if pinned_matches {
            pinned.as_deref()
        } else {
            None
        },
    );

    let dest_dir = paths::app_download_dir(app_id);
    let mut attempts: Vec<DownloadAttempt> = Vec::new();

    for cand in &ordered {
        match try_candidate(handle, &app, cand, &cfg, &dest_dir, connections).await {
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
                    mode: done.mode.to_string(),
                    connections: done.connections,
                    segments: done.segments,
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
    let res = download_inner(Some(&handle), app_id, None).await;
    active_downloads().lock().await.remove(app_id);
    res
}

/// 测试用：不带 AppHandle（不发进度事件），连接数取 settings.json。
#[cfg(test)]
pub async fn download_app_headless(app_id: &str) -> Result<DownloadResult, String> {
    download_inner(None, app_id, None).await
}

/// 测试用：显式指定连接数（1 = 强制单连接，用于对比）。
#[cfg(test)]
pub async fn download_app_headless_with_connections(
    app_id: &str,
    connections: usize,
) -> Result<DownloadResult, String> {
    download_inner(None, app_id, Some(connections)).await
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
        assert_eq!(
            filename_from_url(u).as_deref(),
            Some("EpicInstaller-20.3.3.msi")
        );
    }

    #[test]
    fn filename_fallback_by_installer_type() {
        assert_eq!(
            resolve_file_name(
                "https://example.com/download",
                "https://example.com/download",
                "wix",
                "epic-games"
            ),
            "epic-games-setup.msi"
        );
        assert_eq!(
            resolve_file_name(
                "https://example.com/download",
                "https://example.com/download",
                "inno",
                "pdfgear"
            ),
            "pdfgear-setup.exe"
        );
        assert_eq!(
            resolve_file_name(
                "https://example.com/x",
                "https://example.com/x",
                "zip",
                "dragonkms"
            ),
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

    // ---------- 多连接分段：纯逻辑单测 ----------

    #[test]
    fn clamp_connections_bounds() {
        assert_eq!(clamp_connections(0), 1);
        assert_eq!(clamp_connections(1), 1);
        assert_eq!(clamp_connections(16), 16);
        assert_eq!(clamp_connections(32), 32);
        assert_eq!(clamp_connections(33), 32);
        assert_eq!(clamp_connections(usize::MAX), 32);
    }

    #[test]
    fn plan_segments_none_for_small_or_single_connection() {
        assert!(plan_segments(0, 16).is_empty());
        assert!(plan_segments(MIN_SPLIT_SIZE, 16).is_empty(), "刚好 1MB 切不出 2 段");
        assert!(plan_segments(MIN_SPLIT_SIZE * 2 - 1, 16).is_empty());
        assert!(plan_segments(MIN_SPLIT_SIZE * 8, 1).is_empty());
        assert!(plan_segments(MIN_SPLIT_SIZE * 8, 0).is_empty());
        assert!(plan_segments(1, 16).is_empty());
    }

    #[test]
    fn plan_segments_respects_min_split_size_and_connection_cap() {
        // SteamSetup.exe 2,380,800 字节（2.27MB）：按 1MB 最小段 → 2 段
        let segs = plan_segments(2_380_800, 16);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0], Segment { start: 0, end: 1_190_400 });
        assert_eq!(segs[1], Segment { start: 1_190_400, end: 2_380_800 });
        assert!(segs.iter().all(|s| s.len() >= MIN_SPLIT_SIZE));

        // 200MB / 16 连接 → 16 段，每段 12.5MB
        let total = 200 * MIN_SPLIT_SIZE;
        let segs = plan_segments(total, 16);
        assert_eq!(segs.len(), 16);
        assert!(segs.iter().all(|s| s.len() == total / 16));

        // 请求 100 连接被上限 32 卡住；10MB / 32 连接 → 受最小段大小限制为 10 段
        let segs = plan_segments(10 * MIN_SPLIT_SIZE, 100);
        assert_eq!(segs.len(), 10);
        assert!(segs.iter().all(|s| s.len() == MIN_SPLIT_SIZE));

        // 请求 32 连接、文件够大 → 32 段
        let segs = plan_segments(32 * MIN_SPLIT_SIZE, 999);
        assert_eq!(segs.len(), MAX_CONNECTIONS);
    }

    #[test]
    fn plan_segments_cover_all_bytes_exactly_once() {
        for total in [
            2 * MIN_SPLIT_SIZE,
            2 * MIN_SPLIT_SIZE + 1,
            3 * MIN_SPLIT_SIZE + 12345,
            16 * MIN_SPLIT_SIZE + 7,
            100_000_003,
        ] {
            for conns in [1usize, 2, 3, 7, 16, 32, 64] {
                let segs = plan_segments(total, conns);
                let effective = clamp_connections(conns).min((total / MIN_SPLIT_SIZE) as usize);
                if effective <= 1 {
                    assert!(segs.is_empty(), "total={} conns={}", total, conns);
                    continue;
                }
                assert_eq!(segs.len(), effective, "total={} conns={}", total, conns);
                assert_eq!(segs[0].start, 0);
                let mut cursor = 0;
                for s in &segs {
                    assert_eq!(s.start, cursor, "总大小 {} 的连接数 {} 有空洞/重叠", total, conns);
                    assert!(s.len() >= MIN_SPLIT_SIZE);
                    cursor = s.end;
                }
                assert_eq!(cursor, total, "总大小 {} 没覆盖完", total);
            }
        }
    }

    #[test]
    fn parse_content_range_total_cases() {
        assert_eq!(parse_content_range_total("bytes 0-0/2380800"), Some(2_380_800));
        assert_eq!(parse_content_range_total("bytes 0-0/0"), Some(0));
        assert_eq!(parse_content_range_total(" bytes 5-9/100 "), Some(100));
        assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
        assert_eq!(parse_content_range_total("bytes 0-0/"), None);
        assert_eq!(parse_content_range_total("garbage"), None);
        assert_eq!(parse_content_range_total(""), None);
    }

    #[test]
    fn parse_content_range_full() {
        assert_eq!(
            parse_content_range("bytes 1048576-2380799/2380800"),
            Some(ContentRange {
                start: 1_048_576,
                end: 2_380_799,
                total: Some(2_380_800)
            })
        );
        assert_eq!(
            parse_content_range("bytes 0-0/*"),
            Some(ContentRange {
                start: 0,
                end: 0,
                total: None
            })
        );
        // 缺 "bytes " 前缀 / 起止倒挂 / 畸形 → None
        assert_eq!(parse_content_range("0-0/100"), None);
        assert_eq!(parse_content_range("bytes 9-5/100"), None);
        assert_eq!(parse_content_range("bytes 0-0"), None);
        assert_eq!(parse_content_range("bytes a-b/100"), None);
    }

    #[test]
    fn content_range_validation_rejects_misaligned_or_unknown_ranges() {
        // 正好对应请求起点 + 探测到的总大小 → 接受
        assert!(content_range_matches(
            Some("bytes 1048576-2380799/2380800"),
            1_048_576,
            2_380_800
        ));
        assert!(content_range_matches(Some("bytes 0-2380799/2380800"), 0, 2_380_800));
        // 服务器返回了从 0 开始的区间，但我们要的是 1MB 偏移 → 不写
        assert!(!content_range_matches(
            Some("bytes 0-1048575/2380800"),
            1_048_576,
            2_380_800
        ));
        // 起始位置偏了 → 不写
        assert!(!content_range_matches(
            Some("bytes 1048577-2380799/2380800"),
            1_048_576,
            2_380_800
        ));
        // 总大小和探测的不一致 → 不写
        assert!(!content_range_matches(
            Some("bytes 1048576-2380799/9999999"),
            1_048_576,
            2_380_800
        ));
        // 没有该头 / 畸形 / 总大小是 * → 不写
        assert!(!content_range_matches(None, 0, 2_380_800));
        assert!(!content_range_matches(Some("garbage"), 0, 2_380_800));
        assert!(!content_range_matches(Some("bytes 0-2380799/*"), 0, 2_380_800));
    }

    #[test]
    fn decide_plan_segmented_vs_single_fallback() {
        // SteamSetup 大小：206 + 总大小 + 16 连接 → 2 段
        let info = ProbeInfo {
            status: 206,
            range_total: Some(2_380_800),
            content_length: Some(1),
        };
        match decide_plan(&info, 16) {
            PlanDecision::Segmented { total, segments } => {
                assert_eq!(total, 2_380_800);
                assert_eq!(segments.len(), 2);
            }
            other => panic!("应走分段: {:?}", other),
        }

        // 200：服务器忽略 Range → 回落单连接
        let ignored = ProbeInfo {
            status: 200,
            range_total: None,
            content_length: Some(2_380_800),
        };
        assert_eq!(decide_plan(&ignored, 16), PlanDecision::Single);

        // 206 但 Content-Range 没给总大小（bytes 0-0/*）→ 回落单连接
        let unknown_total = ProbeInfo {
            status: 206,
            range_total: None,
            content_length: None,
        };
        assert_eq!(decide_plan(&unknown_total, 16), PlanDecision::Single);

        // 文件不够 2 段 → 回落单连接
        let small = ProbeInfo {
            status: 206,
            range_total: Some(MIN_SPLIT_SIZE + 123),
            content_length: None,
        };
        assert_eq!(decide_plan(&small, 16), PlanDecision::Single);

        // 连接数配成 1 → 单连接
        let big = ProbeInfo {
            status: 206,
            range_total: Some(100 * MIN_SPLIT_SIZE),
            content_length: None,
        };
        assert_eq!(decide_plan(&big, 1), PlanDecision::Single);
        // 其它状态（如 403/404/416）→ 单连接路径去试（自己会报 HTTP 错误）
        let weird = ProbeInfo {
            status: 416,
            range_total: None,
            content_length: None,
        };
        assert_eq!(decide_plan(&weird, 16), PlanDecision::Single);
    }

    #[test]
    fn range_status_actions_cover_retry_fallback_and_fail() {
        assert_eq!(range_status_action(206), RangeStatusAction::Stream);
        assert_eq!(range_status_action(200), RangeStatusAction::FallbackSingle);
        assert_eq!(range_status_action(408), RangeStatusAction::Retry);
        assert_eq!(range_status_action(429), RangeStatusAction::Retry);
        assert_eq!(range_status_action(500), RangeStatusAction::Retry);
        assert_eq!(range_status_action(503), RangeStatusAction::Retry);
        assert_eq!(range_status_action(403), RangeStatusAction::Fail);
        assert_eq!(range_status_action(404), RangeStatusAction::Fail);
        assert_eq!(range_status_action(416), RangeStatusAction::Fail);
    }

    #[test]
    fn retry_backoff_counts_exact_attempt_budget() {
        // 前 PER_RANGE_ATTEMPTS-1 次失败后还有重试机会，第 PER_RANGE_ATTEMPTS 次失败后放弃
        for a in 1..PER_RANGE_ATTEMPTS {
            let d = retry_backoff(a).expect("应还有重试机会");
            assert!(d >= Duration::from_millis(150));
        }
        assert_eq!(retry_backoff(PER_RANGE_ATTEMPTS), None);
        assert_eq!(retry_backoff(PER_RANGE_ATTEMPTS + 1), None);
    }

    #[test]
    fn scheduler_resplits_failed_segment_and_still_covers_all_bytes() {
        let total = 4 * MIN_SPLIT_SIZE;
        let plan = plan_segments(total, 4);
        assert_eq!(plan.len(), 4);
        let mut sched = SegScheduler::new(&plan);
        let mut finished: Vec<Segment> = Vec::new();
        let mut resplits = 0u32;

        let mut guard = 0;
        while let Some(item) = sched.next() {
            guard += 1;
            assert!(guard < 200, "调度死循环");
            // 模拟：原始第一段（depth=0, start=0）写到 1/3 处连接断了 → 重新切分剩余部分；
            // 其余（含重切出来的两半）都成功下完。
            if item.depth == 0 && item.seg.start == 0 {
                let done_upto = item.seg.start + item.seg.len() / 3;
                finished.push(Segment {
                    start: item.seg.start,
                    end: done_upto,
                });
                let remaining = sched
                    .requeue_failed(&item, done_upto, "模拟连接重置")
                    .expect("应能重新切分");
                assert_eq!(remaining, item.seg.end - done_upto);
                resplits += 1;
            } else {
                // 重切出来的两半（depth=1）与其余原始段（depth=0）都成功
                assert!(item.depth <= 1);
                assert!(item.seg.len() > 0);
                finished.push(item.seg);
            }
        }
        assert_eq!(resplits, 1);
        assert_eq!(sched.pending(), 0);

        // 所有写成功的范围拼起来刚好覆盖 [0, total) 且不重叠
        finished.sort_by_key(|s| s.start);
        let mut cursor = 0;
        for r in &finished {
            assert_eq!(r.start, cursor, "范围之间有空洞/重叠: {:?}", finished);
            assert!(r.len() > 0);
            cursor = r.end;
        }
        assert_eq!(cursor, total);
    }

    #[test]
    fn scheduler_gives_up_when_remainder_small_or_depth_exhausted() {
        let total = 8 * MIN_SPLIT_SIZE;
        let plan = plan_segments(total, 2);
        let mut sched = SegScheduler::new(&plan);

        // 剩余不到 RESPLIT_MIN_REMAINING → 无法再切，返回 Err
        let item = sched.next().unwrap();
        let done_upto = item.seg.end - (RESPLIT_MIN_REMAINING / 2);
        assert!(sched.requeue_failed(&item, done_upto, "boom").is_err());
        assert_eq!(sched.pending(), 1, "失败的极短剩余不应再塞回队列");

        // 重切次数到顶 → 返回 Err（即使剩余还很大）
        let deep = WorkItem {
            seg: Segment {
                start: 0,
                end: 4 * RESPLIT_MIN_REMAINING,
            },
            depth: MAX_RESPLIT_DEPTH,
        };
        assert!(sched.requeue_failed(&deep, 0, "still failing").is_err());

        // 其实已经下完（剩余 0）→ Ok 且不重排
        let item2 = sched.next().unwrap();
        assert!(sched.requeue_failed(&item2, item2.seg.end, "late error").is_ok());
        assert_eq!(sched.pending(), 0);

        // requeue_failed 把剩余切成按顺序的前后两半（深度 +1）
        let mut sched2 = SegScheduler::new(&[Segment { start: 100, end: 100 + 4 * MIN_SPLIT_SIZE }]);
        let it = sched2.next().unwrap();
        let done = 100 + MIN_SPLIT_SIZE;
        let rem = sched2.requeue_failed(&it, done, "x").unwrap();
        assert_eq!(rem, 3 * MIN_SPLIT_SIZE);
        let first = sched2.next().unwrap();
        let second = sched2.next().unwrap();
        assert_eq!(first.seg.start, done);
        assert_eq!(first.seg.end, done + rem / 2);
        assert_eq!(second.seg.start, first.seg.end);
        assert_eq!(second.seg.end, it.seg.end);
        assert_eq!(first.depth, 1);
        assert_eq!(second.depth, 1);
    }

    #[test]
    fn scheduler_depth_two_failure_splits_again_until_depth_limit() {
        // 反复重切：4MB 段失败一次变两段 2MB(depth1)，2MB 失败一次变两段 1MB(depth2)，
        // 1MB 失败一次变两段 512KB(depth3)，depth 3 之后不再切（返回 Err）。
        let total = 8 * MIN_SPLIT_SIZE;
        let plan = plan_segments(total, 2); // 两段各 4MB
        let mut sched = SegScheduler::new(&plan);

        let a = sched.next().unwrap();
        assert_eq!(a.seg.len(), 4 * MIN_SPLIT_SIZE);
        sched.requeue_failed(&a, 0, "e1").unwrap();
        let b1 = sched.next().unwrap();
        assert_eq!(b1.depth, 1);
        assert_eq!(b1.seg.len(), 2 * MIN_SPLIT_SIZE);

        sched.requeue_failed(&b1, b1.seg.start, "e2").unwrap();
        let c = sched.next().unwrap();
        assert_eq!(c.depth, 2);
        assert_eq!(c.seg.len(), MIN_SPLIT_SIZE);

        sched.requeue_failed(&c, c.seg.start, "e3").unwrap();
        let d = sched.next().unwrap();
        assert_eq!(d.depth, MAX_RESPLIT_DEPTH);
        assert_eq!(d.seg.len(), MIN_SPLIT_SIZE / 2);

        // depth 3 到上限，即使剩余还很大也不能再切
        assert!(sched.requeue_failed(&d, d.seg.start, "e4").is_err());
        // 其它没处理的任务仍在队列里
        assert!(sched.pending() >= 3);
    }
}
