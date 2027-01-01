# 装机软件清单（标准化名 + 官方下载源）

> 核实日期：2027-01-01 · 数据文件：`apps/index.json` + `apps/<id>.json`（一程序一文件）
> 核实方式：官方页面/官方 API + `winget show`（winget-pkgs 清单）+ 本机 `HEAD` 实测；本机网络在部分域名上连不通，逐条注明。

用户的 14 个软件已经标准化为官方名称，并逐个核实了官方页面、官方最新版直链（或「最新直链怎么取」）与 winget 包 ID。

---

## 1. 汇总表

| # | 用户原话 | 标准名（官方名） | 官网 | 官方最新下载直链 / 获取方式 | winget ID | 安装器 / 静默参数 | 镜像 · 备份 | 备注 |
|---|---|---|---|---|---|---|---|---|
| 1 | radminlan | **Radmin VPN**（Famatech） | https://www.radmin-vpn.com/ | 无固定滚动直链；抓 https://www.radmin.com/download/ 里的 `Radmin_VPN_<ver>.exe`（当前 `2.1.4952.2`） | `Famatech.RadminVPN` | inno · `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`（推断） | 官方直链（不可 gh-proxy）· 建议备份 | Famatech 未改名；radmin.com = Radmin 远程控制，radmin-vpn.com = Radmin VPN |
| 2 | 火绒 | **火绒安全软件**（Huorong Security，北京火绒网络科技） | https://www.huorong.cn/ | **滚动重定向**：`https://www.huorong.cn/product/downloadHr60.php?pro=hr60` → 302 `down-tencent.huorong.cn/sysdiag-all-x86-6.0.13.6-2026.12.31.1.exe` | 无（仅 msstore `XPDNH1FMW7NB40`） | exe · 静默参数未知 | 官方直链（不可 gh-proxy）· 建议备份 | 下载页 `huorong.cn/person5.html` 的按钮就是这个地址 |
| 3 | steam | **Steam**（Valve） | https://store.steampowered.com/about/ | **滚动直链**：`https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe`（另有 fastly / cloudflare / akamaihd 三个同路径 CDN） | `Valve.Steam` | nullsoft · `/S`（推断） | 官方直链 · 建议备份 | 四个 CDN 均实测 200（2,380,800 字节） |
| 4 | opencode | **OpenCode**（opencode.ai / anomalyco） | https://opencode.ai/ | **滚动直链**：`https://opencode.ai/update/api/latest/desktop/opencode/opencode-desktop-win-x64.exe` → 302 `opencode.ai/files/bin/2.7.0/…`；GitHub 资产名也固定 | `Anomaly.OpenCode.Desktop`（CLI 另见 `Anomaly.OpenCode`） | exe（NSIS）· `/S`（推断） | **上游可镜像（gh-proxy）** · 不备份 | GitHub `releases/latest/download/opencode-desktop-win-x64.exe` 实测 200 |
| 5 | clash | **Clash Party**（mihomo-party-org） | https://clashparty.org/ | 资产名带版本 → 读 release 的 `latest.yml` 或 GitHub API 拿 `clash-party-windows-<ver>-x64-setup.exe`（当前 `2.0.6`） | `Mihomo-Party.Clash-Party` | nullsoft · `/S`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 「clash」按本机已装的 Clash Party 收录（见歧义） |
| 6 | 向日葵远程控制 | **向日葵远程控制 / Sunlogin（AweSun）**（上海贝锐 Oray） | https://sunlogin.oray.com/ | 官方 API：`https://client-api.oray.com/softwares/SUNLOGIN_X_WINDOWS?x64=1` → `downloadurl`（当前 `16.8.0.34767`，`https://dl.oray.com/sl/windows/AweSun_16.8.0.34767_x64.exe`） | 无 | exe · 静默参数未知 | 官方直链 · 建议备份 | 下载页按钮由该 API 驱动；接口同时给 md5 |
| 7 | pdfgear | **PDFgear** | https://www.pdfgear.com/ | 无滚动名；抓 https://www.pdfgear.com/download/ 的 `pdfgear_setup_v<ver>.exe`（当前 `3.0.2`，`downloadfiles.pdfgear.com/releases/windows/`） | `PDFgear.PDFgear` | inno · `/VERYSILENT …`（推断） | 官方直链 · 建议备份 | 本机 2.1.20 落后；包 ~140MB |
| 8 | https://www.yishimei.cn/network/319.html | **DragonKMS 神龙版**（亦是美网络） | 发布页（无厂商官网）：https://www.yishimei.cn/network/319.html | **无官方直链**：蓝奏云 / 夸克 / 百度网盘；页面标当前 `v26.11.16` | 无 | zip（内含 exe）· 静默参数未知 | **需自建备份（必须）· 26.11.16 已备份** | 特殊项：只能人工下载后放我们仓库，并记 sha256；备份在 GitHub Release 预发布 `backup-dragonkms-26.11.16`（rar，7,691,790 字节，sha256 `5ce9a469…08014`）；包内 `RunMe.cmd` 会删 Defender，别自动跑 |
| 9 | mdm下载器 | **Mister Download Manager (MDM)**（anefzaoui） | https://misterdownloadmanager.com/zh-hans/ | 资产名带版本 → GitHub API `releases/latest` 拿 `MisterDownloadManager-<ver>-setup.exe`（当前 `0.6.1`） | `AhmedNefzaoui.MisterDownloadManager` | inno · `/VERYSILENT …`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 依赖 VC++ 2015+ x64；release 里还有 `SHA256SUMS.txt` + `.sig` |
| 10 | dsh | **DeepSeek Harness (DSH)**（DeepSeek） | https://www.deepseek.com/harness/ | **滚动直链**：`https://download.deepseek.com/desktop/dsh-latest-windows-x64.exe`（313,306,880 字节） | `DeepSeek.DeepSeekHarnessDesktop`（另有 `DeepSeek.DeepSeekHarness`，moniker `dsh`） | nullsoft · `/S`（推断） | 官方直链 · 建议备份 | GitHub 仓库只有源码无安装包资产；winget 版本滞后 |
| 11 | NVIDIA app | **NVIDIA App** | https://www.nvidia.com/en-us/software/nvidia-app/（中国站 `nvidia.cn/software/nvidia-app/`） | 无滚动名；抓官方页里的 `us.download.nvidia.com/nvapp/client/<ver>/x64/NVIDIA_app_v<ver>_x64.exe`（当前 `11.0.9.603`） | 无（仅 msstore `XP8CLZL93F5Z4P`） | exe · `-s`（社区 chocolatey 写的是 `-s`，未官方确认） | 官方直链 · 建议备份 | 本机对 nvidia 下载域 403，未实测到字节与 sha256 |
| 12 | epic | **Epic Games Launcher**（Epic Games） | https://store.epicgames.com/ | 无滚动名；读 winget manifest 最新版 → `https://epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/Windows/EpicInstaller-20.3.3.msi?launcherfilename=EpicInstaller-20.3.3.msi`（Legacy，1.3.210.0） | `EpicGames.EpicGamesLauncher` | wix/msi · `msiexec /i … /qn /norestart` | 官方直链 · 建议备份 | 重点歧义：新 Preview 启动器在 https://launcher.epicgames.com/（见 §4） |
| 13 | audiorelay | **AudioRelay** | https://audiorelay.net/ | 无滚动名；抓 https://audiorelay.net/downloads 的 `dl.audiorelay.net/setups/windows/audiorelay-<ver>.exe`（当前 `0.27.5`） | `AsaphaHalifa.AudioRelay` | inno · `/VERYSILENT …`（推断） | 官方直链 · 建议备份 | 上游 2023 年后没发新版（ReleaseDate 2023-04-02） |
| 14 | potplayer | **PotPlayer**（Kakao / DAUM） | https://potplayer.tv/（旧站 https://potplayer.daum.net/） | **滚动直链**：`https://t1.daumcdn.net/potplayer/PotPlayer/Version/Latest/PotPlayerSetup64.exe`（页面给的是 `t1.kakaocdn.net` 同路径） | `Daum.PotPlayer` | nullsoft · `/S`（推断） | 官方直链 · 建议备份 | `Version/Latest/` 就是滚动路径；另有 32 位与 ARM64 |

