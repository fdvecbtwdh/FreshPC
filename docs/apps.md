# 装机软件清单（标准化名 + 官方下载源）

> 核实日期：2027-01-01 · 数据文件：`apps/index.json` + `apps/<id>.json`（一程序一文件）
> 核实方式：官方页面/官方 API + `winget show`（winget-pkgs 清单）+ `gh api`（GitHub Releases 资产 + digest）+ 本机 `HEAD` / `Range GET` 实测；本机网络对 `github.com` 的 HEAD 会超时（GET 通）、`telegram.org` 全超时、部分 CDN 拒绝 HEAD（405）或返回 403，逐条注明。新增 20 个的静默参数只在本机「下载前 3MB 特征」层面确认了安装器类型（NSIS / 7z SFX 等），未实测静默安装。

用户的 34 个软件（原 14 个 + 2027-01-01 新增的 20 个）已经标准化为官方名称，并逐个核实了官方页面、官方最新版直链（或「最新直链怎么取」）与 winget 包 ID；新增的 20 个的「本机已装版本」取自本机注册表（`localVersion`），`observedVersion` 是 2027-01-01 实测到的官方最新版。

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
| 15 | 7-Zip | **7-Zip**（Igor Pavlov） | https://www.7-zip.org/ | 抓 https://www.7-zip.org/download.html 取当前版（`26.07`，2026-12-29）：页面的安装包链接直接指向官方 GitHub `…/ip7z/7zip/releases/download/26.07/7z2607-x64.msi`（或 `.exe`） | `7zip.7zip` | wix（msi）· `msiexec /i … /qn /norestart`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 官网 `/a/7z2607-x64.exe` 实测 302 → GitHub；本机 26.02 |
| 16 | Git | **Git / Git for Windows** | https://gitforwindows.org/ | 资产带版本：GitHub API `releases/latest` → tag `v2.56.1.windows.2` 的 `Git-2.56.1.2-64-bit.exe`（tag 去 `v` + `.windows.` 拼成资产版本） | `Git.Git` | inno · `/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART`（winget 清单写的就是这个） | **上游可镜像（gh-proxy）** · 不备份 | 本机 2.55.0.3 |
| 17 | Node.js LTS | **Node.js LTS**（OpenJS Foundation） | https://nodejs.org/ | 官方索引 `https://nodejs.org/dist/index.json` 取第一条 `lts != false`（当前 `v26.15.1`，Lithium）→ `dist/v26.15.1/node-v26.15.1-x64.msi` | `OpenJS.NodeJS.LTS` | wix（msi）· `msiexec /i … /qn /norestart`（推断） | 官方直链（不可 gh-proxy）· 建议备份 | 本机 24.18.0 属 24 线（Krypton，最新 24.24.0，另列源） |
| 18 | Python 3.14 | **Python 3.14**（Python Software Foundation） | https://www.python.org/ | 抓 https://www.python.org/downloads/windows/ 的 3.14 段（当前 `3.14.11`）→ `ftp/python/3.14.11/python-3.14.11-amd64.exe`；或读 winget manifest | `Python.Python.3.14` | burn（exe）· `/quiet InstallAllUsers=0 PrependPath=1 Include_test=0`（未实测） | 官方直链 · 建议备份 | 页面顶部「Latest Python 3」是 3.15.3（别的分支）；本机 3.14.6 |
| 19 | Visual Studio Code | **Visual Studio Code**（Microsoft） | https://code.visualstudio.com/ | **滚动重定向**：`https://code.visualstudio.com/sha/download?build=stable&os=win32-x64-user` → 302 `…/VSCodeUserSetup-x64-1.151.1.exe`（系统级把 `os` 换成 `win32-x64`） | `Microsoft.VisualStudioCode` | inno · `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /MERGETASKS=!runcode`（推断） | 官方直链 · 建议备份 | 也有 `update.code.visualstudio.com/latest/win32-x64/stable`；本机 1.129.1 |
| 20 | OBS Studio | **OBS Studio**（OBS Project） | https://obsproject.com/ | 资产带版本：GitHub API `releases/latest` → `OBS-Studio-33.1.0-Windows-x64-Installer.exe` | `OBSProject.OBSStudio` | nullsoft · `/S`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 本机 32.2.2 |
| 21 | Telegram Desktop | **Telegram Desktop**（Telegram FZ-LLC） | https://desktop.telegram.org/ | 官方滚动 `https://telegram.org/dl/desktop/win64`（**本机连不通**）；改用 GitHub `releases/latest`（tag `v7.6.0`）→ `td-setup-win-x64-7.6.0.exe` | `Telegram.TelegramDesktop` | inno · `/VERYSILENT …`（推断） | **上游可镜像（gh-proxy）** · 不备份 | telegram.org / desktop.telegram.org / t.me 本机超时；本机 7.3.3 |
| 22 | LocalSend | **LocalSend**（Tien Do Nam） | https://localsend.org/ | 资产带版本：GitHub API `releases/latest` → `LocalSend-1.19.1-windows-x86-64.exe` | `LocalSend.LocalSend` | inno · `/VERYSILENT …`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 本机 1.17.0 |
| 23 | 微信 WeChat | **WeChat / 微信**（腾讯） | https://windows.weixin.qq.com/ | 抓下载页 HTML 取链接：`https://dldir1v6.qq.com/weixin/Universal/Windows/WeChatWin_4.2.2.exe`（页面标 4.2.2(64位)，winget 记 4.2.2.16） | `Tencent.WeChat.Universal` | nullsoft · `/S`（推断） | 官方直链 · 建议备份 | 旧 3.9 线另有滚动 `…/weixin/Windows/WeChatSetup.exe`；本机 4.2.1.11 |
| 24 | QQ | **QQ**（腾讯） | https://im.qq.com/ | 官方配置 JSON `https://qq-web.cdn-go.cn/im.qq.com_new/latest/rainbow/pcConfig.json` → `Windows.ntDownloadX64Url`（当前 9.9.38，**本机实测 403**） | `Tencent.QQ.NT` | exe · `/s`（winget 清单） | 官方直链 · 建议备份 | 实际可下的是 winget 的 `/QQNT/9.9.38/beta/8742bdc3/QQ9.9.38.55173_x64.exe`（206）；本机 9.9.33.51802 |
| 25 | 搜狗输入法 | **搜狗输入法**（Sogou） | https://shurufa.sogou.com/（pinyin.sogou.com 302 过去） | 官网首页 HTML 直接给 `http://ime.gtimg.com/pc/pinyin_guanwang_16.12.0.7354.exe`；winget 另用 `…/pc/build/_sogou_pinyin_16.12.0.7354_0.exe` | `Sogou.SogouInput` | nullsoft · `/S`（推断） | 官方直链 · 建议备份 | 两个官方包版本同、大小差 29,120 字节；本机 16.11.0.7076 |
| 26 | Watt Toolkit / Steam++ | **Watt Toolkit**（原 Steam++，BeyondDimension） | https://steampp.net/ | 资产带版本：GitHub API `releases/latest`（tag 纯版本号 `3.4.0`）→ `Steam++_v3.4.0_win_x64_jit.exe` | 无 | nullsoft · `/S`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 仓库 BeyondDimension/SteamTools；还有 aot 与便携 7z；本机 3.1.2025.0 |
| 27 | 图吧工具箱 | **图吧工具箱 / Tuba Toolbox**（Sunlight Studio / 图拉丁吧） | https://www.tbtool.cn/ | **无直链**：下载页「立即下载」= 小飞机网盘 `https://share.feijipan.com/s/HCi1J97i`，其余是 123云盘/百度/天翼/微云/蓝奏；页面标 `2027.01` 与 sha256 `6733F8E8…621B8138` | 无（`luolangaga.tubatools` 是第三方 WinUI3 重构版，不收） | exe（自解压）· 静默参数未知 | **需自建备份（必须）· 已备份 2025.07R2（预发布 `backup-tubatools-2025.07r2`）** | 假站多，官网只有 tbtool.cn；本机 2025.07 |
| 28 | 百度网盘 | **百度网盘 / Baidu Netdisk**（Baidu） | https://pan.baidu.com/ | 官网页面是 JS、只挂旧链接（7.45.2.1）；最新读 winget manifest（`8.11.7`）→ `https://issuepcdn.baidupcs.com/issue/netdisk/yunguanjia/x64/BaiduNetdisk_8.11.7.101_x64.exe` | `Baidu.BaiduNetdisk` | nullsoft · `/S`（推断） | 官方直链 · 建议备份 | 该 CDN 拒绝 HEAD（405），用 Range GET 验到 560,572,648 字节；本机 8.6.0 |
| 29 | 夸克网盘 | **夸克 Quark**（Quark / 阿里） | https://www.quark.cn/ | **滚动重定向**：`https://download.quark.cn/download/quarkpc?ch=pcquark@homepage_oficial` → 302 `umcdn.quark.cn/…/QuarkPC_V7.7.8.1125_…exe` | `Alibaba.Quark`（另有 `Alibaba.QuarkCloudDrive`，是另一个客户端） | inno · `/VERYSILENT …`（推断） | 官方直链 · 建议备份 | 本机「夸克」7.8.0.1130 来自客户端自更新，公开直链只到 7.7.8.1125 |
| 30 | 钉钉 DingTalk | **DingTalk / 钉钉**（钉钉中国 / Alibaba） | https://www.dingtalk.com/ | 官网主按钮 JS 生成：`https://www.dingtalk.com/win/d/` → 302 `…/win_downloader/20261223142238/dingtalk_downloader.exe`（在线下载器，5,373,800 字节）；页面静态完整包只有无障碍版 `8.2.0` | `Alibaba.DingTalk.Mainland`（winget 停在 7.1.0，见歧义） | nullsoft · `/S`（推断） | 官方直链（**只有在线下载器**）· **必须人工备份完整包** | 本机 8.3.40-Release.260630007；winget 的 Mainland / Overseas 两包都不可靠 |
| 31 | 腾讯会议 Tencent Meeting | **Tencent Meeting / 腾讯会议**（腾讯） | https://meeting.tencent.com/ | 官方接口：`GET https://meeting.tencent.com/web-service/query-download-info?q=<urlencode JSON>&nonce=<16位随机>` → `info-list[0]` 的 `url/version/md5/size`（当前 `3.50.0.441`，308,323,256 字节） | `Tencent.TencentMeeting` | nullsoft · `/SilentInstall=0`（winget 清单） | 官方直链 · 建议备份 | winget 另有主通道 3.51.1.404（`…publish.exe`）；本机 3.47.2.405 |
| 32 | FormatFactory 格式工厂 | **FormatFactory / 格式工厂**（Free Time） | https://www.pcfreetime.com/ | 抓 `http://www.pcfreetime.com/formatfactory/index.php?language=cn` 取 `http://download.pcfreetime.com/FFSetup5.22.0.0.exe` | 无 | exe（7z SFX）· 静默参数未知 | 官方直链 · 建议备份 | `index.html` 是宝塔默认空白页，要用 `index.php`；本机 5.12.0.0 |
| 33 | Obsidian | **Obsidian**（Dynalist Inc.） | https://obsidian.md/ | 资产带版本：GitHub API `releases/latest` → `Obsidian-1.16.2.exe` | `Obsidian.Obsidian` | nullsoft · `/S`（推断） | **上游可镜像（gh-proxy）** · 不备份 | 仓库 `obsidian-releases` 只放 release 资产；本机 1.14.4 |
| 34 | Bandizip | **Bandizip**（Bandisoft） | https://www.bandisoft.com/bandizip/ | **滚动重定向**：`https://www.bandisoft.com/bandizip/dl.php?web` → 302 `bandisoft.okconnect.cn/bandizip/BANDIZIP-SETUP-STD-X64.EXE?auth_key=…`；另有固定名 `https://bandisoft.app/bandizip/BANDIZIP-SETUP-STD-X64.EXE` | `Bandisoft.Bandizip` | exe（7z SFX）· `/S`（winget 清单） | 官方直链 · 建议备份 | **只收官方 Standard 免费版安装包**（8.03）：专业版付费、不接受任何破解/注册机；本机 7.09 |

