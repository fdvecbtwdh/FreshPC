// FreshPC 入口：release 构建不弹控制台窗口（windows 子系统）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    freshpc_lib::run()
}