「静默参数」里标（推断）的是按安装器类型（Inno / NSIS / MSI）的通用参数写的，**没有在本机实测静默安装**，进开发阶段要逐个跑一遍确认。

---

## 2. 镜像与备份的判定规则（主人补充）

对每个软件只需要三种归属之一，`apps/<id>.json` 里写在 `mirror.strategy`：

| `mirror.strategy` | 含义 | 是否自建仓库备份 | 清单里的项 |
|---|---|---|---|
| `upstream_mirror` | 上游本身在 GitHub Releases / 有可被镜像站直接代理的地址（gh-proxy 前缀镜像能覆盖） | **不备份**，镜像站直接指向上游 | opencode、clash-party、mdm |
| `official_direct` | 上游只有厂商 CDN 直链，不是 GitHub，gh-proxy 这类前缀镜像代理不到 | 不强制；配置里留 `backup.targets`，出问题再补 | radmin-vpn、huorong、steam、sunlogin、pdfgear、dsh、nvidia-app、epic-games、audiorelay、potplayer |
| `own_backup_required` | 连可用的官方直链都没有（只有网盘） | **必须**由我们人工下载、上传 GitHub Release / GitLab 并固定 sha256 | dragonkms（已备份 26.11.16 到 GitHub Release 预发布 `backup-dragonkms-26.11.16`；GitLab 待补） |

