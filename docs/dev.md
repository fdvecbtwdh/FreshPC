# 开发文档（Tauri 2 骨架 + Rust 后端核心）

> 更新日期：2027-01-02 · 对应本轮：设置→关于自身更新接上 `apply_self_update`（安装并重启）、Win10 缺 WebView2 的启动前检测与提示（`webview2.rs`）、体积预算放宽到 20MB 以内。前端 UI 见 docs/ui.md。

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
- 依赖 WebView2（Win11 自带）；Win10 缺 WebView2 时启动前检查注册表并弹原生提示框（可打开微软官方下载页），见 §11.1。

## 2. 目录结构

```
package.json / vite.config.ts / tsconfig.json / index.html   前端（vanilla-ts + Vite，最简）
src/main.ts, src/detail.ts, src/queue.ts, src/settings-page.ts, src/styles.css
                                                             Fluent UI：侧栏列表 + 详情页 + 底部停靠区 + 设置页（见 docs/ui.md）
mirrors.json                                                 镜像与仓库地址配置（仓库是源，客户端可热更新）
docs/dev.md                                                  本文档
scripts/gen-icons.mjs                                        生成 src-tauri/icons（无第三方依赖）
src-tauri/
  Cargo.toml / build.rs / tauri.conf.json
  capabilities/default.json                                  仅 core:default
  icons/                                                     32x32.png / 128x128.png / icon.ico（脚本生成）
  src/
    main.rs            入口（release 无控制台窗口；先判 `--freshpc-apply-update` 助手模式，再查 WebView2，最后 `run()`）
    lib.rs             Tauri commands 注册 + 启动后台刷新 + live 测试
    paths.rs           %APPDATA%\FreshPC\* 路径、原子写 JSON
    settings.rs        设置读写（settings.json）
    net.rs             reqwest 客户端 + 超时文本抓取
    mirrors.rs         mirrors.json 结构、模板展开、raw CDN 回退拉取、热更新
    catalog.rs         列表缓存/内置默认/refresh_catalog/list_apps（AppDoc 含 summary/recommendation/detect）
    detect.rs          本机已安装检测：注册表 Uninstall 键 + winget list + 常见安装路径（detect_installed）
    resolver.rs        按 latest.resolver 产出候选下载 URL（含镜像变体；fixed/redirect/
                       github_latest_asset/vendor_api/scrape_page/winget_manifest）
    speedtest.rs       Range 256KB 测速 + 选源顺序
    download.rs        aria2 风格多线程分段下载（Range 并发写 .part）+ 单连接回落、进度事件、
                       低速切源、sha256 校验
    install.rs         静默安装计划 + ShellExecuteExW(runas) 提权执行
    selfupdate.rs      check_self_update / download_self_update / apply_self_update（助手中转替换自身 + 重启）
    webview2.rs        Win10 缺 WebView2 Runtime 的启动前检查（注册表 pv）+ 原生消息框 + 打开微软下载页（§11.1）
```

## 3. 运行期数据目录（`%APPDATA%\FreshPC\`）

| 路径 | 说明 |
|---|---|
| `settings.json` | 用户设置（见 §4） |
| `mirrors.json` | `mirrors.json` 的本地缓存（拉取失败保留旧的，再失败用 exe 内置默认） |
| `catalog\index.json` | 列表索引缓存（首次运行从内置默认写入） |
| `catalog\apps\<id>.json` | 每个程序的配置文件缓存 |
| `cache\downloads\<id>\<file>` | 下载好的安装包（`.part` 为未完成临时文件） |
| `cache\updates\<file>` | 自身更新下载的新 exe |
| `cache\updates\apply.log` | 自身更新替换/回滚/重启日志（助手追加写） |

写入一律「写 `.tmp` 再 rename」原子替换；列表刷新失败不会破坏已有缓存。

## 4. 设置（`settings.json`）

```json
{
  "autoUpdateCatalog": true,
  "pinnedSources": { "steam": "official-fastly" },
  "downloadConnections": 16
}
```

- `autoUpdateCatalog`：启动时自动更新列表（默认 **true**；关掉后启动不联网、一直用本地缓存）。
- `downloadConnections`：单文件分段下载的**并发连接数**（默认 **16**，代码里 clamp 到 `1..=32`；缺省/老配置没有该字段时用 16；`1`（或 `0`）= 强制单连接流式下载）。值写坏（字符串/负数/小数/null）只回退这一项默认 16，不会连累其它设置；大于 32 按 32 算。实际连接数还会被文件大小限制（每段最小 1MB，见 §9）。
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
- 下载并发连接数**不在** `mirrors.json` 里（`mirrors.json` 是可热更新的远端配置，客户端只读缓存），放在用户本地的 `settings.json`：`downloadConnections`（见 §4）。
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
- `apps/<id>.json` 的可选字段（serde 都有 `default`，旧缓存/旧文件缺字段也能解析）：
  - `summary`（string）：面向普通用户的一两句话介绍（详情页「这是什么」）；
  - `recommendation`（`recommended` \| `optional` \| `caution`）+ `recommendReason`（string）：
    详情页「要不要选」的建议与原因；
  - `detect`（`DetectRule { displayNamePatterns: string[], publisher: string?, exePaths: string[] }`）：
    本机已安装检测线索（见 §12.1）。34 个程序都补齐了这三个字段；catalog 单测会校验非空/取值合法。

## 7. 解析（resolver）→ 候选下载 URL

按 `apps/<id>.json` 的 `latest.resolver.kind`：

| kind | 本轮状态 | 行为 |
|---|---|---|
| `fixed` | ✅ | `resolver.url` + `sources[]`（若 url 已出现在 sources 则不重复加） |
| `redirect` | ✅ | 同上（下载时 reqwest 自动跟 302，文件名取最终 URL） |
| `github_latest_asset` | ✅ | 先解析最新版本：`latest.yml`（取 `version:` / `path:`）或 GitHub API `releases/latest`（`tag_name` + `assets[].browser_download_url`）；用 `{VERSION}` 填 `assetPattern` 与 sources 的 `template` |
| `vendor_api` | ✅ | sunlogin：GET `resolver.url`（JSON），取 `resolver.jsonField`（下载直链，默认 `downloadurl`）与 `resolver.versionField`（版本号，默认 `versionno`）；找不到字段/非 http 直链/网络失败 → 回退清单 `sources` + note |
| `scrape_page` | ✅ | radmin-vpn / pdfgear / audiorelay / nvidia-app：抓 `resolver.url` 的 HTML（先还原 `\/`、`&amp;`），用 `resolver.match` 正则（`regex-lite`）整段匹配出最新版直链、第一个捕获组当版本号。候选页面顺序：`resolver.url` → `download_page` → `officialSite`（NVIDIA 额外互备 `www.nvidia.cn` / `www.nvidia.com` 下载页）。全失败且 app 有 `wingetId` 时回退 `winget_manifest`；再失败保留清单 `sources` + note（如 nvidia 本机 403） |
| `winget_manifest` | ✅ | epic-games：`wingetId`（`resolver.wingetId` 或 app 的）→ `manifests/<首字母>/<Publisher>/<Package>`；GitHub contents API 列版本目录（直连 + gh-proxy 前缀回退）取最大版本；读该版本目录的 `<Id>.installer.yaml` 取 `InstallerUrl`（和同块的 `InstallerSha256`），按 installer 块解析、优先 `x64`（其次无架构/`neutral`），走 raw.githubusercontent → jsDelivr → gh-proxy 回退。API 不可用（限流/被墙）则退回清单观测版本目录；再失败保留清单 `sources` + note。epic 的 `{BUILD}` 占位符仍填不了，更新版本的 URL 由 winget `InstallerUrl` 提供 |
| `manual` | 人工 | 不产生候选（`manual_netdisk` 网盘链接不算下载源），note 说明需人工备份（dragonkms） |

