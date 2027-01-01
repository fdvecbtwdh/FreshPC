//! 本地路径约定：所有运行期数据都在 `%APPDATA%\FreshPC\` 下。
//!
//! ```text
//! %APPDATA%\FreshPC\
//!   settings.json              # 用户设置（启动自动更新列表开关、手动指定源）
//!   mirrors.json               # mirrors.json 的本地缓存（拉取失败时回退内置默认值）
//!   catalog\index.json         # 列表索引缓存
//!   catalog\apps\<id>.json     # 每个程序一个文件的缓存
//!   cache\downloads\<id>\...   # 下载缓存（安装包）
//!   cache\updates\...          # 自身更新下载的 exe（雏形）
//! ```

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 覆盖式重命名（Windows 上 `fs::rename` 走 `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`，
/// 但目标被杀软/索引器短暂占用时仍可能失败，失败就删掉目标再试一次）。
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            if to.exists() && fs::remove_file(to).is_ok() && fs::rename(from, to).is_ok() {
                return Ok(());
            }
            Err(first_err)
        }
    }
}

/// 同目录下唯一的临时文件名：`<name>.<pid>.<n>.tmp`，避免并发写互相覆盖。
pub fn unique_tmp_path(path: &Path) -> PathBuf {
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("freshpc");
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!("{}.{}.{}.tmp", file_name, std::process::id(), n))
}

/// 先写临时文件再替换，避免写一半断电/崩溃留下坏 JSON。
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = unique_tmp_path(path);
    fs::write(&tmp, bytes)?;
    replace_file(&tmp, path)
}

/// `%APPDATA%\FreshPC`
pub fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("FreshPC");
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        return PathBuf::from(home)
            .join("AppData")
            .join("Roaming")
            .join("FreshPC");
    }
    PathBuf::from(".freshpc")
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn mirrors_cache_path() -> PathBuf {
    data_dir().join("mirrors.json")
}

pub fn catalog_dir() -> PathBuf {
    data_dir().join("catalog")
}

pub fn catalog_index_path() -> PathBuf {
    catalog_dir().join("index.json")
}

pub fn catalog_apps_dir() -> PathBuf {
    catalog_dir().join("apps")
}

pub fn catalog_app_path(id: &str) -> PathBuf {
    catalog_apps_dir().join(format!("{}.json", id))
}

pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

pub fn downloads_dir() -> PathBuf {
    cache_dir().join("downloads")
}

pub fn app_download_dir(app_id: &str) -> PathBuf {
    downloads_dir().join(app_id)
}

pub fn updates_dir() -> PathBuf {
    cache_dir().join("updates")
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(value).map_err(|e| format!("序列化失败: {}", e))?;
    atomic_write(path, &data).map_err(|e| format!("写入 {} 失败: {}", path.display(), e))
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<T>(&text).ok()
}

/// 只允许简单 id（防路径穿越）。
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = std::env::temp_dir().join(format!("freshpc-test-{}", std::process::id()));
        let p = dir.join("settings.json");
        atomic_write(&p, b"{\"a\":1}").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"a\":1}");
        // 第二次覆盖写（目标已存在）
        atomic_write(&p, b"{\"a\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"a\":2}");
        let leftovers = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftovers, 0, "不应残留临时文件");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_id_rejects_traversal() {
        assert!(is_safe_id("steam"));
        assert!(is_safe_id("clash-party"));
        assert!(is_safe_id("nvidia_app"));
        assert!(!is_safe_id("../evil"));
        assert!(!is_safe_id("a/b"));
        assert!(!is_safe_id(""));
        assert!(!is_safe_id("a\\b"));
    }
}
