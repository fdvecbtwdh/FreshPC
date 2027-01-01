//! 静默安装：按 `installer.type` / `installer.silentArgs` 组装命令，
//! 通过 ShellExecuteExW(`runas`) 提权运行并等退出码。
//!
//! - inno：`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`
//! - nullsoft：`/S`
//! - msi/wix：`msiexec /i <file> /qn /norestart`
//! - zip：留人工（返回 status=manual）
//! - 其它（exe 且 silentArgs 为空）：留人工

use crate::catalog::{self, AppDoc};
use crate::download;
use crate::paths;
use serde::Serialize;
use std::path::Path;

pub const INNO_SILENT_ARGS: &[&str] = &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"];
pub const NULLSOFT_SILENT_ARGS: &[&str] = &["/S"];
pub const MSI_SILENT_ARGS: &[&str] = &["/qn", "/norestart"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SilentPlan {
    Run { program: String, args: Vec<String> },
    Manual { reason: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub app_id: String,
    pub app_name: String,
    pub installer_type: String,
    pub file_path: Option<String>,
    /// "installed" | "failed" | "manual" | "needs_download"
    pub status: String,
    pub exit_code: Option<i32>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub message: String,
}

pub fn split_args(s: &str) -> Vec<String> {
    s.split_whitespace().map(|x| x.to_string()).collect()
}

/// 自定义 silentArgs 含 `<...>` 占位符（如 epic 的 `EpicInstaller-<ver>.msi`）时不直接用。
fn custom_silent_args(app: &AppDoc) -> Option<&str> {
    app.installer
        .silent_args
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('<'))
}

pub fn silent_plan(app: &AppDoc, file_path: &Path) -> SilentPlan {
    let kind = app.installer.kind.to_ascii_lowercase();
    let file = file_path.to_string_lossy().to_string();
    match kind.as_str() {
        "zip" => SilentPlan::Manual {
            reason: "zip 压缩包不做自动安装，请人工解压运行（见 apps/<id>.json）".to_string(),
        },
        "msi" | "wix" | "msix" => {
            let mut args = vec!["/i".to_string(), file];
            args.extend(MSI_SILENT_ARGS.iter().map(|s| s.to_string()));
            SilentPlan::Run {
                program: "msiexec".to_string(),
                args,
            }
        }
        "inno" => {
            let args = match custom_silent_args(app) {
                Some(s) => split_args(s),
                None => INNO_SILENT_ARGS.iter().map(|s| s.to_string()).collect(),
            };
            SilentPlan::Run {
                program: file,
                args,
            }
        }
        "nullsoft" | "nsis" => {
            let args = match custom_silent_args(app) {
                Some(s) => split_args(s),
                None => NULLSOFT_SILENT_ARGS.iter().map(|s| s.to_string()).collect(),
            };
            SilentPlan::Run {
                program: file,
                args,
            }
        }
        _ => match custom_silent_args(app) {
            Some(s) => SilentPlan::Run {
                program: file,
                args: split_args(s),
            },
            None => SilentPlan::Manual {
                reason: format!(
                    "安装器类型 {} 且清单里 silentArgs 为空/未知，静默参数需实测，先留人工安装",
                    app.installer.kind
                ),
            },
        },
    }
}

/// 按 Windows `CommandLineToArgvW` 规则转义单个参数（MS 文档的 backslash/quote 规则）。
pub fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                if backslashes > 0 {
                    out.push_str(&"\\".repeat(backslashes));
                    backslashes = 0;
                }
                out.push(c);
            }
        }
    }
    if backslashes > 0 {
        // 结尾的反斜杠要加倍，否则会把收尾的双引号转义掉
        out.push_str(&"\\".repeat(backslashes * 2));
    }
    out.push('"');
    out
}

/// 把参数拼成 Windows 命令行参数串。
pub fn format_params(args: &[String]) -> String {
    args.iter()
        .map(|a| quote_windows_arg(a))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(windows)]
fn shell_execute_runas(program: &str, params: &str) -> Result<i32, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }
    let verb = wide("runas");
    let file = wide(program);
    let params_w = wide(params);

    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params_w.as_ptr();
    info.nShow = 1; // SW_SHOWNORMAL

    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        return Err(format!(
            "启动安装程序失败（可能是取消了 UAC 提权或文件不存在）: {}",
            err
        ));
    }
    if info.hProcess.is_null() {
        return Err("启动安装程序失败：没有拿到进程句柄".to_string());
    }
    let wait = unsafe { WaitForSingleObject(info.hProcess, INFINITE) };
    let mut code: u32 = 0;
    let got = unsafe { GetExitCodeProcess(info.hProcess, &mut code) };
    unsafe { CloseHandle(info.hProcess) };
    if wait != 0 {
        return Err(format!("等待安装进程结束失败: wait={}", wait));
    }
    if got == 0 {
        return Err("读取安装进程退出码失败".to_string());
    }
    Ok(code as i32)
}

#[cfg(not(windows))]
fn shell_execute_runas(_program: &str, _params: &str) -> Result<i32, String> {
    Err("静默安装目前只支持 Windows".to_string())
}

pub fn is_success_exit(code: i32) -> bool {
    // 0 = 成功；3010 = 成功但需重启；1641 = 成功并已重启
    matches!(code, 0 | 3010 | 1641)
}