「静默参数」里标（推断）的是按安装器类型（Inno / NSIS / MSI）的通用参数写的，**没有在本机实测静默安装**，进开发阶段要逐个跑一遍确认；标了「winget 清单」的是 winget-pkgs manifest 的 `InstallerSwitches` 原文（同样没本机实测）。

---

## 2. 镜像与备份的判定规则（主人补充）

对每个软件只需要三种归属之一，`apps/<id>.json` 里写在 `mirror.strategy`：

| `mirror.strategy` | 含义 | 是否自建仓库备份 | 清单里的项 |
|---|---|---|---|
| `upstream_mirror` | 上游本身在 GitHub Releases / 有可被镜像站直接代理的地址（gh-proxy 前缀镜像能覆盖） | **不备份**，镜像站直接指向上游 | opencode、clash-party、mdm、7zip、git、obs-studio、telegram-desktop、localsend、watt-toolkit、obsidian |
| `official_direct` | 上游只有厂商 CDN 直链，不是 GitHub，gh-proxy 这类前缀镜像代理不到 | 不强制；配置里留 `backup.targets`，出问题再补（`backup.required=true` 的两个例外见下） | radmin-vpn、huorong、steam、sunlogin、pdfgear、dsh、nvidia-app、epic-games、audiorelay、potplayer、nodejs、python314、vscode、wechat、qq、sogou-ime、baidunetdisk、quark、dingtalk（只给在线下载器，`backup.required=true`）、tencent-meeting、formatfactory、bandizip |
| `own_backup_required` | 连可用的官方直链都没有（只有网盘） | **必须**由我们人工下载、上传 GitHub Release / GitLab 并固定 sha256 | dragonkms（已备份 26.11.16 到 GitHub Release 预发布 `backup-dragonkms-26.11.16`；GitLab 待补）、tubatools 图吧工具箱（已备份 2025.07R2 → GitHub Release 预发布 `backup-tubatools-2025.07r2`；官网 2027.01 未备；GitLab 待补） |

