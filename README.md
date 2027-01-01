# FreshPC

Windows 新电脑「快速装机」工具：把常用软件一次性装好。**单文件便携 exe，双击即用**，界面做 Fluent 观感。

状态：**开发中** —— Tauri 2 项目骨架 + Rust 后端核心（列表/镜像/解析/测速/下载/安装/设置/自身更新检查）已完成，前端 UI 与 CI 下一步。接口与数据目录见 [docs/dev.md](docs/dev.md)。

## 构建与运行

```sh
npm install
npm run tauri build     # 产物：src-tauri/target/release/freshpc.exe（单文件便携 exe，前端资源内嵌）
npm run tauri dev       # 开发模式
cd src-tauri && cargo test   # 单元测试（不联网）
```

- 前置：Node 20+、Rust stable（MSVC 工具链）+ Visual Studio Build Tools（VC + Windows SDK）；全新机器折腾 Rust 的步骤见 [docs/dev.md](docs/dev.md) §1。
- **产物**：`src-tauri/target/release/freshpc.exe`（3,411,968 字节 ≈ 3.25 MB；`bundle.active=false`，只出 exe 不出安装器，本轮实测 `npm run tauri build` 退出码 0）。
- 运行期数据都在 `%APPDATA%\FreshPC\`（设置、列表缓存、下载缓存），详见 [docs/dev.md](docs/dev.md) §3。

## 目标（需求）

- 给刚到货、什么都没装的新 Windows 电脑快速安装一组常用软件。
- **体积小**：单个便携 exe（不内嵌安装包，运行时下载），方便拷到新电脑。
- UI 像 Windows 原生设置（Fluent 观感）。
- 每个软件都有：
  - **官方最新版直链**（官方发新版本也能下到最新版）
  - **兜底源**：需要时用本仓库 GitHub Release 备份 / GitLab 备份兜底
  - **多镜像源**（参考 SteamLAN 的做法：gh-proxy 前缀镜像 / GitLab Generic Registry / jsDelivr …）
  - **测速自动切换**：源速度过低（< 100 KB/s）时自动切到下一个源
  - **设置里手动选具体的某个源**

## 设计约束（主人已定）

### 技术栈：Tauri 2，产物必须是单文件 exe

- **Tauri 2**（Windows 10/11）：前端内嵌进 exe，产物 1–3 MB；Win11 自带 WebView2（Win10 若缺 WebView2 需处理，见表里备注/后续调研）。
- 程序本身必须是**单文件（便携 exe，双击即用）**：不依赖安装器、不写注册表安装项、解压即跑。
- 依据：[docs/research-ui.md](docs/research-ui.md)（Tauri 2 1.07/3.03 MB 实测 vs WinUI 3 36–77 MB）。

### 数据：一个程序一个配置文件 + 索引

- `apps/index.json`：索引（全部程序一行一个，含 id / 标准名 / 用户原话 / 文件路径 / wingetId / 镜像策略）。
- `apps/<id>.json`：该程序**所有下载途径**（官方直链、官方接口、镜像可代理性、我们自己的备份、校验值、静默参数…）都写在这一个文件里。
- **以后加程序 = 加一个文件 + 索引加一行**，不动别的程序。
- 结构说明见 [docs/apps.md](docs/apps.md) §6。

### 列表更新：每次打开软件拉一次

- 程序**每次启动时**从仓库 `main` 拉一次列表（`apps/index.json` 及被引用文件）做热更新。
- **拉取失败就保留本地缓存**（离线也能用旧列表）。
- 用户可以在设置里**关掉「启动时更新列表」**，继续用旧列表。

### 镜像 vs 自建备份（新规则）

- 如果某个程序上游**本身有仓库（如 GitHub Releases）且镜像站能直接访问到**（gh-proxy 前缀镜像 / GitLab 镜像）→ **不再下载备份到我们仓库**，直接用镜像指向上游即可。
- 只有**拿不到可镜像官方直链**的（例如 DragonKMS 只有网盘链接）才需要我们自己的仓库/GitLab 备份。
- 每个程序在 `apps/<id>.json` 里标 `mirror.strategy`：`upstream_mirror`（上游可镜像，走镜像）/ `official_direct`（官方直链、镜像站代理不到，可选自建备份）/ `own_backup_required`（必须自建备份）。

### 程序自身也要自动更新（我们的 Release + CI）

- 检查**我们自己的** GitHub Release（`fdvecbtwdh/FreshPC` 的 `releases/latest`）有没有新版本，入口放在设置/关于页或右上角。
- 有新版就下载并替换自身；下载同样走多镜像回退（避免 GitHub 访问不了）。
- 新的单文件 exe 作为我们仓库 GitHub Release 的资产发布。
- 仓库配置 **GitHub Actions CI**：每次 push 到 `main` 自动构建并发布新的 Release（版本号 / 标签方案待定，可参考 SteamLAN 的 `latest.json` 做法）。

## 文档

- [开发文档](docs/dev.md) —— Tauri 2 骨架、构建产物路径、数据目录、`mirrors.json` 结构、Tauri 命令与事件清单、TODO
- [UI 技术栈调研](docs/research-ui.md) —— Magpie 实际用的是 WinUI 2.8 + XAML Islands；WinUI 3 体积大；Tauri 2 / Avalonia / WPF 对比与推荐
- [下载源与镜像 / 测速调研](docs/research-sources.md) —— 官方最新直链、GitHub Release 备份限制、gh-proxy / GitLab 镜像现状、Range 测速与回退、配置结构
- [装机软件清单（标准化名 + 官方下载源）](docs/apps.md) —— 14 个软件的官方名、官网、官方最新直链或获取方式、winget ID、安装器/静默参数、镜像与备份归属；数据在 `apps/`

## 待定

- 程序自身更新的版本号 / 标签方案（参考 SteamLAN `latest.json`）
- 静默安装参数逐个实测（清单里标「推断」的）
- Epic 新旧启动器取舍、DragonKMS 的备份与合规提示如何落地
