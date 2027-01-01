# 前端 UI（Fluent / Windows 11「设置」风格）

> 更新日期：2027-01-02 · 对应 `src/`：vanilla TS + Vite，**零额外运行时依赖**（只有已有的 `@tauri-apps/api`）。
> 不引用任何外部 CDN 字体 / 图标，完全离线可用。

## 1. 文件结构

```
index.html            入口（color-scheme meta + 首屏底色，避免白闪）
src/main.ts           入口/编排：外壳（侧栏 + 导航）、程序列表、详情页状态与数据加载、
                      底部「已勾选与安装进度」区、事件监听、设置/自身更新状态
src/detail.ts         右侧程序详情页：面向普通用户的主区域（这是什么 / 要不要选 / 大小版本来源 /
                      本机是否已装）+ 默认折叠的「高级信息 / 技术细节」
src/queue.ts          安装队列控制器：串行 resolve_sources → download_app → install_app，
                      进度卡片（渲染在底部固定区里）
src/settings-page.ts  设置页视图：常规 / 列表与镜像 / 下载源 / 关于（自身更新）
src/dom.ts            极简 DOM helper、内联 SVG 图标、格式化（字节/速度/时间/日期）
src/types.ts          与 Rust 后端 serde 序列化一致的 TS 类型（含 AppDoc / DetectResult / DetectRule）
src/styles.css        Fluent 视觉：设计变量（深浅色）、Mica 近似、卡片、开关、进度条、
                      详情页、底部停靠区、滚动条
```

构建产物（`npm run build`）：`dist/index.html` ≈ 0.71 KB、`dist/assets/*.css` ≈ 33.05 KB（gzip 6.49 KB）、
`dist/assets/*.js` ≈ 67.91 KB（gzip 20.96 KB），最终被内嵌进单文件 exe。

## 2. 界面结构

```
┌────────── 侧栏（Fluent NavigationView 风格，300px）──────────┬──────────────── 内容区 ─────────────────┐
│ 品牌（FreshPC · 新电脑快速装机）                               │ 应用页：页头（标题 + 清空选择 / 安装所选(N)）│
│ 导航：应用 / 设置（选中项左侧 3px 强调色竖条 + 圆角高亮）       │   列表元信息 + 更新/失败横幅                │
│ 搜索框（名称 / id / winget / 安装器类型）                      │   ┌ 程序详情页（可滚动，默认占位提示）      │
│ 程序列表：checkbox + 名称（+「已安装 vX」徽标）+ 简要信息       │   │  「这是什么」「要不要选」「版本、大小和    │
│   点 checkbox = 勾选；点整行 = 选中并在右侧看详情             │   │    来源」「本机是否已装」                │
│   自定义「已安装 vX」绿色徽标（来自 detect_installed）         │   │  ▸ 高级信息 / 技术细节（默认折叠）       │
│ 底部：程序数量 · 列表时间 · 已安装 N/M 个                      │   └────────────────────────────────────── │
│                                                              │   底部固定区「已勾选与安装进度」：         │
│                                                              │     待下载 chips + 队列卡片（进度/重试）   │
└──────────────────────────────────────────────────────────────┴──────────────────────────────────────────┘
```

- 视觉：`Segoe UI Variable Text / Display`（缺失时退回 `Segoe UI` / 系统字体）、8px 圆角卡片、半透明
  卡片 + `backdrop-filter`、Mica 近似背景（多层径向渐变 + 线性渐变）、`prefers-color-scheme` 深浅色
  （浅色 `#0067c0` 强调色，深色 `#60cdff`）、`color-scheme: light dark` 让原生下拉框同步主题、
  细滚动条、焦点可见描边。
- 图标全部是 `dom.ts` 里 16×16 的内联 SVG（`stroke=currentColor`），无 icon font、无图片资源。
- 应用页是「上：详情（可滚动）+ 下：固定停靠区」的两段布局（`.content` 不再整体滚动；设置页自己滚动）。
- 窄视口（`max-width: 980px`，含窗口最小宽度 860）下，页头按钮/详情页头部自动上下排；底部停靠区
  最大高度放宽到 `44vh`。
- 中文界面；列表副标题显示英文名 / 版本 / 安装器类型，悬停 `title` 显示 id、wingetId、用户原话、
  镜像策略、解析方式、本机检测结果。

## 3. 侧栏程序列表与右侧程序详情页

### 3.1 侧栏列表（`list_apps`）

