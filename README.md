# FreshPC

Windows 新电脑「快速装机」工具：像 Windows 11 设置一样的原生界面（Fluent / WinUI 3），把常用软件一次性装好。

状态：**调研中（尚未开工）**。

## 目标（需求）

- 给刚到货、什么都没装的新 Windows 电脑快速安装一组常用软件。
- **体积小**：方便拷到新电脑；安装包不内嵌，运行时下载。
- UI 像 Windows 原生设置（参考 Magpie 使用的 WinUI 3 / Fluent Design）。
- 每个软件都有：
  - **官方最新版直链**（官方发新版本也能下到最新版）
  - **本仓库 GitHub Release 备份**（官方源不可访问/下载失败时兜底）
  - **多镜像源**（参考 SteamLAN 的做法：gh-proxy 前缀镜像 / jsDelivr / GitLab …）
  - **测速自动切换**：源速度过低（< 100 KB/s）时自动切到下一个源
  - **设置里手动选具体的某个镜像源**

## 调研文档

- [UI 技术栈调研](docs/research-ui.md) —— Magpie 实际用的是 WinUI 2.8 + XAML Islands；WinUI 3 体积大；Tauri 2 / Avalonia / WPF 对比与推荐
- [下载源与镜像 / 测速调研](docs/research-sources.md) —— 官方最新直链、GitHub Release 备份限制、gh-proxy / GitLab 镜像现状、Range 测速与回退、配置结构

## 待定

- UI 技术栈选型（Tauri 2 / Avalonia AOT / WinUI 2.8 XAML Islands / WPF）
- 要安装的软件清单（等主人给）
