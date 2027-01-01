# 前端 UI（Fluent / Windows 11「设置」风格）

> 更新日期：2027-01-01 · 对应 `src/`：vanilla TS + Vite，**零额外运行时依赖**（只有已有的 `@tauri-apps/api`）。
> 不引用任何外部 CDN 字体 / 图标，完全离线可用。

## 1. 文件结构

```
index.html            入口（color-scheme meta + 首屏底色，避免白闪）
src/main.ts           入口/编排：外壳（侧栏 + 导航）、应用页、事件监听、设置/自身更新状态
src/queue.ts          安装队列控制器：串行 resolve_sources → download_app → install_app，进度卡片
src/settings-page.ts  设置页视图：常规 / 列表与镜像 / 下载源 / 关于（自身更新）
src/dom.ts            极简 DOM helper、内联 SVG 图标、格式化（字节/速度/时间/日期）
src/types.ts          与 Rust 后端 serde 序列化一致的 TS 类型
src/styles.css        Fluent 视觉：设计变量（深浅色）、Mica 近似、卡片、开关、进度条、滚动条
```

构建产物（`npm run build`）：`dist/index.html` ≈ 0.7 KB、`dist/assets/*.css` ≈ 24 KB（gzip 5.2 KB）、
`dist/assets/*.js` ≈ 47 KB（gzip 14.9 KB），最终被内嵌进单文件 exe。

## 2. 界面结构

```
┌─────────────── 侧栏（Fluent NavigationView 风格，300px）───────────────┬──────────── 内容区 ────────────┐
│ 品牌（FreshPC · 新电脑快速装机）                                         │ 应用页：标题 + 「安装所选 (N)」 │
│ 导航：应用 / 设置（选中项左侧 3px 强调色竖条 + 圆角高亮）                 │   列表元信息 + 更新/失败横幅     │
│ 搜索框（名称 / id / winget / 安装器类型）                                │   安装队列卡片                   │
│ 程序列表：checkbox + 名称 + 简要信息（版本/滚动链接 · 安装器类型）         │ 设置页：常规 / 列表与镜像 /      │
│ 底部：程序数量 · 列表时间                                                │   下载源 / 关于（自身更新）      │
└────────────────────────────────────────────────────────────────────────┴──────────────────────────────┘
```

- 视觉：`Segoe UI Variable Text / Display`（缺失时退回 `Segoe UI` / 系统字体）、8px 圆角卡片、半透明
  卡片 + `backdrop-filter`、Mica 近似背景（多层径向渐变 + 线性渐变）、`prefers-color-scheme` 深浅色
  （浅色 `#0067c0` 强调色，深色 `#60cdff`）、`color-scheme: light dark` 让原生下拉框同步主题、
  细滚动条、焦点可见描边。
- 图标全部是 `dom.ts` 里 16×16 的内联 SVG（`stroke=currentColor`），无 icon font、无图片资源。
- 窄视口（`max-width: 980px`，含最小窗口 860px）下，页头按钮和设置块标题自动上下排，避免文字列被挤窄。
- 中文界面；应用名优先 `nameZh`，副标题显示英文名 / 版本 / 安装器类型，悬停 `title` 显示 id、
  wingetId、用户原话、镜像策略、解析方式。

## 3. 应用页与安装流程

1. 侧栏列表来自 `list_apps`（`CatalogList.apps`）。每项：checkbox + 名称 + 简要信息；搜索框实时过滤
   （`id / name / nameZh / userInput / wingetId / installerType / mirrorStrategy`）；选中项高亮 + 左侧强调条；
   导航「应用」上显示已选数量徽标。
2. 右上角主按钮「安装所选 (N)」（`#btn-install`）随选中数量更新；运行中禁用并显示 spinner +「正在安装…」。
   旁边「清空选择」在有待选时出现。