- 每项：checkbox + 名称（可带「已安装 vX」绿色徽标）+ 简要信息；搜索框实时过滤
  （`id / name / nameZh / userInput / wingetId / installerType / mirrorStrategy`）。
- **点 checkbox = 勾选**（不改右侧详情）；**点整行（或聚焦后 Enter/空格）= 选中并在右侧看详情**；
  两者独立高亮：
  - 勾选：`data-selected="true"` → 强调色淡底 + 左侧 3px 竖条；
  - 查看中：`data-active="true"` → `--layer-hover` 底 + 强调色描边；
  - 同时选中+勾选：淡强化渐变底。
- 「已安装 vX」徽标来自 `detect_installed` 的结果（见 §4）：装了就显示（版本未知时只显示「已安装」），
  悬停 `title` 有版本 / 匹配名 / 「仍可勾选重装」提示。已安装的程序**仍可正常勾选**。
- 导航「应用」上显示已勾选数量徽标；侧栏底部显示 `N 个程序 · 列表时间` 与 `已安装 M / N 个`
  （检测中显示「正在检测本机已安装…」，失败显示「本机已安装检测失败」）。

### 3.2 详情页（`get_app` + `resolve_sources` + `detect_installed`）

点击左侧某一行 → 右侧上半区显示该程序的详情（`get_app { id }` 读 `AppDoc`，结果按 id 缓存；
目录刷新时清空缓存）。**主区域面向普通用户，只放 4 块**（都在 `.detail-cards` 里）：

1. **这是什么**：`summary`（apps/<id>.json 里新加的人话简介；缺失时退回 notes 第一段）——
   不限制一句话，普通用户能看懂即可，不写技术细节。
2. **要不要选**：`recommendation` 徽标 —— `recommended` →「推荐」（绿）、`optional` →「可选」（强调色）、
   `caution` →「谨慎」（黄）+ 一句 `recommendReason`。
3. **版本、大小和来源**：4 个事实小卡片
   - 大概多大：清单 `sources[].sizeBytes`（按 `priority` 取第一个有值的；启用优先）→「约 X MB」；
   - 当前版本：`resolve_sources.version`（已解析到就用）否则 `latest.observedVersion` + 观测日期 / 滚动链接说明；
   - 从哪下载：`officialSite` / `downloadPage` 的域名 + 完整 URL（可选中的小字文本，不在 WebView 里打开外链）；
   - 安装方式：`installerLabel(installer.type)` +「勾选后自动静默安装 / 可能需要手动点几下」。
4. **本机是否已装**：来自 `detect_installed` 的结果（详见 §4）
   - 已安装：绿「已安装」+ `版本 vX`（或「已安装（版本未知）」）+ 检测方式/匹配名 + 黄色提示
     「本机已经安装了这个程序。仍然可以勾选它重新安装或升级（可能会覆盖当前版本）；不想动它就别勾选。」；
   - 未检测到：灰「未检测到」+ 说明；
   - 检测中：spinner +「正在检查本机是否已安装…」；失败：红色状态行（可重试）；「重新检测」按钮。
- 头部：大标题（中文名）、英文名副标题、建议徽标、已安装徽标、`id: <id>`、厂商，以及一个
  「勾选并加入安装列表 / 已勾选 · 点击取消」按钮（等价于左侧 checkbox）。
- **高级信息 / 技术细节**（`<details id="detail-advanced">`，**默认折叠**；展开状态在重新渲染时保留）：
  - 基本信息：name / nameZh / id / vendor / wingetId / msstoreId / userInput / officialSite /
    downloadPage / localVersion / observedVersion / observedAt / rollingUrl；
  - 已安装检测线索：`detect.displayNamePatterns`、`detect.publisher`、`detect.exePaths` + 本次命中项；
  - 解析（resolver）：`kind`、`howToResolve`、resolver 的 url/assetPattern/finalUrl/jsonField/
    versionField/match/wingetId，以及 `resolve_sources` 的结果（解析到的版本、supported、note、
    **候选源列表**：id / kind / 镜像徽标 / priority / 完整 URL / size / sha256）+「重新解析」按钮；
  - 安装器：`installer.type`（含中文标签）、`silentArgs`、`silentArgsVerified`；
  - 镜像与备份：`mirror.strategy`（含标签）、`ghProxyApplicable`、`mirror.note`、
    `backup.required / why / targets`；
  - 清单下载源 `sources[]`（按 priority 排序）：id、kind、停用/版本化徽标、priority、url/template、
    sha256、sizeBytes；
  - `notes`（保留换行）与 `ambiguities` 列表。