pub async fn install_app(app_id: &str) -> Result<InstallResult, String> {
    if !paths::is_safe_id(app_id) {
        return Err(format!("非法 id: {}", app_id));
    }
    let (app, _origin) = catalog::load_app(app_id)?;
    let Some(file) = download::latest_downloaded_file(app_id) else {
        return Ok(InstallResult {
            app_id: app_id.to_string(),
            app_name: app.name_zh.clone(),
            installer_type: app.installer.kind.clone(),
            file_path: None,
            status: "needs_download".to_string(),
            exit_code: None,
            command: None,
            args: Vec::new(),
            message: format!(
                "缓存目录 {} 里没有已下载的安装包，请先调用 download_app(\"{}\")",
                paths::app_download_dir(app_id).display(),
                app_id
            ),
        });
    };
    let file_str = file.to_string_lossy().to_string();

    match silent_plan(&app, &file) {
        SilentPlan::Manual { reason } => Ok(InstallResult {
            app_id: app_id.to_string(),
            app_name: app.name_zh.clone(),
            installer_type: app.installer.kind.clone(),
            file_path: Some(file_str),
            status: "manual".to_string(),
            exit_code: None,
            command: None,
            args: Vec::new(),
            message: reason,
        }),
        SilentPlan::Run { program, args } => {
            let params = format_params(&args);
            let program_for_thread = program.clone();
            let params_for_thread = params.clone();
            let result = tokio::task::spawn_blocking(move || {
                shell_execute_runas(&program_for_thread, &params_for_thread)
            })
            .await
            .map_err(|e| format!("安装任务异常: {}", e))?;

            let (status, exit_code, message) = match result {
                Ok(code) if is_success_exit(code) => (
                    "installed".to_string(),
                    Some(code),
                    format!("{} 静默安装完成（退出码 {}）", app.name_zh, code),
                ),
                Ok(code) => (
                    "failed".to_string(),
                    Some(code),
                    format!("{} 安装器退出码 {}（非 0/3010/1641）", app.name_zh, code),
                ),
                Err(e) => ("failed".to_string(), None, e),
            };
            Ok(InstallResult {
                app_id: app_id.to_string(),
                app_name: app.name_zh.clone(),
                installer_type: app.installer.kind.clone(),
                file_path: Some(file_str),
                status,
                exit_code,
                command: Some(program),
                args,
                message,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_app;

    fn app(id: &str) -> AppDoc {
        load_app(id).unwrap().0
    }

    fn run(plan: SilentPlan) -> (String, Vec<String>) {
        match plan {
            SilentPlan::Run { program, args } => (program, args),
            SilentPlan::Manual { reason } => panic!("不该是 manual: {}", reason),
        }
    }

    #[test]
    fn inno_silent_args() {
        let doc = app("pdfgear");
        let (program, args) = run(silent_plan(&doc, Path::new("C:\\tmp\\pdfgear_setup.exe")));
        assert_eq!(program, "C:\\tmp\\pdfgear_setup.exe");
        assert_eq!(args, vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    }

    #[test]
    fn inno_defaults_when_silent_args_missing() {
        let mut doc = app("pdfgear");
        doc.installer.silent_args = None;
        let (_, args) = run(silent_plan(&doc, Path::new("C:\\tmp\\x.exe")));
        assert_eq!(args, vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    }

    #[test]
    fn nullsoft_silent_args() {
        for id in ["steam", "potplayer", "dsh"] {
            let doc = app(id);
            let (_, args) = run(silent_plan(&doc, Path::new("C:\\tmp\\setup.exe")));
            assert_eq!(args, vec!["/S"], "{}", id);
        }
    }

    #[test]
    fn msi_uses_msiexec_with_placeholder_silent_args_ignored() {
        let doc = app("epic-games");
        // 清单里 silentArgs 是 `msiexec /i EpicInstaller-<ver>.msi /qn /norestart`（带占位符）
        let (program, args) = run(silent_plan(&doc, Path::new("C:\\tmp\\EpicInstaller-20.3.3.msi")));
        assert_eq!(program, "msiexec");
        assert_eq!(
            args,
            vec!["/i", "C:\\tmp\\EpicInstaller-20.3.3.msi", "/qn", "/norestart"]
        );
    }

    #[test]
    fn zip_and_unknown_exe_are_manual() {
        let doc = app("dragonkms");
        assert!(matches!(
            silent_plan(&doc, Path::new("C:\\tmp\\dragonkms.zip")),
            SilentPlan::Manual { .. }
        ));
        // huorong: type=exe, silentArgs=null → 人工
        let doc = app("huorong");
        assert!(matches!(
            silent_plan(&doc, Path::new("C:\\tmp\\sysdiag.exe")),
            SilentPlan::Manual { .. }
        ));
    }

    #[test]
    fn exe_with_silent_args_runs_them() {
        let doc = app("nvidia-app"); // type=exe, silentArgs="-s"
        let (program, args) = run(silent_plan(&doc, Path::new("C:\\tmp\\NVIDIA_app.exe")));
        assert_eq!(program, "C:\\tmp\\NVIDIA_app.exe");
        assert_eq!(args, vec!["-s"]);
    }

    #[test]
    fn params_quoting() {
        let params = format_params(&[
            "/i".to_string(),
            "C:\\Program Files\\My App\\setup.msi".to_string(),
            "/qn".to_string(),
        ]);
        assert_eq!(params, r#"/i "C:\Program Files\My App\setup.msi" /qn"#);
        assert_eq!(quote_windows_arg(""), "\"\"");
        assert_eq!(quote_windows_arg("plain"), "plain");
        assert_eq!(quote_windows_arg("a\"b"), r#""a\"b""#);
        assert_eq!(
            quote_windows_arg("C:\\dir with space\\"),
            r#""C:\dir with space\\""#
        );
        assert_eq!(quote_windows_arg("a\"b \\"), r#""a\"b \\""#);
    }

    #[test]
    fn success_exit_codes() {
        assert!(is_success_exit(0));
        assert!(is_success_exit(3010));
        assert!(is_success_exit(1641));
        assert!(!is_success_exit(1));
        assert!(!is_success_exit(1603));
    }
}
