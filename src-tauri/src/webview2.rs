//! Win10 缺 WebView2 Runtime 的启动前检查与提示。
//!
//! - Win11 自带 Microsoft Edge WebView2 Runtime；Win10 可能没有，缺了 Tauri 窗口建不出来
//!   （表现为启动就退出/白屏），所以在 `main()` 里创建 Tauri 窗口之前先检查。
//! - 检测方式照微软官方文档（https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution）：
//!   读 `Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}` 的 `pv`（REG_SZ），
//!   任一候选路径存在且版本 > 0.0.0.0 即视为已安装。
//! - 缺失时弹 Windows 原生消息框（`MessageBoxW`，不引任何重依赖）：选「是」用 `ShellExecuteW`
//!   打开微软官方 Evergreen Bootstrapper 下载链接（默认浏览器），选「否」直接退出；
//!   两种情况都直接退出（返回 true 让 `main()` 不启动 Tauri）。
//!   - 方案取舍：不内嵌、也不自己下载执行 bootstrapper（不引二进制、不执行从网络拿到的 exe、
//!     不会被代理/证书劫持；官方 fwlink 指向微软自己的下载页，用户点一下装完再打开 FreshPC 即可）。
//! - 本机（Win11）有 WebView2，无法真缺测：用环境变量 `FRESHPC_SIMULATE_NO_WEBVIEW2=1`
//!   （也会在界面上提示「模拟」）强制走缺失分支来手工验证弹框；逻辑层有单测覆盖。

/// 微软官方 WebView2 下载链接（Evergreen Bootstrapper，在线安装最新运行时）。
pub const WEBVIEW2_DOWNLOAD_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// 本地验证用：设为 `1`/`true`/`yes`/`on` 时强制认为没有 WebView2，走一遍提示框 + 退出。
pub const SIMULATE_ENV: &str = "FRESHPC_SIMULATE_NO_WEBVIEW2";

/// 候选注册表路径（64 位 Windows 的机器级 WOW6432Node + 32 位机器级 + 用户级；多列几个位置无害）。
/// 产品 GUID：`{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}`（WebView2 Runtime 的 EdgeUpdate 客户端 id）。
pub const REG_PATHS: [&str; 4] = [
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    r"HKCU\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    r"HKCU\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
];

/// `pv` 值是否表示「已安装」：非空、各段都是数字、且至少一段 > 0（`0.0.0.0` = 未安装）。
pub fn pv_is_valid(pv: &str) -> bool {
    let s = pv.trim();
    if s.is_empty() {
        return false;
    }
    let mut any_nonzero = false;
    for part in s.split('.') {
        let part = part.trim();
        if part.is_empty() {
            return false;
        }
        match part.parse::<u32>() {
            Ok(n) => {
                if n > 0 {
                    any_nonzero = true;
                }
            }
            Err(_) => return false,
        }
    }
    any_nonzero
}

/// 用「读某个注册表路径的 pv（不存在返回 None）」闭包判定是否已装 WebView2（可单测）。
pub fn runtime_installed_with<F>(read_pv: F) -> bool
where
    F: Fn(&str) -> Option<String>,
{
    REG_PATHS
        .iter()
        .any(|p| read_pv(p).as_deref().map(pv_is_valid).unwrap_or(false))
}

/// 环境变量模拟开关：`1`/`true`/`yes`/`on`（不区分大小写、忽略首尾空白）。用于本机模拟缺 WebView2。
pub fn simulate_missing_from_env(v: Option<&str>) -> bool {
    matches!(
        v.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("1") | Some("true") | Some("yes") | Some("on")
    )
}

/// 本机是否装了 WebView2 Runtime（含 `FRESHPC_SIMULATE_NO_WEBVIEW2` 模拟）。
pub fn runtime_installed() -> bool {
    if simulate_missing_from_env(std::env::var(SIMULATE_ENV).ok().as_deref()) {
        return false;
    }
    runtime_installed_with(read_pv_for_path)
}

/// 读指定注册表路径的 `pv` 字符串值（`REG_SZ` / `REG_EXPAND_SZ`）；不存在/读失败返回 None。
#[cfg(windows)]
fn read_pv_for_path(path: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };
    const ERROR_SUCCESS: u32 = 0;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let (root_name, sub) = path.split_once('\\')?;
    let root: HKEY = match root_name {
        "HKLM" => HKEY_LOCAL_MACHINE,
        "HKCU" => HKEY_CURRENT_USER,
        _ => return None,
    };
    let sub_w = wide(sub);
    let mut key: HKEY = std::ptr::null_mut();
    let opened = unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut key) };
    if opened != ERROR_SUCCESS {
        return None;
    }
    let pv_w = wide("pv");
    let mut ty: u32 = 0;
    let mut len: u32 = 0;
    let mut r = unsafe {
        RegQueryValueExW(
            key,
            pv_w.as_ptr(),
            std::ptr::null(),
            &mut ty,
            std::ptr::null_mut(),
            &mut len,
        )
    };
    let mut out = None;
    if r == ERROR_SUCCESS && (ty == REG_SZ || ty == REG_EXPAND_SZ) && len > 0 {
        let mut buf: Vec<u16> = vec![0; (len as usize / 2) + 2];
        let mut len2 = (buf.len() * 2) as u32;
        r = unsafe {
            RegQueryValueExW(
                key,
                pv_w.as_ptr(),
                std::ptr::null(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut len2,
            )
        };
        if r == ERROR_SUCCESS {
            let chars = (len2 as usize / 2).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..chars]);
            let s = s.trim_matches('\0').trim();
            if !s.is_empty() {
                out = Some(s.to_string());
            }
        }
    }
    unsafe { RegCloseKey(key) };
    out
}