- 选中程序时在后台调用 `resolve_sources { id }`（按 id 缓存 loading/ok/error；失败不阻塞主区域，
  只在高级面板里显示并给「重新解析」）；结果回来时重渲染详情但保留滚动位置与折叠状态。
- 还没有选中任何程序时，详情区显示占位卡片（说明「点左侧看详情 / 勾选复选框加入下方安装列表」+
  当前本机检测状态与「重新检测本机已安装」按钮）。

## 4. 本机已安装检测（`detect_installed`）

- 后端命令 `detect_installed { ids?: string[] }` → `DetectResult[] { appId, installed, version?,
  matchedName?, method }`；`ids` 省略时检测整个清单，返回顺序与入参一致（见 docs/dev.md §12）。
  `method`：`registry` / `winget` / `path` / `none`（判定顺序：注册表 → winget → 常见路径；
  匹配不到就 `installed=false`，不硬凑）。
- 检测来源：
  1. 注册表 Uninstall 键（HKLM、HKLM\WOW6432Node、HKCU、HKCU\WOW6432Node）的
     DisplayName / DisplayVersion / Publisher；
  2. `winget list --disable-interactivity --accept-source-agreements`（一次跑完解析；没有 winget/
     超时/无输出则跳过）；
  3. `apps/<id>.json` 的 `detect.exePaths`（支持 `%ProgramFiles%` 等环境变量展开，文件存在即算已装）。
- `apps/<id>.json` 新增的检测线索字段：`detect: { displayNamePatterns: string[]（DisplayName 子串，OR）,
  publisher?: string（Publisher 子串，填了就要求同时命中）, exePaths?: string[] }`；
  wingetId（app 的 `wingetId` 或 `latest.resolver.wingetId`）也用来匹配 `winget list`。
  34 个程序都补了 `displayNamePatterns`（有 wingetId 的也补）。
- UI 行为：
  - 启动、目录刷新后自动检测整个清单（后台跑，不阻塞界面；`winget list` 本机实测约 12 秒、子进程上限
    25 秒，超时/被杀时不信任半张表、直接退回注册表+路径，所以有 loading 状态并允许在运行中排队下一次检测）；
  - 安装队列某条目 `status=done` 后，自动对那几个 appIds 重新检测一次，让徽标/详情立刻变「已安装」
    （这种子集刷新不翻 loading 状态、复用 5 分钟内的 winget 输出缓存，不重跑 `winget list`）；
  - 详情页「重新检测」与占位卡片上的按钮 → `detect_installed {}`（全量）。
  - 左侧列表「已安装 vX」徽标、详情页「本机是否已装」块、侧栏底部 `已安装 M / N 个` 都来自
    这一份 `Map<appId, DetectResult>`。

## 5. 底部固定区「已勾选与安装进度」与安装流程

底部固定区（`#install-dock`，`.dock`，`max-height: 38vh`，内部可滚动）替代了原来的「安装队列卡片」列表：

- 头部：图标 +「已勾选与安装进度」+ `已勾选 N · 队列 M` +（有 `done/manual` 时）「清除已完成」。
- **待下载**（已勾选但还不在队列里的程序）：一排圆角 chip（`#dock-pending`），每个显示程序名、
  「待下载」、以及 `×` 取消勾选按钮；点 chip 本身 = 选中并看详情。勾选/取消勾选实时同步。
  点「安装所选 (N)」后，这些 chip 会变成队列卡片。
- **队列卡片**（`QueueController`，渲染为 `repeat(auto-fill, minmax(320px, 1fr))` 网格）：
  - 串行执行 `resolve_sources` → `download_app`（监听 `download://progress`）→ `install_app`；
  - 状态：`queued` 等待中 / `resolving` 解析下载源 / `downloading` 下载中 / `installing` 安装中 /
    `done` 已安装（绿）/ `manual` 需手动安装（黄）/ `error` 失败（红）；
  - 下载阶段：`probing`（不确定进度条）、`downloading`（百分比 + 速度 + 已下载/总量 + 当前 sourceId）、
    `switching`（黄色警告 + message）、`verifying`、`done`、`error`；进度条宽度取 `percent`
    （没有则 `downloaded/total`）；`@mirror` 变体原样显示；
  - 安装中：不确定进度条 +「静默安装中…（提权时可能弹出 UAC 确认）」；`installed` 显示安装器类型、
    退出码、文件名/大小/来源/sha256 校验结果、尝试记录；`manual` 显示 `message` 与 `filePath`；
  - 失败：红色卡片 + 错误文本 +「重试」按钮（`retry(appId)` 单项重跑同一流程；运行中不并发）；
  - 其它队列语义不变：整批失败继续处理后面的 app；全部跑完后失败卡片才出现重试；
    「清除已完成」移除 `done/manual` 卡片并**同时取消这些程序的勾选**（否则它们会立刻以「待下载」
    重新出现在停靠区）；失败卡片保留以便重试。
