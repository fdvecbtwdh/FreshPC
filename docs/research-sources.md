# 调研：官方最新直链 · 仓库备份 · 多镜像 · 测速回退

> 调研日期：2027-01-01

## 1. 每个软件的「官方最新版直链」怎么来

- **GitHub 项目**：`https://github.com/<owner>/<repo>/releases/latest/download/<asset>`（官方支持，跳过 draft/prerelease，资产名要固定）。
  <https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases>
- **winget manifest**（schema 1.28）：`manifests/<首字母>/<Publisher>/<Package>/<Version>/<Id>.installer.yaml`，`InstallerUrl`、`InstallerSha256`、`InstallerType` 必填。
  <https://github.com/microsoft/winget-pkgs/blob/master/doc/manifest/schema/1.28.0/installer.md>
  - 取最新版：`GET api.github.com/repos/microsoft/winget-pkgs/contents/manifests/<l>/<Publisher>/<Package>` 列版本目录 → 取最大语义化版本 → raw 读 yaml。未认证 API 60 次/小时/IP。
  - **InstallerUrl 绑定具体版本 + SHA256，不是永远最新**；winget 校验禁止跳转链接（`Validation-Indirect-URL`），"永远指向最新版的 vanity URL" 会报 `Error-Hash-Mismatch`。
    <https://github.com/microsoft/winget-pkgs/blob/master/doc/ValidationFailureGuide.md>
  - → 要么每次重查最新 manifest，要么用厂商自己的滚动直链。
- 其它数据源：Chocolatey `chocolateyInstall.ps1` 的 `$url`/`$version`；Scoop bucket 的 `autoupdate.url`（`$version` 模板）。
  <https://github.com/ScoopInstaller/Scoop/wiki/App-Manifest-Autoupdate>

## 2. 仓库里放备份：GitHub Release 可行

- 单资产 < 2 GiB、单 Release ≤ 1000 个资产；单 Release 总大小/带宽无硬上限；`.git` 磁盘上限 10 GB。
  <https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases>
  <https://docs.github.com/en/repositories/creating-and-managing-repositories/repository-limits>
- 注意 Acceptable Use Policy §9：显著过量占用带宽/文件托管可能被限流或删库 —— 当兜底备份，不当公共 CDN。
  <https://docs.github.com/en/site-policy/acceptable-use-policies/github-acceptable-use-policies>
- 备份要随上游升版重算 SHA256。

## 3. 镜像（参考 SteamLAN 的做法）

| 类型 | 现状 |
|---|---|
| gh-proxy 前缀 `<mirror>/<完整 GitHub URL>` | 2026-12 社区实测仍可用：`gh-proxy.com`、`gh-proxy.org`、`v4.gh-proxy.org`、`xsadwsd.kdns.fr`、`github.ednovas.xyz`、`tvv.tw`、`fastgit.cc`。`ghproxy.imciel.com` 维护者已请求移除；`ghfast.top`、`ghproxy.net` 等已被剔除。要保留「健康探测 + 热更新」 |
| jsDelivr `/gh/` | **不能代理 Release 资产**（只能 Git 仓库文件，单文件 >20MB 不支持）→ 只用来镜像 JSON/YAML 小文件 |
| GitLab Generic Package Registry | 可照搬 SteamLAN：`PUT /projects/:id/packages/generic/:name/:version/:file` 上传，公开项目匿名 `GET`，单文件 ≤5 GB，不计入 Free 10GiB 仓库配额 |
| winget | 官方文档未见镜像/测速回退机制 |

来源：<https://zachthinking.github.io/posts/github-proxy-mirror/>、<https://github.com/bcggxx/fast-clone/releases/tag/mirror-status>、<https://github.com/qfw66/xiugou-tv/issues/67>、<https://github.com/jsdelivr/jsdelivr/issues/18203>、<https://docs.gitlab.com/user/packages/generic_packages/>

## 4. 测速与回退

- **样本法**：`Range: bytes=0-262143` 拉 256 KB，只接受 `206`（返回 200 大包马上中止），分别记 TTFB 与传输耗时；HEAD 只测延迟、不判吞吐。
- **窗口**：100 KB/s 下 256 KB ≈ 2.56 s → 2–3 s 窗口、单源超时 4–5 s；连续 2 次低于 100 KB/s 再切下一个源，避免冷启动误判。
- 业界参照：aria2 `--lowest-speed-limit=100K` + `--uri-selector=adaptive`（用历史速度选源）。

来源：<https://aria2.github.io/manual/en/html/aria2c.html>、<https://github.com/RC1844/FastGithub>

## 5. 配置结构（设计建议）

两份可热更新 JSON（文件放仓库 raw，读取走镜像/CDN，拉取失败保留旧文件）：

- `mirrors.json`：`{id, kind: gh_proxy_prefix|gitlab_generic|jsdelivr_repo, urlTemplate, enabled, priority, lastProbe, health}`
- `apps.json`：`{id, wingetId, version, sha256, pinnedSourceId?, sources: [{id, kind: official|github_release|own_github_backup|own_gitlab, url|template, sha256, priority, sizeBytes, enabled}]}`

要点：模板变量 `{OFFICIAL_URL}/{VERSION}/{ASSET}/{TAG}/{OWNER}/{REPO}`；镜像在运行时由前缀 + 基础 URL 生成（不写 N×M 组合）；所有下载验 SHA256；`pinnedSourceId` 给设置页手选；更新用 `If-None-Match` + 原子替换。
