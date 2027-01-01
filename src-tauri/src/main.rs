// FreshPC 入口：release 构建不弹控制台窗口（windows 子系统）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 自身更新助手模式：`<exe> --freshpc-apply-update <oldPid> <targetExe> <sourceExe>`
    // 由 apply_self_update 拉起的新 exe 在旧进程退出后替换 exe 并重启（见 selfupdate.rs）。
    if let Some(code) = freshpc_lib::maybe_run_self_update_helper() {
        std::process::exit(code);
    }
    freshpc_lib::run()
}