要点：`official_direct` 是「现在能直接下、但哪天被墙/失效没有镜像可切」的那类，所以配置里保留自行备份的开关；真正必须备份的只有拿不到直链的 DragonKMS。

---

## 3. 每个软件：最新直链怎么来（逐条验证）

### 1. Radmin VPN（用户说 radminlan）
- 品牌核实：Famatech **没有改名**。`www.radmin.com`（远程控制 Radmin）首页链到 `https://www.radmin-vpn.com/`（Radmin VPN）。两者是同一家公司的两个产品。
- 最新直链怎么来：**没有固定名字的滚动 URL**（`https://download.radmin.com/download/files/Radmin_VPN.exe` 实测 404）。改为抓官网下载页 `https://www.radmin.com/download/` 的 HTML，里面直接写着当前版安装包链接：
  `https://download.radmin-vpn.com/download/files/Radmin_VPN_2.1.4952.2.exe`。
- 实测：`https://download.radmin.com/download/files/Radmin_VPN_2.1.4952.2.exe` → **HEAD 200，55,371,080 字节**（与 winget manifest 的 SHA256 `717a8714…d5a4` 一致）。`*.radmin-vpn.com` 在本机网络连不通（连接被拒），但 `download.radmin.com` 可达，两个是同一文件的两个域名。
- winget：`Famatech.RadminVPN` 2.1.4952.2，`Installer Type: inno`。装时要管理员权限装虚拟网卡。

### 2. 火绒安全软件（Huorong Security）
- 官网 https://www.huorong.cn/ ；下载页 https://www.huorong.cn/person5.html ，按钮 href = `https://www.huorong.cn/product/downloadHr60.php?pro=hr60`。
- 最新直链怎么来：**该 PHP 地址就是滚动入口**，实测 `302` → `https://down-tencent.huorong.cn/sysdiag-all-x86-6.0.13.6-2026.12.31.1.exe`（HEAD 200，55,683,184 字节）。文件名带版本 + 日期，客户端只要 GET 这个 PHP 地址再跟 `Location` 就拿到最新版。
- 注意：文件名写 `x86`，官方只发这一个「全量包」（`sysdiag-all`），没有单独的 x64 包；`pro=appstore2` 是火绒应用商店（`HrAppStore2`），别混。
- winget：**没有**。商店里只有 msstore `XPDNH1FMW7NB40`。静默参数官方未公开（需实测）。

### 3. Steam
- 官网 / 下载页：https://store.steampowered.com/about/（本机访问超时，未能实测 200）。
- 最新直链怎么来：**Valve 官方 CDN 上就是滚动文件名** `SteamSetup.exe`，实测 200、2,380,800 字节的四个等价地址：
  `https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe`（winget manifest 里用的就是这个）、
  `https://cdn.fastly.steamstatic.com/...`、`https://cdn.cloudflare.steamstatic.com/...`、`https://steamcdn-a.akamaihd.net/...`。
- winget：`Valve.Steam` 2.10.91.91，`nullsoft`，SHA256 `7d3654…2bcb`（就是滚动文件某一刻的值）。