要点：`official_direct` 是「现在能直接下、但哪天被墙/失效没有镜像可切」的那类，所以配置里保留自行备份的开关；真正必须备份的是拿不到直链的 DragonKMS、图吧工具箱，外加 **钉钉**（官方主下载只发在线下载器 stub，拿不到可离线复现的完整包，所以虽然算 `official_direct`，`backup.required` 也标了 `true`）。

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

### 15. 7-Zip
- 官网 https://www.7-zip.org/ ，下载页 https://www.7-zip.org/download.html（200）。本机 26.02。
- 最新直链怎么来：**版本化直链，没有滚动名**。下载页直接写当前版 `7-Zip 26.07 (2026-12-29)`，页面上的安装包链接全部指向官方 GitHub Releases：`https://github.com/ip7z/7zip/releases/download/26.07/7z2607-x64.msi`（资产名把版本点号去掉：26.07 → 2607）。要取最新就抓下载页 HTML（匹配 `7z(\d{4})-x64.msi`）或 GitHub API `repos/ip7z/7zip/releases/latest`。
- 实测：`https://www.7-zip.org/a/7z2607-x64.exe` HEAD → **302** 到 GitHub 资产；`7z2607-x64.msi` Range GET **206**，2,006,528 字节（sha256 `0b3eed0a…c3b82b`，GitHub API digest 与 winget manifest 26.07 一致）；`7z2607-x64.exe` 1,662,272 字节（sha256 `8e060d5a…0c37e49`）。
- winget：`7zip.7zip` 26.07，manifest 同时列 exe（`/S`）与 msi（wix）；清单主源用 msi，exe 作为备选源。

### 16. Git（Git for Windows）
- 项目页/官网 https://gitforwindows.org/ ，下载按钮指向 GitHub release。本机 2.55.0.3。
- 最新直链怎么来：**资产带版本**。GitHub API `repos/git-for-windows/git/releases/latest` → tag `v2.56.1.windows.2`，资产 `Git-2.56.1.2-64-bit.exe`（tag 去掉 `v`、把 `.windows.` 拼成点 → 2.56.1.2）。
- 实测：`.../download/v2.56.1.windows.2/Git-2.56.1.2-64-bit.exe` Range GET **206**，75,244,576 字节（sha256 `4666c082…bd8b1f`，GitHub digest 与 winget manifest 一致）。同 release 还有 arm64 安装包、MinGit zip、PortableGit。
- winget：`Git.Git` 2.56.1.2，`inno`，`Silent: /SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART`。

