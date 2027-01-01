//! 本机已安装检测（`detect_installed`）：
//! 1. 注册表 Uninstall 键（HKLM / HKCU / WOW6432Node 的 DisplayName / DisplayVersion / Publisher）
//! 2. `winget list`（一次跑完解析，有 winget 才用）
//! 3. `apps/<id>.json` 里 `detect.exePaths` 列出的常见安装路径
//!
//! 匹配不到就 `installed=false`，不硬凑。匹配逻辑都做成了纯函数，单测不依赖真实系统。

use crate::catalog::{self, DetectRule};
use crate::paths;
use serde::Serialize;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// 注册表 / winget 里发现的一条已安装记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledEntry {
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DetectResult {
    pub app_id: String,
    pub installed: bool,
    pub version: Option<String>,
    pub matched_name: Option<String>,
    /// `registry` | `winget` | `path` | `none`
    pub method: String,
}

// ---------- 纯匹配逻辑 ----------

/// `%VAR%` 环境变量展开（`lookup` 注入，单测不依赖真实环境）。
pub fn expand_env_with(raw: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        let name = &after[..end];
        if name.is_empty() {
            return None;
        }
        out.push_str(&lookup(name)?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// 用真实环境变量展开路径；未知变量返回 None（不把 `%FOO%` 当成字面路径）。
pub fn expand_env_vars(raw: &str) -> Option<String> {
    expand_env_with(raw, &|name| std::env::var(name).ok())
}

/// 用 `detect` 规则匹配注册表 Uninstall 条目：DisplayName 子串命中（任一 pattern）+ 可选 Publisher 子串。
/// 优先返回带版本号的条目。
pub fn match_registry(rule: &DetectRule, entries: &[InstalledEntry]) -> Option<(String, Option<String>)> {
    let patterns: Vec<String> = rule
        .display_name_patterns
        .iter()
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if patterns.is_empty() {
        return None;
    }
    let want_pub = rule
        .publisher
        .as_deref()
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty());
    let mut fallback: Option<(String, Option<String>)> = None;
    for entry in entries {
        let name_l = entry.name.to_lowercase();
        if !patterns.iter().any(|p| name_l.contains(p.as_str())) {
            continue;
        }
        if let Some(wp) = &want_pub {
            let pub_l = entry.publisher.as_deref().unwrap_or("").to_lowercase();
            if !pub_l.contains(wp.as_str()) {
                continue;
            }
        }
        if entry.version.as_deref().map(|v| !v.trim().is_empty()).unwrap_or(false) {
            return Some((entry.name.clone(), entry.version.clone()));
        }
        if fallback.is_none() {
            fallback = Some((entry.name.clone(), None));
        }
    }
    fallback
}

fn first_version_token(s: &str) -> Option<String> {
    for tok in s.split_whitespace().take(4) {
        let t = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-' && c != '_' && c != '+');
        if t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            return Some(t.to_string());
        }
    }
    None
}

/// 把 `winget list` 的一行按「2 个及以上连续空白」切成列（Name / Id / Version / Available / Source）。
/// 只按字符边界切，不做 lower() 偏移换算，避免非 ASCII 字符大小写变换后长度变化导致切错/panic。
fn split_winget_columns(line: &str) -> Vec<&str> {
    let mut cells: Vec<&str> = Vec::new();
    let mut cell_start: Option<usize> = None;
    let mut last_end = 0usize;
    let mut space_run = 0usize;
    for (i, ch) in line.char_indices() {
        if ch == ' ' || ch == '\t' {
            if cell_start.is_some() {
                space_run += 1;
            }
            continue;
        }
        if let Some(s) = cell_start {
            if space_run >= 2 {
                cells.push(line[s..last_end].trim());
                cell_start = Some(i);
            }
        } else {
            cell_start = Some(i);
        }
        space_run = 0;
        last_end = i + ch.len_utf8();
    }
    if let Some(s) = cell_start {
        cells.push(line[s..last_end].trim());
    }
    cells
}

/// 去掉 winget 截断的 Id 列尾巴（`...` / `…`）。
fn strip_id_ellipsis(cell: &str) -> Option<&str> {
    cell.strip_suffix("...")
        .or_else(|| cell.strip_suffix('…'))
        .map(str::trim_end)
}

