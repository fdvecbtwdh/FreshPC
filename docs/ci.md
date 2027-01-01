# CI：push 到 main 自动构建并发布 Release

工作流：`.github/workflows/build-release.yml`（name: `Build & Release`）。

## 触发与流程

- 触发：`push` 到 `main`，另加 `workflow_dispatch`（可在 Actions 页手动跑）。
- 权限：`permissions: contents: write`，用内置 `GITHUB_TOKEN`（`secrets.GITHUB_TOKEN`）发布。
- 并发：`concurrency: group: build-release-main, cancel-in-progress: false`，两次 push 串行，避免撞 tag / 抢 latest。
- 步骤：
  1. `actions/checkout@v4`
  2. `actions/setup-node@v4`（Node 22，`cache: npm`）
  3. `dtolnay/rust-toolchain@stable`，`targets: x86_64-pc-windows-msvc`
  4. `Swatinem/rust-cache@v2`（`workspaces: src-tauri -> target`）
  5. `npm ci`
  6. `npm run tauri build` → 产物 `src-tauri/target/release/freshpc.exe`（`bundle.active=false`，只出 exe）
  7. 算版本 / tag（见下）
  8. 打包资产：`dist-release/FreshPC.exe`、`FreshPC.exe.sha256`、`latest.json`
  9. `gh release create ... --latest --generate-notes`（并先删同名旧 release/tag，重跑幂等）
  10. 校验：`gh release view` 确认三个资产都在，`gh release list` 确认该 release 是 `isLatest`，再轮询 `GET /repos/fdvecbtwdh/FreshPC/releases/latest`（和 `check_self_update()` 同一个接口，最长等 120 秒，因为该响应有 ~60 秒 CDN 缓存）确认 `tag_name`、`FreshPC.exe` 与 sha256（资产 `digest`）都对得上。

job 上有 `if: github.ref == 'refs/heads/main'`：`workflow_dispatch` 可以从任意分支手动触发，但只有 main 上才会真的发布。

## 版本 / tag 方案

```
base    = src-tauri/tauri.conf.json 的 version（当前 0.1.0，要求 X.Y.Z）
version = <base>.<GITHUB_RUN_NUMBER>       例：0.1.0.7
tag     = v<version>                      例：v0.1.0.7
```

- 第 4 段是 workflow 的 `run_number`（每次运行 +1），所以**每次 push 到 main 都有新 tag、不撞号**。
- 为什么不用 `-rc.N` / `+build.N` 后缀：`selfupdate.rs` 的 `version_newer()` 会 `split(['-', '+'])` 只取前面的数字段——`0.1.0-rc.7` 会被当成 `0.1.0`，比当前版本 `0.1.0` 不新，更新提示永远不出现。第 4 段数字则会被正常比较：
  - `0.1.0.7` vs 当前 `0.1.0`（`env!("CARGO_PKG_VERSION")` = `0.1.0`）→ 数字段 `[0,1,0,7] > [0,1,0]` → 有更新。
  - `0.1.0.8 > 0.1.0.7`；`0.1.0.100 > 0.1.0.99`（按数字比，不是字符串）。
- 以后改 `tauri.conf.json` 的 version 为 `0.2.0`，tag 变 `v0.2.0.<run_number>`，同样比所有 `0.1.0.*` 新。
- `Cargo.toml` 的 version 是编译进 exe 的「当前版本」，不要跟着每次 CI 改；只有发真正的语义版本时才一起改。
- 重跑同一次 workflow run（Re-run jobs）时 `run_number` 不变，发布步骤会先 `gh release delete <tag> --yes --cleanup-tag` + 删远端 tag，再重建，所以重跑不会失败也不会留重复。

## Release 资产

| 资产 | 内容 |
|---|---|
| `FreshPC.exe` | `src-tauri/target/release/freshpc.exe` 的副本，固定名 |
| `FreshPC.exe.sha256` | `<hex>  FreshPC.exe` 文本 |
| `latest.json` | 机器可读元数据（见下） |

`latest.json` 字段：`version`（不带 v）、`tag`（带 v）、`asset` / `assetName`（`FreshPC.exe`）、`assetUrl`、`releaseUrl`、`sha256`、`size`、`publishedAt`（UTC ISO8601）、`commit`、`notes`、`assets[]`（`{name, sha256, size}`）。

### 与 `src-tauri/src/selfupdate.rs` 的对接（已核对源码）

- `check_self_update()` 读 `https://api.github.com/repos/fdvecbtwdh/FreshPC/releases/latest` → 取 `tag_name`，去掉前导 `v`/`V` 作为 `latestVersion`，所以 `v0.1.0.7` → `0.1.0.7`。
- 该接口返回的是 GitHub 标记为 **latest** 的 release；工作流用 `--latest` 发布，保证新 release 就是 latest。
- 回退路径 `releases/latest` 页面重定向拿 tag 也能解析 `v0.1.0.7`（`parse_tag_from_url`）。
- `download_self_update(None)` 在资产里筛 `.exe` 结尾的，按 `(名字含 freshpc, 名字含 portable, 大小)` 取最大 → 只有 `FreshPC.exe` 一个 exe 资产，且含 `freshpc`，必然选中。
- 下载后若 release 资产带 `digest`（`sha256:<hex>`）会校验；我们另附 `FreshPC.exe.sha256`（以及 `latest.json` 里的 `sha256`/`size`）供人工 / 外部校验。