3. 点击安装后，对选中的每个 app（按列表顺序）**串行**执行：
   - `resolve_sources { id }` → 记录候选源数量、解析出的版本、`supported/note`（卡片副标题显示
     「候选源 N 个 · 版本 x · 安装器类型」）。
   - `download_app { id }` → 卡片进入「下载中」；监听 `download://progress` 更新：
     - `stage` → 文案：`probing` 测速选源中（不确定进度条）、`downloading` 进度百分比、
       `switching` 黄色警告 + message、`verifying` 校验、`done`、`error`；
     - 进度条宽度取 `percent`（没有则 `downloaded/total`）、`speedBps` 格式化速度、
       `downloaded/total` 字节、当前 `sourceId`（含 `@mirror` 变体原样显示）。
     - 下载由后端自动测速/切源；`switching` 时卡片变黄并显示切换说明。
   - `install_app { id }` → 卡片进入「安装中」（不确定进度条 + 提示可能弹 UAC）。
     - `status="installed"` → 绿色「已安装」，显示来源、文件名、大小、sha256 校验结果、尝试记录（多个源时）、
       退出码；
     - `status="manual"` → 黄色「需手动安装」，显示 `message` 与 `filePath`；
     - 其它 / `needs_download` / invoke 报错 → 红色「失败」。
   - 任何一步失败：卡片标红（红色左边条 + 边框底色 + 红色错误文案 + `data-tone="err"`），
     整批继续处理后面的 app；全部跑完后失败卡片出现「重试」按钮。
4. 重试：`retry(appId)` 单项重跑同一流程（`resolve_sources → download_app → install_app`），
   运行期间不允许并发重试/重装。
5. 队列标题右侧「清除已完成」在存在 `done/manual` 条目时出现，点后移除这些卡片；失败卡片保留以便重试。
6. 空队列显示引导卡片（说明勾选→安装→重试，以及设置页功能）。

## 4. 设置页

侧栏「设置」切换到设置页（`#page-settings`），分四个卡片区块：

### 4.1 常规
- **启动时自动更新列表**：Fluent ToggleSwitch（`role="switch"`、`aria-checked`）。
  点击 → `set_settings { settings: { ...settings, autoUpdateCatalog: !v } }`，写盘后用返回值回填
  （成功/失败都有 toast，失败回滚显示）。默认 `true`。

### 4.2 列表与镜像
- 显示当前列表元信息：`N 个程序 · 来源（内置默认/本地缓存）· 列表时间`。
- 状态行：
  - 启动后台刷新中（只读，不阻塞手动刷新）；
  - 手动刷新中（spinner）；
  - `RefreshResult` 成功：`列表已更新：更新数/总数 · 经 via · 耗时 · 索引时间`，有失败时变黄并列
    `id: error`，有 `keptCached` 时显示保留数量；
  - 失败：红色 `列表更新失败：…（继续使用本地缓存）`。
- 按钮 **刷新列表** → `refresh_catalog`（手动调用后直接把结果写入状态；后端启动刷新则走 `catalog://updated` /
  `catalog://update-failed` 事件）。
- 按钮 **刷新镜像** → `refresh_mirrors`；显示 `updated / rawCdnCount / prefixMirrorCount / via / updatedAt`，
  `error` 字段非空时按失败展示（保留现有配置）。
- 镜像列表（`get_mirrors`）：配置元信息（schema、更新时间、仓库、测速抽样/阈值/窗口/连续窗口数），
  `raw_cdns` 与 `prefix_mirrors` 两组按 `priority` 升序：启用圆点（停用置灰 + 「已停用」徽标）、id、kind、
  优先级、`urlTemplate`（等宽字体）、note；底部显示 GitLab 兜底状态与说明。

### 4.3 下载源（每个 app 手动选源）
- 列出 `list_apps` 的每个程序：名称、`id · 安装器 · 观测版本 · 解析方式 · 镜像策略`、当前状态药丸
  （「自动（测速选源）」或「手动：<候选 id>」）、「选择下载源 / 收起」按钮。
