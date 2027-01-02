<div align="center">

# KitStep

[English](README.md) · **简体中文**

[![最新版本][release-badge]][releases-latest]
[![GPL-3.0-only][license-badge]](LICENSE)
[![Windows 10/11 x64][platform-badge]][releases-latest]

在 Windows 上集中更新 GitHub 桌面软件、便携版、Agent CLI 和 AI Skills。先看版本差异，再校验安装包，更新后不习惯还能一键回退。

[下载 Windows 版][releases-latest] · [快速开始](#快速开始) · [更新清理](#更新清理) · [可选 AI 辅助](#可选-ai-辅助)

</div>

![我的软件对比本地与最新版本，展示待确认软件和仅关注的仓库](docs/images/overview-apps.png)

## 快速开始

1. 从 [最新发布页][releases-latest] 下载 `KitStep_*_x64-setup.exe` 和 `SHA256SUMS.txt`。在下载目录打开 PowerShell，对比下列命令显示的两份摘要。

   ```powershell
   Get-FileHash .\KitStep_*_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

2. 摘要一致后，运行安装包为当前用户安装。未签名的构建可能触发 Windows SmartScreen 提示。如果摘要不一致，请删除安装包。
3. 打开「我的软件」，点击「扫描本机」。KitStep 会检查 Windows 卸载记录、便携版目录和命令行工具目录。遇到「待确认软件」，先核对匹配的 GitHub 仓库，再点「确认」。没有匹配上的软件也可以手动关联仓库。
4. 点击「检查更新」，对比本地版本与最新版本。可以逐个更新、勾选后批量更新，或一键更新所有符合条件的软件。只想跟踪发布动态时，选择「仅关注」即可。

本文截图使用模拟数据，展示了开启 AI 辅助后的界面。管理软件、技能、备份和更新残留都无需配置 AI 服务。

## 下载、安装与回退

- **选择安装方式。** 选择「无感安装」后，支持此方式的软件会自动完成安装。想自己选择组件或目录时，用「普通安装」打开安装向导。可在设置中分别指定默认新装目录和下载缓存目录，并开启更新后自动清理。
- **核对官方 SHA-256。** 安装前，KitStep 会对照 GitHub 发布文件的官方摘要或项目方的校验清单。摘要不一致会中止更新，缺少必要校验信息时可前往发布页手动核对。
- **掌控大文件下载。** 支持分段下载的大安装包会用多路并发加速。进度条旁的圆形按钮可以暂停、继续或取消，取消后自动清理临时缓存。下载中或已暂停时关窗，可以确认取消下载并退出。安装或回退期间则会提示等待完成。
- **切换代理后继续下载。** 直连持续较慢时会出现网络提醒。选择跟随系统代理后，开启或切换代理会自动重连，服务器支持续传时从原进度继续。
- **软件还在运行时保留安装包。** 退出软件和托盘进程后，可用已校验的安装包继续无感安装，无需重新下载。也可以仅此次改用普通安装。
- **14 天内一键回退。** 有可用备份时，从软件或技能详情恢复上一版程序、包版本或技能快照，保留个人应用数据。在设置中可以查看或清空回退备份。

### Agent CLI

KitStep 能识别由 `npm`、`pnpm` 或 `bun` 全局安装的 Claude Code、Codex CLI、Gemini CLI 和 OpenCode 等工具。查版本直连公开 npm 源，不占用 GitHub API 额度。升级调用原包管理器，实时显示日志，也能回退到上一版。通过 GitHub 发布的单文件命令行工具沿用上面的软件更新流程。

## AI Skills

自动扫描 Codex、Claude Code、Gemini CLI、Cursor 等工具的常用技能目录，也可以添加自定义目录。KitStep 读取 `SKILL.md`，把指向同一技能的软链接合并显示。更新来源可以是 Git 仓库、技能锁文件，也可以手动关联 GitHub 仓库及其子目录。

批量更新会跳过有本地修改的技能。点击「查看改动」预览增删差异，再决定先备份后覆盖，还是保留本地、跳过此次更新。快照保留 14 天。

![AI Skills 列出所属目录、更新来源和本地修改状态](docs/images/overview-skills.png)

## 更新清理

点击扫描才查找更新残留，后台没有常驻的清理进程。KitStep 会跨盘检查常用软件和 Electron Updater、Squirrel.Windows 等更新框架的目录，结合 Windows 可执行文件的 PE 信息和图标识别安装包。环形图显示各盘占用，列表逐项对比安装包和本机已装版本。

| 安全分级 | 默认处理 |
| --- | --- |
| 可安心清理 | 默认勾选，清理前可以核对预计释放的空间。 |
| 需确认留存 | 不勾选。请逐项核对旧版程序目录、可能待安装的新版和版本不明的安装包。 |
| 使用中，暂不可清理 | 自动跳过，等软件释放文件后再扫描。 |

默认跳过「下载」文件夹。手动开启后，只列出超过 7 天且至少 10 MB 的安装程序供核对。可以打开文件位置，或忽略想在今后扫描中跳过的项目。

清理默认移入 **Windows 回收站**，彻底删除另有二次确认。程序内置保护规则，排除草稿、聊天记录、个人数据目录，以及 KitStep 自己的下载缓存和回退快照。

![更新清理按磁盘展示占用，对比安装包版本并标明三种安全分级](docs/images/overview-cleaner.png)

## 可选 AI 辅助

AI 辅助**默认关闭**，未配置并启用时主列表不显示 AI 操作按钮。所有请求都由你手动发起，途中可以取消。

| 位置 | 用法 |
| --- | --- |
| 我的软件 | 对单条或多选更新使用「AI 更新速阅」，查看主要变化、升级建议与兼容性提示。 |
| 软件详情 | 展开发布说明原文，点击「AI 翻译成中文」，随时切回原文对照。 |
| 更新清理 | 对一个或多个陌生安装包使用「AI 识别」，了解来源和删除影响。AI 不会改变安全分级或代为勾选。 |
| 未匹配的本机软件 | 单条或多选使用「AI 找仓库」。KitStep 在本机向 GitHub 验真，通过后才显示候选仓库，交由你「确认」。 |

设置提供六种连接选项，包括 DeepSeek、OpenAI、硅基流动、通义千问、本机 Ollama 和自定义 OpenAI 兼容接口。可以在线拉取并搜索模型列表，也可以手动输入模型名称。本机 Ollama 自动绕过代理直连，无需 API 密钥。

API 密钥和 GitHub 凭据加密保存在 Windows 凭据管理器中。发送必要的元数据或发布说明前，KitStep 会对本地用户目录、临时目录等路径脱敏，不上传本地文件内容。结果缓存在本机 SQLite 中，已缓存的速阅和识别结果默认收起，展开查看无需再次请求。

## GitHub 访问与本地数据

配置、日志和数据库保存在本机，无遥测。免登录即可检查公开 GitHub 项目，并有公开网页兜底。需要更多查询额度时，可使用 GitHub 设备登录，或填写不勾选任何权限的经典个人令牌。通常可从每小时 60 次提升至 5,000 次，无需仓库写权限。

<details>
<summary>自行编译时使用自己的 GitHub OAuth 应用</summary>

[注册 OAuth 应用](https://github.com/settings/applications/new)，填写项目主页，回调地址用 `http://localhost` 占位。开启 Device Flow，启动 KitStep 前将公开的客户端 ID 写入环境变量 `KITSTEP_GITHUB_CLIENT_ID`。设备登录无需客户端密钥。

</details>

## 本地开发

在 Windows x64 上准备稳定版 Rust、MSVC 工具链、Windows SDK、WebView2、Node.js 和 pnpm。

```powershell
git clone https://github.com/NiftyFold/KitStep.git
cd KitStep
pnpm --dir ui install --frozen-lockfile
cargo test --workspace
pnpm --dir ui test
.\scripts\build-windows.ps1
```

运行 `pnpm --dir ui tauri dev` 调试桌面端，或用 `cargo build -p kitstep-cli` 单独构建命令行工具。详见[架构说明](docs/architecture.md)。

## 开源协议

Copyright © NiftyFold。本项目按 [GNU 通用公共许可证第 3 版](LICENSE)（仅此版本，`GPL-3.0-only`）开源。

[releases-latest]: https://github.com/NiftyFold/KitStep/releases/latest
[release-badge]: https://img.shields.io/github/v/release/NiftyFold/KitStep?display_name=tag
[license-badge]: https://img.shields.io/badge/license-GPL--3.0--only-blue.svg
[platform-badge]: https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4.svg
