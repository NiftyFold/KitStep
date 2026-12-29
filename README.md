<div align="center">

# KitStep by NiftyFold

*One Step Up, Always Reversible*

**English** | [简体中文](README.zh-CN.md)

[![Latest Release][release-badge]][releases-latest]
[![License: GPL-3.0-only][license-badge]](LICENSE)
[![Platform: Windows 10/11 x64][platform-badge]][releases-latest]

Keep GitHub apps, Agent CLIs, and AI Skills up to date on Windows with SHA-256 verification and one-click rollback. Reclaim space by cleaning up leftover installers from desktop apps, with optional AI assistance that stays off by default.

</div>

---

<p align="center">
  <img src="docs/images/overview-apps.png" alt="KitStep Apps and Agent CLIs overview" width="100%" />
</p>

<p align="center">
  <img src="docs/images/overview-skills.png" alt="KitStep AI Skills manager with local edit protection and diff preview" width="100%" />
</p>

<p align="center">
  <img src="docs/images/overview-cleaner.png" alt="KitStep Update Cleanup comparing installer and installed versions, with separate groups for safe, review, and in-use files" width="100%" />
</p>

## Core Capabilities

### 1. GitHub Apps, Portables & CLIs
- **Auto-Discovery**: Scans Windows uninstall entries, portable app folders, and local CLI directories to match installed tools with their upstream GitHub Releases.
- **SHA-256 Verification**: Automatically verifies downloads against GitHub official asset digests and release checksum manifests before installing, halting immediately on mismatch.
- **Flexible Installation**: Choose between silent upgrades and interactive installer wizards, set a custom default install directory for new installs, or subscribe to any repository in **Watch-Only** mode to track releases without installing.

### 2. Agent CLIs (Zero GitHub Quota)
- **Native Package-Manager Tracking**: Detects globally installed `npm`, `pnpm`, and `bun` Agent CLIs — including Claude Code, Codex CLI, Gemini CLI, and OpenCode — alongside GitHub single-binary CLIs such as `rtk`.
- **Direct npm Registry Checks**: Checks npm-distributed CLIs directly against the public npm registry without spending GitHub API quota.
- **Live Logs & Version Rollback**: Upgrades through the original package manager with live terminal output and one-click rollback to the previous version.

### 3. AI Skills Manager (Safe by Design)
- **Multi-Directory Discovery & Deduplication**: Scans common skill directories (`.agents`, `.claude`, `.gemini`, `.codex`, `.cursor`, plus custom paths), parses `SKILL.md`, and automatically merges shared symlinks into a single entry.
- **Multi-Source Tracking**: Tracks upstream updates from Git repositories, skill lockfiles, or manually linked GitHub repositories and subpaths.
- **Edit Protection, Diff Preview & Snapshots**: Detects local edits before updating to block silent overwrites, lets you inspect a unified diff preview and choose **Backup & Overwrite** or **Keep Local & Skip**, and retains 14-day rollback snapshots.

### 4. Update Cleanup

**Scan on demand.** KitStep finds apps across drives, including Jianying Pro (剪映), NetEase Cloud Music, Orca, and WeChat. It first checks known update locations used by apps and frameworks such as Electron Updater and Squirrel.Windows, then looks for other likely installers in common update folders. No background monitor runs between scans.

- **Compare before cleaning.** See the installer version next to the installed version. Only **Safe to clean** items are preselected. **Review first** includes old program folders, possible pending updates, and recent installers with unknown versions. **In use** items are skipped.
- **Choose what to include.** KitStep skips your Downloads folder by default. If you include it, only installers at least 10 MB in size and more than seven days old appear for review. You can open any item's location or ignore it in future scans.
- **Keep a way back.** Each cleanup defaults to the Windows Recycle Bin. Permanent deletion asks for separate confirmation. You can turn off that reminder when confirming and restore it in Settings.

Cleanup excludes drafts, chat histories, personal data folders, KitStep's own download cache, and its 14-day rollback snapshots.

### 5. Optional AI Assist
- **Off by Default, Zero Clutter**: No AI buttons appear in the main interface unless you enable them. Every core feature — updates, AI Skills, rollback, and Update Cleanup — works fully locally without AI.
- **Flexible Endpoints & Privacy**: Works with any OpenAI-compatible API, with built-in presets for DeepSeek, OpenAI, SiliconFlow, Qwen, local Ollama, and custom endpoints. API keys are encrypted in Windows Credential Manager; local Ollama allows an empty key and automatically bypasses system proxies to connect directly. Requests redact user home directory paths before leaving your machine, never upload local file contents, cache results locally in SQLite, and can be canceled at any time.
- **Three Manual Single/Multi-Select Actions**:
  - **Update Cleanup → AI Identify**: Explains unfamiliar installer origins and deletion impact without changing safety tiers or auto-selecting items for removal.
  - **My Apps → AI Highlights**: Condenses long English release notes into upgrade advice, key changes, and compatibility notes.
  - **Unmatched Local Apps → AI Find Open-Source Repo**: Verifies every candidate live against the local GitHub API before showing **Confirm Source**, reducing hallucinations and filtering out closed-source software.

