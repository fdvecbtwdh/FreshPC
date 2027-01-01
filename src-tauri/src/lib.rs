//! FreshPC 后端核心（Tauri 2 commands）。接口文档见 `docs/dev.md`。

mod catalog;
mod detect;
mod download;
mod install;
mod mirrors;
mod net;
mod paths;
mod resolver;
mod selfupdate;
mod settings;
mod speedtest;
mod webview2;

use tauri::Emitter;

// ---------- 设置 ----------

#[tauri::command]
fn get_settings() -> settings::Settings {
    settings::load()
}

#[tauri::command]
fn set_settings(settings: settings::Settings) -> Result<settings::Settings, String> {
    crate::settings::save(&settings)?;
    Ok(crate::settings::load())
}

// ---------- 列表 ----------

#[tauri::command]
fn list_apps() -> Result<catalog::CatalogList, String> {
    catalog::ensure_cache_seeded()?;
    Ok(catalog::list_apps())
}

#[tauri::command]
fn get_app(id: String) -> Result<catalog::AppDoc, String> {
    Ok(catalog::load_app(&id)?.0)
}

/// 从仓库 main 拉最新列表（apps/index.json + apps/<id>.json）；失败保留本地缓存。
#[tauri::command]
async fn refresh_catalog() -> Result<catalog::RefreshResult, String> {
    catalog::refresh().await
}

/// 「启动时更新列表」开关的封装：开关关掉时直接返回 None，不联网。
#[tauri::command]
async fn startup_refresh() -> Result<Option<catalog::RefreshResult>, String> {
    match catalog::startup_refresh().await {
        None => Ok(None),
        Some(r) => r.map(Some),
    }
}

// ---------- 本机已安装检测 ----------

/// 检测程序是否已安装在本机（注册表 Uninstall 键 + `winget list` + 常见安装路径）。
/// `ids` 省略时检测整个清单；返回顺序与入参一致。
#[tauri::command]
async fn detect_installed(ids: Option<Vec<String>>) -> Result<Vec<detect::DetectResult>, String> {
    tokio::task::spawn_blocking(move || detect::detect_installed(ids.as_deref()))
        .await
        .map_err(|e| format!("检测本机已安装任务异常: {}", e))?
}

// ---------- 镜像 ----------

#[tauri::command]
fn get_mirrors() -> mirrors::MirrorsConfig {
    mirrors::load()
}

#[tauri::command]
async fn refresh_mirrors() -> mirrors::MirrorRefreshResult {
    mirrors::refresh().await
}

// ---------- 解析 / 测速 / 下载 / 安装 ----------

#[tauri::command]
async fn resolve_sources(id: String) -> Result<resolver::ResolvedSources, String> {
    resolver::resolve_sources(&id).await
}

#[tauri::command]
async fn probe_sources(id: String) -> Result<Vec<speedtest::ProbeResult>, String> {
    let (_resolved, probes) = speedtest::probe_app_sources(&id).await?;
    Ok(probes)
}

#[tauri::command]
async fn download_app(
    app: tauri::AppHandle,
    id: String,
) -> Result<download::DownloadResult, String> {
    download::download_app(app, &id).await
}

#[tauri::command]
async fn install_app(id: String) -> Result<install::InstallResult, String> {
    install::install_app(&id).await
}

// ---------- 自身更新 ----------

#[tauri::command]
async fn check_self_update() -> Result<selfupdate::SelfUpdateInfo, String> {
    selfupdate::check_self_update().await
}

#[tauri::command]
async fn download_self_update(
    app: tauri::AppHandle,
    asset: Option<String>,
) -> Result<selfupdate::SelfUpdateDownload, String> {
    selfupdate::download_self_update(&app, asset.as_deref()).await
}

/// 替换自身 + 重启：默认用 `%APPDATA%\FreshPC\cache\updates\` 下最新的 exe，或显式传 `filePath`
/// （即 `download_self_update` 返回的 filePath）。命令返回后约 0.6 秒当前进程退出，由更新助手完成替换。
#[tauri::command]
fn apply_self_update(
    app: tauri::AppHandle,
    file_path: Option<String>,
) -> Result<selfupdate::ApplySelfUpdateResult, String> {
    selfupdate::apply_self_update(&app, file_path.as_deref())
}

