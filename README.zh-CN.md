<div align="center">

# KitStep by NiftyFold

*稳步升级，随时回退*

[English](README.md) | **简体中文**

[![最新版本][release-badge]][releases-latest]
[![开源协议: GPL-3.0-only][license-badge]](LICENSE)
[![适用平台: Windows 10/11 x64][platform-badge]][releases-latest]

在 Windows 上集中更新 GitHub 软件、Agent CLI 与 AI Skills，支持 SHA-256 校验和一键回退。还可以清理各类桌面软件更新后留下的安装包，腾出磁盘空间，并提供默认关闭的可选 AI 辅助。

</div>

---

<p align="center">
  <img src="docs/images/overview-apps.png" alt="KitStep 我的软件与 Agent CLI 主界面" width="100%" />
</p>

<p align="center">
  <img src="docs/images/overview-skills.png" alt="KitStep AI Skills 技能库与本地修改保护抽屉" width="100%" />
</p>

<p align="center">
  <img src="docs/images/overview-cleaner.png" alt="KitStep 更新清理对比安装包与本机版本，分组展示可安心清理、需确认留存和使用中的文件" width="100%" />
</p>

## 核心能力

### 1. GitHub 软件、便携版与命令行工具
- **自动扫描发现**：一键识别本机已安装软件、便携版文件夹和常用命令行工具，并自动匹配对应的 GitHub 项目发布页。
- **下载即做 SHA-256 校验**：安装前自动核对 GitHub 官方文件摘要与发布校验清单，摘要不一致立即中止，避免装错或损坏。
- **灵活安装与仅关注模式**：支持静默更新或弹出安装向导，可自定义新装软件的默认目录；对暂不想安装的开源项目，也能通过「仅关注」模式订阅新版本提醒。

### 2. Agent CLI 管理（不占 GitHub 额度）
- **原包管理器精准追踪**：自动识别通过 `npm` / `pnpm` / `bun` 全局安装的 Agent CLI（Claude Code、Codex CLI、Gemini CLI、OpenCode 等）以及 `rtk` 等 GitHub 命令行工具。
- **直连 npm 源查更新**：npm 系 Agent CLI 直接查询公开 npm 源，完全不消耗 GitHub API 额度。
- **实时升级日志与一键回退**：调用原包管理器升级并实时展示过程日志，新版不顺手时可一键回退到上一个版本。

### 3. AI Skills 技能库（更新前先保护）
- **多目录扫描与软链接去重**：自动扫描 `.agents`、`.claude`、`.gemini`、`.codex`、`.cursor` 及自定义目录中的 `SKILL.md`，并将多个工具共享的软链接合并为同一条目。
- **多种更新来源**：支持自动识别 Git 仓库、技能清单（lockfile），也支持为本地技能手动关联 GitHub 仓库或子目录链接。
- **防误覆盖、Diff 预览与 14 天快照**：检测到本地有修改时自动暂停覆盖，先看清增删变更预览，再选择「先留备份，再覆盖更新」或「保留本地，跳过此次」，并保留 14 天一键恢复快照。

### 4. 更新清理

**点击才扫描，不在后台常驻。** 即使剪映专业版、网易云音乐、Orca、微信等软件装在不同磁盘上，KitStep 也能找到它们。扫描时先检查这些软件和 Electron Updater、Squirrel.Windows 等更新框架的专用目录，再到常见的更新和临时文件夹中查找其他安装包。

- **看清版本再清理。** 列表直接对比安装包版本和本机已装版本。只有「可安心清理」的项目默认勾选。旧版程序目录、可能待安装的新包、近期下载且版本未识别的文件归入「需确认留存」。使用中的文件自动跳过。
- **自己决定扫描范围。** 默认不扫描「下载」文件夹。手动开启后，只列出超过 7 天、至少 10 MB 的安装程序，留给你逐项核对。可以打开文件位置，也可以忽略想保留的项目。
- **每次默认移入 Windows 回收站。** 选择「直接彻底删除」时，会再弹窗确认。确认时可勾选不再提醒，之后随时能在「设置」里重新开启「彻底删除前二次确认」。

更新清理会避开草稿、聊天记录和个人数据目录，也会跳过 KitStep 自身的下载缓存与 14 天回退快照。

### 5. 可选 AI 辅助
- **默认关闭、零打扰克制体验**：不开启时主界面不出现任何 AI 按钮；所有核心更新、AI Skills、回退与更新清理功能完整支持本地/离线使用。
- **灵活接口与隐私保护**：兼容任意 OpenAI 格式接口（内置 DeepSeek / OpenAI / 硅基流动 / 通义千问 / 本机 Ollama / 自定义预设），API 密钥加密存入 Windows 凭据管理器；本机 Ollama 允许留空密钥并自动绕过系统代理直连。外发前自动对用户目录路径脱敏，绝不上传本地文件内容，自带 SQLite 本地缓存且可随时取消。
- **三大纯手动单条/多选辅助**：
  - **更新清理 → AI 帮我辨认**：解释陌生安装包来源与删除影响，不改变安全分级、不代勾删除。
  - **我的软件 → AI 划重点**：将长篇英文 Release Notes 提炼为升级建议、核心变化与兼容性注意点。
  - **未匹配本机软件 → AI 帮找开源仓库**：候选必须经本地 GitHub API 实名验真后才呈现「确认来源」，防幻觉并拦截闭源软件。

