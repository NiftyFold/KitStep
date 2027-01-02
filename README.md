<div align="center">

# KitStep

**English** · [简体中文](README.zh-CN.md)

[![Latest release][release-badge]][releases-latest]
[![GPL-3.0-only][license-badge]](LICENSE)
[![Windows 10/11 x64][platform-badge]][releases-latest]

Update GitHub apps, portable tools, Agent CLIs and AI Skills on Windows. Check what changed, verify downloads and roll back a recent update in one click.

[Download for Windows][releases-latest] · [Getting started](#getting-started) · [Update Cleaner](#update-cleaner) · [Optional AI Assist](#optional-ai-assist)

</div>

![My Apps showing local and latest versions, an app awaiting confirmation and a watched repository](docs/images/overview-apps.png)

## Getting started

1. Download `KitStep_*_x64-setup.exe` and `SHA256SUMS.txt` from the [latest release][releases-latest]. Open PowerShell in the download folder and compare the two hashes.

   ```powershell
   Get-FileHash .\KitStep_*_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

2. If the hashes match, run the per-user installer. Windows SmartScreen may flag unsigned builds. If the hashes differ, discard the file.
3. In **My Apps**, select **Scan**. KitStep checks Windows uninstall entries, portable folders and CLI locations. For each app **Awaiting confirmation**, review the matched GitHub repository before choosing **Confirm**. You can link an unmatched app manually.
4. **Check for updates** to compare installed and published versions. Update one app, a selection or all eligible apps. Choose **Watch only** to follow releases without installing anything.

The screenshots use simulated data and show AI Assist enabled. You can manage apps, skills, backups and cleanup without an AI provider.

## Updates, downloads and rollback

- **Choose how to install.** Silent install runs supported installers without a wizard. Guided install opens the installer so you can review its options. In Settings, choose a default folder for new installations, set the download cache location and enable automatic cleanup after updates.
- **Verify GitHub downloads.** KitStep checks SHA-256 against the GitHub asset digest or the publisher’s release checksums. A mismatch stops the update. If the required checksum is unavailable, review the release manually.
- **Control large downloads.** Parallel range requests speed up supported downloads. Use the round controls beside the progress bar to pause, resume or cancel. Canceling removes temporary files. Closing KitStep during a download asks whether to cancel and exit. During installation or rollback, wait for the operation to finish.
- **Recover from a slow connection.** KitStep flags sustained slow direct downloads. In system proxy mode, enabling or changing the proxy reconnects automatically and resumes from the last byte when the server supports it.
- **Keep a verified installer.** If the app is still running, quit it, including its tray process, and continue the silent install without downloading again. You can also switch to guided install just this once.
- **Roll back within 14 days.** Open the app or skill details to restore an available backup in one click. Rollback restores the program, package version or skill snapshot and leaves personal app data alone. Review or clear backups in Settings.

### Agent CLIs

KitStep detects global installs of Claude Code, Codex CLI, Gemini CLI and OpenCode managed by `npm`, `pnpm` or `bun`. Version checks go directly to the public npm registry and use no GitHub API quota. Upgrades use the original package manager, with live output and a way back to the previous version. GitHub-hosted single-binary tools use the release workflow above.

## AI Skills

Scan common skill folders for Codex, Claude Code, Gemini CLI and Cursor, or add your own. KitStep reads `SKILL.md`, merges symlinks that point to the same skill and tracks updates through Git, lockfiles or a GitHub repository and subdirectory you link.

Batch updates skip skills with local edits. Open **View changes** to inspect the diff, then back up and overwrite or keep your edits and skip that update. Snapshots are available for 14 days.

![AI Skills with directory, update source and local edit status for each skill](docs/images/overview-skills.png)

## Update Cleaner

Start a scan when you want to free space. No cleaner runs in the background. KitStep checks known update locations across drives, including Electron Updater and Squirrel.Windows folders. It uses Windows executable (PE) metadata and icons to identify installers, compares package and installed versions, and shows space by drive in a ring chart.

| Group | Default action |
| --- | --- |
| Safe to clean | Preselected. Review the space you can reclaim before continuing. |
| Review first | Unchecked. Inspect old program folders, possible pending updates and installers with uncertain versions. |
| In use | Skipped. Rescan after the app releases the file. |

The Downloads folder is excluded by default. Opt in to review installers at least 10 MB in size and more than seven days old. You can open a file’s location or ignore it in future scans.

Cleanup sends files to the **Windows Recycle Bin** by default. Permanent deletion has a separate confirmation prompt. Built-in exclusions protect drafts, chats, personal data folders, KitStep’s download cache and rollback snapshots.

![Update Cleaner showing disk usage, version comparisons and three safety groups](docs/images/overview-cleaner.png)

## Optional AI Assist

AI Assist is **off by default**. Its action buttons stay hidden in the main lists until you configure and enable it. Requests run only when you ask, and you can cancel them.

| Where | What you can do |
| --- | --- |
| My Apps | Summarize release notes for one or several updates, including compatibility concerns. |
| App details | Open the original notes and translate them into Chinese. Switch back to the original at any time. |
| Update Cleaner | Identify one or several unfamiliar installers and review the likely effect of removal. AI cannot change safety groups or select files for deletion. |
| Unmatched apps | Find candidate repositories for one or several apps. KitStep checks suggestions against GitHub from your machine before offering **Confirm**. |

Settings offers six connection options — DeepSeek, OpenAI, SiliconFlow, Qwen, local Ollama and a custom OpenAI-compatible endpoint. Fetch and search the provider’s model list or enter a model name manually. Local Ollama connects directly, bypassing proxies, and needs no API key.

Windows Credential Manager encrypts API keys and GitHub credentials. Before sending metadata or release notes, KitStep masks local user profile and temporary directory paths. It does not upload local file contents. Results are cached locally in SQLite. Saved summaries and identifications start collapsed and reopen without another request.

## GitHub access and local data

KitStep stores settings, logs and its database locally and collects no telemetry. Public GitHub checks work without signing in, with a public web fallback. To raise the usual API limit from 60 to 5,000 requests per hour, use GitHub device sign-in or a classic personal access token with no scopes selected. No repository write access is needed.

<details>
<summary>Use your own GitHub OAuth app in a custom build</summary>

[Register an OAuth app](https://github.com/settings/applications/new) with the project homepage and `http://localhost` as the callback placeholder. Enable Device Flow and set `KITSTEP_GITHUB_CLIENT_ID` to the public client ID before launching KitStep. Device Flow does not require a client secret.

</details>

## Development

On Windows x64, install stable Rust with the MSVC toolchain, Windows SDK, WebView2, Node.js and pnpm.

```powershell
git clone https://github.com/NiftyFold/KitStep.git
cd KitStep
pnpm --dir ui install --frozen-lockfile
cargo test --workspace
pnpm --dir ui test
.\scripts\build-windows.ps1
```

Run `pnpm --dir ui tauri dev` for desktop development or `cargo build -p kitstep-cli` for the standalone CLI. See the [architecture notes](docs/architecture.md).

## License

Copyright © NiftyFold. Licensed under the [GNU General Public License v3.0 only](LICENSE) (`GPL-3.0-only`).

[releases-latest]: https://github.com/NiftyFold/KitStep/releases/latest
[release-badge]: https://img.shields.io/github/v/release/NiftyFold/KitStep?display_name=tag
[license-badge]: https://img.shields.io/badge/license-GPL--3.0--only-blue.svg
[platform-badge]: https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4.svg