/// 该列是否可能是 wingetId 列：全等（忽略大小写），或列宽不足被截断成 `前缀...`/`前缀…`。
fn id_cell_matches(cell: &str, winget_id_lower: &str) -> bool {
    let cell_lower = cell.trim().to_lowercase();
    if cell_lower == winget_id_lower {
        return true;
    }
    if let Some(prefix) = strip_id_ellipsis(&cell_lower) {
        // 截断列至少要有 6 个字符，避免过短前缀误伤；且 wingetId 必须以该前缀开头
        return prefix.chars().count() >= 6 && winget_id_lower.starts_with(prefix);
    }
    false
}

/// 从 `winget list` 输出里按 wingetId 找版本号（不区分大小写）。
/// 按列解析：要求 Id 列（或截断的 Id 列 `前缀...`）命中，版本取紧随其后的那一列；
/// 这样 `Git.Git` 不会误命中 `Git.Git.Extras`，也不会把 Name 列里的同名文字当 Id。
pub fn parse_winget_version(output: &str, winget_id: &str) -> Option<String> {
    let wid = winget_id.trim();
    if wid.is_empty() {
        return None;
    }
    let wid_lower = wid.to_lowercase();
    for line in output.lines() {
        let cells = split_winget_columns(line);
        if cells.len() < 2 {
            continue;
        }
        for (i, cell) in cells.iter().enumerate() {
            if !id_cell_matches(cell, &wid_lower) {
                continue;
            }
            if let Some(version) = cells.get(i + 1).and_then(|c| first_version_token(c)) {
                return Some(version);
            }
        }
    }
    None
}

/// 核心判定（数据源注入，方便单测）：
/// 注册表（DisplayName/Publisher 匹配）→ winget（wingetId 匹配）→ 常见安装路径（文件存在）。
pub fn detect_with(
    app_id: &str,
    rule: &DetectRule,
    winget_id: Option<&str>,
    entries: &[InstalledEntry],
    winget_output: Option<&str>,
    path_exists: &dyn Fn(&str) -> bool,
) -> DetectResult {
    let none = |app_id: &str| DetectResult {
        app_id: app_id.to_string(),
        installed: false,
        version: None,
        matched_name: None,
        method: "none".to_string(),
    };

    if let Some((name, version)) = match_registry(rule, entries) {
        return DetectResult {
            app_id: app_id.to_string(),
            installed: true,
            version,
            matched_name: Some(name),
            method: "registry".to_string(),
        };
    }
    if let (Some(wid), Some(out)) = (winget_id, winget_output) {
        if let Some(version) = parse_winget_version(out, wid) {
            return DetectResult {
                app_id: app_id.to_string(),
                installed: true,
                version: Some(version),
                matched_name: Some(wid.trim().to_string()),
                method: "winget".to_string(),
            };
        }
    }
    for raw in &rule.exe_paths {
        let Some(path) = expand_env_vars(raw) else {
            continue;
        };
        if path_exists(&path) {
            return DetectResult {
                app_id: app_id.to_string(),
                installed: true,
                version: None,
                matched_name: Some(path),
                method: "path".to_string(),
            };
        }
    }
    none(app_id)
}

// ---------- 系统数据源 ----------

#[cfg(windows)]
fn collect_uninstall_entries() -> Vec<InstalledEntry> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };
    const ERROR_SUCCESS: u32 = 0;
    const ERROR_NO_MORE_ITEMS: u32 = 259;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn query_string(hkey: HKEY, value_name: &str) -> Option<String> {
        let name_w = wide(value_name);
        let mut ty: u32 = 0;
        let mut len: u32 = 0;
        let r = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if r != ERROR_SUCCESS || (ty != REG_SZ && ty != REG_EXPAND_SZ) || len == 0 {
            return None;
        }
        let mut buf: Vec<u16> = vec![0; (len as usize / 2) + 2];
        let mut len2 = (buf.len() * 2) as u32;
        let r = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut len2,
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let chars = (len2 as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..chars]);
        let s = s.trim_matches('\0').trim();
        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    }

    let roots: [(HKEY, &str); 4] = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];

    let mut entries = Vec::new();
    for (root, sub) in roots {
        let sub_w = wide(sub);
        let mut root_key: HKEY = std::ptr::null_mut();
        let opened = unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut root_key) };
        if opened != ERROR_SUCCESS {
            continue;
        }
        let mut index: u32 = 0;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let r = unsafe {
                RegEnumKeyExW(
                    root_key,
                    index,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            index += 1;
            if r == ERROR_NO_MORE_ITEMS {
                break;
            }
            if r != ERROR_SUCCESS {
                if index > 8192 {
                    break;
                }
                continue;
            }
            let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let sub_w = wide(&sub_name);
            let mut child: HKEY = std::ptr::null_mut();
            let ok = unsafe { RegOpenKeyExW(root_key, sub_w.as_ptr(), 0, KEY_READ, &mut child) };
            if ok == ERROR_SUCCESS {
                if let Some(name) = query_string(child, "DisplayName") {
                    entries.push(InstalledEntry {
                        name,
                        version: query_string(child, "DisplayVersion"),
                        publisher: query_string(child, "Publisher"),
                    });
                }
                unsafe { RegCloseKey(child) };
            }
        }
        unsafe { RegCloseKey(root_key) };
    }
    entries
}