### 4. OpenCode
- 官网 https://opencode.ai/ ，下载页 https://opencode.ai/desktop （实测 200）。
- 最新直链怎么来（两条都验过）：
  1. 官方更新接口 `https://opencode.ai/update/api/latest/desktop/opencode/opencode-desktop-win-x64.exe` → **HEAD 200，302 到** `https://opencode.ai/files/bin/2.7.0/opencode-desktop-win-x64.exe`（170,144,136 字节）；
  2. GitHub `https://github.com/anomalyco/opencode/releases/latest/download/opencode-desktop-win-x64.exe` → **200**（资产名不带版本，等于永久滚动链接，可被 gh-proxy 镜像）。
- winget：`Anomaly.OpenCode.Desktop` 2.7.0（`Installer Type: exe`，URL 就是上面的 GitHub 资产）；CLI 另包 `Anomaly.OpenCode`（portable zip `opencode-windows-x64.zip`）。本机 2.6.4。

### 5. Clash Party（用户说 clash）
- 官网 https://clashparty.org/（200），首页「立即下载」→ GitHub releases/latest。仓库 `mihomo-party-org/mihomo-party` 已改名为 `mihomo-party-org/clash-party`（GitHub API 自动重定向，27.8k stars）。
- 最新直链怎么来：**资产名带版本**，没有固定名。两种取法：① release 里一直有 electron-builder 的 `latest.yml`（实测 200，含 `version`）；② GitHub API `releases/latest` 拿 tag + asset 名 → `clash-party-windows-<ver>-x64-setup.exe`。
- 实测：`.../releases/latest/download/clash-party-windows-2.0.6-x64-setup.exe` HEAD **200**，208,676,899 字节（winget SHA256 `6ae9da…04f1`）。
- winget：`Mihomo-Party.Clash-Party` 2.0.6，`nullsoft`。

### 6. 向日葵远程控制（Sunlogin / AweSun，Oray）
- 官网 https://sunlogin.oray.com/（200），下载页 https://sunlogin.oray.com/download/（200，但页面是前端渲染、不含直链）。
- 最新直链怎么来：下载页 JS 调的是官方接口 —— 实测可用的是
  `GET https://client-api.oray.com/softwares/SUNLOGIN_X_WINDOWS?x64=1` → JSON 里 `versionno: "16.8.0.34767"`、`downloadurl: "https://dl.oray.com/sl/windows/AweSun_16.8.0.34767_x64.exe"`、`md5: 841C123810222F1443E02C2DAF997E55`、`size: 96.3MB`。
  该直链 **HEAD 200，101,069,760 字节**。`dl.oray.com/sl/windows/AweSun_x64.exe` 实测 404（无固定名）。
- winget：**没有**（`winget search` 搜 Sunlogin / Oray / AweSun / 向日葵 全无）。
- 本机 16.5.0.30905，安装目录 `C:\Program Files\Oray\AweSun`，文件名 `AweSun_*_x64.exe` 对得上。

### 7. PDFgear
- 官网 https://www.pdfgear.com/（200），下载页 https://www.pdfgear.com/download/（200，页面里就是 `https://downloadfiles.pdfgear.com/releases/windows/pdfgear_setup_v3.0.2.exe`）。
- 最新直链怎么来：**没有滚动名**（`pdfgear_setup_latest.exe` 实测 403）。要么抓下载页 HTML，要么读 winget manifest 最新版。
- 实测：`pdfgear_setup_v3.0.2.exe` HEAD **200**，146,572,424 字节（winget SHA256 `64b3d9…b050`）。
- winget：`PDFgear.PDFgear` 3.0.2，`inno`。本机 2.1.20。

### 8. DragonKMS 神龙版（特殊项）
- 来源就是发布页 https://www.yishimei.cn/network/319.html（200）。**没有官网、没有直链、没有 winget**。
- 页面当前标 **DragonKMS v26.11.16**，下载只有三个网盘：
  - 蓝奏云 `https://wwbap.lanzout.com/b02f8rjkpi` 提取码 8888
  - 夸克 `https://pan.quark.cn/s/0e0875c95624?pwd=bexx` 提取码 bexx
  - 百度 `https://pan.baidu.com/s/1K-Ur82wZbI7nlFPKFwdUwA?pwd=8888` 提取码 8888
- 处理方式：**必须由我们人工下载 → 传到我们自己的 GitHub Release / GitLab → 清单里固定 sha256**，升级也只能人工做。包是压缩包（页面要求用新版 WinRAR 解压），内含 exe，静默参数未知。
- 风险提示：KMS 激活工具，Defender 常误报（页面自述，给了说明链接 yishimei.cn/computer/1440.html）；KMS 激活可能违反微软许可条款，UI 里应标注风险并默认不勾选。