/// 更新助手入口：main() 在启动 Tauri 前调用；带 `--freshpc-apply-update` 参数时返回退出码。
pub fn maybe_run_self_update_helper() -> Option<i32> {
    selfupdate::maybe_run_update_helper()
}

/// main() 在创建 Tauri 窗口前调用：本机缺 WebView2 Runtime 时弹原生提示框
/// （可选打开微软官方下载页），返回 true 表示已提示、应直接退出（不启动 Tauri）。
/// 环境变量 `FRESHPC_SIMULATE_NO_WEBVIEW2=1` 可模拟「缺失」在本机验证提示流程（见 webview2.rs）。
pub fn prompt_if_missing_webview2() -> bool {
    webview2::prompt_if_missing()
}

// ---------- 入口 ----------

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // 首次运行：把内置列表写到缓存目录
            let _ = catalog::ensure_cache_seeded();
            let _ = std::fs::create_dir_all(paths::data_dir());

            // 每次启动：如果「启动自动更新列表」开着，后台拉一次 mirrors.json + 列表
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if !crate::settings::load().auto_update_catalog {
                    return;
                }
                let mirrors_res = mirrors::refresh().await;
                let _ = handle.emit("mirrors://updated", &mirrors_res);
                match catalog::refresh().await {
                    Ok(res) => {
                        let _ = handle.emit("catalog://updated", &res);
                    }
                    Err(e) => {
                        let _ = handle.emit("catalog://update-failed", &e);
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_settings,
            list_apps,
            get_app,
            detect_installed,
            refresh_catalog,
            startup_refresh,
            get_mirrors,
            refresh_mirrors,
            resolve_sources,
            probe_sources,
            download_app,
            install_app,
            check_self_update,
            download_self_update,
            apply_self_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running FreshPC");
}

/// 联网测试（默认忽略，手动跑）：
/// `cargo test -p freshpc live_ -- --ignored --nocapture --test-threads=1`
#[cfg(test)]
mod live_tests {
    #[tokio::test]
    #[ignore]
    async fn live_refresh_mirrors_and_catalog() {
        let m = crate::mirrors::refresh().await;
        println!("mirrors refresh: {:?}", m);
        assert!(m.updated, "mirrors refresh failed: {:?}", m.error);
        let r = crate::catalog::refresh().await;
        println!("catalog refresh: {:?}", r);
        let r = r.expect("refresh_catalog 失败");
        assert!(r.apps_count >= 14);
        assert!(r.apps_updated >= 14, "failed: {:?}", r.failed);
    }

    #[tokio::test]
    #[ignore]
    async fn live_resolve_github_latest_asset() {
        let resolved = crate::resolver::resolve_sources("clash-party")
            .await
            .expect("resolve clash-party");
        println!(
            "clash-party resolver: version={:?} note={:?} candidates={}",
            resolved.version,
            resolved.note,
            resolved.candidates.len()
        );
        assert!(resolved.supported);
        assert!(resolved.version.is_some());
        assert!(!resolved.candidates.is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn live_probe_steam_sources() {
        let (resolved, probes) = crate::speedtest::probe_app_sources("steam")
            .await
            .expect("probe steam");
        for p in &probes {
            println!(
                "{}: status={:?} bytes={} speed={}B/s accepted={} err={:?}",
                p.id, p.status, p.bytes, p.speed_bps, p.accepted, p.error
            );
        }
        assert_eq!(resolved.candidates.len(), 4);
        assert!(probes.iter().any(|p| p.accepted || p.ok));
    }

    #[tokio::test]
    #[ignore]
    async fn live_download_steam() {
        let r = crate::download::download_app_headless("steam")
            .await
            .expect("download steam");
        println!(
            "downloaded {} -> {} ({} bytes, sha256={}, verified={:?}, source={})",
            r.app_id, r.file_path, r.size_bytes, r.sha256, r.verified, r.source_id
        );
        for a in &r.attempts {
            println!(
                "  attempt {} {} -> {:?} ({} bytes, {} B/s, err={:?})",
                a.source_id, a.outcome, a.outcome, a.bytes, a.speed_bps, a.error
            );
        }
        assert_eq!(r.size_bytes, 2380800, "Steam 滚动直链当前大小");
        assert_eq!(
            r.sha256, "7d3654531c32d941b8cae81c4137fc542172bfa9635f169cb392f245a0a12bcb",
            "下载内容 sha256 应与清单一致"
        );
        // 只有带 sha256 的源（official-akamai）才会 verified=Some(true)；其它源无期望值 → None
        assert_ne!(r.verified, Some(false), "sha256 校验不应失败");
        assert!(std::path::Path::new(&r.file_path).exists());
    }

    /// 多连接分段下载 live 测试：SteamSetup.exe（2,380,800 字节，Steam CDN 支持 Range）。
    /// 默认连接数（每段最小 1MB → 实际 2 段）分段下完 → 校验 sha256 与清单一致；
    /// 再强制单连接下一次，确认两条路径的结果逐字节一致。
    #[tokio::test]
    #[ignore]
    async fn live_download_steam_multithread_matches_single() {
        const STEAM_SHA: &str =
            "7d3654531c32d941b8cae81c4137fc542172bfa9635f169cb392f245a0a12bcb";

        let seg = crate::download::download_app_headless_with_connections("steam", 16)
            .await
            .expect("分段下载 steam");
        println!(
            "segmented: mode={} connections={} segments={} size={} sha256={} verified={:?} source={} elapsed={}ms",
            seg.mode,
            seg.connections,
            seg.segments,
            seg.size_bytes,
            seg.sha256,
            seg.verified,
            seg.source_id,
            seg.elapsed_ms
        );
        for a in &seg.attempts {
            println!(
                "  attempt {} -> {} ({} bytes, {} B/s, err={:?})",
                a.source_id, a.outcome, a.bytes, a.speed_bps, a.error
            );
        }
        assert_eq!(seg.mode, "segmented", "Steam CDN 支持 Range，应走多连接分段");
        assert!(seg.segments >= 2, "segments={}", seg.segments);
        assert_eq!(seg.size_bytes, 2380800);
        assert_eq!(seg.sha256, STEAM_SHA, "分段下载内容 sha256");
        assert_ne!(seg.verified, Some(false));

        let single = crate::download::download_app_headless_with_connections("steam", 1)
            .await
            .expect("单连接下载 steam");
        println!(
            "single: mode={} connections={} segments={} size={} sha256={} verified={:?} elapsed={}ms",
            single.mode,
            single.connections,
            single.segments,
            single.size_bytes,
            single.sha256,
            single.verified,
            single.elapsed_ms
        );
        assert_eq!(single.mode, "single");
        assert_eq!(single.segments, 0);
        assert_eq!(single.size_bytes, seg.size_bytes);
        assert_eq!(
            single.sha256, seg.sha256,
            "分段下载与单连接下载必须逐字节一致"
        );
        assert!(std::path::Path::new(&seg.file_path).exists());
    }

    #[tokio::test]
    #[ignore]
    async fn live_resolve_vendor_scrape_winget() {
        for id in [
            "sunlogin",
            "radmin-vpn",
            "pdfgear",
            "audiorelay",
            "nvidia-app",
            "epic-games",
        ] {
            let resolved = crate::resolver::resolve_sources(id)
                .await
                .unwrap_or_else(|e| panic!("resolve {} 失败: {}", id, e));
            println!(
                "\n{}: kind={} version={:?} supported={} note={:?} candidates={}",
                id,
                resolved.resolver_kind,
                resolved.version,
                resolved.supported,
                resolved.note,
                resolved.candidates.len()
            );
            for c in resolved.candidates.iter().take(4) {
                println!("   #{} {} [{}] {}", c.priority, c.id, c.kind, c.url);
            }
            assert!(resolved.supported, "{}", id);
            assert!(!resolved.candidates.is_empty(), "{}", id);
            assert!(
                resolved.candidates.iter().all(|c| !c.url.contains('{')),
                "{} 候选里不应该有未填充占位符",
                id
            );
            assert!(resolved.version.is_some(), "{} 应带版本号", id);
        }
    }

    #[tokio::test]
    #[ignore]
    async fn live_check_self_update() {
        match crate::selfupdate::check_self_update().await {
            Ok(info) => println!("self update info: {:?}", info),
            Err(e) => println!("self update check error (若仓库还没发 Release 属正常): {}", e),
        }
    }
}
