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
  6. 算版本 / tag（`steps.version`，见下）——**必须在 build 之前**，因为要注入 exe
  7. `npm run tauri build`（环境变量 `FRESHPC_BUILD_VERSION=<version>`）→ 产物 `src-tauri/target/release/freshpc.exe`（`bundle.active=false`，只出 exe）；exe 自报版本 = tag 去掉前导 `v`
  8. 打包资产：`dist-release/FreshPC.exe`、`FreshPC.exe.sha256`、`latest.json`；顺带校验 exe 字节里确实内嵌了 `version` 字符串（没内嵌就直接让这一步失败）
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
  - 本地 dev 构建（自报 `0.1.0`）vs `0.1.0.7` → 数字段 `[0,1,0,7] > [0,1,0]` → 有更新。
  - CI 构建（自报 `0.1.0.7`）vs `0.1.0.7` → 相等 → 无更新；vs `0.1.0.8` → 有更新。
  - `0.1.0.8 > 0.1.0.7`；`0.1.0.100 > 0.1.0.99`（按数字比，不是字符串）。
- 以后改 `tauri.conf.json` 的 version 为 `0.2.0`，tag 变 `v0.2.0.<run_number>`，同样比所有 `0.1.0.*` 新。
- `Cargo.toml` / `tauri.conf.json` 的 version 不跟着每次 CI 改（保持 `0.1.0`），只有发真正的语义版本时才一起改。

### exe 自报版本（`current_version()`）= tag 的版本

- CI 构建：workflow 在 `npm run tauri build` 前把 `version`（`0.1.0.N`，不带 `v`）放进环境变量 `FRESHPC_BUILD_VERSION`；`src-tauri/src/selfupdate.rs::current_version()` 用 `option_env!("FRESHPC_BUILD_VERSION")` 在编译期把它写进 exe。`check_self_update()` 的 `currentVersion` 和自更新请求的 `User-Agent` 都用它。
  - 所以 `v0.1.0.N` 的 exe 自检 latest=`0.1.0.N` 时：`version_newer("0.1.0.N", "0.1.0.N")` = false → **不再「永远有更新」**；看到 `v0.1.0.(N+1)` / `v0.2.0.1` 才是 true。
  - 4 段与 3 段补齐按 0 比较：`0.1.0` 与 `0.1.0.0` 相等；`0.1.0.N` 与 `0.1.0` 比较时第 4 段 `N>0` → `0.1.0.N` 更新。
- 本地 dev 构建（`cargo test` / `tauri dev` / 手动 `tauri build`）：不设 `FRESHPC_BUILD_VERSION`，回退到 `CARGO_PKG_VERSION`（`0.1.0`）→ 本地 dev exe 看到任何 `v0.1.0.N` release 都算有更新（符合预期）。
- `src-tauri/build.rs`：`FRESHPC_BUILD_VERSION` 非空时校验格式（`X.Y.Z` 或 `X.Y.Z.N`，纯数字段），非法直接让构建失败；并输出 `cargo:rerun-if-env-changed=FRESHPC_BUILD_VERSION`，让增量 / 缓存（`Swatinem/rust-cache`）里的 target 不会复用上一次构建的版本字符串。
- 为什么不直接改 `Cargo.toml` / `tauri.conf.json` 的 version 成 4 段：Cargo 的 `version` 必须是 3 段 semver（`0.1.0.N` 会被拒），而 `tauri.conf.json` 的 X.Y.Z 正是 tag 的前 3 段（base）。所以只注入一段编译期字符串，不动两个清单文件，也不需要 `Cargo.lock` 跟着变。
- 打包步骤的兜底校验：把 `FreshPC.exe` 按 Latin-1 读成字符串，必须 `Contains(version)`（Rust 字符串字面量在 PE 里是连续 UTF-8/ASCII 字节），否则这一步直接 throw，不会发出「自报版本不对」的 release。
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
- `currentVersion` 来自 exe 内嵌的 `current_version()`：CI 构建 = 本次的 `version`（`0.1.0.N`，与 tag 一致）；本地 dev 构建 = `0.1.0`。`updateAvailable = version_newer(latest, current)`，两边都按数字段比较。
- 该接口返回的是 GitHub 标记为 **latest** 的 release；工作流用 `--latest` 发布，保证新 release 就是 latest。
- 回退路径 `releases/latest` 页面重定向拿 tag 也能解析 `v0.1.0.7`（`parse_tag_from_url`）。
- `download_self_update(None)` 在资产里筛 `.exe` 结尾的，按 `(名字含 freshpc, 名字含 portable, 大小)` 取最大 → 只有 `FreshPC.exe` 一个 exe 资产，且含 `freshpc`，必然选中。
- 下载后若 release 资产带 `digest`（`sha256:<hex>`）会校验；我们另附 `FreshPC.exe.sha256`（以及 `latest.json` 里的 `sha256`/`size`）供人工 / 外部校验。

## 已知限制

- **旧版 exe（自报 `0.1.0`）升级前仍会「永远有更新」**：已经是 `v0.1.0.N` 的 exe 自报版本 = `v0.1.0.N`，装完最新 release 后 `check_self_update()` 返回 `updateAvailable=false`；但此前发出去的、自报版本还是 `0.1.0` 的 exe（`current_version()` 注入之前构建的）在替换成新版本之前仍会一直报「有更新」，下载到的就是 latest release 的 exe，替换后即恢复正常。
- **exe 自报版本与 Windows 文件版本 / `tauri.conf.json` 不同步**：`Cargo.toml` 与 `tauri.conf.json` 仍是 `0.1.0`（4 段不能进 Cargo semver，且 `tauri.conf.json` 是 tag 的 base），只有 `current_version()` 是 `0.1.0.N`；不签名、不读 PE 版本资源，所以无影响。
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

2027-01-01 补（exe 自报版本 = tag 版本）：

- `FRESHPC_BUILD_VERSION` 注入实测（`CARGO_TARGET_DIR=F:\freshpc-core2-target`）：
  - 不设变量：`cargo test` → `56 passed; 0 failed; 6 ignored`（exit 0），新增的 `current_version_matches_build_env_or_cargo_pkg_version` 断言 `current_version() == CARGO_PKG_VERSION == "0.1.0"`；`version_comparison_four_segments` 覆盖 `0.1.0.N` 与 `0.1.0` / `0.1.0.(N+1)` / `0.2.0.1` 的比较。
  - `FRESHPC_BUILD_VERSION=0.1.0.7` 再跑 `cargo test selfupdate::` → `14 passed; 0 failed`（exit 0），同一测试断言 `current_version() == "0.1.0.7"`（即环境变量确实在编译期进了 exe），且 `version_newer("0.1.0.7","0.1.0.7") == false`、`version_newer("0.1.0.8","0.1.0.7") == true`。
  - 非法值 `FRESHPC_BUILD_VERSION=abc` 跑 `cargo check` → exit 101，build.rs 报 `FRESHPC_BUILD_VERSION 'abc' 非法：必须是 X.Y.Z 或 X.Y.Z.N（纯数字段）`。
  - 编译产物字节校验：`FRESHPC_BUILD_VERSION=0.1.0.7` 编译出的测试 exe 按 Latin-1 读出的字符串包含 `0.1.0.7`，旧的（未注入）`debug/freshpc.exe` 不包含 —— 与打包步骤里新加的 `Contains($env:VERSION)` 检查同一思路。
- 工作流 YAML 重新解析通过；步骤顺序 Compute version/tag → Build → Package（build 步骤带 `FRESHPC_BUILD_VERSION: ${{ steps.version.outputs.version }}`）。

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