- 展开时调用 `resolve_sources { id }`（带缓存 + loading + 失败重试 +「重新解析」按钮），显示：
  - `解析方式 <resolverKind>（未实现自动解析时注明用清单兜底）· 版本 · 候选源 N 个` 与 `note`；
  - 下拉选择：`自动（测速选择最快的源）` + 每个候选（`id`，镜像变体带「（镜像）」和 `@mirror` 后缀，
    按 `priority` 升序）；若当前 `pinnedSources[appId]` 不在本次候选中，会额外保留一项标注
    「当前设置，不在本次候选中」；
  - 候选明细列表（可滚动）：`id`、徽标（直连/镜像、kind、是否有 sha256）、优先级、完整 URL、host、大小、
    镜像 id；当前固定项高亮描边；manual 应用显示「没有可用的候选下载源」+ 后端 note；
  - 选择变更 → `set_settings { settings: { ..., pinnedSources } }`（选自动时删除该 app 的 key），
    成功后更新药丸、候选高亮并 toast；
  - 区块右上角「全部恢复自动」：清空 `pinnedSources`（有固定项时才显示）。

### 4.4 关于（FreshPC 自身更新）
- 「检查更新」→ `check_self_update`；显示：当前版本、最新版本、状态徽标（未检查 / 检查中 / 有新版本 /
  已是最新 / 检查失败）、release 名称/发布时间、release URL（文本展示，可选中复制）、检查来源
  `checkedVia`、release notes、资产列表、`errors[]`（黄色「回退记录」）。
- 「下载更新」按钮 + 资产下拉（`assets.length > 1` 时显示，默认优先名字含 FreshPC 的 `.exe`）；
  条件不满足时禁用并在 `title` 说明原因（未检查 / 已是最新 / 没有资产）。
  调用 `download_self_update { asset }`，监听 `selfupdate://progress` 显示进度条/阶段/速度/已下载字节/消息。
  完成后显示结果面板：资产名、大小、`当前 → 最新`、sha256 校验结果（`verified` 为 `null` 注明 release
  未提供摘要）、`filePath`，以及 `todo` 说明（**替换自身仍是后端 TODO，UI 明确提示「只下载到缓存目录」**）。
  失败显示红色错误行。

## 5. 启动刷新与事件

- 启动时的后台刷新由 Rust 端 `setup` 钩子完成（先 `refresh_mirrors` 再 `refresh_catalog`，等价于
  `startup_refresh` 的逻辑）。**前端不重复调用 `startup_refresh`**，只在 `boot()` 一开始先注册监听：
  - `mirrors://updated` → 更新镜像状态，必要时重新 `get_mirrors` 并重绘列表；
  - `catalog://updated` → 记录 `RefreshResult`、重新 `list_apps`、刷新侧栏/设置页/横幅；
  - `catalog://update-failed` → 红色横幅 + toast，保留本地缓存。
- `autoUpdateCatalog=true` 时界面在启动阶段显示「正在后台更新程序列表与镜像配置…」的 pending 横幅；
  收到事件即收起；若 30 秒仍无事件则自动收起（避免后端未触发时一直转圈）。
- 其余事件：`download://progress`（队列）、`selfupdate://progress`（自身更新）。
- 所有 `listen` 均在加载数据前注册，避免错过启动早期的 `mirrors://updated`。

## 6. 与后端命令 / 事件的对应

| UI 动作 | 命令 / 事件 |
|---|---|
| 启动 | `get_settings`、`list_apps`、`get_mirrors`、`listen` 四个事件 |
| 勾选安装 / 重试 | `resolve_sources` → `download_app`（`download://progress`）→ `install_app` |
| 设置开关 / 固定源 / 恢复自动 | `set_settings`（用返回值回填） |
| 刷新列表 | `refresh_catalog`（事件 `catalog://updated` / `catalog://update-failed`） |
| 刷新镜像 | `refresh_mirrors`（事件 `mirrors://updated`） |
| 设置页候选源 | `resolve_sources` |
| 检查 / 下载自身更新 | `check_self_update`、`download_self_update`（`selfupdate://progress`） |
| 镜像列表 | `get_mirrors` |