- 没有任何勾选、队列也为空时，停靠区显示一行引导文案（勾选 → 安装 → 这里看进度/重试）。
- 顶部「安装所选 (N)」随勾选数量更新；运行中禁用并显示 spinner +「正在安装…」；「清空选择」在有勾选时出现。
  这两个按钮与 `queue.running` 的关系保持原样。

## 6. 设置页

侧栏「设置」切换到设置页（`#page-settings`，自身滚动），分四个卡片区块：

### 6.1 常规
- **启动时自动更新列表**：Fluent ToggleSwitch（`role="switch"`、`aria-checked`）。
  点击 → `set_settings { settings: { ...settings, autoUpdateCatalog: !v } }`，写盘后用返回值回填
  （成功/失败都有 toast，失败回滚显示）。默认 `true`。

### 6.2 列表与镜像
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

### 6.3 下载源（每个 app 手动选源）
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

### 6.4 关于（FreshPC 自身更新）
- 「检查更新」→ `check_self_update`；显示：当前版本、最新版本、状态徽标（未检查 / 检查中 / 有新版本 /
  已是最新 / 检查失败）、release 名称/发布时间、release URL（文本展示，可选中复制）、检查来源
  `checkedVia`、release notes、资产列表、`errors[]`（黄色「回退记录」）。
- 「下载更新」按钮 + 资产下拉（`assets.length > 1` 时显示，默认优先名字含 FreshPC 的 `.exe`）；
  条件不满足时禁用并在 `title` 说明原因（未检查 / 已是最新 / 没有资产）。
  调用 `download_self_update { asset }`，监听 `selfupdate://progress` 显示进度条/阶段/速度/已下载字节/消息。
  完成后显示结果面板：资产名、大小、`当前 → 最新`、sha256 校验结果（`verified` 为 `null` 注明 release
  未提供摘要）、`filePath`，以及后端 `todo` 的下一步提示；下载完成后下载按钮文案变「重新下载」。
  失败显示红色错误行。
- **「安装并重启」**按钮（`#btn-self-apply`，与「下载更新」同一行；下载完成前禁用，`title` 提示先下载）：
  - 点击 → `invoke("apply_self_update", { filePath: result.filePath })`（`result.filePath` 即下载到
    `%APPDATA%\FreshPC\cache\updates\<name>` 的文件；`apply_self_update` 只接受该目录下的文件）。
  - 调用中：按钮 spinner「正在安装并重启…」，结果区多一行「正在启动更新助手并重启…」，检查/下载/安装按钮
    与资产下拉全部禁用。
  - 成功（`ApplySelfUpdateResult`）：按钮变「正在重启…」并保持禁用，结果区显示「正在重启… 本应用即将退出，
    更新助手会替换程序本体并自动重新打开 FreshPC。」+ 助手 `message` + `sourceExe → targetExe` + `logPath`；
    当前进程约 0.6 秒后退出，由更新助手替换 exe 并重启（失败自动回滚，见 docs/dev.md §11）。
  - 失败（后端返回错误，如文件不在 `cache\updates`、PE 校验失败、助手启动失败）：结果区显示红色
    「安装更新失败：…」，按钮恢复可点击重试。
  - 重新「检查更新」或「重新下载」会清掉上次的安装状态（`applied` / `applyError`）。

## 7. 启动刷新与事件

- 启动时的后台刷新由 Rust 端 `setup` 钩子完成（先 `refresh_mirrors` 再 `refresh_catalog`，等价于
  `startup_refresh` 的逻辑）。**前端不重复调用 `startup_refresh`**，只在 `boot()` 一开始先注册监听：
  - `mirrors://updated` → 更新镜像状态，必要时重新 `get_mirrors` 并重绘列表；
  - `catalog://updated` → 记录 `RefreshResult`、重新 `list_apps`、刷新侧栏/设置页/横幅、清空详情/解析缓存、
    重新拉当前详情并重新检测本机已安装；
  - `catalog://update-failed` → 红色横幅 + toast，保留本地缓存。
