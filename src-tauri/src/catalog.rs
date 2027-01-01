//! 列表（catalog）：本地缓存 `%APPDATA%\FreshPC\catalog\`，`refresh_catalog` 从仓库 main 拉
//! `apps/index.json` + 每个 `apps/<id>.json`。拉取失败保留本地缓存；首次运行（无缓存）用 exe
//! 内置的默认列表（编译时嵌入仓库 `apps/`）。

use crate::mirrors;
use crate::paths;
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/bundled_apps.rs"));

// ---------- 索引 ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexFile {
    #[serde(rename = "schemaVersion", default)]
    pub schema_version: u32,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub apps: Vec<AppIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppIndexEntry {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_zh: String,
    #[serde(default)]
    pub user_input: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub winget_id: Option<String>,
    #[serde(default)]
    pub installer_type: String,
    #[serde(default)]
    pub mirror_strategy: String,
    #[serde(default)]
    pub backup_required: bool,
    #[serde(default)]
    pub rolling_url: bool,
}

// ---------- 单个程序 ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppDoc {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "nameZh", default)]
    pub name_zh: String,
    #[serde(rename = "userInput", default)]
    pub user_input: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(rename = "officialSite", default)]
    pub official_site: String,
    #[serde(rename = "downloadPage", default)]
    pub download_page: String,
    #[serde(rename = "wingetId", default)]
    pub winget_id: Option<String>,
    #[serde(rename = "msstoreId", default)]
    pub msstore_id: Option<String>,
    #[serde(rename = "localVersion", default)]
    pub local_version: Option<String>,
    #[serde(default)]
    pub installer: InstallerInfo,
    #[serde(default)]
    pub latest: LatestInfo,
    #[serde(default)]
    pub mirror: MirrorInfo,
    #[serde(default)]
    pub sources: Vec<SourceEntry>,
    #[serde(default)]
    pub backup: BackupInfo,
    /// 面向普通用户的一两句话介绍（详情页「这是什么」）。
    #[serde(default)]
    pub summary: String,
    /// 给普通用户的简单建议：`recommended` | `optional` | `caution`。
    #[serde(default)]
    pub recommendation: String,
    #[serde(rename = "recommendReason", default)]
    pub recommend_reason: String,
    /// 本机已安装检测线索（见 `detect.rs`）。
    #[serde(default)]
    pub detect: DetectRule,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub ambiguities: Vec<String>,
}