**自建备份（2027-01-01 已完成，v26.11.16）**
- 下载路径（蓝奏云，实测走通，全程不需要登录）：
  1. `GET https://wwbap.lanzout.com/b02f8rjkpi` → 302 到 `https://www.lanzoum.com/b02f8rjkpi`，返回阿里 ESA 的 `acw_sc__v2` JS 挑战（`<script>var arg1='…'` + 混淆脚本）。方法：用 node 原样 `eval` 这段脚本，桩一个 `document` 抓它写进 `document.cookie` 的 `acw_sc__v2=…`，再把该 cookie 追加进 curl 的 cookie jar 重放（同时要带响应种下的 `acw_tc` / `cdn_sec_tc` / `codelen`；只手动加 `-H "Cookie: …"` 会丢 jar 里的其他 cookie，过不了）。
  2. 分享页 HTML 里有 `fid=14255438`、`uid=759394`、`t`、`k`，`POST https://apifile2.woozooo.com/ajaxfolder.php?file=14255438`（表单 `lx=2&fid=…&uid=…&puid=…&pg=1&rep=0&t=…&k=…&up=1&ls=1&pwd=8888`）→ JSON 列出 `DragonKMS_26.11.16.rar`（文件页 id `ip8PI4h7qmcj`，7.3 M，2026-11-24）和 `无法下载？？请看这里.txt`。
  3. `GET https://www.lanzoum.com/ip8PI4h7qmcj` → iframe `/fn?...` → 页面里 `wp_sign`/`ajaxdata`(`e21h`)；`POST https://www.lanzoum.com/ajaxfiles.php?file=332973049`（`action=downprocess&websignkey=e21h&signs=e21h&sign=<wp_sign>&websign=&kd=1&ves=1`）→ JSON 的 `dom` + `url`，拼 `https://developer4.lanrar.com/file/<url>`。
  4. 该下载域同样有 `acw_sc__v2` 挑战，再解一次 → 302 到 `https://zip3.webgetstore.com/…/DragonKMS_26.11.16.rar?fn=DragonKMS_26.11.16.rar` → 200。
- 实测结果：`7,691,790` 字节，sha256 `5ce9a4693301f8479494e3718562c59fabfef2d8f6994ea8c94cc321bac08014`（下载到 `F:\tmp\dragonkms`，没占 C 盘）。
- 内容校验（`tar -tf` / 解压）：`DragonKMS v26.11.16.exe`（26,784,768 字节；FileDescription/ProductName=DragonKMS，FileVersion=26.11.16.0，CompanyName=www.yishimei.cn，OriginalFilename=DragonKMS_Activator.dll，**Authenticode 未签名**）、`RunMe.cmd`、`Files/PowerRun.exe`、`Files/files_removal.bat`、`Files/RemoveSecHealthApp.ps1`、`Files/Remove_Defender/*.reg`（13 个禁用/移除 Defender 的注册表）、`Files/Remove_SecurityComp/Remove_SecurityComp.reg`、`用前必看.txt`（关杀软步骤说明）、`常用工具\下载地址.txt`。
- **安全提示**：`RunMe.cmd` 会自提权、用 `PowerRun.exe` 批量导入上述 `.reg`、删除 `smartscreen.exe` 并移除 Windows 安全中心 Appx，目的就是绕过杀软查杀；FreshPC 只能把主 exe 当安装目标，**绝不能自动执行 `RunMe.cmd` / `.reg` / `.ps1`**。
- 上传（GitHub Release 预发布）：`gh release create backup-dragonkms-26.11.16 DragonKMS_26.11.16.rar DragonKMS_26.11.16.rar.sha256 --repo fdvecbtwdh/FreshPC --target main --prerelease --title "DragonKMS 26.11.16 backup (prerelease)" --notes-file …`。
  - 资产地址：`https://github.com/fdvecbtwdh/FreshPC/releases/download/backup-dragonkms-26.11.16/DragonKMS_26.11.16.rar`（Release 资产 `digest` = `sha256:5ce9a469…08014`，`size` 7691790）。
  - 为什么 `--prerelease`：主程序自更新读 `repos/fdvecbtwdh/FreshPC/releases/latest`，预发布不进 `latest`。上传前后 `gh api …/releases/latest --jq .tag_name` 都是 `v0.1.0.3`；`gh release list` 里 `backup-dragonkms-26.11.16` 为 `isPrerelease=true, isLatest=false`。