- `autoUpdateCatalog=true` 时界面在启动阶段显示「正在后台更新程序列表与镜像配置…」的 pending 横幅；
  收到事件即收起；若 30 秒仍无事件则自动收起（避免后端未触发时一直转圈）。
- 其余事件：`download://progress`（底部停靠区队列卡片）、`selfupdate://progress`（自身更新）。
- 所有 `listen` 均在加载数据前注册，避免错过启动早期的 `mirrors://updated`。
- 启动顺序：读设置 →（注册监听已先完成）→ 并发 `list_apps` + `get_mirrors` → 画列表/占位详情/停靠区 →
  触发一次 `detect_installed`（全量）。

## 8. 与后端命令 / 事件的对应

| UI 动作 | 命令 / 事件 |
|---|---|
| 启动 | `get_settings`、`list_apps`、`get_mirrors`、`detect_installed`、`listen` 五个事件 |
| 点左侧整行（看详情） | `get_app { id }`、`resolve_sources { id }` |
| 详情页「重新检测」/ 安装完成后刷新徽标 | `detect_installed { ids? }` |
| 勾选安装 / 重试 | `resolve_sources` → `download_app`（`download://progress`）→ `install_app` |
| 设置开关 / 固定源 / 恢复自动 | `set_settings`（用返回值回填） |
| 刷新列表 | `refresh_catalog`（事件 `catalog://updated` / `catalog://update-failed`） |
| 刷新镜像 | `refresh_mirrors`（事件 `mirrors://updated`） |
| 设置页候选源 | `resolve_sources` |
| 检查 / 下载 / 安装自身更新 | `check_self_update`、`download_self_update`（`selfupdate://progress`）、`apply_self_update { filePath }` |
| 镜像列表 | `get_mirrors` |

## 9. 验证

1. `npm ci`（exit 0）。无新增依赖，`package.json` / `package-lock.json` 未改动。
2. `npm run build`（`tsc --noEmit && vite build`，exit 0）：`dist/index.html` 0.71 KB、
   `dist/assets/index-*.css` 33.05 KB（gzip 6.49 KB）、`dist/assets/index-*.js` 65.23 KB（gzip 20.41 KB）。