## 已知限制

- **exe 内部的「当前版本」仍是 `0.1.0`**：`selfupdate.rs` 用 `env!("CARGO_PKG_VERSION")`，而 CI 不改 `src-tauri/**`，所以 `v0.1.0.N` 的 exe 自检时 `0.1.0.N > 0.1.0` 恒为真 → 装好最新构建后仍会显示「有更新」，下载到的就是最新 release 的同一个 exe（语义上等于「每次 push 都是新的构建」通道）。替换自身目前本身也是 TODO。要精确比较，需要以后在构建时把 build 号注入 exe（例如 `build.rs` 生成 `RELEASE_VERSION` 常量），或在发正式版本时同步提升 `Cargo.toml` / `tauri.conf.json` 的 version。
- **构建期间 main 前进**：若这次构建的几分钟里 main 上又有新提交（尤其改了 `.github/workflows/`），用 `GITHUB_TOKEN` 为旧 commit 建 tag/release 可能被 GitHub 拒绝（403，`GITHUB_TOKEN` 没有 `workflows` 写权限）。缓解：重跑/等下一次 push；频繁并发时改用带 `workflows: write` 的 PAT 或 GitHub App token。
- `workflow_dispatch` 手动触发也消耗 `run_number`，所以第一次发布不一定正好是 `v0.1.0.1`，只是不小于它。

## 本地能验证的 / 不能验证的

本地已验证（2027-01-01）：

- 工作流 YAML 用 PyYAML 解析通过（`on` / `permissions` / `concurrency` / `if` / 10 个 step 齐全），文件无 BOM（UTF-8）。
- 把「Compute version and tag」「Package release assets」两段 PowerShell 抽出来在临时目录（`tauri.conf.json` + 假 exe 123456 字节，`BUILD_NUMBER=7`）实跑，退出码 0：
  - 输出 `version=0.1.0.7`、`tag=v0.1.0.7`；
  - 生成 `FreshPC.exe`（sha256 `1c2381…c3cc`）、`FreshPC.exe.sha256`、`latest.json`（JSON 结构见上，含全部字段）。
- `version_newer()` 规则用等价脚本复核：`0.1.0.7 > 0.1.0`、`0.1.0.7 > 0.1.0.6`、`0.1.0.7 !> 0.1.0.7`、`0.1.0.100 > 0.1.0.99`、`0.2.0.1 > 0.1.0.999` 全部符合预期。
- `gh` 2.97.0 实测：`gh release view --json isLatest` 不存在（已改用 `gh release list --json tagName,isLatest`）；`--notes-file` + `--generate-notes` 不冲突（自定义说明前置到自动生成的 notes）；`gh auth status` 已登录 `fdvecbtwdh`，token 含 `repo` + `workflow`；远端 `fdvecbtwdh/FreshPC` 公开，默认分支 `main`，当前没有已存在的 release / tag。
- 独立 reviewer 复查了 tag/资产名与 `selfupdate.rs` 的兼容性、YAML 表达式、pwsh 脚本、gh 参数、并发/权限，提出的问题（`isLatest` 字段、BOM、tag 删除退出码、`workflow_dispatch` 分支守卫、缓存轮询、文档措辞）已全部修掉。

本地**不能**验证（需要 workflow 进 `main` 后真跑一次）：

- windows-latest runner 上的 `npm ci` + `npm run tauri build` 是否能端到端成功（本地同命令曾成功，但 runner 镜像/缓存行为未实测）。
- `Swatinem/rust-cache@v2`、`dtolnay/rust-toolchain@stable` 的实际缓存命中与耗时。
- `gh release create --latest --generate-notes` 在该仓库首次发布时的行为（尤其「之前没有任何 release/tag」的 first-run 路径），以及 `GITHUB_TOKEN` 在 Actions 里实际发布权限。
- 「Verify published release」步骤里的 `releases/latest` 接口比对与资产大小。
- 发布后 `check_self_update()` / `download_self_update()` 对真实 release 的端到端结果。

## 备注

- 首次生效前提：该 workflow 文件必须在 `main` 分支上（在 feature 分支上不会触发 `push: branches: [main]`）。
- 仓库没有 tag / release 历史，`run_number` 从 1 开始；若此前没有运行过该 workflow，第一次发布会是 `v0.1.0.1`。
- 不签名：资产是明文 exe，不走 Tauri updater 签名。常规情况下只用内置 `GITHUB_TOKEN`，不需要 PAT（唯一例外见上面「已知限制」里 main 前进的场景）。