#[cfg(not(windows))]
fn read_pv_for_path(_path: &str) -> Option<String> {
    None
}

/// 启动前检查：缺 WebView2 时弹原生提示框（选「是」打开微软下载页），返回 true 表示应直接退出。
/// 已安装返回 false（继续正常启动）。非 Windows 平台不做检查（直接继续）。
#[cfg(windows)]
pub fn prompt_if_missing() -> bool {
    if runtime_installed() {
        return false;
    }
    show_missing_prompt();
    true
}

#[cfg(not(windows))]
pub fn prompt_if_missing() -> bool {
    false
}

#[cfg(windows)]
fn show_missing_prompt() {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO, SW_SHOWNORMAL,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let simulated = simulate_missing_from_env(std::env::var(SIMULATE_ENV).ok().as_deref());
    let mut body = String::from(
        "FreshPC 的界面需要 Microsoft Edge WebView2 运行时，但当前系统没有检测到它（常见于 Windows 10；Windows 11 已自带）。\n\n\
         是否现在打开微软官方下载页面？\n\
         打开后下载安装 Microsoft Edge WebView2 Runtime（Evergreen Bootstrapper），装完再重新打开 FreshPC 即可。\n\n\
         官方下载地址（也可以复制到浏览器）：\n",
    );
    body.push_str(WEBVIEW2_DOWNLOAD_URL);
    body.push_str("\n\n选「是」= 打开下载页面并退出；选「否」= 直接退出。");
    if simulated {
        body.push_str(&format!(
            "\n\n（当前是通过环境变量 {} 模拟触发，仅用于本机验证提示流程。）",
            SIMULATE_ENV
        ));
    }

    let title = wide("FreshPC · 缺少 WebView2 运行时");
    let text = wide(&body);
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    };
    if answer == IDYES {
        let verb = wide("open");
        let url = wide(WEBVIEW2_DOWNLOAD_URL);
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pv_validity_cases() {
        assert!(pv_is_valid("120.0.2210.91"));
        assert!(pv_is_valid(" 1.0.0.0 "));
        assert!(pv_is_valid("0.0.0.1"));
        assert!(!pv_is_valid("0.0.0.0"));
        assert!(!pv_is_valid("0"));
        assert!(!pv_is_valid("0.0.0"));
        assert!(!pv_is_valid(""));
        assert!(!pv_is_valid("   "));
        assert!(!pv_is_valid("abc"));
        assert!(!pv_is_valid("1.0.x"));
        assert!(!pv_is_valid("1..0"));
    }

    #[test]
    fn runtime_installed_with_any_valid_registry_candidate() {
        // 全都没有 → 未安装
        assert!(!runtime_installed_with(|_| None));
        // 只有 0.0.0.0 / 空串 → 未安装
        assert!(!runtime_installed_with(|_| Some("0.0.0.0".to_string())));
        assert!(!runtime_installed_with(|_| Some("".to_string())));
        // 机器级（WOW6432Node）有 → 已安装
        let hklm_wow = REG_PATHS[0];
        assert!(runtime_installed_with(|p| {
            if p == hklm_wow {
                Some("121.0.2277.128".to_string())
            } else {
                None
            }
        }));
        // 用户级（HKCU）有 → 已安装
        let hkcu = REG_PATHS[2];
        assert!(runtime_installed_with(|p| {
            if p == hkcu {
                Some("120.0.2210.91".to_string())
            } else {
                None
            }
        }));
        // 一条是 0.0.0.0、另一条有效 → 仍算已安装
        assert!(runtime_installed_with(|p| {
            if p == REG_PATHS[1] {
                Some("0.0.0.0".to_string())
            } else if p == hkcu {
                Some("120.0.2210.91".to_string())
            } else {
                None
            }
        }));
    }

    #[test]
    fn registry_paths_cover_documented_locations() {
        let joined = REG_PATHS.join("|");
        assert!(joined.contains("{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"));
        // 微软文档 64 位 Windows 的两个位置
        assert!(REG_PATHS
            .contains(&r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"));
        assert!(REG_PATHS
            .contains(&r"HKCU\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"));
        assert!(WEBVIEW2_DOWNLOAD_URL.starts_with("https://go.microsoft.com/fwlink/"));
    }

    #[test]
    fn simulate_env_parsing() {
        assert!(simulate_missing_from_env(Some("1")));
        assert!(simulate_missing_from_env(Some("true")));
        assert!(simulate_missing_from_env(Some(" TRUE ")));
        assert!(simulate_missing_from_env(Some("yes")));
        assert!(simulate_missing_from_env(Some("on")));
        assert!(!simulate_missing_from_env(None));
        assert!(!simulate_missing_from_env(Some("0")));
        assert!(!simulate_missing_from_env(Some("false")));
        assert!(!simulate_missing_from_env(Some("")));
    }

    /// 读本机真实注册表（仅打印，供人工核对；本机 Win11 应当能找到 WebView2）。
    #[test]
    fn registry_smoke_reads_this_machine() {
        for p in REG_PATHS {
            println!("{} -> pv={:?}", p, read_pv_for_path(p));
        }
        let env_off = std::env::var(SIMULATE_ENV)
            .map(|v| simulate_missing_from_env(Some(&v)))
            .unwrap_or(false);
        if env_off {
            assert!(!runtime_installed(), "模拟开关打开时应判定为未安装");
        } else {
            println!("runtime_installed() = {}", runtime_installed());
        }
    }
}