- 升级时的人工步骤：打开发布页看版本号 → 按上面步骤重新下载 → 算 sha256/size → 用新 tag（`backup-dragonkms-<版本>`，同样 `--prerelease`）上传 → 更新 `apps/dragonkms.json` 的 `own-github-release-backup` 源（url / sha256 / sizeBytes / note）与 `backup.note`，确认 `releases/latest` 仍是主程序版本。
- 没做/没验证的：夸克与百度链接仍未实测下载；GitLab Generic Package Registry 备份还没上传（`backup.targets` 里的 `own_gitlab`）；静默安装参数仍未知。

### 9. Mister Download Manager（MDM）
- 主页 https://misterdownloadmanager.com/zh-hans/ ，仓库 https://github.com/anefzaoui/misterdownloadmanager （28.7k stars，持续更新）。
- 最新直链怎么来：**资产名带版本**，用 GitHub API `releases/latest` 拿 `MisterDownloadManager-<ver>-setup.exe`（当前 0.6.1）。实测 `releases/latest/download/MisterDownloadManager-0.6.1-setup.exe` HEAD **200**，34,004,676 字节（winget SHA256 `f459d0…3e37`）。
- 校验：release 里另有两个资产 `SHA256SUMS.txt`（5809 字节）和 `SHA256SUMS.txt.sig`，可以直接当校验来源；另有 `-portable.zip` / `-x64.zip` / `-arm64.zip` 等便携版。
- winget：`AhmedNefzaoui.MisterDownloadManager` 0.6.1，`inno`，依赖 `Microsoft.VCRedist.2015+.x64`。

### 10. DeepSeek Harness（DSH）
- 官网 https://www.deepseek.com/harness/（200）、下载页 https://www.deepseek.com/download/（200）。
- 最新直链怎么来：**官网页面直接给滚动链接** `https://download.deepseek.com/desktop/dsh-latest-windows-x64.exe`，实测 **HEAD 200，313,306,880 字节**（页面里还有 macOS/Linux 的同规则链接）。另外 winget 用版本化通道 URL：`https://download.deepseek.com/dsh-desk/bin/win-x64/deepseek-harness-<ver>-win-x64.exe`（稳定通道 0.1.7-rc.1；`.../win-x64/develop/…` 是 0.4.1-alpha.1）。
- 上游 GitHub `deepseek-ai/deepseek-harness` 只有 tag 与发布说明、**没有安装包资产** → 安装包不能被 gh-proxy 镜像。
- winget 有两个包：`DeepSeek.DeepSeekHarnessDesktop`（0.4.1-alpha.1）与 `DeepSeek.DeepSeekHarness`（0.1.7-rc.1，moniker `dsh`）；本机 0.2.2-rc.5，说明 winget 更新滞后于官方滚动链接。

### 11. NVIDIA App
- 官网 https://www.nvidia.com/en-us/software/nvidia-app/（200）、中国站 https://www.nvidia.cn/software/nvidia-app/（200）。官方 FAQ（nvidia.custhelp.com a_id/5521）明确指向这个页面。
- 最新直链怎么来：**官方页 HTML 里就是版本化直链**（无固定名）：
  `https://us.download.nvidia.com/nvapp/client/11.0.9.603/x64/NVIDIA_app_v11.0.9.603_x64.exe`（美国站）与 `https://cn.download.nvidia.com/nvapp/client/11.0.9.603/x64/NVIDIA_app_v11.0.9.603_x64.exe`（中国站），另有 `arm64` 变体。
- 实测受限：本机对 `us./cn.download.nvidia.com` 的 HEAD 被 302 到 `download.nvidia.cn` 后返回 **403**（148 字节 HTML），没拿到字节数/哈希。另有一个 OTA JSON 接口 `https://ota.nvidia.com/NvApp/v1.0/self-update?{"version":"11.0.0.0","channel":"Official","osVersion":"11.0"}` 实测 200 但只返回 `11.0.5.420`（落后），不当作最新版来源。
- winget：**没有**（`Nvidia.App` 在 winget-pkgs 里 404），只有 msstore `XP8CLZL93F5Z4P`；社区 chocolatey 包 `nvidia-app` 停在 11.0.9.565。

