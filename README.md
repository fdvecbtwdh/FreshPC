# FreshPC

Windows 新电脑「快速装机」工具：勾几个常用软件，一次性装好。**单文件便携 exe，双击即用**，界面走 Windows 11「设置」的 Fluent 观感。

**最新版**：[Releases](https://github.com/fdvecbtwdh/FreshPC/releases/latest) —— 当前 **v0.1.0.5**（`FreshPC.exe` ≈ 3.6 MB；Windows 10/11 x64；Win11 自带 WebView2，Win10 缺 WebView2 时启动前会提示安装）

状态：**可用（v0.1 系列）** —— 清单 / 镜像 / 测速 / 下载 / 静默安装 / 自更新 / UI / CI 都已落地。

## 它做什么

- 左侧列表勾选要装的程序（内置 34 个：Radmin VPN、火绒安全软件、Steam、OpenCode、Clash Party、向日葵远程控制、PDFgear、DragonKMS 神龙版、Mister Download Manager (MDM)、DeepSeek Harness (DSH)、NVIDIA App、Epic Games Launcher、AudioRelay、PotPlayer、7-Zip、Git、Node.js LTS、Python 3.14、Visual Studio Code、OBS Studio、Telegram Desktop、LocalSend、微信、QQ、搜狗输入法、Watt Toolkit（Steam++）、图吧工具箱、百度网盘、夸克、钉钉、腾讯会议、FormatFactory 格式工厂、Obsidian、Bandizip）。
- 点「安装所选」：每个程序依次**解析官方最新下载地址 → 测速选源 → 下载（sha256 校验）→ 静默安装**，进度/速度/当前源实时显示，失败标红可重试。
- **下载源**：官方直链优先；慢（< 100 KB/s，连续 2 个 3 秒窗口）或失败就自动切下一个候选源（镜像 / 备用 CDN）；设置里可以手动指定某个程序的下载源（`settings.pinnedSources`）。
- **设置页**：启动时自动更新列表开关、每程序下载源、镜像列表与「刷新列表 / 刷新镜像」、关于（自身更新）。
- **自身更新**：读本仓库 `releases/latest`，有新版会提示；设置 → 关于里「检查更新 → 下载更新（直连 + 前缀镜像回退）→ 安装并重启」：调用 `apply_self_update`，用 helper 进程方式等旧进程退出 → 覆盖自身 → 重启，失败自动回滚（全过程写 `cache\updates\apply.log`）。
- **Win10 缺 WebView2**：界面依赖 WebView2 运行时（Win11 自带）；启动前查注册表（`EdgeUpdate\Clients\{F3017226-…}` 的 `pv`），缺失时弹 Windows 原生提示框，可一键打开微软官方下载页安装，然后退出（不会白屏/静默崩溃）。
- 运行期数据都在 `%APPDATA%\FreshPC\`：`settings.json`、`mirrors.json`、`catalog\`（列表缓存）、`cache\downloads\`、`cache\updates\`。

## 列表数据：一程序一文件

- `apps/index.json`：索引（id / 标准名 / 用户原话 / 文件 / wingetId / 镜像策略）。
- `apps/<id>.json`：该程序**所有下载途径**都写在这一个文件里（官方直链或接口、resolver、sha256、静默参数、镜像策略、备份说明）。
- **加程序 = 加一个 `apps/<id>.json` + 索引加一行**，不动别的程序（字段说明见 [docs/apps.md](docs/apps.md) §6）。
- 每次启动从仓库 `main` 拉一次列表（raw → jsDelivr → gh-proxy 回退），**失败保留本地缓存**；设置里可关掉「启动时自动更新列表」。

## 下载源 · 镜像 · 备份

- `mirrors.json`：`prefix_mirrors`（gh-proxy 前缀镜像）、`raw_cdns`（jsDelivr 等，只镜像仓库小文件）、`gitlab`（预留）。
- 测速：Range 256 KB（只认 206）、3 秒窗口、<100 KB/s 连续 2 次 → 切下一个源。
- **镜像 vs 自建备份**（每程序的 `mirror.strategy`）：
  - `upstream_mirror` —— 上游在 GitHub Releases、镜像可直接代理 → **不备份**，走镜像（OpenCode、Clash Party、MDM、7-Zip、Git、OBS Studio、Telegram Desktop、LocalSend、Watt Toolkit、Obsidian）。
  - `official_direct` —— 厂商 CDN 直链，前缀镜像代理不到 → 不强制备份（钉钉是例外：官方只发在线下载器，离线兜底要人工备份完整包）。
  - `own_backup_required` —— 拿不到可镜像直链（只有网盘）→ 必须自建备份：**DragonKMS**（GitHub Release 预发布 tag `backup-dragonkms-26.11.16`，不参与 latest）与 **图吧工具箱**（只有网盘，尚未备份）。

## CI 与发布

- GitHub Actions（`.github/workflows/build-release.yml`）：**每次 push 到 main** → windows-latest 构建 `npm run tauri build` → 发布 Release `v<版本>.<GITHUB_RUN_NUMBER>`（现为 `v0.1.0.N`），资产 `FreshPC.exe`、`FreshPC.exe.sha256`、`latest.json`，`--latest`、幂等。
- 版本号：CI 把 `0.1.0.<run>` 通过 `FRESHPC_BUILD_VERSION` 注入构建，exe 自报版本 = tag（`check_self_update` 不再「永远有新版」）。
- 说明见 [docs/ci.md](docs/ci.md)。

## 构建

```sh
npm install
npm run tauri build     # 产物：src-tauri/target/release/freshpc.exe（单文件便携 exe，前端资源内嵌）
npm run tauri dev       # 开发模式
cd src-tauri && cargo test   # 单元测试（不联网）
```

- 前置：Node 20+、Rust stable（MSVC 工具链）+ Visual Studio Build Tools（VC + Windows SDK）；见 [docs/dev.md](docs/dev.md) §1。
- 产物体积实测：本轮（2027-01-02，本地 `0.1.0` 构建）的 `FreshPC.exe` = 3,767,808 字节（≈ 3.59 MB）；体积预算为 20 MB 以内（当前远低于预算，不再为体积抠）。
  （`v0.1.0.5` 发布产物是 3,584,000 字节 ≈ 3.42 MB。）
- `bundle.active=false`：只出 exe，不生成 NSIS/MSI 安装器。

## 设计约束

- **技术栈 Tauri 2，产物单文件 exe**：前端内嵌、Win11 自带 WebView2（依据：[docs/research-ui.md](docs/research-ui.md)）；Win10 缺 WebView2 时启动前检测并弹原生提示（可打开微软官方下载页），见 [docs/dev.md](docs/dev.md) §11.1。
- **UI**：Fluent / Windows 11「设置」观感（CSS 自绘，非 WinUI 原生控件）—— 见 [docs/ui.md](docs/ui.md)。
- **列表热更新**、**镜像回退 + 测速切换**、**手动选源**、**自更新走我们自己的 Release** —— 见上文。

## 文档

- [开发文档](docs/dev.md) —— 构建、数据目录、mirrors.json、Tauri 命令与事件、下载/安装/自更新实现、TODO
- [前端 UI](docs/ui.md) —— 界面结构、安装队列、设置页
- [CI / 发布](docs/ci.md) —— workflow、版本与资产方案
- [装机软件清单（标准化名 + 官方下载源）](docs/apps.md) —— 34 个软件的官方名、官网、直链或获取方式、winget ID、安装器/静默参数、镜像与备份归属；数据在 `apps/`
- [UI 技术栈调研](docs/research-ui.md) · [下载源与镜像 / 测速调研](docs/research-sources.md)

## 已知限制 / 待办

- 已完成（不再列为待办）：多线程分段下载引擎（见 docs/dev.md §9）、设置 → 关于的「安装并重启」已接上 `apply_self_update`（见 docs/ui.md §6.4）、Win10 缺 WebView2 启动前提示（见 docs/dev.md §11.1）。
- 静默安装参数多数是按安装器类型推断的（Inno `/VERYSILENT…`、NSIS `/S`、MSI `/qn`），**尚未逐个实测**。
- DragonKMS 的压缩包里带 `RunMe.cmd` + `Remove_Defender` 脚本（会禁用/删 Defender 与安全中心）：**FreshPC 只能提取主 exe，绝不能自动执行这些脚本**；KMS 还有许可风险，UI 应标风险并默认不勾。
- DragonKMS 的 GitLab 备份未上传；夸克 / 百度链接未实测。
- 自身更新「安装并重启」的真机端到端（下载新 Release → 替换自身 → 重启）还没在发布环境里点过；替换阶段失败只能看 `cache\updates\apply.log`（旧版本会被自动重新拉起），UI 只显示调用阶段的错误。
- Win10 真缺 WebView2 的场景只用单测 + 环境变量 `FRESHPC_SIMULATE_NO_WEBVIEW2=1` 模拟验证过（本机 Win11 自带 WebView2）；弹框里选「是」打开微软下载页后的安装流程未实测。
- Epic 有 Legacy 与新版 Preview 启动器之分，清单暂收 Legacy。
- 部分直链（NVIDIA App 等）在特定网络下 403，未拿到字节/sha256。