### 6. 隐私安全、额度与空间掌控
- **本地优先，零遥测**：数据、日志与配置全部保存在本机 `%LOCALAPPDATA%\KitStep`，登录凭据加密存放在 Windows 凭据管理器，不收集、不上传任何使用数据。
- **免登录也能用，按需提额**：支持免登录公开网页兜底查更新，也支持 15 秒一键登录 GitHub（只读公开信息、零写权限）或手动配置个人令牌，将额度提升至 5,000 次/小时。
- **缓存与回退空间可控**：支持自定义下载缓存目录、更新后自动清理临时安装包，并可在设置页随时查看或清空 14 天内的回退备份。

## 快速开始与下载

1. 前往 [GitHub Releases][releases-latest] 下载最新的 Windows x64 安装包（`KitStep_*_x64-setup.exe`）与校验文件 `SHA256SUMS.txt`。
2. *（可选）* 运行前可在 PowerShell 中核对安装包的 SHA-256 摘要：

```powershell
Get-FileHash .\KitStep_*_x64-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

> 开源构建目前未附加商业代码签名，首次运行时 Windows SmartScreen 可能会弹出提示。核对 `SHA256SUMS.txt` 一致后，点击「更多信息 → 仍要运行」即可。

3. 打开 KitStep，点击「扫描本机」并核对新发现的软件来源；如需集中存放新下载的便携版或命令行工具，可在「设置 → 默认新装目录」中指定目标文件夹。

### GitHub 查询额度说明

通过 `npm` / `pnpm` / `bun` 安装的 Agent CLI 直连公开 npm 源，**不消耗 GitHub 额度**。针对 GitHub 软件更新，KitStep 提供三档方式：

| 使用方式 | 查询额度 | 说明与权限 |
| --- | --- | --- |
| **免登录（默认）** | 60 次/小时 + 公开网页兜底 | 装完即用；使用共享代理节点时较容易触发限流。 |
| **一键登录 GitHub（推荐）** | 5,000 次/小时 | 浏览器输入短码约 15 秒完成，**零仓库写权限**，仅读取公开版本信息。 |
| **手动配置令牌（PAT）** | 5,000 次/小时 | 无需勾选任何敏感权限，保存于本机 Windows 凭据管理器。 |

<details>
<summary>可选：自编译用户如何配置自己的 GitHub OAuth App（Device Flow）</summary>

普通用户无需自己创建，直接使用软件内置的「一键登录 GitHub」或手动令牌即可。以下仅面向自行编译源码、希望使用独立 OAuth App 的开发者：

1. 打开 `https://github.com/settings/applications/new`（路径：右上角头像 → Settings → 左侧最底部 Developer settings → OAuth Apps → New OAuth App）。
2. 填写以下信息：
   - **Application name**：`KitStep`
   - **Homepage URL**：`https://github.com/NiftyFold/KitStep`
   - **Application description**：`Windows GitHub 软件、Agent CLI 与 AI Skills 一键更新工具`（选填）
   - **Authorization callback URL**：`http://localhost`（必填占位项，桌面端设备登录实际用不到）
3. **务必勾选 `Enable Device Flow`**；**不需要**生成 Client Secret（桌面端设备登录仅使用公开的 `Client ID`）。
4. 获取公开的 `Client ID`（通常以 `Ov23li...` 开头）后，可在启动 KitStep 前设置环境变量 `KITSTEP_GITHUB_CLIENT_ID`，或填入 [crates/kitstep-core/src/oauth.rs](crates/kitstep-core/src/oauth.rs) 中的 `GITHUB_OAUTH_CLIENT_ID` 常量。

</details>

## 安全与隐私承诺

- **安装前必做校验**：自动核对 GitHub 官方摘要或发布校验文件，校验失败立即停止更新。
- **只退程序，不删个人数据**：无论是桌面软件、Agent CLI 还是 AI Skills，回退只恢复程序本体或技能快照，不删改你的个人配置与业务数据。
- **本地改动保护**：AI Skills 存在本地修改时默认跳过批量更新，每次覆盖更新前均保留 14 天回退快照。
- **本地优先、零数据上报**：无埋点、无后台上传。GitHub 凭据与可选 AI 密钥仅存于 Windows 凭据管理器；启用 AI 辅助并主动点击时，外发前自动脱敏用户目录路径，绝不上传本地文件内容。

## 本地开发与构建

**环境要求**（Windows 10/11 x64）：Stable Rust（MSVC 工具链与 Windows SDK）、WebView2、Node.js 与 pnpm。

```powershell
git clone https://github.com/NiftyFold/KitStep.git
cd KitStep
pnpm --dir ui install --frozen-lockfile

# 运行后端与前端测试
cargo test --workspace
pnpm --dir ui test

# 构建 Windows NSIS 安装包
.\scripts\build-windows.ps1
```

开发调试可运行 `pnpm --dir ui tauri dev`，也可通过 `cargo build -p kitstep-cli` 单独构建命令行版本。架构设计说明见 [docs/architecture.md](docs/architecture.md)。

## 开源协议

Copyright © NiftyFold。本项目基于 [GNU General Public License v3.0 only](LICENSE)（`GPL-3.0-only`）协议开源。

<!-- Repository links: update these URLs if the repository is transferred -->
[releases-latest]: https://github.com/NiftyFold/KitStep/releases/latest
[release-badge]: https://img.shields.io/github/v/release/NiftyFold/KitStep?display_name=tag
[license-badge]: https://img.shields.io/badge/license-GPL--3.0--only-blue.svg
[platform-badge]: https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4.svg