- `supported`：`resolver.kind` 是否已实现（除 `manual` 外现在都是 true）。已实现但这次解析失败时 `supported` 仍为 true，`note` 写明失败原因，候选回退到清单 `sources`（`resolver` 解析出的新直链若有则排最前，priority 0，id `resolver-<kind>`，winget 的还带 `sha256`）。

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

## 9. 下载（`download_app(id)`）—— aria2 风格多线程分段引擎

- 流程：解析候选 → 测速（未手动指定时）→ 按选源顺序逐个试 → 成功即返回。
- 引擎（Rust 内置，不引入外部二进制；只用现有 `reqwest`/`tokio`）：
  1. **探测**（每个候选源一次）：`GET Range: bytes=0-0`（跟随重定向，15s 超时）。
     - `206` + `Content-Range: bytes 0-0/<total>` → 支持 Range，拿到总大小；
     - `200` → 服务器忽略 Range：这个响应的 body 就是完整文件，直接复用走单连接（不重下）；
     - 其它状态 / 206 但 `Content-Range` 是 `*` 拿不到总大小 → 走单连接（单连接自己报 HTTP 错误）。
  2. **切分**（纯函数 `plan_segments`）：段数 = `min(连接数, total / 1MB)`，每段大小尽量均分（余数给前几段），每段 ≥ `MIN_SPLIT_SIZE`（1MB，aria2 `--min-split-size` 思路）。连接数来自 `settings.json` 的 `downloadConnections`（默认 16，clamp `1..=32`，`1` = 强制单连接）。切不出 ≥2 段（文件 < 2MB 或连接数 1）→ 单连接。
  3. **并发写同一 `.part`**：先把 `.part` `set_len(total)` 预分配；每段一条独立 `GET Range: bytes=a-b`，worker 各自打开同一个 `.part`、`seek` 到自己的偏移顺序写（`tokio::fs`，Windows 上多句柄不同偏移写同一文件是安全的；不产生一堆分段临时文件、也不需要最后合并）。
  4. **重试 / 重新切分**（`SegScheduler`，纯逻辑可单测）：每段内部最多 `PER_RANGE_ATTEMPTS=3` 次，失败（网络错误 / 15s 无数据 / 5xx/408/429 / 流提前结束）都从已写偏移 `cursor` 续传（下次 `Range: bytes=cursor-b`）；3 次用尽后把剩余 `[cursor, end)` **重新切两半**塞回队列（最多重切 `MAX_RESPLIT_DEPTH=3` 层，剩余 < 256KB 或层数到顶就直接判该源失败）。4xx（除 408/429）不重试，直接交给重新切分/失败。
  5. **回落单连接**：任一 worker 收到 `200`（服务器忽略 Range）→ 整个分段方案作废，删 `.part`，按普通 `GET` 单连接重下（`mode=single`）。
  6. **进度 / 速度 / 低速切源**：`downloaded` = 各连接已写字节之和（`AtomicU64`）；协调器每 100ms tick：每 `speedTest.windowMs`（默认 3s）算一次**总速度**，`< 102400 B/s` 记一次，**连续 2 次**（`consecutiveLowWindows`）低于阈值 → 中止全部连接（`JoinSet::shutdown`）、删 `.part`、事件 `stage=switching`、下一个候选源重头下；中间有一个窗口达标就清零。每 250ms 发一次进度事件（`speedBps` = 总字节增量 / 时间）。
  7. **完成**：全部段写完 → 顺序读一遍 `.part` 算 sha256（并发乱序写入无法在流里边下边按文件顺序增量哈希，所以比单连接多一遍顺序磁盘读；大文件会多几秒，属实现取舍）→ 校验通过后按 `paths::replace_file` 原子改名为 `<filename>`；sha256 不匹配删 `.part` 并切源（不带 sha256 的源 `verified=null`）。
  8. **完整性保护**：每个 206 分段响应都校验 `Content-Range` 的起点 == 本次请求的 `cursor`、总大小 == 探测到的 total；对不上（或缺失/`*`/畸形）就不写、记一次失败交给重试/重切，防止代理返回错误区间把内容写到错位偏移。
- 文件名：探测/最终 URL 最后一段（percent-decode；`?launcherfilename=` 之类查询参数也认），取不到按 `installer.type` 兜底 `<id>-setup.exe|.msi|.zip`。
- 进度事件 `download://progress`（字段不变，兼容旧前端）：
  ```json
  { "appId": "steam", "sourceId": "official-akamai", "url": "https://…",
    "stage": "probing|downloading|switching|verifying|done|error",
    "downloaded": 123456, "total": 2380800, "speedBps": 130000, "percent": 5.2,
    "message": null }
  ```
  分段模式下 `stage=downloading` 的第一条事件 `message` 是 `分段下载：N 段 / M 连接`。
- 失败/重试情况：`outcome` 取值沿用 `ok|http_error|network_error|timeout|low_speed|sha256_mismatch|io_error`。分段模式下某一个范围反复失败 → 重切剩余部分；重切到顶仍失败 → 该源记 `network_error` 并切下一个候选源。
- 返回 `DownloadResult`：`filePath` / `fileName` / `sizeBytes` / `sha256`（实测）/ `sha256Expected` / `verified`（`true|null`）/ `version` / `attempts[]`（每个源的 outcome，含该源 `bytes`/`speedBps`/`elapsedMs`）/ `elapsedMs`，以及本轮新增的 `mode`（`"segmented"`|`"single"`）/ `connections`（实际并发连接数）/ `segments`（计划分段数，单连接为 0）。
- 落盘：先写 `<file>.part`，完成后覆盖式替换为目标文件（`paths::replace_file`：rename，失败则删目标重试）；失败/中止路径用 `remove_part`（Windows 上句柄未释放时短暂重试删除）清掉 `.part`。JSON 的设置/缓存写入用唯一临时文件名 + 原子替换；同类刷新有进程内互斥锁。
- 同一个 `appId` 同时只允许一个下载（否则报错）。
- 不内嵌安装包；下载完的包留在缓存目录，下次直接安装。
- 说明：不做跨进程断点续传（`.part` 不保留进度元数据，失败即删）；本次范围是「同一次下载内」的并发分段 + 重试 + 重切。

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
  版本比较：按数字段比较（去前导 `v`，忽略 `-预发布` 后缀；缺的段按 0，所以 `0.1.0.7 > 0.1.0`、`0.1.0.7 == 0.1.0.7`、`0.1.0.8 > 0.1.0.7`）。