#[cfg(not(windows))]
fn collect_uninstall_entries() -> Vec<InstalledEntry> {
    Vec::new()
}

/// `winget list` 子进程上限。超时/被杀时不信任输出（可能是半张表）→ 返回 None，
/// 检测退回注册表 + 常见路径（不拿不完整的数据下 `installed=false` 的结论）。
const WINGET_TIMEOUT: Duration = Duration::from_secs(25);
/// 同一次运行内复用 winget 输出的时长（安装完成后只重查个别 app 时不必每次再跑 ~12s 的 winget list）。
const WINGET_CACHE_TTL: Duration = Duration::from_secs(300);

static WINGET_CACHE: std::sync::Mutex<Option<(Instant, Option<String>)>> = std::sync::Mutex::new(None);

/// 跑一次 `winget list` 并返回 stdout 文本；没有 winget / 超时 / 失败返回 None。
///
/// stdout 重定向到临时文件而不是管道：既不会被管道缓冲区写满卡住子进程，也不会因为
/// winget 派生的孙进程还握着管道写端而让读线程 join 永远不返回。
#[cfg(windows)]
fn run_winget_list() -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let out_path = std::env::temp_dir().join(format!(
        "freshpc-winget-{}-{}.txt",
        std::process::id(),
        stamp
    ));
    let out_file = std::fs::File::create(&out_path).ok()?;

    let mut child = match Command::new("winget")
        .args(["list", "--disable-interactivity", "--accept-source-agreements"])
        .stdin(Stdio::null())
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(c) => c,
        Err(_) => {
            let _ = std::fs::remove_file(&out_path);
            return None;
        }
    };

    let started = Instant::now();
    let mut finished = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                finished = true;
                break;
            }
            Ok(None) => {
                if started.elapsed() > WINGET_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }

    let text = if finished {
        std::fs::read(&out_path)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).to_string())
    } else {
        None
    };
    let _ = std::fs::remove_file(&out_path);
    match text {
        Some(t) if !t.trim().is_empty() => Some(t),
        _ => None,
    }
}

#[cfg(not(windows))]
fn run_winget_list() -> Option<String> {
    None
}

/// 带进程内缓存的 winget 输出：`fresh=false` 时优先用 5 分钟内的缓存（子集刷新用）；
/// `fresh=true` 时强制重跑（启动全量检测 / 用户点「重新检测」）。
fn winget_output_cached(fresh: bool) -> Option<String> {
    if let Ok(guard) = WINGET_CACHE.lock() {
        if let Some((at, cached)) = guard.as_ref() {
            if !fresh && at.elapsed() < WINGET_CACHE_TTL {
                return cached.clone();
            }
        }
    }
    let text = run_winget_list();
    if let Ok(mut guard) = WINGET_CACHE.lock() {
        *guard = Some((Instant::now(), text.clone()));
    }
    text
}

// ---------- 对外入口 ----------