### 17. Node.js LTS
- 官网 https://nodejs.org/ ，下载页 https://nodejs.org/en/download 。本机 24.18.0。
- 最新直链怎么来：官方版本索引 `GET https://nodejs.org/dist/index.json`（342,958 字节）→ 取第一条 `lts` 非 `false` 的记录：当前 **v26.15.1**（`lts: "Lithium"`，2026-12-17）→ `https://nodejs.org/dist/v26.15.1/node-v26.15.1-x64.msi`。Node 24 线（Krypton）仍在维护，最新 v24.24.0。没有滚动名，nodejs.org 也没有 GitHub 安装包资产。
- 实测：26.15.1 msi HEAD **200**，36,802,560 字节（sha256 `23756b66…8ff82`，winget manifest）；24.24.0 msi Range GET **206**，33,484,800 字节。
- winget：`OpenJS.NodeJS.LTS` 26.15.1（wix）；另有 `OpenJS.NodeJS` 26.12.1。清单按「当前 LTS 线」记 26.15.1，另留 v24.24.0 的源。

### 18. Python 3.14
- 官网 https://www.python.org/ ，下载页 https://www.python.org/downloads/windows/（200）。本机 3.14.6。
- 最新直链怎么来：**版本化直链**。Windows 下载页里 3.14.x 当前是 `3.14.11` → `https://www.python.org/ftp/python/3.14.11/python-3.14.11-amd64.exe`；或读 winget manifest `Python.Python.3.14`。注意页面顶部「Latest Python 3 Release - Python 3.15.3」是**另一个分支**，别拿它当 3.14。
- 实测：`python-3.14.11-amd64.exe` HEAD **200**，33,396,784 字节（sha256 `6151191b…39dabae`，winget manifest）；release 页 https://www.python.org/downloads/release/python-31411/ 实测 206（52,952 字节 HTML）。
- winget：`Python.Python.3.14` 3.14.11，`burn`（manifest 同时列 32 位 `.exe`、arm64 与便携 zip）。

### 19. Visual Studio Code
- 官网 https://code.visualstudio.com/ ，下载页 https://code.visualstudio.com/Download 。本机 1.129.1（装在 `D:\Microsoft VS Code`，机器级）。
- 最新直链怎么来：**滚动重定向**。`GET https://code.visualstudio.com/sha/download?build=stable&os=win32-x64-user` → 302 到 `https://vscode.download.prss.microsoft.com/dbazure/download/stable/5333c1dd678257d8b3d71cbd683e0923ad2d3d0d/VSCodeUserSetup-x64-1.151.1.exe`（用户级）；把 `os` 换成 `win32-x64` 得到系统级 `VSCodeSetup-x64-1.151.1.exe`。等价入口还有 `https://update.code.visualstudio.com/latest/win32-x64/stable`。
- 实测：两个入口都 HEAD 302 → 200；User 包 261,851,472 字节（sha256 `d83d74ea…8f4da`，winget），System 包 261,850,496 字节（sha256 `1b9d5c76…7ac40b`）。
- winget：`Microsoft.VisualStudioCode` 1.151.1，`inno`，user 与 machine 两个作用域各一个包。

### 20. OBS Studio
- 官网 https://obsproject.com/ ，下载页 https://obsproject.com/download 。本机 32.2.2。
- 最新直链怎么来：**资产带版本**。GitHub API `repos/obsproject/obs-studio/releases/latest` → **33.1.0**（2026-12-29）→ `OBS-Studio-33.1.0-Windows-x64-Installer.exe`；同 release 还有便携 zip 与 arm64。
- 实测：Range GET **206**，194,166,512 字节（sha256 `dd4ad6c5…d1171d`，GitHub digest 与 winget manifest 一致）；便携 zip 236,405,068 字节（资产列表）。
- winget：`OBSProject.OBSStudio` 33.1.0，`nullsoft`。

### 21. Telegram Desktop
- 官网/下载页 https://desktop.telegram.org/ —— **本机网络连不通**（`telegram.org`、`desktop.telegram.org`、`t.me` 用 curl 全部超时 rc=28），官方滚动入口 `https://telegram.org/dl/desktop/win64` 没测到 302。本机 7.3.3。
- 最新直链怎么来：改用官方发布渠道 GitHub `telegramdesktop/tdesktop`：API `releases/latest` → tag `v7.6.0`（2026-12-29）→ 资产 `td-setup-win-x64-7.6.0.exe`（同 release 有 x86/arm 安装包与 `td-portable-*` zip）。
- 实测：Range GET **206**，71,542,088 字节（sha256 `d5ab9a27…cd525870`，GitHub digest 与 winget manifest 一致）。
- winget：`Telegram.TelegramDesktop` 7.6.0，`inno`。

### 22. LocalSend
- 官网 https://localsend.org/ ，下载页 https://localsend.org/download 。本机 1.17.0。
- 最新直链怎么来：GitHub `localsend/localsend` `releases/latest` → **v1.19.1**（2026-12-12）→ `LocalSend-1.19.1-windows-x86-64.exe`（另有 `-windows-x86-64.zip` / `-windows-arm-64.zip` 便携版）。
- 实测：Range GET **206**，19,942,288 字节（sha256 `3769facc…83df98a`，GitHub digest 与 winget manifest 一致）。
- winget：`LocalSend.LocalSend` 1.19.1，`inno`。

