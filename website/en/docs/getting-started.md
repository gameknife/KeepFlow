---
title: Install and update
description: Install KeepFlow on Windows or macOS, take the first steps, update, move to another computer or build from source.
---

# Install and update

## Download

| System | File | What to do |
| :--- | :--- | :--- |
| Windows 10 / 11 (x64) | [KeepFlow-windows-x64.exe](https://github.com/gameknife/KeepFlow/releases/latest/download/KeepFlow-windows-x64.exe) | Put it in a writable folder and open it |
| macOS 11+ (Apple silicon and Intel) | [KeepFlow-macos-universal.dmg](https://github.com/gameknife/KeepFlow/releases/latest/download/KeepFlow-macos-universal.dmg) | Open it and drag the app to Applications |

The Windows version uses the built-in WebView2, so there is no installer. Older versions and checksums are on [GitHub Releases](https://github.com/gameknife/KeepFlow/releases). The interface is in Chinese.

::: tip First launch on macOS
The app is not notarised by Apple yet. Right-click KeepFlow in Finder and choose **Open**. If macOS still says it is damaged, run:

```bash
xattr -cr /Applications/KeepFlow.app
```
:::

## First steps

1. Open **设置 → 工作区与 AI 源** (Settings → Workspace and AI sources) and enter the folder where your code lives, such as `D:\code`.
2. KeepFlow finds the Git repositories inside and reads sessions from Claude Code, Codex and Antigravity. The first index takes as long as you have history; after that only new entries are read.
3. For pull requests and issues, add an access token under **设置 → GitHub 连接** (Settings → GitHub). See [Projects and session sources](./workspace-and-sources).

## Updates

The app looks for a new version when it starts. Choose **更新并重启** (Update and restart) and it replaces itself in place, leaving your data alone. Every download is checked against a signature and is not installed if it doesn’t match.

## Where your data lives

On Windows the data sits next to the program in `.private/`, with exported posters in `分享图片/`. `.private/github/` holds your GitHub token, so when sharing the app send `KeepFlow.exe` alone, without the folder.

## Build from source

You need Node.js 22, stable Rust and [keep-suite-kit](https://github.com/gameknife/keep-suite-kit) checked out next to the app.

```bash
git clone https://github.com/gameknife/keep-suite-kit.git
git clone https://github.com/gameknife/KeepFlow.git
cd keep-suite-kit && npm install && npm run build
cd ../KeepFlow && npm install
npx tauri dev
```

Before committing:

```bash
npm run build
npm run test:rust  # Rust tests for log parsing, Git matching and sync merging
```

To package a single program, use PowerShell on Windows, or `./scripts/build-app.sh` on macOS and Linux:

```powershell
.\scripts\build-app.ps1
```