3. `cargo test`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`，exit 0）：**86 passed, 0 failed, 7 ignored**，
   见 docs/dev.md §13 的本轮记录（detect 单测 12 个 + 真实数据源冒烟 2 个 + catalog 字段完整性/旧缓存补齐 2 个 +
   旧「14 个 app」单测改成 34）。
4. **UI 实机验证（浏览器 + mock 后端）**：仓库外 `%TEMP%\freshpc-ui2-harness` 用 `window.__TAURI_INTERNALS__`
   mock（`list_apps`/`get_app`/`detect_installed`/`resolve_sources`/`download_app`/`install_app`/
   `set_settings`/`refresh_*`/`check_self_update`/`download_self_update` 及事件；`apps/*.json` 的真实数据
   被灌进 mock 的 APPS/DOCS）加载真实 `dist/` 产物，用 Orca 内置浏览器深色 + 浅色（把 dark media 换掉的
   临时 CSS 副本）截图检查：
   - 左侧 34 项列表 + 8 个「已安装 vX」徽标 + 底栏 `已安装 8 / 34 个`；点 checkbox 只勾选不改详情
     （`active` 保持 steam），点整行才切换详情并显示强调色描边；
   - Steam 详情：名称/建议「可选」/简介/4 个事实卡（约 2.27 MB、2.10.91.91、store.steampowered.com、
     NSIS）/「已安装 v2.10.91.91 + 重装提示」；高级面板默认折叠，展开后 8 个分段齐全
     （基本信息、检测线索、resolver + 4 个候选源、安装器、镜像/备份、sources 4 条、notes、ambiguities）；
   - DragonKMS 详情：「谨慎」徽标 + 原因、未检测到、ZIP 安装方式、约 7.34 MB；
   - 底部停靠区：勾选 3 个（Steam / Clash Party / DragonKMS）→ 3 个「待下载」chip + `已勾选 3 · 队列 0`；
     点「安装所选 (3)」→ chip 变为队列卡片（下载进度 → 安装中 → 已安装/需手动安装）→「清除已完成」后
     队列清空且自动取消勾选；火绒首次下载失败 → 红色卡片 + 重试按钮 → 重试后变「需手动安装」；
   - 浅色主题（禁用 dark media 的临时副本）下详情页与停靠区配色正常。
   - 说明：此验证覆盖前端逻辑与 Fluent 视觉，不替代 `npm run tauri build` 后对真实后端的端到端点击；
     真实后端的 `detect_installed` 由 `cargo test` 的 `detect_installed_smoke_real_sources` 在本机真实
     注册表 + `winget list` 上验证过（本机命中 24 个 winget 应用），真实详情页的 `get_app`/`resolve_sources`
     走的是既有后端命令（单测/live 记录见 docs/dev.md §13）。
5. **2027-01-02 补（自身更新「安装并重启」UI）**：
   - `npm run build`（exit 0）：`dist/index.html` 0.71 KB、`dist/assets/index-*.css` 33.05 KB（gzip 6.49 KB）、
     `dist/assets/index-*.js` 67.91 KB（gzip 20.96 KB）。
   - `cargo test`（`CARGO_TARGET_DIR=F:\freshpc-core2-target`，`APPDATA` 隔离到临时空目录，exit 0）：
     **91 passed, 0 failed, 7 ignored**（docs/dev.md §13 本轮记录）。
   - `npm run tauri build`（exit 0）：`F:\freshpc-core2-target\release\freshpc.exe` = **3,767,808 字节（3.59 MB）**。
   - 自动化的设置页「关于」流程（mock 后端 + Edge headless CDP，harness 在仓库外 `%TEMP%\freshpc-ui2-harness`，
     mock 了 `apply_self_update`：第一次抛错、第二次成功）：检查更新 → 下载完成后「安装并重启」从禁用变可点、
     下载按钮变「重新下载」；第一次点击显示红色「安装更新失败：模拟失败…」且按钮恢复可点；第二次点击显示
     「正在重启…」+ 助手 message / 替换路径 / 日志路径，传入参数 `filePath` 等于下载结果里的路径，检查/下载/
     安装按钮全部禁用（脚本断言 `PASS=true`，exit 0）。
   - 未验证：真实 exe 里点「安装并重启」的端到端（需发布新 Release 并被旧版本下载、替换自身、重启）；替换
     阶段失败（`apply.log` 回滚/重新拉起）的界面提示。

## 10. 已知限制 / 留待后续

- 自身更新：UI 已接上「安装并重启」（`apply_self_update`），调用后应用会退出/重启（界面显示「正在重启…」，
  进程约 0.6 秒后由更新助手替换并重新打开）；未提供「打开文件位置」按钮（没有 opener 插件/权限，纯前端无法
  安全打开资源管理器）。真机点「安装并重启」的端到端没在发布环境实测；替换阶段失败只在
  `%APPDATA%\FreshPC\cache\updates\apply.log`（旧版本会被助手重新拉起），界面不展示该日志。
- Win10 缺 WebView2 的提示框由 Rust 在创建 Tauri 窗口前弹出（原生 `MessageBoxW`，见 docs/dev.md §11.1），
  不走前端界面；本机 Win11 自带 WebView2，真缺环境未实测（只有单测 + `FRESHPC_SIMULATE_NO_WEBVIEW2=1` 模拟）。
- release URL / 官网 URL 只显示为可选文本，不在 WebView 里打开外链。
- 详情页每次选中程序会在后台调一次 `resolve_sources`（按 id 缓存；已解析过的不会重复请求）；
  若用户只关心简介/是否已装，这次解析可能带来一次网络请求（失败不影响主区域）。
- 本机检测的 `winget list` 在部分机器上较慢（本机实测约 12 秒，子进程上限 25 秒，超时/被杀则视为没有
  winget 输出并退回注册表 + 常见路径），检测是后台进行的、有 loading 状态；同一会话 5 分钟内复用 winget 输出。
  没有 winget 时自动只用注册表 + 常见路径（本机实测内置规则注册表命中 33/34 个 app；未命中的 dragonkms 确实
  没装，需要 winget 或人工判断）。
- `detect` 的 `displayNamePatterns` 是子串匹配 + 可选 Publisher 过滤；极少数机器上若有同名/同 publisher
  的其它软件可能误报（目前 34 个规则都配了较具体的名称 + publisher）。
- zip / 未知静默参数安装器的人工流程：目前只展示 `InstallResult.message` 与 `filePath`。
- 前端不显示后端日志/网络错误细节（只显示后端返回的错误字符串）。
- 窗口标题栏仍是系统默认标题栏（未引入自定义 titlebar / 拖拽区域）；Mica 为 CSS 近似，不是系统
  `DWMWA_SYSTEMBACKDROP_TYPE` 真 Mica（需要改 `src-tauri`，不在本轮范围）。
