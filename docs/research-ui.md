# 调研：UI 技术栈（像 Windows 11 设置的 Fluent 观感）

> 调研日期：2027-01-01 · 结论待主人选择

## 参考物：Magpie v0.13.0 用的是什么

本机下载的 `Magpie-v0.13.0-x64` 目录里只有 `Magpie.exe`(4.1MB) + `Microsoft.UI.Xaml.dll`(5.7MB) + `resources.pri`(2.4MB) + `Updater.exe` + `TouchHelper.exe`。

- **不是 WinUI 3 / Windows App SDK**：Magpie 是 C++/WinRT + Win32 + **WinUI 2.8 + 旧版 XAML Islands**（UWP `DesktopWindowXamlSource`），unpackaged 便携 zip。
  来源：<https://github.com/Blinue/Magpie/discussions/898>、<https://github.com/Blinue/Magpie>
- 为什么这么小也能跑：WinUI 2 的 `Microsoft.UI.Xaml.dll` + `resources.pri` 可 registration-free WinRT 与 exe 同目录部署，核心 UWP XAML 由系统提供（Win10 1903+/Win11 自带）。
  来源：<https://github.com/microsoft/microsoft-ui-xaml/issues/8631>、<https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/xaml-islands/xaml-islands>
- 不需要 Windows App Runtime，v0.10 起也不需要 .NET（<https://github.com/Blinue/Magpie/discussions/439>）；未打包时需 VC++ 运行库。
- WinUI 2.8 已停更（2022），开发门槛高（C++/WinRT + XAML Islands），**不建议**照搬。

## WinUI 3（Windows App SDK）的体积与依赖

| 方案 | 体积 | 全新 Windows 11 能直接跑？ |
|---|---|---|
| framework-dependent unpackaged (C#) | 约 36MB（.NET 8，含 `Microsoft.Windows.SDK.NET.dll` 等） | **不能**：要另装 Windows App Runtime x64（约 100–120MB）+ .NET/VC++。bootstrapper 只加载已装运行时，不会自动下载 |
| self-contained (C#) | 空窗口约 77MB（.NET 8 + WASDK 1.7 trim）；精简后约 36MB（.NET 10） | 能（xcopy）；unpackaged + self-contained 才支持 PublishSingleFile（WASDK ≥1.5） |
| self-contained (C++) | 推断约 15–35MB | 能，但开发成本高 |

来源：<https://qiita.com/spc_ksudoh/items/64d188467a8996380567>、<https://github.com/GigasoftInc/winui-starter>、<https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/unpackage-winui-app>、<https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/deploy-unpackaged-apps>、<https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads>

**WinUI 3 很难同时满足「十几 MB 内 + 全新 Win11 零预装」。**

## 其它能做 Fluent 观感的方案（同一小应用实测，2026-12）

来源：<https://dawloom.com/blog/tauri-vs-electron-vs-wpf-benchmark>

| 栈 | 安装器 / 磁盘 | 依赖 | 观感 |
|---|---|---|---|
| **Tauri 2** | 官方 <600KB；实测 **1.07 / 3.03MB** | WebView2（**Win11 自带**） | 靠 CSS 高还原，非原生控件 |
| Avalonia 12.2 Fluent2 | framework-dependent 7.98 / 27.17MB；**Native AOT 10.48 / 35.37MB** | AOT 零运行时 | 较高但自绘 |
| WPF (.NET 10) + Fluent 主题 / WPF-UI 4.x | framework-dependent 0.10 / 0.16MB（要 .NET 10 Desktop Runtime ~57–60MB）；self-contained 42.69 / 139.55MB |  | 高（.NET 9 起官方 Fluent 主题，WPF-UI 支持 Mica/Acrylic/NavigationView） |
| Electron | 115.60 / 356.94MB | 自带 Chromium | 可还原，体积淘汰 |
| WinUI 2.8 XAML Islands (C++) | ~10MB 便携 | 系统自带 XAML | 原生（Magpie 同款），但已停更、难开发 |
| WinUI 3 | 见上 | 要 runtime 或 self-contained 36–77MB | 原生 |

## 结论（待主人定）

- **体积优先 → Tauri 2**：1–3MB，Win11 自带 WebView2；UI 用 CSS 复刻 Fluent（Mica 背景可用 `window-vibrancy`/自绘），后端 Rust 调 winget / 下载 / 测速。
- **零 Web 依赖备选 → Avalonia 12.2 Native AOT**（约 10MB，零运行时）或 WPF + Fluent 主题（开发最快，但 42–55MB 或先装 60MB .NET）。
- **要「原生」到像素级 → WinUI 2.8 XAML Islands（Magpie 同款）** 但 WinUI 2.8 停更 + 开发门槛高；WinUI 3 与「小体积」冲突。