### 23. WeChat（微信）
- 官网/下载页 https://windows.weixin.qq.com/ （200）。本机 4.2.1.11。
- 最新直链怎么来：**版本化链接直接写在页面 HTML 里**（不用 JS）：「下载 4.2.2 (64位)」→ `https://dldir1v6.qq.com/weixin/Universal/Windows/WeChatWin_4.2.2.exe`（文件名只到第三段版本号）；「下载 3.9.12」→ `…/weixin/Windows/WeChatSetup_x86.exe`（同目录还有 64 位的滚动名 `WeChatSetup.exe`）。抓页面 HTML 匹配 `WeChatWin_(\d+\.\d+\.\d+)\.exe` 即可。
- 实测：`WeChatWin_4.2.2.exe` HEAD **200**，262,174,896 字节（sha256 `6712eddb…c7984c1b00`，winget manifest）；旧 3.9 滚动 `WeChatSetup.exe` 200，283,125,176 字节。
- winget：`Tencent.WeChat.Universal` 4.2.2.16（4.x 线）；老包 `Tencent.WeChat` 3.9.12.57 用的就是 `WeChatSetup.exe`。

### 24. QQ
- 官网 https://im.qq.com/ ，下载页 https://im.qq.com/index/#/windows（SPA）。本机 9.9.33.51802。
- 最新直链怎么来：官网页面调官方配置 **`https://qq-web.cdn-go.cn/im.qq.com_new/latest/rainbow/pcConfig.json`**（200，1,581 字节）：`Windows.version = 9.9.38`、`updateDate 2026-12-16`、`ntDownloadX64Url = https://qqdl.gtimg.cn/qqfile/QQNTV2/9.9.38/release/4bf75e37/QQ_9.9.38_261216_x64_01.exe`（路径带构建 hash，每版都变）。
- 实测：配置 JSON 200；它给的 `ntDownloadX64Url` 在本机 **403**（0 字节，换 UA/Referer 一样）。同一版本 winget manifest 的 `https://qqdl.gtimg.cn/qqfile/QQNT/9.9.38/beta/8742bdc3/QQ9.9.38.55173_x64.exe` Range GET **206**，334,427,312 字节（sha256 `210da461…b627e45`）。
- winget：`Tencent.QQ.NT` 9.9.38.55173，`exe`，`Silent: /s`；另有老包 `Tencent.QQ` 9.5.3.28008（旧版 QQ）。

### 25. 搜狗输入法
- 官网 https://pinyin.sogou.com/ → 302 到 https://shurufa.sogou.com/（200）。本机 16.11.0.7076（`C:\Program Files (x86)\SogouInput`）。
- 最新直链怎么来：**官网首页 HTML 里就是版本化直链** `http://ime.gtimg.com/pc/pinyin_guanwang_16.12.0.7354.exe`（`guanwang` = 官网包）；winget manifest 用的是另一个官方包 `https://ime.gtimg.com/pc/build/_sogou_pinyin_16.12.0.7354_0.exe`。两个都没有滚动名。抓首页匹配 `pinyin_guanwang_(\d+\.\d+\.\d+\.\d+)\.exe`。
- 实测：官网包 HEAD **200**，255,159,240 字节（http/https 都 200）；winget 包 HEAD 200，255,130,120 字节（sha256 `aa4e16dd…f69de09`）。两个包差 29,120 字节。
- winget：`Sogou.SogouInput` 16.12.0.7354，`nullsoft`（下载前 300KB 有 NSIS 签名）。

### 26. Watt Toolkit（原 Steam++）
- 官网 https://steampp.net/ ；下载页/仓库 https://github.com/BeyondDimension/SteamTools/releases/latest 。**winget 没有包**（搜 Watt Toolkit / Steam++ 均无）。本机 3.1.2025.0（注册表键名还叫 Steam++，Publisher 江苏蒸汽凡星科技）。
- 最新直链怎么来：GitHub `BeyondDimension/SteamTools` `releases/latest` → tag **3.4.0**（无 `v` 前缀，2026-12-09）→ `Steam++_v3.4.0_win_x64_jit.exe`（默认）、`…_aot.exe`，以及对应 `.7z` 便携版。
- 实测：`jit.exe` Range GET **206**，78,727,184 字节（sha256 `a5dc8c17…6dc569ac`，GitHub digest），文件头是 Nullsoft NSIS；`aot.exe` 47,586,280 字节、`jit.7z` 76,237,366 字节（资产列表）。

### 27. 图吧工具箱（特殊项）
- 官网 https://www.tbtool.cn/ ，下载页 https://www.tbtool.cn/download/ （200）。**没有直链**：页面「立即下载」按钮就是小飞机网盘分享 `https://share.feijipan.com/s/HCi1J97i`，另有 123云盘 / 百度 / 天翼 / 微云 / 蓝奏（分主安装包、传统版、绿色版 7z 三组，带提取码）。页面标 **最新版本 2027.01**、文件哈希 `6733F8E8992E647B16102A20CFD809476A73F28784E768BA8B43DAED621B8138`（sha256）。本机 2025.07（`C:\图吧工具箱\图吧工具箱202507`）。
- 处理方式：与 DragonKMS 同类 → **必须人工下载 → 上传我们自己的 GitHub Release / GitLab → 清单固定 sha256**；升级也要人工重做。2027-01-01 已用本机安装包做备份：`D:\BaiduNetdiskDownload\图吧工具箱2025.07R2安装包.7z`（196,975,734 字节，sha256 `64cc197c1145e82c1eebf7483d37fa206efbbc2974f60bde3d45c59528c47b0a`）→ GitHub Release 预发布 `backup-tubatools-2025.07r2`（资产 `Tubatools-2025.07R2-setup.7z` + `.sha256`）。**官网当前 2027.01 仍未备份**。
- 风险：官网声明曾被必应屏蔽、搜索结果前排是仿站（含木马）；官方域名只有 tbtool.cn，并声明从不提供夸克网盘/迅雷网盘链接。winget 上的 `luolangaga.tubatools` 与商店「图吧工具箱winui3」是第三方 WinUI3 重构版，不是原作者（Sunlight Studio）的作品。