### 12. Epic Games Launcher
- 官方下载页 https://store.epicgames.com/download（本机被 Cloudflare 403，页面级验证没做成）。
- 最新直链怎么来：**读 winget manifest** `EpicGames.EpicGamesLauncher` 的最新版本目录（当前 1.3.210.0）→ `InstallerUrl`：
  `https://epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/Windows/EpicInstaller-20.3.3.msi?launcherfilename=EpicInstaller-20.3.3.msi`。实测 HEAD **200**，264,237,056 字节，`application/x-ole-storage`。`EpicInstaller.msi`（无版本）实测 404；Epic 的 `launcher-public-service-…/assets/Windows?label=Live` 现在 401，匿名不可用。
- winget：`EpicGames.EpicGamesLauncher` 1.3.210.0，`wix`（msi），显示名带 `(Legacy)`。
- **歧义**：Epic 2026-10 起了新 Preview 启动器（官方页 https://launcher.epicgames.com/ ，装它会自动卸掉 Legacy）。清单默认收 Legacy（winget 有包、直链可验证）；新 Preview 的安装包链接待补。

### 13. AudioRelay
- 官网 https://audiorelay.net/（200），下载页 https://audiorelay.net/downloads（200）→ 直链 `https://dl.audiorelay.net/setups/windows/audiorelay-0.27.5.exe`。
- 最新直链怎么来：**无滚动名**，抓下载页或读 winget manifest。实测 HEAD **200**，71,536,752 字节（winget SHA256 `ef4b23…368f`）。
- winget：`AsaphaHalifa.AudioRelay` 0.27.5，`inno`。ReleaseDate 2023-04-02，基本停更。

### 14. PotPlayer
- 官网：https://potplayer.tv/（winget manifest 的 Homepage，本机 200）；旧站 https://potplayer.daum.net/（本机连不上）。
- 最新直链怎么来：**滚动路径 `Version/Latest/`**，页面上的链接是 `https://t1.kakaocdn.net/potplayer/PotPlayer/Version/Latest/PotPlayerSetup64.exe`；winget manifest 用的是 `https://t1.daumcdn.net/potplayer/PotPlayer/Version/Latest/PotPlayerSetup64.exe`。实测 **daumcdn 200，51,257,600 字节**（kakaocdn 在本机被拒）。同规则还有 `PotPlayerSetup.exe`（32 位）与 `PotPlayerSetupARM64.exe`。
- winget：`Daum.PotPlayer` 26.10.21.0，`nullsoft`，SHA256 `71374c…b87e`。

---

## 4. 没查到 / 有歧义的项

| 项 | 情况 |
|---|---|
| 「clash」 | 用户原话只有「clash」，本机装的是 **Clash Party**（2.0.6），清单按本机收；若是 Clash Verge 等别的客户端，要换 id（文档与 JSON 里已标注假设）。 |
| Epic 两个启动器 | Legacy（winget `EpicGames.EpicGamesLauncher`）vs 新 Preview（launcher.epicgames.com）；默认 Legacy，Preview 链接未验证。 |
| NVIDIA App 直链 | URL 来自官方页面 HTML，但本机访问被 403，**字节数/sha256 未实测**；winget 无包，msstore 有。 |
| 向日葵 winget | winget 没有包；直链只能靠官方 JSON 接口取，接口另返回 md5 可校验。 |
| 火绒静默参数 | 官方未公开，需实测；winget 无包。 |
| 火绒安装包 | 官方只给 `sysdiag-all-x86-…`（名字写 x86），无 x64 单独包。 |
| 火绒 winget | 无 winget 包，只有 msstore id `XPDNH1FMW7NB40`。 |
| DragonKMS | 无官网、无直链、无 winget，只有网盘；必须人工备份。26.11.16 已从蓝奏云下载并备份到 GitHub Release 预发布 `backup-dragonkms-26.11.16`（7,691,790 字节，sha256 `5ce9a469…08014`）；夸克/百度未实测，GitLab 未上传；压缩包自带 `RunMe.cmd`（删/禁 Defender），不能自动执行。 |
| DSH winget 包 | 两个包（`DeepSeek.DeepSeekHarnessDesktop` / `DeepSeek.DeepSeekHarness`）并存且版本号滞后，官方滚动链接才是准的。 |
| Radmin VPN 站点 | `*.radmin-vpn.com` 本机连不通（未实测 200）；用 `www.radmin.com/download/` 与 `download.radmin.com` 代替验证。 |
| Steam 官网页 | `store.steampowered.com` 本机超时未实测；四个 CDN 实测 200。 |
| 所有「（推断）」静默参数 | Inno `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`、NSIS `/S`、MSI `/qn` 都是安装器类型通用值，未逐个跑过静默安装。 |
| 版本化直链的滚动性 | radmin-vpn / pdfgear / sunlogin / nvidia-app / epic / audiorelay 等「抓页面 / 调厂商接口 / 读 winget manifest」拿最新版的方式，都需要在客户端实现「取最新版号」这一步（见 §5）。 |

