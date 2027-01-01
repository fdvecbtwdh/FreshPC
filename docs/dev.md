# 开发文档（Tauri 2 骨架 + Rust 后端核心）

> 更新日期：2027-01-01 · 对应本轮：Tauri 2 项目骨架 + 核心后端（Rust）。前端 UI 还没做，`src/` 里只有占位页。

## 1. 环境与构建

前置：

- Node.js 20+（本机 v24 / npm 11 验证）
- Rust stable（MSVC 工具链，`x86_64-pc-windows-msvc`）+ Visual Studio Build Tools（VC 工具 + Windows SDK）
  - 本机 Rust 是用 rustup 装的：`rustup-init.exe -y --profile minimal --default-toolchain stable`
    （`static.rust-lang.org` 慢时用 `RUSTUP_DIST_SERVER=https://rsproxy.cn RUSTUP_UPDATE_ROOT=https://rsproxy.cn/rustup`）
  - crates 下载慢时在 `%USERPROFILE%\.cargo\config.toml` 换源：
    ```toml
    [source.crates-io]
    replace-with = 'rsproxy-sparse'
    [source.rsproxy-sparse]
    registry = "sparse+https://rsproxy.cn/index/"
    ```

命令：

```sh
npm install
npm run tauri build        # 前端 tsc+vite → dist/，再 cargo build --release（前端资源内嵌进 exe）
npm run tauri dev          # 开发模式（vite 1420 端口 + cairo/webview 窗口）
cd src-tauri && cargo test  # 单元测试（不联网）
cd src-tauri && cargo test live_ -- --ignored --nocapture --test-threads=1   # 联网集成测试（可选）
```

**产物（单文件便携 exe）**：`src-tauri/target/release/freshpc.exe`

- `tauri.conf.json` 里 `bundle.active = false`、`targets = []`：只产出 exe，不生成 NSIS/MSI 安装器。
- exe 是唯一的运行文件：前端 `dist/` 资源 + `apps/*.json` + `mirrors.json` 都在编译时内嵌（`build.rs` 把仓库 `apps/` 与 `mirrors.json` 拷到 `OUT_DIR` 后 `include_str!`），运行时不需要旁边放任何文件。
- 依赖 WebView2（Win11 自带；Win10 缺 WebView2 时的处理留待后续）。

## 2. 目录结构

```
package.json / vite.config.ts / tsconfig.json / index.html   前端（vanilla-ts + Vite，最简）
src/main.ts, src/styles.css                                  占位页（只调 list_apps / get_settings）
mirrors.json                                                 镜像与仓库地址配置（仓库是源，客户端可热更新）
docs/dev.md                                                  本文档
scripts/gen-icons.mjs                                        生成 src-tauri/icons（无第三方依赖）
src-tauri/
  Cargo.toml / build.rs / tauri.conf.json
  capabilities/default.json                                  仅 core:default
  icons/                                                     32x32.png / 128x128.png / icon.ico（脚本生成）
  src/
    main.rs            入口（release 无控制台窗口）
    lib.rs             Tauri commands 注册 + 启动后台刷新 + live 测试
    paths.rs           %APPDATA%\FreshPC\* 路径、原子写 JSON
    settings.rs        设置读写（settings.json）
    net.rs             reqwest 客户端 + 超时文本抓取
    mirrors.rs         mirrors.json 结构、模板展开、raw CDN 回退拉取、热更新
    catalog.rs         列表缓存/内置默认/refresh_catalog/list_apps
    resolver.rs        按 latest.resolver 产出候选下载 URL（含镜像变体）
    speedtest.rs       Range 256KB 测速 + 选源顺序
    download.rs        流式下载、进度事件、低速切源、sha256 校验
    install.rs         静默安装计划 + ShellExecuteExW(runas) 提权执行
    selfupdate.rs      check_self_update / download_self_update（替换自身留 TODO）
```

## 3. 运行期数据目录（`%APPDATA%\FreshPC\`）

| 路径 | 说明 |
|---|---|
| `settings.json` | 用户设置（见 §4） |
| `mirrors.json` | `mirrors.json` 的本地缓存（拉取失败保留旧的，再失败用 exe 内置默认） |
| `catalog\index.json` | 列表索引缓存（首次运行从内置默认写入） |
| `catalog\apps\<id>.json` | 每个程序的配置文件缓存 |
| `cache\downloads\<id>\<file>` | 下载好的安装包（`.part` 为未完成临时文件） |
| `cache\updates\<file>` | 自身更新下载的新 exe（雏形） |