/// `apps/<id>.json` 里的 `detect` 字段：检测本机是否已安装的线索。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DetectRule {
    /// 不区分大小写的子串，匹配注册表 Uninstall 键的 DisplayName（OR 关系）。
    #[serde(default)]
    pub display_name_patterns: Vec<String>,
    /// 可选：不区分大小写的子串，匹配注册表 Publisher；填了就要求同时命中。
    #[serde(default)]
    pub publisher: Option<String>,
    /// 常见安装路径（支持 `%ProgramFiles%` 等环境变量占位符）。
    #[serde(default)]
    pub exe_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstallerInfo {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(rename = "silentArgs", default)]
    pub silent_args: Option<String>,
    #[serde(rename = "silentArgsVerified", default)]
    pub silent_args_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LatestInfo {
    #[serde(default)]
    pub observed_version: Option<String>,
    #[serde(default)]
    pub observed_at: Option<String>,
    #[serde(default)]
    pub rolling_url: bool,
    #[serde(default)]
    pub how_to_resolve: String,
    #[serde(default)]
    pub resolver: ResolverInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResolverInfo {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub asset_pattern: Option<String>,
    #[serde(default)]
    pub final_url: Option<String>,
    #[serde(default)]
    pub json_field: Option<String>,
    #[serde(default)]
    pub version_field: Option<String>,
    #[serde(default)]
    pub r#match: Option<String>,
    #[serde(default)]
    pub winget_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MirrorInfo {
    #[serde(default)]
    pub strategy: String,
    #[serde(default)]
    pub gh_proxy_applicable: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourceEntry {
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub versioned: bool,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub priority: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub targets: Vec<String>,
}

fn default_true() -> bool {
    true
}

// ---------- 内置默认值（编译时嵌入） ----------

pub fn embedded_index() -> IndexFile {
    static IDX: OnceLock<IndexFile> = OnceLock::new();
    IDX.get_or_init(|| {
        serde_json::from_str::<IndexFile>(include_str!(concat!(
            env!("OUT_DIR"),
            "/bundled_index.json"
        )))
        .unwrap_or_default()
    })
    .clone()
}

pub(crate) fn embedded_app_text(id: &str) -> Option<&'static str> {
    BUNDLED_APP_FILES
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| *v)
}

/// 首次运行：把内置列表写到缓存目录（只补缺失的文件，已有缓存不覆盖）。
pub fn ensure_cache_seeded() -> Result<(), String> {
    for (id, text) in BUNDLED_APP_FILES {
        let path = paths::catalog_app_path(id);
        if !path.exists() {
            paths::atomic_write(&path, text.as_bytes())
                .map_err(|e| format!("写入内置列表 {} 失败: {}", id, e))?;
        }
    }
    let index_path = paths::catalog_index_path();
    if !index_path.exists() {
        let index_text = include_str!(concat!(env!("OUT_DIR"), "/bundled_index.json"));
        paths::atomic_write(&index_path, index_text.as_bytes())
            .map_err(|e| format!("写入列表索引缓存失败: {}", e))?;
    }
    Ok(())
}

/// 读本地缓存的索引；没有/损坏则用内置索引。
pub fn load_index() -> (IndexFile, &'static str) {
    if let Some(idx) = paths::read_json::<IndexFile>(&paths::catalog_index_path()) {
        if !idx.apps.is_empty() {
            return (idx, "cache");
        }
    }
    (embedded_index(), "bundled")
}

/// 读某个程序的 `<id>.json`：缓存优先，没有就用内置。
/// 老版本缓存里缺的 UI/检测字段（`summary` / `recommendation` / `recommendReason` / `detect`）
/// 用内置清单补齐——只补空的，不覆盖缓存里已有的内容（远端刷新后自然会拿到新文件）。
pub fn load_app(id: &str) -> Result<(AppDoc, &'static str), String> {
    if !paths::is_safe_id(id) {
        return Err(format!("非法 id: {}", id));
    }
    if let Some(mut doc) = paths::read_json::<AppDoc>(&paths::catalog_app_path(id)) {
        if !doc.id.is_empty() {
            if let Some(text) = embedded_app_text(id) {
                if let Ok(embedded) = serde_json::from_str::<AppDoc>(text) {
                    fill_missing_ui_fields(&mut doc, &embedded);
                }
            }
            return Ok((doc, "cache"));
        }
    }
    if let Some(text) = embedded_app_text(id) {
        let doc: AppDoc = serde_json::from_str(text).map_err(|e| e.to_string())?;
        return Ok((doc, "bundled"));
    }
    Err(format!("找不到程序配置: {}", id))
}

/// 用内置文档补齐旧缓存缺的新字段（只补空值）。
fn fill_missing_ui_fields(doc: &mut AppDoc, embedded: &AppDoc) {
    if doc.summary.trim().is_empty() {
        doc.summary = embedded.summary.clone();
    }
    if doc.recommendation.trim().is_empty() {
        doc.recommendation = embedded.recommendation.clone();
    }
    if doc.recommend_reason.trim().is_empty() {
        doc.recommend_reason = embedded.recommend_reason.clone();
    }
    let d = &doc.detect;
    let rule_empty = d.display_name_patterns.is_empty()
        && d.exe_paths.is_empty()
        && d.publisher
            .as_deref()
            .map(|p| p.trim().is_empty())
            .unwrap_or(true);
    if rule_empty {
        doc.detect = embedded.detect.clone();
    }
}

// ---------- 对外返回结构 ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSummary {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub user_input: String,
    pub winget_id: Option<String>,
    pub installer_type: String,
    pub mirror_strategy: String,
    pub backup_required: bool,
    pub rolling_url: bool,
    pub observed_version: Option<String>,
    pub resolver_kind: Option<String>,
    pub detail_available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogList {
    pub source: String,
    pub updated_at: String,
    pub apps: Vec<AppSummary>,
    pub missing: Vec<String>,
}

pub fn list_apps() -> CatalogList {
    let (index, source) = load_index();
    let mut apps = Vec::with_capacity(index.apps.len());
    let mut missing = Vec::new();
    for entry in &index.apps {
        let doc = load_app(&entry.id).ok().map(|(d, _)| d);
        let detail_available = doc.is_some();
        if !detail_available {
            missing.push(entry.id.clone());
        }
        let doc = doc.unwrap_or_default();
        apps.push(AppSummary {
            id: entry.id.clone(),
            name: if entry.name.is_empty() { doc.name.clone() } else { entry.name.clone() },
            name_zh: if entry.name_zh.is_empty() { doc.name_zh.clone() } else { entry.name_zh.clone() },
            user_input: entry.user_input.clone(),
            winget_id: entry.winget_id.clone(),
            installer_type: if entry.installer_type.is_empty() { doc.installer.kind.clone() } else { entry.installer_type.clone() },
            mirror_strategy: if entry.mirror_strategy.is_empty() { doc.mirror.strategy.clone() } else { entry.mirror_strategy.clone() },
            backup_required: entry.backup_required,
            rolling_url: entry.rolling_url,
            observed_version: doc.latest.observed_version.clone(),
            resolver_kind: if doc.latest.resolver.kind.is_empty() { None } else { Some(doc.latest.resolver.kind.clone()) },
            detail_available,
        });
    }
    CatalogList {
        source: source.to_string(),
        updated_at: index.updated_at.clone(),
        apps,
        missing,
    }
}

// ---------- 刷新（从仓库 main 拉） ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedApp {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResult {
    pub updated: bool,
    pub apps_count: usize,
    pub apps_updated: usize,
    pub kept_cached: Vec<String>,
    pub failed: Vec<FailedApp>,
    pub index_updated_at: String,
    pub via: String,
    pub duration_ms: u64,
}