---

## 5. 「官方最新版直链」的几种取法（客户端实现要支持）

| 类型（`latest.resolver.kind`） | 说明 | 谁用 |
|---|---|---|
| `fixed`（固定名滚动链接） | URL 永远不变，内容就是最新版 | steam、opencode 更新接口、dsh（dsh-latest-…）、potplayer（Version/Latest/） |
| `redirect` | 一个稳定 URL 302 到带版本号的最终文件 | 火绒（downloadHr60.php）、opencode（update/api/latest） |
| `github_latest_asset` | 无固定名；用 GitHub API `releases/latest`（或 release 里的 `latest.yml`）拼资产名 | clash-party、mdm |
| `vendor_api` / `scrape_page` | 调厂商 JSON 接口或抓官网页面 HTML 提取当前版本 | sunlogin（client-api.oray.com）、radmin-vpn、pdfgear、audiorelay、nvidia-app、huorong（同时也是 redirect） |
| `winget_manifest` | 读 winget-pkgs 最新版本目录里的 `InstallerUrl`（版本 + SHA256 都在） | epic-games |
| `manual` | 人工下载 + 我们自己的备份（dragonkms 已把 26.11.16 备份到 GitHub Release 预发布，见 §3-8） | dragonkms |

---

## 6. 数据文件结构（一程序一配置文件）

按主人要求，数据不是一个大 JSON，而是：

```
apps/
  index.json          # 索引：id / 标准名 / 用户原话 / 文件路径 / wingetId / 安装器 / 镜像策略 / 是否需备份
  radmin-vpn.json     # 每个程序一个文件：它自己的所有下载途径都写在里面
  huorong.json
  steam.json
  ...
```

- **加程序 = 加一个 `apps/<id>.json` + 在 `index.json` 里加一行**，不改别的文件。
- 客户端**每次启动拉一次列表更新**（从仓库 main 读 `apps/index.json` 与被引用文件；失败就保留本地缓存；用户可以在设置里关掉自动更新，继续用旧列表）。
- 单个 `apps/<id>.json` 的字段：

| 字段 | 说明 |
|---|---|
| `id` / `name` / `nameZh` / `userInput` | 稳定 id、官方名、中文名、用户原话（便于对照） |
| `vendor` / `officialSite` / `downloadPage` | 厂商、官网、官方下载页 |
| `wingetId` / `msstoreId` / `localVersion` | winget 包 ID（无则 `null`）、商店 ID、本机已装版本 |
| `installer` | `{type, silentArgs, silentArgsVerified}` —— 安装器类型与静默参数 |
| `latest` | `{observedVersion, observedAt, rollingUrl, howToResolve, resolver{kind,url,match/assetPattern/jsonField}}` |
| `mirror` | `{strategy: upstream_mirror\|official_direct\|own_backup_required, ghProxyApplicable, note}` |
| `sources[]` | `{id, kind, url, template, versioned, sha256, sizeBytes, priority, enabled, verified{at,method,status,note}}`，`kind` ∈ `official` / `official_api` / `github_release` / `manual_netdisk` / `own_backup`（后者是我们自己 GitHub Release 上的备份资产，dragonkms 在用）；镜像地址**不列举**，运行时由 `mirrors.json` 的前缀 + `url` 拼出来 |
| `backup` | `{required, why, targets[]}` —— 是否必须自建备份 |
| `notes` / `ambiguities[]` | 备注与歧义记录 |

镜像和速度回退的运行期规则仍按 [docs/research-sources.md](research-sources.md) §3–§4（前缀镜像运行时拼接、Range 256KB 抽样测速、<100 KB/s 切源、全源失败回退我们的 GitHub Release / GitLab）。