写入一律「写 `.tmp` 再 rename」原子替换；列表刷新失败不会破坏已有缓存。

## 4. 设置（`settings.json`）

```json
{
  "autoUpdateCatalog": true,
  "pinnedSources": { "steam": "official-fastly" }
}
```

- `autoUpdateCatalog`：启动时自动更新列表（默认 **true**；关掉后启动不联网、一直用本地缓存）。
- `pinnedSources`：`appId -> 候选源 id`，手动指定源，命中后**跳过自动测速**直接用它作为首选（仍会失败回退到其它源）。
  - 候选源 id 形如 `official-akamai`（官方源）或 `official-akamai@gh-proxy`（镜像变体，`@` 后是 mirrors.json 里的 mirror id）。
  - 写 `source id`（不带 `@`）也能匹配到它的第一个镜像变体。

## 5. `mirrors.json`（仓库根）

结构照 SteamLAN `manager/mirrors.json`：`prefix_mirrors` / `raw_cdns` / `gitlab`，外加 `repo` / `official_repo` / `speedTest`。

- `raw_cdns[]`：拉仓库小文件（`apps/index.json`、`apps/<id>.json`、`mirrors.json`）用，按 `priority` 升序：
  `raw-github`（raw.githubusercontent.com）→ `jsdelivr`（`https://cdn.jsdelivr.net/gh/<owner>/<repo>@<branch>/<path>`）→ `gh-proxy` 系前缀镜像（`targetTemplate` 指到 raw）。
  模板变量：`{OWNER}` `{REPO}` `{BRANCH}` `{PATH}` `{URL}`。
- `prefix_mirrors[]`：GitHub 源下载/元数据的前缀镜像，`urlTemplate` 里 `{URL}` 替换成**完整 GitHub URL**（如 `https://gh-proxy.com/https://github.com/...`）。列表：gh-proxy.com / gh-proxy.org / v4.gh-proxy.org / github.ednovas.xyz / tvv.tw / fastgit.cc（都可在远端热更新里改）。
- `gitlab`：预留（Generic Package Registry 兜底，`enabled:false`，未配置项目）。
- `official_repo`：`fdvecbtwdh/FreshPC` 的 releases API / 页面地址（自身更新用）。
- `speedTest`：`rangeBytes=262144`、`rangeHeader=bytes=0-262143`、`windowMs=3000`、`minSpeedBytesPerSec=102400`、`consecutiveLowWindows=2`。
- 镜像只在前缀上拼，不在 `apps/*.json` 里列举 N×M 组合。

## 6. 列表（catalog）

- `list_apps()` 读本地缓存（`%APPDATA%\FreshPC\catalog\`）；缓存不存在时先用编译时内嵌的 `apps/` + `index.json` 播种（首次运行离线也能用）。
- `refresh_catalog()`：从仓库 `main` 拉 `apps/index.json` + 索引里每个 `file`（`apps/<id>.json`），raw → jsDelivr → gh-proxy 回退。
  - 索引拉取/解析失败 → 返回 Err，**缓存原样保留**。
  - 单个程序文件失败 → 保留该程序旧缓存，记入 `failed[]`。
  - 只接受 `id` 合法（`[A-Za-z0-9_-]+`）且文件内 `id` 与索引一致的条目。
  - 先写程序文件、最后原子写 `index.json`。
- 启动时：`setup` 钩子里若 `autoUpdateCatalog=true` 就后台跑一次（先 `refresh_mirrors` 再 `refresh_catalog`），结果用事件通知 UI：
  - `mirrors://updated`（`MirrorRefreshResult`）
  - `catalog://updated`（`RefreshResult`）
  - `catalog://update-failed`（错误字符串）
- `startup_refresh()` 命令是同一逻辑的手动/按需封装（开关关掉时返回 `null`，不联网）。

## 7. 解析（resolver）→ 候选下载 URL

按 `apps/<id>.json` 的 `latest.resolver.kind`：