### 28. 百度网盘
- 官网 https://pan.baidu.com/ ，下载页 https://pan.baidu.com/download （页面 200，但是 JS 渲染）。本机 8.6.0。
- 最新直链怎么来：**官网不在 HTML 里给最新直链**（页面 JS bundle 里还硬编码着 `BaiduNetdisk_7.45.2.1.exe`，2024-11-25；另有 `issuecdn.baidupcs.com/.../channel/BaiduNetdisk_bydh_7.43.0.4.exe`，更旧）。最新版读 winget manifest `Baidu.BaiduNetdisk`（当前 **8.11.7**）→ `https://issuepcdn.baidupcs.com/issue/netdisk/yunguanjia/x64/BaiduNetdisk_8.11.7.101_x64.exe`（x64）/ `…/yunguanjia/BaiduNetdisk_8.11.7.101.exe`（32 位）。`BaiduNetdisk.exe`、`BaiduNetdisk_x64.exe` 都 404（无滚动名）。
- 实测：该 CDN 拒绝 HEAD（**405**），用 Range GET：x64 **206**，560,572,648 字节（sha256 `ee21dc62…79eae78`，winget）；32 位 516,279,968 字节；旧 7.45.2.1 408,513,144 字节。
- winget：`Baidu.BaiduNetdisk` 8.11.7，`nullsoft`。

### 29. 夸克 Quark
- 官网 https://www.quark.cn/ 。本机「夸克」7.8.0.1130（`C:\Program Files\Quark`，Publisher 广州市动悦信息技术有限公司）。
- 最新直链怎么来：**滚动重定向** `GET https://download.quark.cn/download/quarkpc?ch=pcquark@homepage_oficial` → 302 → `https://umcdn.quark.cn/download/37212/quarkpc/pcquark@homepage_oficial/QuarkPC_V7.7.8.1125_pc_pf30002_(zh-cn)_release_(Build3384415-1000-x64).exe`。官网首页 HTML 的 `downloadConfig.downloadLink` 挂的是 2024 年的 `QuarkPC_V1.2.5.25`（`pcquark@store_guanwang`），不要用它。
- 实测：滚动入口 Range GET **206**，417,967,544 字节；版本化 umcdn 链接 sha256 `b3c61749…998c32c`（winget manifest `Alibaba.Quark` 7.7.8.1125）。
- 本机 7.8.0.1130 是客户端自己更新上去的：`build_info.json` 写 `product_channel = pcquark@homepage_oficial@999`、`output_exe_name = QuarkPC_V7.8.0.1130_windows_pf5001_(zh-cn)_release_999_(Build261231161859)`；按这个命名去拼 umcdn 直链 **404**，公开直链目前只到 7.7.8.1125。
- winget：`Alibaba.Quark` 7.7.8.1125（`inno`）；另有 `Alibaba.QuarkCloudDrive` 3.24.0（夸克网盘客户端，另一个产品）。

### 30. 钉钉 DingTalk（官方只发在线下载器）
- 官网 https://www.dingtalk.com/ ，下载页 https://www.dingtalk.com/download （200，JS 渲染）。本机 8.3.40-Release.260630007（`C:\Program Files (x86)\DingDing`）。
- 最新直链怎么来：页面 Windows 主按钮不是 `<a href>`；本机用 Orca 浏览器点出跳转地址 `https://www.dingtalk.com/win/d/` → **302** 到 `https://dtapp-pub.dingtalk.com/dingtalk-desktop/win_downloader/20261223142238/dingtalk_downloader.exe`（**在线下载器**，不是完整包；curl 直接请求 `/win/d/` 也能复现 302）。页面静态 HTML 里唯一的完整安装包链接是内嵌 JSON 的 `winAccessibilityDownloadLink`（Windows **无障碍版**）`https://dtapp-cast.dingtalk.com/202908242023/4090273bee39319286ee77436ca0b845/dingtalk-desktop/win_installer/Release/DingTalk_v8.2.0.260119001.exe`。
- 实测：下载器 Range GET **206**，5,373,800 字节，Last-Modified 2026-12-23，Content-MD5(base64) `5hVwGtzG34ftND/LX7GBUw==`；无障碍版完整包 HEAD **200**，460,186,048 字节。
- 版本：客户端版本号直链里读不到，本机 8.3.40-Release.260630007 是已知最新。winget 的 `Alibaba.DingTalk.Mainland` 停在 7.1.0-Release.10199111（2023-10-30）；`Alibaba.DingTalk.Overseas` 追到 8.3.10-Release.260413002，但 InstallerUrl 指向 `…/Release/overseas/DingTalk_v8.2.13.260209001.exe`（海外构建）；winget-pkgs issue #362604 记录过这两包互相串改。
- 结论：`official_direct`（有官方 302 入口），但只拿到在线下载器 → `backup.required = true`，离线兜底要人工拿完整包自建备份。

### 31. 腾讯会议 Tencent Meeting
- 官网 https://meeting.tencent.com/ ，下载页 https://meeting.tencent.com/download/ （200，Next.js）。本机 3.47.2.405。
- 最新直链怎么来：页面调官方接口 **`GET https://meeting.tencent.com/web-service/query-download-info?q=<urlencode(JSON)>&nonce=<16 位随机串>`**（POST 返回 404），其中 `q = [{"package-type":"app","channel":"0300000000","arch":"x86_64","platform":"windows"}]` → `info-list[0]` 给 `version / url / md5 / size`。
- 实测：接口 200，返回 `version = 3.50.0.441`、`size = 308,323,256`、`md5 = 95d008a86700804484d09909d359e00a`、`url = https://updatecdn.meeting.qq.com/cos/95d008a86700804484d09909d359e00a/TencentMeeting_0300000000_3.50.0.441_x86_64.publish.officialwebsite.exe`（HEAD **200**）。
- winget：`Tencent.TencentMeeting` 3.51.1.404（主通道 `…/c342024d6e00c6a6fbfaa4ae53e54447/TencentMeeting_0300000000_3.51.1.404_x86_64.publish.exe`，HEAD 200，311,666,240 字节，sha256 `76413023…4d677e`），比官网接口给的 3.50.0.441 新一个小版本；`nullsoft`，`Silent: /SilentInstall=0`。

