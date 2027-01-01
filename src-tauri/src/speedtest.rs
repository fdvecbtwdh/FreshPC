//! 测速与选源：Range `bytes=0-262143`（只认 206）、2–3s 窗口、阈值 100KB/s。

use crate::mirrors::{MirrorsConfig, SpeedTestConfig};
use crate::resolver::{self, CandidateSource, ResolvedSources};
use futures_util::future::join_all;
use futures_util::StreamExt;
use reqwest::header::RANGE;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub id: String,
    pub url: String,
    pub status: Option<u16>,
    pub ok: bool,
    /// 206 + 速度 >= 阈值 → 接受
    pub accepted: bool,
    pub bytes: u64,
    pub elapsed_ms: u64,
    pub ttfb_ms: u64,
    pub speed_bps: u64,
    pub error: Option<String>,
}

fn probe_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .user_agent(format!("FreshPC/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("probe client")
    })
}

/// 单源测速：GET + `Range: bytes=0-262143`，只认 206（返回 200 说明不支持 Range，直接中止）。
pub async fn probe_url(id: &str, url: &str, cfg: &SpeedTestConfig) -> ProbeResult {
    let started = Instant::now();
    let mut out = ProbeResult {
        id: id.to_string(),
        url: url.to_string(),
        status: None,
        ok: false,
        accepted: false,
        bytes: 0,
        elapsed_ms: 0,
        ttfb_ms: 0,
        speed_bps: 0,
        error: None,
    };

    let req = probe_client().get(url).header(RANGE, cfg.range_header.clone());
    let resp = match tokio::time::timeout(Duration::from_secs(4), req.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            out.error = Some(e.to_string());
            out.elapsed_ms = started.elapsed().as_millis() as u64;
            return out;
        }
        Err(_) => {
            out.error = Some("连接超时(4s)".to_string());
            out.elapsed_ms = started.elapsed().as_millis() as u64;
            return out;
        }
    };
    out.ttfb_ms = started.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    out.status = Some(status);
    if status != 206 {
        out.error = Some(if status == 200 {
            "服务端忽略 Range（HTTP 200），中止".to_string()
        } else {
            format!("HTTP {}", status)
        });
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return out;
    }

    let window = Duration::from_millis(cfg.window_ms);
    let target = cfg.range_bytes;
    let mut stream = resp.bytes_stream();
    let mut bytes: u64 = 0;
    loop {
        if bytes >= target || started.elapsed() >= window {
            break;
        }
        let remaining = window.saturating_sub(started.elapsed());
        match tokio::time::timeout(remaining, stream.next()).await {
            Ok(Some(Ok(chunk))) => bytes += chunk.len() as u64,
            Ok(Some(Err(e))) => {
                out.error = Some(e.to_string());
                break;
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }

    let elapsed_ms = (started.elapsed().as_millis() as u64).max(1);
    out.bytes = bytes;
    out.elapsed_ms = elapsed_ms;
    out.ok = bytes > 0;
    out.speed_bps = bytes.saturating_mul(1000) / elapsed_ms;
    out.accepted = out.ok && out.speed_bps >= cfg.min_speed_bytes_per_sec;
    out
}

pub async fn probe_candidates(cands: &[CandidateSource], cfg: &SpeedTestConfig) -> Vec<ProbeResult> {
    let futs = cands.iter().map(|c| probe_url(&c.id, &c.url, cfg));
    join_all(futs).await
}

/// 选源顺序：
/// - 手动指定（settings.pinnedSources）命中 → 该源排最前，跳过自动测速；
/// - 否则按「测速接受的源（保持 priority 顺序）」在前，其余按 priority 兜底在后。
pub fn order_candidates(
    cands: &[CandidateSource],
    probes: &[ProbeResult],
    pinned: Option<&str>,
) -> Vec<CandidateSource> {
    if let Some(pin) = pinned {
        if let Some(first) = cands.iter().find(|c| c.id == pin || c.source_id == pin) {
            let mut v = vec![first.clone()];
            v.extend(cands.iter().filter(|c| c.id != first.id).cloned());
            return v;
        }
    }
    let accepted: HashSet<&str> = probes
        .iter()
        .filter(|p| p.accepted)
        .map(|p| p.id.as_str())
        .collect();
    let mut v: Vec<CandidateSource> = cands
        .iter()
        .filter(|c| accepted.contains(c.id.as_str()))
        .cloned()
        .collect();
    v.extend(
        cands
            .iter()
            .filter(|c| !accepted.contains(c.id.as_str()))
            .cloned(),
    );
    v
}

/// 对外：解析 + 探测全部候选源。
pub async fn probe_app_sources(app_id: &str) -> Result<(ResolvedSources, Vec<ProbeResult>), String> {
    let resolved = resolver::resolve_sources(app_id).await?;
    let cfg: MirrorsConfig = crate::mirrors::load();
    let probes = probe_candidates(&resolved.candidates, &cfg.speed_test).await;
    Ok((resolved, probes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: &str, priority: u32) -> CandidateSource {
        CandidateSource {
            id: id.to_string(),
            source_id: id.split('@').next().unwrap().to_string(),
            mirror_id: None,
            url: format!("https://example.test/{}", id),
            kind: "official".to_string(),
            via_mirror: false,
            sha256: None,
            size_bytes: None,
            priority,
        }
    }

    fn probe(id: &str, accepted: bool) -> ProbeResult {
        ProbeResult {
            id: id.to_string(),
            url: String::new(),
            status: Some(206),
            ok: accepted,
            accepted,
            bytes: 262144,
            elapsed_ms: 1000,
            ttfb_ms: 100,
            speed_bps: if accepted { 262144 } else { 5000 },
            error: None,
        }
    }

    #[test]
    fn accepted_sources_go_first_keeping_priority_order() {
        let cands = vec![cand("a", 100), cand("b", 200), cand("c", 300)];
        let probes = vec![probe("a", false), probe("b", true), probe("c", true)];
        let order = order_candidates(&cands, &probes, None);
        let ids: Vec<&str> = order.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["b", "c", "a"]);
    }

    #[test]
    fn pinned_source_skips_auto_order() {
        let cands = vec![cand("a", 100), cand("b", 200), cand("c@gh-proxy", 201)];
        let order = order_candidates(&cands, &[], Some("c@gh-proxy"));
        let ids: Vec<&str> = order.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["c@gh-proxy", "a", "b"]);
    }

    #[test]
    fn pinned_by_source_id_matches_mirror_variant() {
        let cands = vec![cand("a", 100), cand("b@gh-proxy", 201)];
        let order = order_candidates(&cands, &[], Some("b"));
        assert_eq!(order[0].id, "b@gh-proxy");
    }

    #[test]
    fn pinned_unknown_falls_back_to_probe_order() {
        let cands = vec![cand("a", 100), cand("b", 200)];
        let order = order_candidates(&cands, &[probe("a", false), probe("b", true)], Some("nope"));
        assert_eq!(order[0].id, "b");
    }

    #[test]
    fn speed_threshold_constants() {
        let cfg = SpeedTestConfig::default();
        assert_eq!(cfg.range_bytes, 262144);
        assert_eq!(cfg.range_header, "bytes=0-262143");
        assert_eq!(cfg.min_speed_bytes_per_sec, 102400);
        assert_eq!(cfg.consecutive_low_windows, 2);
        assert!((2000..=3000).contains(&cfg.window_ms));
    }
}