| kind | 本轮状态 | 行为 |
|---|---|---|
| `fixed` | ✅ | `resolver.url` + `sources[]`（若 url 已出现在 sources 则不重复加） |
| `redirect` | ✅ | 同上（下载时 reqwest 自动跟 302，文件名取最终 URL） |
| `github_latest_asset` | ✅ | 先解析最新版本：`latest.yml`（取 `version:` / `path:`）或 GitHub API `releases/latest`（`tag_name` + `assets[].browser_download_url`）；用 `{VERSION}` 填 `assetPattern` 与 sources 的 `template` |
| `vendor_api` | TODO | 暂用清单里观测到的 `sources`（兜底可用，可能落后官方最新版）并返回 `supported:false` + note |
| `scrape_page` | TODO | 同上 |
| `winget_manifest` | TODO | 同上（epic 的 `{BUILD}` 占位符填不了就用 sources 里的观测 URL） |
| `manual` | 人工 | 不产生候选（`manual_netdisk` 网盘链接不算下载源），note 说明需人工备份（dragonkms） |

候选（`CandidateSource`）：

- `id`：`<source.id>` 或 `<source.id>@<mirror.id>`（设置里手动选源用这个）。
- 对 GitHub 源（`ghProxyApplicable` 或 `kind=github_release` 或 URL 是 github.com）按 `mirrors.json` 的 `prefix_mirrors` 额外生成镜像变体，`viaMirror=true`。
- `priority`：源 `priority*100`，官方源在前、同源镜像在后。
- `sha256` / `sizeBytes`：**版本化源在解析出的版本 ≠ 清单观测版本时丢弃**（旧哈希不能用来校验新版本）；非版本化滚动源保留。
- 版本：`ResolvedSources.version` = 解析到的最新版本，否则清单 `latest.observedVersion`。

## 8. 测速 / 选源

- `probe_sources(id)`：对每个候选源并发测速。
  - `GET` + `Range: bytes=0-262143`，**只认 206**（返回 200 = 不支持 Range，直接中止记失败）；连接超时 4s；3s 窗口。
  - `speedBps = bytes*1000/elapsedMs`（含 TTFB），`accepted = bytes>0 && speedBps >= 102400`。
- 选源顺序（`speedtest::order_candidates`）：
  1. `pinnedSources` 命中 → 该源排最前（**跳过自动测速**），其余按 priority 兜底；
  2. 否则：测速 `accepted` 的源按 priority 顺序在前，其余按 priority 在最后（全都不达标也会按 priority 逐个试，不会直接失败）。

## 9. 下载（`download_app(id)`）

- 流程：解析候选 → 测速（未手动指定时）→ 按选源顺序逐个试 → 成功即返回。
- 每个源：`GET`（跟随重定向）→ 流式写 `<缓存目录>/<filename>.part` → 完成后改名为 `<filename>`（原子）。
- 文件名：最终 URL 最后一段（percent-decode；`?launcherfilename=` 之类查询参数也认），取不到按 `installer.type` 兜底 `<id>-setup.exe|.msi|.zip`。
- 进度事件 `download://progress`，payload：
  ```json
  { "appId": "steam", "sourceId": "official-akamai", "url": "https://…",
    "stage": "probing|downloading|switching|verifying|done|error",
    "downloaded": 123456, "total": 2380800, "speedBps": 130000, "percent": 5.2,
    "message": null }
  ```
- 低速切源：下载中每 `speedTest.windowMs`（默认 3s）一个窗口，窗口速度 `< 102400 B/s` 记一次；**连续 2 次**低于阈值 → 中止该源（删 `.part`）→ 事件 `stage=switching` → 下一个候选源重头下。中间只要有一个窗口达标计数清零（避免冷启动误判）。
- 失败/重试情况：HTTP 非 200/206、网络错误、15s 无数据（timeout）、低速、sha256 不匹配（删文件）。
- sha256：候选源带 `sha256` 就校验（流式计算），不匹配算失败并切源；不带则 `verified=null`。
- 返回 `DownloadResult`：`filePath` / `fileName` / `sizeBytes` / `sha256`（实测）/ `sha256Expected` / `verified`（`true|null`）/ `version` / `attempts[]`（每个源的 outcome：`ok|http_error|network_error|timeout|low_speed|sha256_mismatch|io_error`，含该源 `bytes`/`speedBps`/`elapsedMs`）/ `elapsedMs`。
- 落盘：先写 `<file>.part`，完成后覆盖式替换为目标文件（`paths::replace_file`：rename，失败则删目标重试），JSON 的设置/缓存写入用唯一临时文件名 + 原子替换；同类刷新有进程内互斥锁（启动后台刷新与手动刷新不会互相踩）。
- 同一个 `appId` 同时只允许一个下载（否则报错）。
- 不内嵌安装包；下载完的包留在缓存目录，下次直接安装。