### 32. FormatFactory 格式工厂
- 官网 http://www.pcfreetime.com/ （200）→ 中文页 `http://www.pcfreetime.com/formatfactory/index.php?language=cn`（200）。注意 `/formatfactory/index.html` 返回的是宝塔默认空白页，`download.php` / `freedownload.php` 都 404。本机 5.12.0.0。
- 最新直链怎么来：**中文页 HTML 里的 href 就是版本化直链** `http://download.pcfreetime.com/FFSetup5.22.0.0.exe`（页面还挂旧版 `http://public.pcfreetime.com/FFSetup4.10.5.0.exe` 与 `/public/FFSetupLatest.exe.torrent`）。`public.pcfreetime.com/pure/FFSetupPureLatest.exe` 实测 **404**（没有滚动名）。
- 实测：`FFSetup5.22.0.0.exe` Range GET **206**，170,588,782 字节；官网没公布 sha256。
- winget **没有包**（`winget search FormatFactory` 无结果）。安装包前 3MB 是 7z SFX（没有 NSIS/Inno 签名），静默参数未知。

### 33. Obsidian
- 官网 https://obsidian.md/ ，下载页 https://obsidian.md/download 。本机 1.14.4。
- 最新直链怎么来：GitHub `obsidianmd/obsidian-releases` `releases/latest` → **v1.16.2**（2026-12-22）→ `Obsidian-1.16.2.exe`（同 release 还有 `obsidian_1.16.2_amd64.deb`、dmg、AppImage、apk 等；仓库只放 release 资产）。
- 实测：Range GET **206**，250,394,528 字节（sha256 `7091e2cb…461d7f4c`，GitHub digest 与 winget manifest 一致）。
- winget：`Obsidian.Obsidian` 1.16.2，`nullsoft`。