## 7. 验证

1. `npm ci`（exit 0）。既无新增依赖，`package.json` / `package-lock.json` 未改动。
2. `npm run build`（`tsc --noEmit && vite build`，exit 0）：`dist/index.html` 0.70 KB、
   `dist/assets/index-*.css` 24.13 KB（gzip 5.18 KB）、`dist/assets/index-*.js` 47.13 KB（gzip 14.87 KB）。
3. `npm run tauri build`（exit 0，先跑 beforeBuildCommand 的 `npm run build`，再 release 编译）→
   单文件 exe **3,430,400 字节（3.27 MB）**，比上一轮（3,411,968 字节）只增加约 18 KB。
   - 本轮直接用默认 `src-tauri/target` 时 C 盘只剩 0.6 GB，cargo 报 `no space on device (os error 112)`；
     于是把 `CARGO_TARGET_DIR` 指到 F 盘（`F:\cargo-target-freshpc-ui`），重跑 exit 0，产物在
     `F:\cargo-target-freshpc-ui\release\freshpc.exe`。仓库里的源码/配置没有为此做任何改动，
     `src-tauri/**` 未改。
4. **UI 实机验证（浏览器 + mock 后端）**：在仓库外（`%TEMP%\freshpc-ui-harness`）用一个
   `window.__TAURI_INTERNALS__` mock（模拟 `list_apps`/`resolve_sources`/`download_app`/`install_app`/
   `set_settings`/`refresh_*`/`check_self_update`/`download_self_update` 及五个事件）加载真实 `dist/`
   产物，通过 Orca 内置浏览器在深色 & 浅色（去掉 `prefers-color-scheme: dark` 的临时副本）主题下截图检查：
   - 侧栏应用列表、选中高亮、计数徽标、搜索过滤（steam → 1 条）；
   - 安装队列：探测/下载进度（百分比、速度、来源、字节数）、`switching` 黄色提示、完成绿色卡片、
     失败红色卡片 + 重试按钮、重试成功后变绿、zip/manual 黄色卡片与文件路径、清除已完成；
   - 设置页：开关落盘回填、Steam 候选源列表 + 固定 `official-fastly`（药丸/高亮/下拉同步）、
     DragonKMS 无候选源提示、`刷新镜像`/`刷新列表` 结果状态行、镜像列表与停用项、
     `检查更新` 结果 / 下载进度 / 已下载结果 + TODO 说明。
   - 说明：此验证覆盖前端逻辑与 Fluent 视觉，不替代 `npm run tauri build` 后对真实后端的端到端点击；
     真实后端的下载/安装/自身更新未在本轮窗口里手动跑（后端行为见 docs/dev.md §13 记录）。

## 8. 已知限制 / 留待后续

- 自身更新只到「下载到缓存目录」（后端 TODO），UI 已明确说明；未提供「打开文件位置」按钮（没有
  opener 插件/权限，纯前端无法安全打开资源管理器）。
- release URL 只显示为可选文本，不在 WebView 里打开外链。
- 安装队列里每个 app 在开始时会多调一次 `resolve_sources` 仅用于显示候选数量/版本（后端 `download_app`
  内部会再解析一次）；若在意额外解析请求，后续可把候选数量改为按需显示。
- 未使用 `probe_sources`（测速由 `download_app` 内部完成）；设置页只列出候选源，不显示实时测速结果。
- 前端不显示后端日志/网络错误细节（只显示后端返回的错误字符串）。
- 窗口标题栏仍是系统默认标题栏（未引入自定义 titlebar / 拖拽区域）；Mica 为 CSS 近似，不是系统
  `DWMWA_SYSTEMBACKDROP_TYPE` 真 Mica（需要改 `src-tauri`，不在本轮范围）。
- zip / 未知静默参数安装器的人工流程：目前只展示 `InstallResult.message` 与 `filePath`。