## 10. 安装（`install_app(id)`）

用缓存目录里最近修改的那个安装包（无则返回 `status:"needs_download"`），按 `installer.type` / `silentArgs` 组装：

| type | 静默方式 |
|---|---|
| `inno` | `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`（清单 `silentArgs` 可用时优先用它） |
| `nullsoft` / `nsis` | `/S`（同上优先清单 `silentArgs`） |
| `msi` / `wix` / `msix` | `msiexec /i <file> /qn /norestart`（忽略清单里带 `<ver>` 占位符的 silentArgs） |
| `zip` | 留人工，`status:"manual"` |
| 其它（如 `exe` 且无 silentArgs） | 留人工，`status:"manual"` 并说明原因；有 `silentArgs` 就用它 |

- 通过 `ShellExecuteExW` + `verb=runas` 提权运行并等退出码（会弹 UAC；取消提权则 `status:"failed"`）。
- 退出码 `0/3010/1641` 算成功 → `status:"installed"`；其它 → `"failed"`。
- 返回 `InstallResult { appId, appName, installerType, filePath, status, exitCode, command, args, message }`。
- 本轮没有实际跑过任何一个安装器的静默安装（会改机器），静默参数仍需逐个实测（见 docs/apps.md §4）。

## 11. 自身更新

- `check_self_update()`：`GET https://api.github.com/repos/fdvecbtwdh/FreshPC/releases/latest`（直连 + 前缀镜像回退）；
  失败回退 `https://github.com/fdvecbtwdh/FreshPC/releases/latest` 页面（跟重定向拿 tag，此时 `assets` 为空）。
  返回 `SelfUpdateInfo { currentVersion, latestVersion, updateAvailable, releaseUrl, releaseName, publishedAt, notes, assets[], checkedVia, errors[] }`。
  版本比较：按数字段比较（去前导 `v`，忽略 `-预发布` 后缀）。
- `download_self_update(asset?)`（**雏形**）：选 release 里的 exe 资产（默认优先名字含 FreshPC 的 `.exe`），走直连 + 前缀镜像回退，流式下到 `%APPDATA%\FreshPC\cache\updates\<name>`，进度事件 `selfupdate://progress`（`{stage, url, downloaded, total, speedBps, percent, message}`）。
  - release 资产带 `digest`（`sha256:<hex>`）就校验，不匹配直接丢弃；没有则 `verified=null`（未校验）。同一时间只允许一个自更新下载。
- **TODO：替换自身**（返回结果里的 `todo` 字段也写明）。Windows 下运行中的 exe 不能被覆盖，需要一个助手中转（如把新 exe 放到临时目录、退出后 `move /y` 替换再启动）；本轮只到「下载并返回文件路径」。

## 12. Tauri 命令一览（`invoke`）

前端：`import { invoke } from "@tauri-apps/api/core"`，参数名用 **camelCase**。

| 命令 | 参数 | 返回 |
|---|---|---|
| `get_settings` | — | `Settings` |
| `set_settings` | `{ settings }` | `Settings`（写盘后的） |
| `list_apps` | — | `CatalogList { source: "cache"\|"bundled", updatedAt, apps: AppSummary[], missing[] }` |
| `get_app` | `{ id }` | `AppDoc`（`apps/<id>.json` 原结构） |
| `refresh_catalog` | — | `RefreshResult { updated, appsCount, appsUpdated, keptCached[], failed[{id,error}], indexUpdatedAt, via, durationMs }` |
| `startup_refresh` | — | `RefreshResult \| null`（开关关了为 null） |
| `get_mirrors` | — | `MirrorsConfig` |
| `refresh_mirrors` | — | `MirrorRefreshResult { updated, rawCdnCount, prefixMirrorCount, updatedAt, via, error }` |
| `resolve_sources` | `{ id }` | `ResolvedSources { appId, appName, resolverKind, version, supported, note, candidates[] }` |
| `probe_sources` | `{ id }` | `ProbeResult[] { id, url, status, ok, accepted, bytes, elapsedMs, ttfbMs, speedBps, error }` |
| `download_app` | `{ id }` | `DownloadResult` |
| `install_app` | `{ id }` | `InstallResult` |
| `check_self_update` | — | `SelfUpdateInfo` |
| `download_self_update` | `{ asset? }` | `SelfUpdateDownload { currentVersion, latestVersion, assetName, url, filePath, sizeBytes, sha256, todo }` |