### 34. Bandizip
- 官网 https://www.bandisoft.com/bandizip/ （200），页面写 **Latest version: v8.03 - December 20, 2026**。本机 7.09。
- 最新直链怎么来：**滚动重定向** `GET https://www.bandisoft.com/bandizip/dl.php?web` → 302 `https://bandisoft.okconnect.cn/bandizip/BANDIZIP-SETUP-STD-X64.EXE?auth_key=…&crc=…`（按地区分 CDN）。另有固定名直链 `https://bandisoft.app/bandizip/BANDIZIP-SETUP-STD-X64.EXE`（winget manifest 用的就是它）。
- 实测：`dl.php?web` 302 → 200，12,788,784 字节；`bandisoft.app` 固定名 HEAD **200**，同样 12,788,784 字节（sha256 `2680c492…d898a2`，winget manifest 8.03）。ARM64 版是 `BANDIZIP-SETUP-STD-A64.EXE`。
- 许可：**只收官方安装包** —— 免费版（Bandizip Standard，`STD` 安装包，功能有限制/带广告）与付费的 Professional 专业版；专业版请到官网购买 License，**不收任何破解、注册机、免广告补丁**。官网只挂最新 8.03，旧 7.09 的官方安装包本轮没找到。
- winget：`Bandisoft.Bandizip` 8.03，`exe`，`Silent: /S`、`SilentWithProgress: /auto`（文件前 3MB 是 7z SFX 结构）。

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
| 版本化直链的滚动性 | radmin-vpn / pdfgear / sunlogin / nvidia-app / epic / audiorelay 等「抓页面 / 调厂商接口 / 读 winget manifest」拿最新版的方式，都需要在客户端实现「取最新版号」这一步（见 §5）。新增 20 个里同类的：7zip、git、obs-studio、telegram-desktop、localsend、watt-toolkit、obsidian（GitHub API）、nodejs（dist/index.json）、python314、wechat、sogou-ime、formatfactory（抓页面）、vscode、quark、dingtalk、bandizip（重定向）、tencent-meeting、qq（厂商接口）、baidunetdisk（winget manifest）。 |
| 7-Zip msi vs exe | 清单主源用 `.msi`（winget 也是 msi/wix）；7-Zip 传统的 `.exe` 安装器（`/S`）作为备选源。 |
| Git 版本号 | Git 本体 2.56.1 vs Windows 构建 2.56.1.2（release tag 是 `v2.56.1.windows.2`）；安装包文件名用后者。 |
| Node.js「LTS」哪条线 | 当前 LTS 主线是 26.x（Lithium，26.15.1）；本机 24.18.0 属 24.x（Krypton）维护线（最新 24.24.0，另列源）。清单 `observedVersion` 取当前 LTS 主线。 |
| Python 3.14 | python.org 最新 Python 3 是 3.15.3；清单按用户给的 3.14 线收（wingetId `Python.Python.3.14`，当前 3.14.11）。 |
| VS Code 安装器 | User 安装包（免管理员，winget 默认）与 System 安装包两个官方都提供；清单主源用 User。 |
| Telegram 官方滚动入口 | `telegram.org` / `desktop.telegram.org` / `t.me` 在本机全部超时，`https://telegram.org/dl/desktop/win64` 没实测到 302；以 GitHub `telegramdesktop/tdesktop` release 为主源。 |
| 微信 4.x vs 3.9 | winget 两个包：`Tencent.WeChat.Universal` 4.2.2.16 / `Tencent.WeChat` 3.9.12.57；4.x 安装包名只到第三段（`WeChatWin_4.2.2.exe`），第四段只在页面/winget 版本号里。 |
| QQ 配置直链 403 | 官方 `pcConfig.json` 的 `Windows.ntDownloadX64Url` 本机实测 403；实际可下的是 winget 的 `/QQNT/9.9.38/beta/8742bdc3/QQ9.9.38.55173_x64.exe`（206）。两者版本号同为 9.9.38。 |
| 搜狗两个官方包 | `pinyin_guanwang_16.12.0.7354.exe`（官网首页，255,159,240 字节）vs `_sogou_pinyin_16.12.0.7354_0.exe`（winget，255,130,120 字节）；版本相同、大小差 29,120 字节。 |
| Watt Toolkit 改名 | Steam++ → Watt Toolkit；仓库仍是 `BeyondDimension/SteamTools`，资产名仍带 Steam++；有 jit / aot 两种发行版；winget 没有包。 |
| 图吧工具箱 | 只有网盘、没有直链（连「立即下载」都是小飞机网盘）；官网唯一域名 `tbtool.cn`（必应搜出来的是假站）；winget 的 `luolangaga.tubatools` / 商店「图吧工具箱winui3」是第三方 WinUI3 重构版，不是原作者；2025.07R2 已自建备份（`backup-tubatools-2025.07r2`）。 |
| 百度网盘直链 | 官网页面不吐最新直链（JS bundle 停在 7.45.2.1），版本取 winget manifest 8.11.7；该 CDN 拒绝 HEAD（405），用 Range GET 验的。 |
| 夸克 | 本机「夸克」7.8.0.1130 = winget `Alibaba.Quark`；winget 另有 `Alibaba.QuarkCloudDrive` 3.24.0（另一个客户端）；公开直链只到 7.7.8.1125（本机 7.8.0.1130 来自客户端自更新）。 |
| 钉钉 | winget `Alibaba.DingTalk.Mainland` 停在 7.1.0（2023）、`Alibaba.DingTalk.Overseas` 指向海外构建（winget-pkgs issue #362604）；官网只发在线下载器（`/win/d/` → `dingtalk_downloader.exe`），静态完整包只有无障碍版 8.2.0。 |
| 腾讯会议 | 官网接口给 3.50.0.441（`officialwebsite` 构建），winget 给主通道 3.51.1.404；接口只能 GET + `q`（URL 编码 JSON 数组）+ `nonce`（16 位随机串），POST 404。 |
| FormatFactory | `/formatfactory/index.html` 是宝塔默认空白页，要用 `index.php`；安装器是 7z SFX、静默参数未知；没有 winget 包。 |
| Bandizip 免费版 / 专业版 | 只收官方 Standard 免费版安装包（8.03）；专业版要官网买 License，**不收任何破解/注册机/补丁**；官网只挂最新 8.03，旧版 7.09 的官方安装包没找到。 |
| GitHub 下载域（本机网络） | 本机对 `github.com` 的 HEAD 会超时，但 GET Range 通（release 资产落在 `release-assets.githubusercontent.com`）；本轮所有 GitHub 资产都用 GET Range 206 + GitHub API digest 核实，没用 HEAD。 |
| 新 20 个的静默参数 | 除 winget manifest 明写的几个（7-Zip `/S`、Git、Bandizip `/S`、QQ `/s`、腾讯会议 `/SilentInstall=0`）外，仍是按安装器类型推断，**未在本机实测**；FormatFactory / 图吧工具箱 是 7z SFX/自解压，静默参数未知。 |

---

## 5. 「官方最新版直链」的几种取法（客户端实现要支持）

| 类型（`latest.resolver.kind`） | 说明 | 谁用 |
|---|---|---|
| `fixed`（固定名滚动链接） | URL 永远不变，内容就是最新版 | steam、opencode 更新接口、dsh（dsh-latest-…）、potplayer（Version/Latest/） |
| `redirect` | 一个稳定 URL 302 到带版本号的最终文件 | 火绒（downloadHr60.php）、opencode（update/api/latest）、vscode（code.visualstudio.com/sha/download）、quark（download.quark.cn/download/quarkpc）、bandizip（bandisoft.com/bandizip/dl.php?web）、dingtalk（dingtalk.com/win/d/ → 在线下载器） |
| `github_latest_asset` | 无固定名；用 GitHub API `releases/latest`（或 release 里的 `latest.yml`）拼资产名 | clash-party、mdm、git、obs-studio、telegram-desktop、localsend、watt-toolkit、obsidian |
| `vendor_api` / `scrape_page` | 调厂商 JSON 接口或抓官网页面 HTML 提取当前版本 | sunlogin（client-api.oray.com）、radmin-vpn、pdfgear、audiorelay、nvidia-app、huorong（同时也是 redirect）、nodejs（nodejs.org/dist/index.json）、tencent-meeting（web-service/query-download-info）、qq（pcConfig.json）、7zip（7-zip.org/download.html）、python314（python.org/downloads/windows）、wechat（windows.weixin.qq.com）、sogou-ime（shurufa.sogou.com）、formatfactory（pcfreetime.com/formatfactory/index.php） |
| `winget_manifest` | 读 winget-pkgs 最新版本目录里的 `InstallerUrl`（版本 + SHA256 都在） | epic-games、baidunetdisk |
| `manual` | 人工下载 + 我们自己的备份（dragonkms 已把 26.11.16 备份到 GitHub Release 预发布，见 §3-8） | dragonkms（已备 26.11.16）、tubatools 图吧工具箱（已备 2025.07R2） |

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
