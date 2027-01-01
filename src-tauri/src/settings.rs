//! 设置存储：`%APPDATA%\FreshPC\settings.json`。

use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// 启动时自动更新列表（默认开；关掉后一直用本地缓存）。
    pub auto_update_catalog: bool,
    /// 手动指定源：app id -> 候选源 id（如 `official-akamai` 或 `official-akamai@gh-proxy`）。
    /// 命中的源会跳过自动测速，直接使用。
    pub pinned_sources: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_update_catalog: true,
            pinned_sources: BTreeMap::new(),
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
    }

    #[test]
    fn missing_fields_fall_back_to_default() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.auto_update_catalog);
        let s: Settings = serde_json::from_str(r#"{"autoUpdateCatalog": false}"#).unwrap();
        assert!(!s.auto_update_catalog);
        let s: Settings =
            serde_json::from_str(r#"{"pinnedSources": {"steam": "official-fastly"}}"#).unwrap();
        assert_eq!(s.pinned_sources.get("steam").map(String::as_str), Some("official-fastly"));
    }
}