/// 从仓库 main 拉 `apps/index.json` + 每个 `apps/<id>.json` 并原子写入缓存。
/// 索引拉取失败 → Err（缓存原样保留）；单个程序文件失败 → 保留该程序旧缓存，记入 failed。
pub async fn refresh() -> Result<RefreshResult, String> {
    // 进程内串行化：启动后台刷新和手动 refresh_catalog 可能并发。
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = LOCK.lock().await;

    let started = std::time::Instant::now();
    let cfg = mirrors::load();
    let index_path = cfg.repo.apps_index_path.clone();

    let (index_text, index_via) = mirrors::fetch_repo_text(&index_path).await?;
    let index: IndexFile = serde_json::from_str(&index_text)
        .map_err(|e| format!("远端 {} 解析失败: {}", index_path, e))?;
    if index.apps.is_empty() {
        return Err("远端 index.json 的 apps 为空，拒绝覆盖缓存".to_string());
    }
    if index.apps.iter().any(|a| !paths::is_safe_id(&a.id)) {
        return Err("远端 index.json 含非法 id，拒绝覆盖缓存".to_string());
    }

    // 只允许拉 `apps/<id>.json`（id 必须与索引一致），防止远端 file 字段诱导任意路径。
    let mut failed: Vec<FailedApp> = Vec::new();
    let mut valid: Vec<(String, String)> = Vec::new();
    for entry in &index.apps {
        let expected = format!("apps/{}.json", entry.id);
        let path = if entry.file.is_empty() {
            expected.clone()
        } else if entry.file == expected {
            entry.file.clone()
        } else {
            failed.push(FailedApp {
                id: entry.id.clone(),
                error: format!("index.json 的 file 字段非法（只允许 {}）", expected),
            });
            continue;
        };
        valid.push((entry.id.clone(), path));
    }

    // 并发拉所有程序文件。
    let fetches = valid.into_iter().map(|(id, path)| async move {
        let res = mirrors::fetch_repo_text(&path).await;
        (id, path, res)
    });
    let results = join_all(fetches).await;

    let mut docs_ok: Vec<(String, String)> = Vec::new();
    for (id, _path, res) in results {
        match res {
            Ok((text, _via)) => match serde_json::from_str::<AppDoc>(&text) {
                Ok(doc) => {
                    if doc.id != id {
                        failed.push(FailedApp {
                            id,
                            error: format!("id 不一致（文件里是 {}）", doc.id),
                        });
                    } else {
                        docs_ok.push((id, text));
                    }
                }
                Err(e) => failed.push(FailedApp {
                    id,
                    error: format!("JSON 解析失败: {}", e),
                }),
            },
            Err(e) => failed.push(FailedApp { id, error: e }),
        }
    }

    // 先写程序文件，最后写索引（索引是"提交点"）。
    let mut apps_updated = 0usize;
    for (id, text) in &docs_ok {
        paths::atomic_write(&paths::catalog_app_path(id), text.as_bytes())
            .map_err(|e| format!("写入 {} 缓存失败: {}", id, e))?;
        apps_updated += 1;
    }
    paths::atomic_write(&paths::catalog_index_path(), index_text.as_bytes())
        .map_err(|e| format!("写入 index.json 缓存失败: {}", e))?;

    let kept_cached: Vec<String> = failed
        .iter()
        .filter(|f| paths::catalog_app_path(&f.id).exists() || embedded_app_text(&f.id).is_some())
        .map(|f| f.id.clone())
        .collect();

    Ok(RefreshResult {
        updated: true,
        apps_count: index.apps.len(),
        apps_updated,
        kept_cached,
        failed,
        index_updated_at: index.updated_at.clone(),
        via: index_via,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// 「启动自动更新列表」respect 设置的封装。
pub async fn startup_refresh() -> Option<Result<RefreshResult, String>> {
    if !crate::settings::load().auto_update_catalog {
        return None;
    }
    Some(refresh().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_index_parses_and_has_all_apps() {
        let idx = embedded_index();
        assert_eq!(idx.apps.len(), 34, "清单应有 34 个程序");
        assert_eq!(idx.schema_version, 1);
        let mut ids: Vec<&str> = idx.apps.iter().map(|a| a.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 34, "id 不能重复");
    }

    #[test]
    fn every_embedded_doc_has_user_facing_fields_and_detect_hints() {
        let idx = embedded_index();
        for entry in &idx.apps {
            let text = embedded_app_text(&entry.id).unwrap();
            let doc: AppDoc = serde_json::from_str(text).unwrap();
            assert!(
                !doc.summary.trim().is_empty(),
                "{} 缺 summary（详情页简介）",
                entry.id
            );
            assert!(
                matches!(doc.recommendation.as_str(), "recommended" | "optional" | "caution"),
                "{} 的 recommendation 非法: {:?}",
                entry.id,
                doc.recommendation
            );
            assert!(
                !doc.recommend_reason.trim().is_empty(),
                "{} 缺 recommendReason",
                entry.id
            );
            let d = &doc.detect;
            assert!(
                !d.display_name_patterns.is_empty()
                    || !d.exe_paths.is_empty()
                    || doc.winget_id.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false),
                "{} 没有任何已安装检测线索（displayNamePatterns / exePaths / wingetId 全空）",
                entry.id
            );
        }
    }

    #[test]
    fn every_index_entry_has_embedded_doc() {
        let idx = embedded_index();
        for entry in &idx.apps {
            let text = embedded_app_text(&entry.id)
                .unwrap_or_else(|| panic!("缺少内置文件 {}", entry.id));
            let doc: AppDoc = serde_json::from_str(text)
                .unwrap_or_else(|e| panic!("{} 解析失败: {}", entry.id, e));
            assert_eq!(doc.id, entry.id);
            assert!(!doc.installer.kind.is_empty(), "{} 缺 installer.type", entry.id);
            assert!(!doc.latest.resolver.kind.is_empty(), "{} 缺 resolver.kind", entry.id);
            assert!(!doc.sources.is_empty(), "{} sources 为空", entry.id);
            for kind in [
                "fixed",
                "redirect",
                "github_latest_asset",
                "vendor_api",
                "scrape_page",
                "winget_manifest",
                "manual",
            ] {
                if kind == doc.latest.resolver.kind {
                    break;
                }
                if kind == "manual" {
                    panic!("{} resolver.kind={} 未知", entry.id, doc.latest.resolver.kind);
                }
            }
        }
    }

    #[test]
    fn embedded_docs_cover_all_files() {
        let idx = embedded_index();
        assert_eq!(BUNDLED_APP_FILES.len(), idx.apps.len());
    }

    #[test]
    fn fill_missing_ui_fields_only_fills_blanks() {
        let mut old = AppDoc {
            id: "steam".into(),
            summary: String::new(),
            recommendation: String::new(),
            recommend_reason: String::new(),
            ..Default::default()
        };
        let emb = AppDoc {
            id: "steam".into(),
            summary: "简介".into(),
            recommendation: "optional".into(),
            recommend_reason: "原因".into(),
            detect: DetectRule {
                display_name_patterns: vec!["Steam".into()],
                publisher: Some("Valve".into()),
                exe_paths: vec!["%ProgramFiles(x86)%\\Steam\\steam.exe".into()],
            },
            ..Default::default()
        };
        fill_missing_ui_fields(&mut old, &emb);
        assert_eq!(old.summary, "简介");
        assert_eq!(old.recommendation, "optional");
        assert_eq!(old.recommend_reason, "原因");
        assert_eq!(old.detect.display_name_patterns, vec!["Steam".to_string()]);
        assert_eq!(old.detect.publisher.as_deref(), Some("Valve"));

        // 已有内容不覆盖（包括只给了 patterns 的旧规则）
        let mut has = AppDoc {
            id: "x".into(),
            summary: "保留".into(),
            recommendation: "caution".into(),
            recommend_reason: "我的".into(),
            detect: DetectRule {
                display_name_patterns: vec!["Own".into()],
                publisher: None,
                exe_paths: vec![],
            },
            ..Default::default()
        };
        fill_missing_ui_fields(&mut has, &emb);
        assert_eq!(has.summary, "保留");
        assert_eq!(has.recommendation, "caution");
        assert_eq!(has.recommend_reason, "我的");
        assert_eq!(has.detect.display_name_patterns, vec!["Own".to_string()]);
    }
}