- `current_version()`（exe 自报版本，`currentVersion` 与自更新请求的 `User-Agent` 都用它）：
  - CI 发版构建：`.github/workflows/build-release.yml` 在 `tauri build` 前注入 `FRESHPC_BUILD_VERSION=<tauri.conf.json version>.<GITHUB_RUN_NUMBER>`（例 `0.1.0.7`，与 release tag 去掉 `v` 相等），`option_env!("FRESHPC_BUILD_VERSION")` 编译期写进 exe → 装好最新 release 后 `check_self_update()` 不再报「有更新」。
  - 本地 dev 构建（未设该环境变量）：回退 `CARGO_PKG_VERSION`（`0.1.0`），看到任何 `v0.1.0.N` release 都算有更新。
  - `src-tauri/build.rs` 校验该变量（必须是 `X.Y.Z` 或 `X.Y.Z.N` 的纯数字段，否则构建失败）并输出 `cargo:rerun-if-env-changed=FRESHPC_BUILD_VERSION`（避免缓存的 target 复用旧版本字符串）。`Cargo.toml` / `tauri.conf.json` 保持 `0.1.0` 不动（Cargo 不认 4 段 semver，`tauri.conf.json` 是 tag 的 base）。
- `download_self_update(asset?)`：选 release 里的 exe 资产（默认优先名字含 FreshPC 的 `.exe`），走直连 + 前缀镜像回退，流式下到 `%APPDATA%\FreshPC\cache\updates\<name>`，进度事件 `selfupdate://progress`（`{stage, url, downloaded, total, speedBps, percent, message}`）。
  - release 资产带 `digest`（`sha256:<hex>`）就校验，不匹配直接丢弃；没有则 `verified=null`（未校验）。同一时间只允许一个自更新下载。
  - 返回的 `todo` 字段是面向用户的下一步提示（「已下载到 filePath；点『安装并重启』即调用 apply_self_update」），字段名保留兼容。