### 6. Privacy, Quota & Control
- **Local-First Architecture**: Runs entirely on your machine with zero telemetry. Databases, logs, and settings stay under `%LOCALAPPDATA%\KitStep`, and GitHub credentials are stored securely in Windows Credential Manager.
- **Flexible Quota Tiers**: Works out of the box without signing in, and scales up effortlessly via 1-click GitHub OAuth Device Flow or a read-only Personal Access Token.
- **Storage & Backup Control**: Customize your download cache folder, auto-clean temporary installers after updates, and inspect or clear 14-day rollback backups at any time.

## Quick Start & Download

1. Download the latest Windows x64 per-user installer (`KitStep_*_x64-setup.exe`) and `SHA256SUMS.txt` from [GitHub Releases][releases-latest].
2. *(Optional)* Verify the installer checksum in PowerShell before running it:

```powershell
Get-FileHash .\KitStep_*_x64-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

> Open-source builds are currently unsigned, so Windows SmartScreen may show a prompt on first launch. Verify `SHA256SUMS.txt`, then select **More info → Run anyway** once it matches.

3. Launch KitStep, click **Scan**, review newly matched sources, and optionally set a custom **Default Install Directory** in Settings for fresh portable or CLI installs.

### GitHub Request Quota Tiers

Agent CLIs installed via `npm` / `pnpm` / `bun` query the public npm registry directly and never use GitHub quota. For GitHub Releases, KitStep supports three modes:

| Mode | Rate Limit | Setup & Permissions |
| --- | --- | --- |
| **No Sign-In (Default)** | 60 req/hr + public-web fallback | Works immediately after install; shared proxies may hit rate limits faster. |
| **1-Click GitHub Login (Recommended)** | 5,000 req/hr | OAuth Device Flow in ~15 seconds; **zero** repository write scopes (public read-only). |
| **Personal Access Token (PAT)** | 5,000 req/hr | Create a classic token with no scopes selected and save it in Settings. |

<details>
<summary>Optional: Configure your own GitHub OAuth App (Device Flow) for custom builds</summary>

Regular users do not need this — the built-in **1-Click GitHub Login** and token flow work out of the box. If you build from source and want an independent OAuth App:

1. Open `https://github.com/settings/applications/new` (*Settings → Developer settings → OAuth Apps → New OAuth App*).
2. Fill in the fields:
   - **Application name**: `KitStep`
   - **Homepage URL**: `https://github.com/NiftyFold/KitStep`
   - **Application description**: `Windows updater for GitHub apps, Agent CLIs, and AI Skills` *(optional)*
   - **Authorization callback URL**: `http://localhost` *(required placeholder; unused by Device Flow)*
3. Check **Enable Device Flow**. You do **not** need to generate a Client Secret (desktop Device Flow uses only the public `Client ID`).
4. Copy the generated public `Client ID` (typically starting with `Ov23li...`) and either set the `KITSTEP_GITHUB_CLIENT_ID` environment variable before launching KitStep or update `GITHUB_OAUTH_CLIENT_ID` in [crates/kitstep-core/src/oauth.rs](crates/kitstep-core/src/oauth.rs).

</details>

## Security & Privacy

- **Mandatory Integrity Checks**: Verifies SHA-256 against official GitHub digests or release checksum files before replacing binaries; any mismatch aborts the update.
- **Program-Only Rollback**: Rolling back restores previous executables, packages, or skill snapshots without deleting or modifying your personal app data or settings.
- **Local Skill Edit Guard**: Modified AI Skills are never overwritten during batch updates; every forced update first saves a 14-day rollback snapshot.
- **Zero Telemetry & Local Secrets**: No analytics and no background tracking. GitHub tokens and optional AI API keys are stored exclusively in Windows Credential Manager, and optional AI requests redact user home paths before leaving your machine without ever uploading local file contents.

## Development

**Prerequisites** (Windows 10/11 x64): Stable Rust (MSVC toolchain + Windows SDK), WebView2, Node.js, and pnpm.

```powershell
git clone https://github.com/NiftyFold/KitStep.git
cd KitStep
pnpm --dir ui install --frozen-lockfile

# Run backend & frontend tests
cargo test --workspace
pnpm --dir ui test

# Build the Windows NSIS installer
.\scripts\build-windows.ps1
```

You can also start desktop development with `pnpm --dir ui tauri dev` or build the standalone CLI with `cargo build -p kitstep-cli`. See [docs/architecture.md](docs/architecture.md) for architecture notes.

## License

Copyright © NiftyFold. Licensed under the [GNU General Public License v3.0 only](LICENSE) (`GPL-3.0-only`).

<!-- Repository links: update these URLs if the repository is transferred -->
[releases-latest]: https://github.com/NiftyFold/KitStep/releases/latest
[release-badge]: https://img.shields.io/github/v/release/NiftyFold/KitStep?display_name=tag
[license-badge]: https://img.shields.io/badge/license-GPL--3.0--only-blue.svg
[platform-badge]: https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4.svg