事件：

| 事件 | payload |
|---|---|
| `download://progress` | `DownloadProgress`（见 §9） |
| `selfupdate://progress` | `SelfUpdateProgress` |
| `mirrors://updated` | `MirrorRefreshResult` |
| `catalog://updated` | `RefreshResult` |
| `catalog://update-failed` | 错误字符串 |

事件监听需要 `core:event:default`（`capabilities/default.json` 里的 `core:default` 已包含）。

## 13. 验证记录（本轮，2027-01-01）

- `cargo test`（单元测试，不联网）：**40 passed, 0 failed, 5 ignored**。
- `cargo test live_ -- --ignored --nocapture --test-threads=1`（联网集成，5 个全过，81.7s）：
  - `live_refresh_mirrors_and_catalog`：`mirrors.json` 更新成功（走 jsdelivr 回退，raw 没拿到）；`refresh_catalog` 14/14 个程序全部更新、`failed=[]`（走 jsdelivr 回退，15.7s）。
  - `live_resolve_github_latest_asset`：clash-party 从 `latest.yml` 解析到 `version=2.0.6`，7 个候选（1 官方 GitHub + 6 个 gh-proxy 前缀镜像）。
  - `live_probe_steam_sources`：4 个 Steam CDN 都返回 206（本机网络慢，~30–40KB/s，`accepted=false` 符合阈值预期；兜底顺序仍按 priority）。
  - `live_download_steam`：下载 `SteamSetup.exe` 2,380,800 字节，sha256 `7d3654…2bcb` 与清单一致，`verified=Some(true)`，源 `official-akamai`（一把过；本机平均 104KB/s，刚好高于阈值）。
  - `live_check_self_update`：GitHub API 返回 404（仓库还没发 Release，CI 是另一个 worker），回退 `releases/latest` 页面也拿不到 tag → 返回明确错误；符合「有 Release 后才有数据」的现状。
- `npm run tauri build`：**exit 0**，产物 `src-tauri/target/release/freshpc.exe`，**3,411,968 字节（3.25 MB）**。初版 4.65MB，去掉 `regex`（改手写 YAML/URL 解析）、`opt-level="z"`、关掉 tauri 默认的 x11/dbus 特性后降到 3.25MB。
- `apps/*.json` 数据未改动（本轮只新增代码 + mirrors.json + 文档）。
- 独立代码审查（reviewer 子代理）后修的几处：`fs::rename` 在 Windows 上目标已存在时的兜底替换 + 唯一临时文件名、下载低速窗口改用配置的 `windowMs`（3s）并补单测、刷新进程内互斥、`index.json` 的 `file` 字段只允许 `apps/<id>.json`、自更新下载校验 release `digest` + 并发锁、Windows 参数 quoting 按 `CommandLineToArgvW` 规则。

## 14. 已知 TODO / 留给下一轮

- `resolver` 的 `vendor_api`（sunlogin）、`scrape_page`（radmin-vpn / pdfgear / audiorelay / nvidia-app / huorong 页面）、`winget_manifest`（epic-games）。
- 自身更新的「替换自身 + 重启」。
- 体积：3.25MB（略超 1–3MB 目标），主要来自 reqwest + 原生 TLS 栈 + Tauri runtime；进一步压缩可考虑换更小的 HTTP 实现（WinHTTP/windows-sys）。
- zip 安装器（dragonkms）与未知静默参数安装器（huorong / opencode）的人工流程（UI 提示 + 打开文件位置）。
- 安装器静默参数逐个实测（docs/apps.md §4）。
- 前端 UI（Fluent 观感）——另一个 worker。
- GitHub Actions CI（另一个 worker）。
- 镜像健康探测 / `lastProbe` 回写（mirrors.json 里预留字段）。
- Win10 缺 WebView2 的提示/处理。