- `apply_self_update(filePath?)`：**替换自身 + 重启**（Windows 下运行中的 exe 不能自覆盖 → 用新 exe 自己当中转助手）：
  1. 目标 = 当前进程 exe（`std::env::current_exe()`）；新文件 = 传入的 `filePath`，不传则取 `cache\updates\` 下最近修改的 `.exe`（优先名字含 `FreshPC`，忽略 `.part`/`.old`/`.new`）。**只接受 `cache\updates\` 目录下的文件**（拒绝任意路径的 exe）；校验新文件是 PE（`MZ` + `PE\0\0`），且不等于当前 exe。进程内用原子标志防止重复触发（`自身更新替换已在启动中`）。
  2. 以**新 exe 自身**带参数再起一个进程（`Command` + `OsString`，不走 shell，路径含空格/中文没问题）：
     `<new.exe> --freshpc-apply-update <oldPid> <targetExe> <sourceExe>`（`DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW`）。
  3. 当前进程把 `ApplySelfUpdateResult { pid, targetExe, sourceExe, logPath, message }` 返回给前端后，约 0.6s 退出（确保 invoke 结果先送达）。
  4. 助手机制（`main()` 在最前面检查 `--freshpc-apply-update`，不会启动 Tauri）：先取 `cache\updates\apply.lock`（`create_new`，>10 分钟视为陈旧锁；同时只允许一个助手，拿不到锁退出码 8 且不动文件）；再用 `OpenProcess(PROCESS_SYNCHRONIZE)` + `WaitForSingleObject` 等旧 pid 退出（上限 60s，超时不动任何文件；`OpenProcess` 只在 `ERROR_INVALID_PARAMETER`（pid 不存在）时认为已退出，其它错误轮询到超时）；再等 400ms 释放句柄 → `swap_in_new_exe`：
     - 旧 exe 改名 `<target>.old` 备份（重试 40×250ms，杀软/索引器短暂占用也扛一下）；
     - 新 exe `copy` 成 `<target>.new`，校验字节数后改名到位（同样重试），再校验落地大小；
     - 任一步失败：删掉半成品，把 `.old` 改名回 `<target>` 回滚，然后重新拉起旧版本；成功则删除 `.old` 并拉起新版本。
  5. 全过程（请求、等待、替换、回滚、重启、退出码）追加写 `%APPDATA%\FreshPC\cache\updates\apply.log`。
  - 说明：从「还没有助手逻辑的旧版本」跨到新版本时，替换本身由**新 exe** 执行，所以只要下载到的新版本带这段逻辑就能用；非 Windows 平台 `wait_for_pid_exit` 直接返回（仅理论上可用，本机只验证 Windows）。
- 前端接线（本轮，`src/main.ts` / `src/settings-page.ts` / `src/types.ts`）：设置 → 关于「检查更新 → 下载更新 → **安装并重启**」。
  - 「安装并重启」按钮在 `download_self_update` 返回 `result` 后才可点；点击调用 `apply_self_update { filePath: result.filePath }`（`filePath` 即下载落地的 `cache\updates\<name>`，后端校验必须在该目录下，见上）。
  - 调用中：按钮转 spinner「正在安装并重启…」+ 结果区「正在启动更新助手并重启…」，所有按钮/资产下拉禁用；返回成功（`ApplySelfUpdateResult`）后显示「正在重启…」+ 助手 message / `sourceExe → targetExe` / `logPath`，按钮保持禁用（当前进程约 0.6s 后退出并由助手重启）；后端返回 `Err`（如文件不在 `cache\updates`、PE 校验失败、助手启动失败）则在结果区显示红色「安装更新失败：…」，按钮恢复可重试。
  - 下载完成后下载按钮文案变「重新下载」，重新检查 / 重新下载会清掉 `applied/appliedError` 状态。`download_self_update` 返回的 `todo` 文案改为面向用户的下一步提示。
  - 没有新增后端命令 / 参数：`apply_self_update { filePath? }` 与 `download_self_update` 的 `filePath` 字段沿用既有实现（见 §12）。

### 11.1 Win10 缺 WebView2 的启动前检查与提示（`webview2.rs`）

- 时机：`main()` 里在 `--freshpc-apply-update` 助手判断之后、`freshpc_lib::run()`（创建 Tauri 窗口）之前调用 `freshpc_lib::prompt_if_missing_webview2()`；返回 `true`（缺运行时、已弹过提示）就 `exit(1)`，不启动 Tauri（否则窗口建不出来：白屏 / 直接退出）。
- 检测（照微软文档）：读注册表 `pv`（`REG_SZ` / `REG_EXPAND_SZ`），候选路径 `REG_PATHS`（4 条）：
  - `HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}`（64 位 Windows 机器级）
  - `HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}`（32 位 Windows 机器级 / 64 位原生位置）
  - `HKCU\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}`（用户级）
  - `HKCU\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}`（额外兜底）
  - `pv` 合法 = 非空、各段数字、至少一段 > 0（`0.0.0.0` / 空 / 解析失败 = 未安装）；任一候选路径合法即视为已安装。用 `windows-sys` 的 `RegOpenKeyExW` / `RegQueryValueExW` / `RegCloseKey`，不额外起进程。
- 缺失时：`MessageBoxW`（`MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND`，标题「FreshPC · 缺少 WebView2 运行时」，中文说明 + 官方下载地址）：
  - 选「是」→ `ShellExecuteW("open", https://go.microsoft.com/fwlink/p/?LinkId=2124703)` 用默认浏览器打开微软官方 Evergreen Bootstrapper 下载链接；选「否」直接退出；两种情况都退出（退出码 1）。
  - **方案取舍**：不内嵌也不自己下载执行 bootstrapper（不把二进制塞进 exe、不执行从网络拿的 exe、不受代理/证书影响），官方 fwlink 由微软维护；用户下载安装 WebView2 Runtime 后重新打开 FreshPC 即可。代价是多一步人工点击（不是全自动安装）。
  - 只新增 `windows-sys` 的 `Win32_UI_WindowsAndMessaging` feature（`MessageBoxW` 等常量；`ShellExecuteW` 已有 `Win32_UI_Shell`），没有新 crate。
- 本机模拟：环境变量 `FRESHPC_SIMULATE_NO_WEBVIEW2=1`（也认 `true`/`yes`/`on`）强制判定为「没有 WebView2」，走一遍真实弹框（弹框正文会注明这是环境变量模拟）并退出。
- 单测（`webview2::tests`，5 个）：`pv_validity_cases`（0.0.0.0 / 空 / 非法格式 / 正常版本）、`runtime_installed_with_any_valid_registry_candidate`（全部缺失 / 只有 0.0.0.0 / HKLM、HKCU 任一命中 / 一条无效一条有效）、`registry_paths_cover_documented_locations`（含文档里的两个 64 位路径与 fwlink 前缀）、`simulate_env_parsing`、`registry_smoke_reads_this_machine`（打印本机真实 pv；本机查到 `HKLM\...\WOW6432Node\...` 的 `pv=159.0.4402.78`，`runtime_installed()=true`）。

## 12. Tauri 命令一览（`invoke`）

前端：`import { invoke } from "@tauri-apps/api/core"`，参数名用 **camelCase**。

| 命令 | 参数 | 返回 |
|---|---|---|
| `get_settings` | — | `Settings` |
| `set_settings` | `{ settings }` | `Settings`（写盘后的） |
| `list_apps` | — | `CatalogList { source: "cache"\|"bundled", updatedAt, apps: AppSummary[], missing[] }` |
| `get_app` | `{ id }` | `AppDoc`（`apps/<id>.json` 原结构，含 `summary` / `recommendation` / `recommendReason` / `detect`） |
| `detect_installed` | `{ ids? }`（省略=整个清单） | `DetectResult[] { appId, installed, version?, matchedName?, method }`（见 §12.1） |
| `refresh_catalog` | — | `RefreshResult { updated, appsCount, appsUpdated, keptCached[], failed[{id,error}], indexUpdatedAt, via, durationMs }` |
| `startup_refresh` | — | `RefreshResult \| null`（开关关了为 null） |
| `get_mirrors` | — | `MirrorsConfig` |
| `refresh_mirrors` | — | `MirrorRefreshResult { updated, rawCdnCount, prefixMirrorCount, updatedAt, via, error }` |
| `resolve_sources` | `{ id }` | `ResolvedSources { appId, appName, resolverKind, version, supported, note, candidates[] }` |
| `probe_sources` | `{ id }` | `ProbeResult[] { id, url, status, ok, accepted, bytes, elapsedMs, ttfbMs, speedBps, error }` |
| `download_app` | `{ id }` | `DownloadResult`（含 `mode` / `connections` / `segments`，见 §9） |
| `install_app` | `{ id }` | `InstallResult` |
| `check_self_update` | — | `SelfUpdateInfo` |
| `download_self_update` | `{ asset? }` | `SelfUpdateDownload { currentVersion, latestVersion, assetName, url, filePath, sizeBytes, sha256, todo }` |
| `apply_self_update` | `{ filePath? }` | `ApplySelfUpdateResult { pid, targetExe, sourceExe, logPath, message }`（返回后当前进程约 0.6s 退出，助手替换 exe 并重启） |

事件：

| 事件 | payload |
|---|---|
| `download://progress` | `DownloadProgress`（见 §9） |
| `selfupdate://progress` | `SelfUpdateProgress` |
| `mirrors://updated` | `MirrorRefreshResult` |
| `catalog://updated` | `RefreshResult` |
| `catalog://update-failed` | 错误字符串 |

事件监听需要 `core:event:default`（`capabilities/default.json` 里的 `core:default` 已包含）。

### 12.1 本机已安装检测（`detect_installed`，`src-tauri/src/detect.rs`）

- 输入：`ids?: string[]`（省略或空数组 = `apps/index.json` 里的全部 id；非法 id 直接返回 Err；
  重复 id 去重）。输出顺序与入参一致：`{ appId, installed, version, matchedName, method }`。
- `method` 取值：`registry` | `winget` | `path` | `none`（判定顺序即优先级，命中即返回；都没有则
  `installed=false, version=null, matchedName=null, method="none"`，不硬凑）。
- **数据源**（一次调用各扫一遍，供所有 app 复用）：
  1. **注册表 Uninstall 键**（`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`、
     `HKLM\SOFTWARE\WOW6432Node\...\Uninstall`、`HKCU\SOFTWARE\...\Uninstall`、
     `HKCU\SOFTWARE\WOW6432Node\...\Uninstall`）：枚举子键，读 `DisplayName` / `DisplayVersion` /
     `Publisher`（`REG_SZ` / `REG_EXPAND_SZ`，UTF-16）。用 `windows-sys` 的 `RegOpenKeyExW` /
     `RegEnumKeyExW` / `RegQueryValueExW`，不额外起进程。非 Windows 平台返回空列表。
  2. **`winget list --disable-interactivity --accept-source-agreements`**（只有清单里存在 `wingetId`
     时才跑；`CREATE_NO_WINDOW`，stdout 重定向到临时文件（不用管道，避免缓冲区写满或孙进程握着写端导致
     读线程卡死），轮询 `try_wait`，25 秒超时 `kill()+wait()`，结束后删除临时文件）：
     - **只有正常退出才使用输出**；超时/被杀/为空一律当作没有 winget（返回 `None`，回退注册表+路径），
       不拿半张表下 `installed=false` 的结论；
     - 解析：逐行按「2 个及以上连续空白」切列，要求 **Id 列**（不区分大小写）与 `wingetId` 全等，
       或与截断的 Id 列（`前缀...` / `前缀…`，前缀 ≥6 字符且 `wingetId` 以它开头）匹配，版本取紧随
       Id 列后的那一列里第一个数字开头的 token。这样 `Git.Git` 不会误命中 `Git.Git.Extras`，
       Name 列出现同样文字也不会当 Id；
     - `wingetId` 取 app 的 `wingetId`，为空时回退 `latest.resolver.wingetId`；
     - 同进程缓存 5 分钟：**全量检测**（`ids` 省略/空，启动与用户点「重新检测」）强制重跑；
       **子集刷新**（`ids` 非空，如安装完成后只重查那几个 app）优先用缓存，避免每次再等 ~12 秒。
  3. **常见安装路径**：`detect.exePaths` 逐条展开 `%ProgramFiles%` / `%ProgramFiles(x86)%` /
     `%LOCALAPPDATA%` / `%APPDATA%` 等环境变量（未知变量 → 跳过该条，不当地址字面量），
     路径存在即 `installed=true`（`version=null`，`matchedName`=展开后的路径）。
- **匹配规则**（`DetectRule`，见 `apps/<id>.json`）：
  - `displayNamePatterns`：对注册表 `DisplayName` 做不区分大小写的**子串**匹配（OR 关系）；
  - `publisher`：可选，对 `Publisher` 做不区分大小写的子串匹配，填了就必须同时命中（例如 QQ 的
    「QQ」+「腾讯」避免命中 QQ 音乐）；空数组/缺字段 = 不用注册表匹配；
  - `exePaths`：见上。
- 命令实现：`#[tauri::command] async fn detect_installed(ids: Option<Vec<String>>)` 用
  `tokio::task::spawn_blocking` 包同步扫描（注册表 + 子进程），不阻塞 Tauri 异步运行时。
- 测试（不联网、不依赖本机装了哪些软件）：`expand_env_with` 环境变量展开、`match_registry` 大小写/
  publisher 过滤/无 pattern 不命中/优先带版本、`parse_winget_version` 大小写/截断省略号/无版本尾/
  列全等（`Git.Git` 不命中 `Git.Git.Extras`，Name 列同名不命中）、`split_winget_columns` 单空格名称、
  `detect_with` 三级优先级与全不命中，共 12 个；另有两个「冒烟」测试会读本机真实数据源（注册表 + winget +
  路径）：`detect_installed_smoke_real_sources`（34 条结构自洽 + 指定 id + 非法 id 报错）与
  `registry_coverage_smoke_with_embedded_rules`（打印内置 34 个规则的注册表命中情况，仅人工核对用）。
- 旧缓存迁移：`catalog::load_app` 读到老版本缓存（缺 `summary`/`recommendation`/`recommendReason`/`detect`）
  时用内置清单**只补空字段**（`fill_missing_ui_fields`），已有内容不覆盖；等下一次 `refresh_catalog` 拉到
  远端新文件后自然走缓存新值。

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

**2027-01-01 补完（resolver 三种 kind + 自身更新「替换自身 + 重启」）**：

- `cargo test`（C: 盘剩余空间 <1GB，所以用 `CARGO_TARGET_DIR=F:\freshpc-core2-target`）：**54 passed, 0 failed, 6 ignored**。新增单测：`vendor_api` JSON 解析、`scrape_page` 用各 app 真实 `resolver.match` 匹配、winget 版本目录/多架构 installer.yaml 解析、三种 kind 的 `supported`/兜底、`selfupdate` 的 PE 校验 / `swap_in_new_exe` 成功与回滚 / 更新文件挑选 / helper 锁 / 参数解析。
- `cargo test live_ -- --ignored --nocapture --test-threads=1`：**6 passed**。新增 `live_resolve_vendor_scrape_winget`：
  - sunlogin：`version=16.8.0.34767`，`resolver-vendor_api` priority 0 = `https://dw.oray.com/sl/windows/AweSun_16.8.0.34767_x64.exe`（官方 API 现在返回 `dw.oray.com` 域名），另有清单 sources 兜底；
  - radmin-vpn `2.1.4952.2` / pdfgear `3.0.2` / audiorelay `0.27.5` / nvidia-app `11.0.9.603`：`scrape_page` 页面匹配成功（`note=None`）；
  - epic-games：`winget_manifest` 读到最新版本目录 `1.3.210.0` 的 `InstallerUrl`（`EpicInstaller-20.3.3.msi`），`note=None`。
- `npm run tauri build`：**exit 0**，产物 `F:\freshpc-core2-target\release\freshpc.exe`，**3,559,424 字节（3.39 MB）**（比上轮 +0.14MB：`regex-lite` + 新逻辑）。构建用 `CARGO_TARGET_DIR` 指到 F: 盘，`src-tauri/target` 没占 C: 盘。
- 自身更新「替换自身 + 重启」端到端手工验证（debug 构建的 exe 走 `--freshpc-apply-update <pid> <target> <source>`，路径用带中文/空格的 `F:\freshpc-e2e\测试 目录\FreshPC 旧版 空格.exe`）：
  - 成功路径：旧进程（占位 ping）退出后 target 被替换成新 exe（sha256 一致）、`.old`/`.new` 无残留、helper 退出码 0、新 exe 被重新拉起（随后手动结束进程）、`apply.lock` 自动清理；
  - 回滚路径：预置 `<target>.new` 目录让复制失败 → target 恢复成旧文件内容、helper 退出码 5、`apply.log` 写明「已回滚到旧版本」。
  - 未验证：`apply_self_update` Tauri 命令（invoke + 0.6s 后退出）在真实 UI 里的调用（前端还没做）；跨「旧版本没有 helper 逻辑」的历史版本升级。
- 独立 reviewer 子代理审查后补的加固：`apply_self_update` 进程内互斥 + 助手 `apply.lock` 文件锁（防并发替换/多实例）、只允许 `cache\updates\` 下的文件（拒绝任意 exe 当助手/覆盖自身）、`OpenProcess` 失败区分「pid 不存在」与其它错误（不再误判已退出）、替换重试窗口 4s→10s、winget installer.yaml 按块解析并优先 `x64`（URL 与 SHA256 同块）、`pick_latest_update_exe` 优先含 `FreshPC` 的文件名。

**2027-01-01 补：exe 内嵌真实构建版本（修掉「永远有更新」）**

- 做法：`selfupdate.rs::current_version()` 用 `option_env!("FRESHPC_BUILD_VERSION")`（未设/空则回退 `env!("CARGO_PKG_VERSION")`）；`check_self_update()` 的 `current` 和自更新 `User-Agent` 改用它；`build.rs` 校验该环境变量格式（`X.Y.Z` 或 `X.Y.Z.N`）并 `rerun-if-env-changed`；CI 把「算版本 / tag」挪到 build 之前，build 步骤注入 `FRESHPC_BUILD_VERSION=<version>`，打包步骤校验 exe 字节里内嵌了 `version`。`Cargo.toml` / `tauri.conf.json` 仍是 `0.1.0`。
- `cargo test`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`，未设 `FRESHPC_BUILD_VERSION`）：**56 passed, 0 failed, 6 ignored**（exit 0）。新增 `selfupdate::tests::version_comparison_four_segments`、`selfupdate::tests::current_version_matches_build_env_or_cargo_pkg_version`。
- `FRESHPC_BUILD_VERSION=0.1.0.7 cargo test selfupdate::`：**14 passed, 0 failed**（exit 0），`current_version()` 断言等于 `0.1.0.7`；`0.1.0.7` 自检同版 `updateAvailable=false`、`0.1.0.8` 才算更新。
- `FRESHPC_BUILD_VERSION=abc cargo check`：exit 101，build.rs 报 `FRESHPC_BUILD_VERSION 'abc' 非法`（CI 传错值会直接构建失败）。
- 未验证：CI 真跑一次（`tauri build` 在 runner 上把注入值编译进 release exe、打包步骤 `Contains(version)` 校验）——需 workflow 进 main 后看 Actions。

**2027-01-01 补：aria2 风格多线程分段下载引擎（`download.rs`）**

- 设计见 §9：探测（`Range: bytes=0-0`）→ 切分（`downloadConnections` 默认 16 / 上限 32 / 每段最小 1MB）→ 每段一条独立 Range GET 并发写同一预分配 `.part` 的不同偏移 → 段内失败从已写偏移续传重试 3 次 → 用尽则把剩余部分重新切两半（最多 3 层，剩余 <256KB 放弃）→ 任一连接收到 `200` 整体回落单连接；低速窗口（总速度）与进度事件语义不变。
- `settings.json` 新增 `downloadConnections`（默认 16，clamp `1..=32`；`1` = 单连接）。未改 `mirrors.json`（它是远端可热更新配置，仓库外的文件不在本轮改动范围）；`DownloadResult` 新增 `mode` / `connections` / `segments` 三个字段（进度事件字段未变）。
- `cargo test`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`）：**70 passed, 0 failed, 7 ignored**（exit 0）。新增单测 14 个：`clamp_connections_bounds`、`plan_segments_none_for_small_or_single_connection`、`plan_segments_respects_min_split_size_and_connection_cap`、`plan_segments_cover_all_bytes_exactly_once`、`parse_content_range_total_cases`、`parse_content_range_full`、`content_range_validation_rejects_misaligned_or_unknown_ranges`、`decide_plan_segmented_vs_single_fallback`、`range_status_actions_cover_retry_fallback_and_fail`、`retry_backoff_counts_exact_attempt_budget`、`scheduler_resplits_failed_segment_and_still_covers_all_bytes`、`scheduler_gives_up_when_remainder_small_or_depth_exhausted`、`scheduler_depth_two_failure_splits_again_until_depth_limit`；`settings::tests::invalid_download_connections_only_resets_that_field` + 补了 `downloadConnections` 缺省/显式解析。
- live（联网）：`cargo test live_download_steam -- --ignored --nocapture --test-threads=1` → **2 passed**（exit 0，加 Content-Range 校验后的最终版本也重跑过）：
  - `live_download_steam_multithread_matches_single`：SteamSetup.exe 2,380,800 字节，`mode=segmented connections=2 segments=2`（2.27MB 按 1MB 最小段切成 2 段），`sha256=7d365453…a12bcb` 与清单一致、`verified=Some(true)`，11.2s；强制单连接对照 `mode=single segments=0` 同 sha256 同大小、13.7s；两条路径结果逐字节一致。
  - `live_download_steam`（默认 settings 连接数）：两次运行里都是 `official-fastly` 在分段下载中总速度只有 42–47KB/s → 连续 2 个窗口后 `low_speed` 切源 → `official-akamai` 成功（说明分段路径的低速切源生效）。
- `npm run tauri build`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`，worktree 里 `npm install` 后）：**exit 0**，产物 `F:\freshpc-core2-target\release\freshpc.exe`，**3,623,424 字节（3.46 MB）**；上轮同 target 里是 3,559,424 字节（3.39 MB），**+64,000 字节（+1.8%）**，没有新增依赖（Cargo.toml / Cargo.lock 未改）。
- 独立 reviewer 子代理审查后按发现补的加固：① 每个 206 分段响应校验 `Content-Range` 起点/总大小（`content_range_matches`，不符就不写，防错位写入）；② 分段模式的低速窗口改为「收到第一个 body 字节后才开始计窗口」，避免慢建连/TTFB 被误判 `low_speed`（和单连接语义对齐）；③ `downloadConnections` 宽容反序列化：字段写坏只回退这个字段默认 16（数字超上限 clamp 32），不再让整份 `settings.json` 回退默认。
- 未验证 / 已知边界：真实服务器忽略 Range 返回 `200` 的回落路径只有单测（`decide_plan` / `range_status_action`）覆盖，没找到现成的 200-忽略-Range 公网源做 live 验证；真实网络里「段内重试 → 重新切分剩余」也只有单测（调度器单测覆盖覆盖完整性/放弃条件），live 中只观察到了低速切源；不做跨进程断点续传（失败即删 `.part`）；分段路径完成后多一遍顺序读盘算 sha256（见 §9 第 7 条，已知取舍）。

**2027-01-01 补：UI 改版（右侧详情页 + 底部「已勾选」固定区 + `detect_installed` 本机已安装检测）**

- 前端（`src/`，界面说明见 docs/ui.md）：
  - 新增 `src/detail.ts`：右侧程序详情页。主区域只放普通用户关心的 4 块（这是什么 = `summary`；要不要选 =
    `recommendation` 徽标 + `recommendReason`；版本/大小/官方来源/安装方式；本机是否已装 + 重装提示 +
    「重新检测」），所有技术字段（sources、sha256、resolver、silentArgs、mirror.strategy、backup、
    detect 线索、notes、ambiguities、`resolve_sources` 的候选源）收进默认折叠的
    `<details id="detail-advanced">`，重渲染时保留展开状态与滚动位置。
  - `src/main.ts`：左侧列表改为「checkbox = 勾选 / 点整行 = 选中并看详情」（`data-selected` 与
    `data-active` 两种高亮）；列表项显示「已安装 vX」徽标；底部固定区 `#install-dock` 合并了「待下载 chip」
    （已勾选未入队）与队列卡片；启动/目录刷新/安装完成后调用 `detect_installed`；「清除已完成」同时取消
    这些程序的勾选；`resolve_sources` 按 app 缓存（loading/ok/error），失败只在高级面板里显示。
  - `src/styles.css`：`.content` 改为不整页滚动（应用页：详情可滚动 + 底部固定停靠区；设置页自身滚动），
    新增详情页/折叠面板/停靠区/待下载 chip/已安装徽标样式与窄视口适配（`max-width: 980px`）。
  - `src/types.ts`：补 `AppDoc` / `DetectRule` / `DetectResult` / `SourceEntry` 等类型。
- 后端：
  - 新增 `src-tauri/src/detect.rs` + Tauri 命令 `detect_installed { ids? }`（见 §12.1）：注册表 Uninstall 键
    （HKLM/HKCU + WOW6432Node 的 DisplayName/DisplayVersion/Publisher）+ `winget list` 一次跑完解析 +
    `detect.exePaths` 常见路径（环境变量展开）。判定顺序 registry → winget → path，匹配不到就
    `installed=false`（不硬凑）。`spawn_blocking` 执行，winget 25s 超时并 `CREATE_NO_WINDOW`。
  - `catalog.rs`：`AppDoc` 新增 `summary` / `recommendation` / `recommendReason` / `detect`（都有 serde default，
    旧缓存/旧文件可直接反序列化）；把原来断言「14 个程序」的旧单测改成 34（main 上新增 20 个 app 后它本来
    就是红的），并新增「每个内置 app 都有非空 summary/recommendReason、合法 recommendation、至少一条检测
    线索」的完整性单测。`embedded_app_text` 改成 `pub(crate)` 供 detect 的冒烟测试用。
- `apps/*.json`（34 个，只新增字段、没有删改原有行：`git diff --numstat -- apps` = 34 files, +272 / -0）：
  每个新增 `summary`（1~3 句人话，不含 winget/CDN/sha256 等术语）、`recommendation`
  （recommended/optional/caution）、`recommendReason`、`detect { displayNamePatterns, publisher, exePaths }`。
- 验证：
  - `npm run build`（`tsc --noEmit && vite build`）：**exit 0**；`dist/index.html` 0.71 KB、
    `dist/assets/index-*.css` 33.05 KB（gzip 6.49 KB）、`dist/assets/index-*.js` 65.23 KB（gzip 20.41 KB）。
  - `cargo test`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`）：**86 passed, 0 failed, 7 ignored**（exit 0）。
    相比上轮（70 passed / 1 failed）：把断言「14 个 app」的旧单测改成 34（main 上本来就红），新增 15 个 ——
    detect 单测 12 个（环境变量展开、注册表子串/publisher 过滤/优先带版本/无 pattern 不命中、
    winget 输出解析含大小写/截断省略号/无版本尾/列全等不误命中 `Git.Git.Extras` 与 Name 列、
    `split_winget_columns`、三级优先级、未知环境变量跳过）+ 真实数据源冒烟 2 个
    （`detect_installed_smoke_real_sources`：34 条结构自洽/指定 id/非法 id 报错；
    `registry_coverage_smoke_with_embedded_rules`：打印内置 34 条规则在本机注册表的命中情况）+
    catalog 2 个（字段完整性、`fill_missing_ui_fields` 只补空不覆盖）。
  - 真实机器实测（本机，2027-01-01）：`detect_installed` 真实注册表 + `winget list` 命中 24 个已安装 app
    （win32 本机 `winget list` 单跑约 12s）；改用内置 34 条 detect 规则直接匹配本机注册表时 **33/34 命中**
    （唯一未命中 `dragonkms`，本机确实没装；修规则前 qq 因 Publisher 是中文「腾讯科技…」、opencode 因
    Publisher 是「OpenCode」而非「Anomaly」未命中，已改正）。
  - `npm run tauri build`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`）：**exit 0**，产物
    `F:\freshpc-core2-target\release\freshpc.exe`，**3,764,736 字节（3.59 MB）**（上轮 3,623,424 → +141,312
    字节，+3.9%；无新增依赖，Cargo.toml / Cargo.lock 未改）。
  - UI 实机验证（浏览器 + mock 后端，harness 在仓库外 `%TEMP%\freshpc-ui2-harness`）：深色 + 浅色截图检查
    了列表徽标、点行/点 checkbox 分离、Steam/DragonKMS 详情、高级折叠面板（8 个分段 + 4 个候选源）、
    待下载 chip、下载进度/安装中/完成/手动安装卡片、失败重试、清除已完成、设置页可滚动。详见 docs/ui.md §9。
  - 独立 reviewer 子代理审查后按发现修的：① `run_winget_list` 改 stdout 重定向临时文件 + 超时 kill（不再用
    reader 线程 join，避免孙进程握管道导致永久卡死），超时/被杀一律返回 None 不用半张表；② winget 匹配改为
    「按 2+ 空格切列 + Id 列全等/截断前缀」，避免 `Git.Git` 误命中 `Git.Git.Extras`，也去掉 lower() 偏移切片
    的潜在 panic；③ winget 输出 5 分钟会话缓存（子集刷新不重跑 12s 的 winget list；全量检测/重新检测仍强制
    刷新）；④ `QueueController.start` 先把这批条目 reset 成 queued 再 `onItemsChange`，修「同一 app 不清完成
    直接重装 → 完成后不再自动重检」；⑤ `load_app` 对旧缓存按字段补齐 `summary/recommendation/detect`；
    ⑥ `reloadCatalog` 时清理不在目录里的 `detectMap`/详情缓存；⑦ 待下载 chip 加 `role=button/tabindex/keydown`、
    `renderSidebar` 重建后恢复焦点；⑧ 文档耗时/措辞与实际一致。
- 未验证 / 已知限制：真实 exe 的端到端点击（`npm run tauri build` 产物只做编译验证，未在窗口里手点）；
  `get_app`/`resolve_sources` 在真实前端的表现依赖既有后端命令；winget 在慢机器上检测耗时较长（后台跑、
  有 loading）；`detect` 子串匹配在极端机器上可能误报（已配 publisher 过滤）；子集检测失败只 toast，
  旧徽标保留到下一次全量检测/重新检测。

**2027-01-02 补：自更新 UI 接 `apply_self_update` + Win10 缺 WebView2 处理 + 体积预算放宽**

- 自更新 UI（`src/settings-page.ts` / `src/main.ts` / `src/types.ts` / `docs/ui.md` §6.4）：下载完成后出现可点的「安装并重启」→ `apply_self_update { filePath }`；调用中/成功（「正在重启…」）/失败（红色错误）三态 + 按钮禁用联动；未新增后端命令/参数，沿用 `apply_self_update { filePath? }`；`selfupdate.rs` 里下载返回的 `todo` 文案改成面向用户的「点『安装并重启』…」（字段名保留）。
- Win10 缺 WebView2：新增 `src-tauri/src/webview2.rs`（+ `lib.rs` 导出 `prompt_if_missing_webview2()`、`main.rs` 在 `run()` 前调用），`Cargo.toml` 的 `windows-sys` 加 `Win32_UI_WindowsAndMessaging` feature；检测/弹框/模拟/单测见 §11.1。
- 体积预算：按主人要求放宽到 **exe 20MB 以内即可**，不再为体积抠（当前 3.59MB）。
- 验证（2027-01-02）：
  - `npm run build`（`tsc --noEmit && vite build`）：**exit 0**；`dist/index.html` 0.71 KB、`dist/assets/index-*.css` 33.05 KB（gzip 6.49 KB）、`dist/assets/index-*.js` 67.91 KB（gzip 20.96 KB）。
  - `cargo test`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`，`APPDATA` 指到临时空目录做隔离）：**91 passed, 0 failed, 7 ignored**（exit 0；上轮 86 + 本轮 webview2 5 个）。
    - 注：不隔离 `APPDATA` 直接跑时 `detect::tests::detect_installed_smoke_real_sources` 会失败（`res.len()=14 != 34`）——原因是本机 `%APPDATA%\FreshPC\catalog\index.json` 还是早先留下的 14 条旧缓存，`detect_installed` 走 `catalog::load_index()` 优先读缓存；与本轮改动无关，隔离 `APPDATA`（让内嵌 34 条生效）或清掉那份缓存即通过。
  - `npm run tauri build`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`）：**exit 0**，产物 `F:\freshpc-core2-target\release\freshpc.exe` **3,767,808 字节（3.59 MB）**（上轮 3,764,736 → +3,072 字节；20MB 预算内）。
  - 前端 UI 行为（mock 后端 + Edge headless CDP 自动点，harness 在仓库外 `%TEMP%\freshpc-ui2-harness`，本轮补了 `apply_self_update` mock：第一次抛错、第二次成功）：检查更新 → 下载更新后「安装并重启」由禁用变可点、下载按钮变「重新下载」；点第一次显示红色「安装更新失败：模拟失败…」且按钮恢复可点；点第二次显示「正在重启…」+ 调用参数 `filePath` 与下载结果一致，检查/下载/安装按钮全部禁用（脚本输出 `PASS=true`，exit 0）。
  - 模拟缺 WebView2（release exe，`FRESHPC_SIMULATE_NO_WEBVIEW2=1`）：进程停在 `MessageBoxW`（`FindWindow('#32770','FreshPC · 缺少 WebView2 运行时')` 命中，进程存活，确认弹框出现）；不带环境变量正常启动：进程存活、窗口标题 `FreshPC`（未弹框）。
- 未验证 / 已知限制：
  - `apply_self_update` 在真实窗口里点「安装并重启」的端到端（需要真的发布一个新 Release 并被旧 exe 下载、替换自身、重启）没做；替换阶段失败（`apply.log` 里记录、旧版本被重新拉起）时的 UI 提示也没做（UI 只显示调用阶段返回的错误）。
  - Win10 真缺 WebView2 的场景无法在本机（Win11 自带 `pv=159.0.4402.78`）复现：只验证了单测 + 环境变量模拟触发弹框；弹框里选「是」→ ShellExecute 打开微软下载页 → 实际安装 WebView2 的流程没实测。
  - 环境变量模拟路径在 release（windows 子系统、无控制台）下不会打印任何东西，只弹框；自动化/脚本里用它时要提前知道会阻塞等用户点消息框。

## 14. 已知 TODO / 留给下一轮

- ~~`resolver` 的 `vendor_api` / `scrape_page` / `winget_manifest`~~（已完成，见 §7）。剩余：
  - huorong 仍是 `redirect`（页面抓取未单独实现，rolling PHP 302 已够用）；
  - winget manifest 的版本目录列表在 GitHub API 限流时退回「清单观测版本目录」（不会自动拿到更新版本的目录）；做到完全自动可加 GitHub token 或解析 `github.com/.../tree/master` 页面；
  - scrape_page 对纯 JS 前端渲染的页面无效（需要直接给出链接的 SSR HTML，例如 nvidia 的页面）。
- ~~自身更新的「替换自身 + 重启」+ UI 接线~~（已完成：`apply_self_update` 见 §11，设置→关于「安装并重启」见 §11 / docs/ui.md §6.4）。剩余：
  - 更新替换只能在真实运行 + 已发布新 Release 的环境做端到端实测（单测覆盖 PE 校验 / 替换 / 回滚 / 参数解析，UI 走 mock 验证；未在 CI 里自动跑「替换自己」）；
  - 替换阶段失败的界面提示（"替换失败/已回滚" 只在 `cache\updates\apply.log` 里；旧版本会被助手重新拉起，UI 目前只显示 `apply_self_update` 调用阶段返回的错误）。
- ~~体积：略超 1–3MB 目标~~ —— 体积预算已放宽到 **exe 20MB 以内**（当前 3.59MB，已满足），不再为体积抠。
- zip 安装器（dragonkms）与未知静默参数安装器（huorong / opencode）的人工流程（UI 提示 + 打开文件位置）。
- 安装器静默参数逐个实测（docs/apps.md §4）。
- ~~前端 UI（Fluent 观感）~~（已完成：详情页 + 底部已勾选固定区 + 已安装检测，见 docs/ui.md / 本轮记录）。
- 本机已安装检测的后续：`winget list` 在部分机器上较慢（本机 12–35s），可考虑缓存到会话级或优先只用
  注册表 + 路径；`detect` 规则目前手写，后续可抽 winget manifest 的 DisplayName 自动补全；
  `detect_installed` 目前只做「是否已装 + 版本」，不做「是否有更新版本」比较。
- GitHub Actions CI（另一个 worker）。
- 镜像健康探测 / `lastProbe` 回写（mirrors.json 里预留字段）。
- ~~Win10 缺 WebView2 的提示/处理~~（已完成，见 §11.1；真缺环境 + 点「是」后的安装流程仍未实测）。
- Win10 真缺 WebView2 的环境验证（本机 Win11 自带，只有单测 + `FRESHPC_SIMULATE_NO_WEBVIEW2=1` 模拟）。