/// 对给定 id（缺省=整个清单）逐个检测是否已安装。
pub fn detect_installed(ids: Option<&[String]>) -> Result<Vec<DetectResult>, String> {
    let (index, _) = catalog::load_index();
    let full_scan = !matches!(ids, Some(list) if !list.is_empty());
    let targets: Vec<String> = match ids {
        Some(list) if !list.is_empty() => {
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for id in list {
                if seen.insert(id.clone()) {
                    out.push(id.clone());
                }
            }
            out
        }
        _ => index.apps.iter().map(|a| a.id.clone()).collect(),
    };

    let mut rules: Vec<(String, Option<String>, DetectRule)> = Vec::new();
    for id in &targets {
        if !paths::is_safe_id(id) {
            return Err(format!("非法 id: {}", id));
        }
        let (doc, _) = catalog::load_app(id)?;
        let winget_id = doc
            .winget_id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                doc.latest
                    .resolver
                    .winget_id
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            });
        rules.push((doc.id.clone(), winget_id, doc.detect.clone()));
    }

    let entries = collect_uninstall_entries();
    let need_winget = rules.iter().any(|(_, wid, _)| wid.is_some());
    // 全量检测（启动 / 用户点「重新检测」）强制重跑 winget list；子集刷新（安装完成后只查几个）用缓存。
    let winget_output = if need_winget {
        winget_output_cached(full_scan)
    } else {
        None
    };
    let path_exists = |p: &str| std::path::Path::new(p).exists();

    Ok(rules
        .iter()
        .map(|(id, wid, rule)| {
            detect_with(
                id,
                rule,
                wid.as_deref(),
                &entries,
                winget_output.as_deref(),
                &path_exists,
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, version: Option<&str>, publisher: Option<&str>) -> InstalledEntry {
        InstalledEntry {
            name: name.to_string(),
            version: version.map(|s| s.to_string()),
            publisher: publisher.map(|s| s.to_string()),
        }
    }

    fn rule(patterns: &[&str], publisher: Option<&str>, paths: &[&str]) -> DetectRule {
        DetectRule {
            display_name_patterns: patterns.iter().map(|s| s.to_string()).collect(),
            publisher: publisher.map(|s| s.to_string()),
            exe_paths: paths.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn expand_env_with_replaces_known_vars() {
        let lookup = |name: &str| match name {
            "ProgramFiles" => Some("C:\\Program Files".to_string()),
            "ProgramFiles(x86)" => Some("C:\\Program Files (x86)".to_string()),
            _ => None,
        };
        assert_eq!(
            expand_env_with("%ProgramFiles(x86)%\\Steam\\steam.exe", &lookup).as_deref(),
            Some("C:\\Program Files (x86)\\Steam\\steam.exe")
        );
        assert_eq!(
            expand_env_with("%ProgramFiles%\\7-Zip\\7z.exe", &lookup).as_deref(),
            Some("C:\\Program Files\\7-Zip\\7z.exe")
        );
        // 未知变量 → None（不把 %NOPE% 当字面路径）
        assert_eq!(expand_env_with("%NOPE%\\x.exe", &lookup), None);
        assert_eq!(expand_env_with("C:\\plain\\path.exe", &lookup).as_deref(), Some("C:\\plain\\path.exe"));
        assert_eq!(expand_env_with("", &lookup), None);
        assert_eq!(expand_env_with("%ProgramFiles%", &lookup).as_deref(), Some("C:\\Program Files"));
    }

    #[test]
    fn match_registry_is_case_insensitive_substring() {
        let entries = vec![
            entry("Steam", Some("2.10.91.91"), Some("Valve Corporation")),
            entry("Git", Some("2.55.0"), Some("The Git Development Community")),
        ];
        let hit = match_registry(&rule(&["steam"], Some("valve"), &[]), &entries);
        assert_eq!(hit, Some(("Steam".to_string(), Some("2.10.91.91".to_string()))));
        let hit = match_registry(&rule(&["GIT"], None, &[]), &entries);
        assert_eq!(hit, Some(("Git".to_string(), Some("2.55.0".to_string()))));
    }

    #[test]
    fn match_registry_requires_publisher_when_given() {
        let entries = vec![
            entry("QQ音乐", Some("20.0"), Some("Tencent Music")),
            entry("QQ", Some("9.9.33"), Some("Tencent Technology")),
        ];
        // 只给 QQ 不给 publisher 会匹配到第一条（QQ音乐）
        let any = match_registry(&rule(&["QQ"], None, &[]), &entries);
        assert_eq!(any.as_ref().map(|x| x.0.as_str()), Some("QQ音乐"));
        // 给了 publisher 就只命中真正的 QQ
        let filtered = match_registry(&rule(&["QQ"], Some("Tencent Technology"), &[]), &entries);
        assert_eq!(filtered, Some(("QQ".to_string(), Some("9.9.33".to_string()))));
        // publisher 不匹配 → 不算命中
        let miss = match_registry(&rule(&["QQ"], Some("Valve"), &[]), &entries);
        assert_eq!(miss, None);
    }

    #[test]
    fn match_registry_without_patterns_never_matches() {
        let entries = vec![entry("Steam", Some("1.0"), Some("Valve"))];
        assert_eq!(match_registry(&rule(&[], None, &[]), &entries), None);
        assert_eq!(match_registry(&rule(&["  "], None, &[]), &entries), None);
    }

    #[test]
    fn match_registry_prefers_entry_with_version() {
        let entries = vec![
            entry("微信", None, Some("Tencent")),
            entry("微信 4.2.1", Some("4.2.1.11"), Some("Tencent")),
        ];
        let hit = match_registry(&rule(&["微信"], None, &[]), &entries);
        assert_eq!(hit, Some(("微信 4.2.1".to_string(), Some("4.2.1.11".to_string()))));
    }

    const WINGET_OUTPUT: &str = "Name                                 Id                                   Version      Source\n\
---------------------------------------------------------------------------------------------------\n\
Steam                                Valve.Steam                          2.10.91.91   winget\n\
7-Zip 24.09 (x64)                    7zip.7zip                            24.09        winget\n\
Node.js — Run JavaScript Everywhere   OpenJS.NodeJS.LTS                    24.18.0      winget\n";

    #[test]
    fn parse_winget_version_matches_ids_case_insensitively() {
        assert_eq!(
            parse_winget_version(WINGET_OUTPUT, "Valve.Steam").as_deref(),
            Some("2.10.91.91")
        );
        assert_eq!(
            parse_winget_version(WINGET_OUTPUT, "valve.steam").as_deref(),
            Some("2.10.91.91")
        );
        assert_eq!(
            parse_winget_version(WINGET_OUTPUT, "OpenJS.NodeJS.LTS").as_deref(),
            Some("24.18.0")
        );
        assert_eq!(parse_winget_version(WINGET_OUTPUT, "Not.Installed"), None);
        assert_eq!(parse_winget_version(WINGET_OUTPUT, ""), None);
    }

    #[test]
    fn parse_winget_version_handles_truncated_id_and_ellipsis() {
        let out = "Name                       Id                            Version\n\
-------------------------------------------------------------------------\n\
Mister Download Manager    AhmedNefzaoui.MisterDown...  2.0.1\n";
        assert_eq!(
            parse_winget_version(out, "AhmedNefzaoui.MisterDownloadManager").as_deref(),
            Some("2.0.1")
        );
    }

    #[test]
    fn parse_winget_version_ignores_non_version_tail() {
        let out = "Name          Id             Version\n----          --             -------\nSteam         Valve.Steam\n";
        assert_eq!(parse_winget_version(out, "Valve.Steam"), None);
    }

    #[test]
    fn parse_winget_version_requires_id_column_not_prefix_or_name() {
        // 只装了 Git.Git.Extras：不能让 `Git.Git` 误命中它的前缀
        let out = "Name                         Id                        Version\n\
---------------------------------------------\n\
Git Extras                   Git.Git.Extras            1.2.3\n";
        assert_eq!(parse_winget_version(out, "Git.Git"), None);
        // Name 列出现同样文字（Id 列是别的包）→ 不命中
        let out2 = "Name          Id                     Version\n\
Git.Git       Some.Other.Package     9.9.9\n";
        assert_eq!(parse_winget_version(out2, "Git.Git"), None);
        // 真装了 Git.Git 才命中
        let out3 = "Name     Id          Version\n\
Git      Git.Git     2.55.0.3\n";
        assert_eq!(
            parse_winget_version(out3, "Git.Git").as_deref(),
            Some("2.55.0.3")
        );
    }

    #[test]
    fn split_winget_columns_handles_single_space_names() {
        let cells = split_winget_columns(
            "Mister Download Manager (MDM)   AhmedNefzaoui.MisterDownloadManager   0.6.1   winget",
        );
        assert_eq!(
            cells,
            vec![
                "Mister Download Manager (MDM)",
                "AhmedNefzaoui.MisterDownloadManager",
                "0.6.1",
                "winget"
            ]
        );
        let cells = split_winget_columns("  leading and   inner   spaces  ");
        assert_eq!(cells, vec!["leading and", "inner", "spaces"]);
        assert!(split_winget_columns("----------").is_empty() || split_winget_columns("----------") == vec!["----------"]);
    }

    #[test]
    fn detect_with_prefers_registry_then_winget_then_path() {
        let r = rule(&["Steam"], Some("Valve"), &["C:\\Steam\\steam.exe"]);
        let entries = vec![entry("Steam", Some("2.10.91.91"), Some("Valve Corporation"))];
        let res = detect_with(
            "steam",
            &r,
            Some("Valve.Steam"),
            &entries,
            Some(WINGET_OUTPUT),
            &|_| true,
        );
        assert!(res.installed);
        assert_eq!(res.method, "registry");
        assert_eq!(res.version.as_deref(), Some("2.10.91.91"));
        assert_eq!(res.matched_name.as_deref(), Some("Steam"));

        // 注册表没有 → 用 winget
        let res = detect_with(
            "steam",
            &rule(&[], None, &[]),
            Some("Valve.Steam"),
            &[],
            Some(WINGET_OUTPUT),
            &|_| false,
        );
        assert!(res.installed);
        assert_eq!(res.method, "winget");
        assert_eq!(res.version.as_deref(), Some("2.10.91.91"));
        assert_eq!(res.matched_name.as_deref(), Some("Valve.Steam"));

        // 注册表和 winget 都没有 → 常见路径
        let res = detect_with(
            "steam",
            &r,
            Some("Valve.Steam"),
            &[],
            None,
            &|p| p.ends_with("\\Steam\\steam.exe"),
        );
        assert!(res.installed);
        assert_eq!(res.method, "path");
        assert_eq!(res.version, None);
        assert!(res.matched_name.unwrap().ends_with("\\Steam\\steam.exe"));

        // 都没有 → installed=false，不硬凑
        let res = detect_with("steam", &r, Some("Valve.Steam"), &[], None, &|_| false);
        assert!(!res.installed);
        assert_eq!(res.method, "none");
        assert_eq!(res.version, None);
        assert_eq!(res.matched_name, None);
        assert_eq!(res.app_id, "steam");
    }

    #[test]
    fn detect_with_unknown_env_var_path_is_skipped() {
        let r = rule(&[], None, &["%FRESHPC_DEFINITELY_NOT_SET%\\x.exe"]);
        let res = detect_with("x", &r, None, &[], None, &|_| true);
        assert!(!res.installed);
        assert_eq!(res.method, "none");
    }

    /// 打印内置清单的 detect 规则在本机真实注册表上的命中情况（只用于人工核对数据质量，不做断言）。
    #[test]
    fn registry_coverage_smoke_with_embedded_rules() {
        let entries = collect_uninstall_entries();
        let idx = catalog::embedded_index();
        let mut hits = Vec::new();
        let mut misses = Vec::new();
        for entry in &idx.apps {
            let Some(text) = catalog::embedded_app_text(&entry.id) else {
                continue;
            };
            let doc: catalog::AppDoc = serde_json::from_str(text).unwrap();
            match match_registry(&doc.detect, &entries) {
                Some((name, ver)) => hits.push(format!("{} -> {} {:?}", entry.id, name, ver)),
                None => misses.push(entry.id.clone()),
            }
        }
        println!("registry scanned: {} entries", entries.len());
        println!("registry hits ({}):\n  {}", hits.len(), hits.join("\n  "));
        println!("registry misses ({}): {:?}", misses.len(), misses);
    }

    /// 真实数据源冒烟（注册表 + winget（若可用）+ 常见路径，不联网）：结果结构自洽即可，
    /// 不假设本机装了哪些程序。
    #[test]
    fn detect_installed_smoke_real_sources() {
        let res = detect_installed(None).expect("detect_installed 不应报错");
        assert_eq!(res.len(), 34, "应覆盖清单里的全部 34 个程序");
        let mut ids: Vec<&str> = res.iter().map(|r| r.app_id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 34, "appId 不能重复");
        for r in &res {
            assert!(
                ["registry", "winget", "path", "none"].contains(&r.method.as_str()),
                "未知 method: {}",
                r.method
            );
            if r.installed {
                assert_ne!(r.method, "none", "{} installed 但 method=none", r.app_id);
            } else {
                assert_eq!(r.method, "none");
                assert!(r.version.is_none());
                assert!(r.matched_name.is_none());
            }
        }
        let installed: Vec<String> = res
            .iter()
            .filter(|r| r.installed)
            .map(|r| {
                format!(
                    "{}={}@{}",
                    r.app_id,
                    r.version.clone().unwrap_or_else(|| "-".to_string()),
                    r.method
                )
            })
            .collect();
        println!("detected installed on this machine: {:?}", installed);

        // 指定 id 时只返回该 id
        let one = detect_installed(Some(&["steam".to_string()])).expect("detect steam");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].app_id, "steam");

        // 非法 id 要报错
        assert!(detect_installed(Some(&["../evil".to_string()])).is_err());
    }
}
