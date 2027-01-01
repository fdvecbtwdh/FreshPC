//! 设置存储：`%APPDATA%\FreshPC\settings.json`。

use crate::paths;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// 单文件分段下载的默认并发连接数（aria2 `--split` / `--max-connection-per-server` 思路）。
pub const DEFAULT_DOWNLOAD_CONNECTIONS: usize = 16;
/// 并发连接数上限（防止配置写成天文数字）。
pub const MAX_DOWNLOAD_CONNECTIONS: usize = 32;

fn default_download_connections() -> usize {
    DEFAULT_DOWNLOAD_CONNECTIONS
}

/// 宽容解析 `downloadConnections`：手改 settings.json 把这个字段写坏
/// （字符串 / 负数 / 小数 / null）时只让这一项回退默认值，不连累整份配置回退默认；
/// 大于上限的数值直接 clamp 到 32（0 / 1 由使用方按单连接处理）。
fn de_download_connections<'de, D>(deserializer: D) -> Result<usize, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match v {
        Some(serde_json::Value::Number(n)) => n
            .as_u64()
            .map(|x| x.min(MAX_DOWNLOAD_CONNECTIONS as u64) as usize)
            .unwrap_or(DEFAULT_DOWNLOAD_CONNECTIONS),
        _ => DEFAULT_DOWNLOAD_CONNECTIONS,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// 启动时自动更新列表（默认开；关掉后一直用本地缓存）。
    pub auto_update_catalog: bool,
    /// 手动指定源：app id -> 候选源 id（如 `official-akamai` 或 `official-akamai@gh-proxy`）。
    /// 命中的源会跳过自动测速，直接使用。
    pub pinned_sources: BTreeMap<String, String>,
    /// 单文件分段下载的并发连接数（`downloadConnections`）：默认 16，范围 1..=32；
    /// `1` = 单连接流式下载。实际连接数还会被文件大小限制（每段最小 1MB，见 download.rs）。
    #[serde(
        default = "default_download_connections",
        deserialize_with = "de_download_connections"
    )]
    pub download_connections: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_update_catalog: true,
            pinned_sources: BTreeMap::new(),
            download_connections: DEFAULT_DOWNLOAD_CONNECTIONS,
        }
    }
}

/// 读取设置；文件不存在或损坏时返回默认值（不覆盖原文件）。
pub fn load() -> Settings {
    paths::read_json::<Settings>(&paths::settings_path()).unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    paths::write_json(&paths::settings_path(), settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_enables_auto_update() {
        let s = Settings::default();
        assert!(s.auto_update_catalog);
        assert!(s.pinned_sources.is_empty());
        assert_eq!(s.download_connections, 16);
    }

    #[test]
    fn missing_fields_fall_back_to_default() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.auto_update_catalog);
        assert_eq!(s.download_connections, DEFAULT_DOWNLOAD_CONNECTIONS);
        let s: Settings = serde_json::from_str(r#"{"autoUpdateCatalog": false}"#).unwrap();
        assert!(!s.auto_update_catalog);
        let s: Settings =
            serde_json::from_str(r#"{"pinnedSources": {"steam": "official-fastly"}}"#).unwrap();
        assert_eq!(s.pinned_sources.get("steam").map(String::as_str), Some("official-fastly"));
        let s: Settings = serde_json::from_str(r#"{"downloadConnections": 8}"#).unwrap();
        assert_eq!(s.download_connections, 8);
        let s: Settings = serde_json::from_str(r#"{"pinnedSources": {}}"#).unwrap();
        assert_eq!(s.download_connections, 16, "老 settings.json 没有该字段时用默认值");
    }

    #[test]
    fn invalid_download_connections_only_resets_that_field() {
        // 字段写坏（字符串/负数/小数/null）→ 只回退默认 16，不连累其它设置
        for bad in [
            r#"{"downloadConnections": "8", "autoUpdateCatalog": false}"#,
            r#"{"downloadConnections": -3, "autoUpdateCatalog": false}"#,
            r#"{"downloadConnections": 2.5, "autoUpdateCatalog": false}"#,
            r#"{"downloadConnections": null, "autoUpdateCatalog": false}"#,
        ] {
            let s: Settings = serde_json::from_str(bad).unwrap_or_else(|e| panic!("{}: {}", bad, e));
            assert_eq!(s.download_connections, DEFAULT_DOWNLOAD_CONNECTIONS, "{}", bad);
            assert!(!s.auto_update_catalog, "其它设置不应被连累: {}", bad);
        }
        // 超过上限 → clamp 到 32
        let s: Settings = serde_json::from_str(r#"{"downloadConnections": 999}"#).unwrap();
        assert_eq!(s.download_connections, MAX_DOWNLOAD_CONNECTIONS);
        // 0 / 1 原样保留，使用方 clamp_connections 当单连接
        let s: Settings = serde_json::from_str(r#"{"downloadConnections": 0}"#).unwrap();
        assert_eq!(s.download_connections, 0);
    }
}
