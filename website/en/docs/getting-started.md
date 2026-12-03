---
title: Install, Updates & Build
description: Download KeepFlow for Windows and macOS, understand signed in-place updates, or build from source
---

# Install, Updates & Build

## Prebuilt Downloads

Download the latest binaries from [GitHub Releases](https://github.com/gameknife/KeepFlow/releases):

- **Windows 10/11 (x64)**: Download `KeepFlow-windows-x64.exe` into any writable folder and run it directly — no installer required (uses the built-in Microsoft Edge WebView2 Runtime).
- **macOS 11+ (Apple silicon & Intel)**: Download `KeepFlow-macos-universal.dmg` and drag `KeepFlow.app` into **Applications**.

> **First launch on macOS**: The app is not notarized by Apple yet. Right-click `KeepFlow.app` in Finder and choose **Open**. If macOS still reports it as damaged, run:
>
> ```bash
> xattr -cr /Applications/KeepFlow.app
> ```

## Signed In-Place Auto-Updates

KeepFlow embeds the shared `keep-tauri-core` updater:

- Checks `latest.json` on GitHub Releases automatically after launch, or manually via **Settings → About & Updates**;
- Verifies every downloaded payload against the compiled-in Keep Suite `minisign` public key before touching any file on disk;
- **Windows**: Writes the new binary beside the running `.exe` and swaps it atomically via rename (`.old` leftovers are cleaned up on the next start);
- **macOS**: Unpacks the signed `.app.tar.gz` beside the running bundle and swaps it with two atomic renames, keeping all local data intact.

## Building from Source

### Prerequisites

- Node.js 20+ and Rust stable toolchain
- Sibling checkout of [keep-suite-kit](https://github.com/gameknife/keep-suite-kit):

```bash
git clone https://github.com/gameknife/keep-suite-kit.git ../keep-suite-kit
cd ../keep-suite-kit && npm install && npm run build
```

### Local Development & Tests

```bash
npm install
npm run build
npm run test:rust
npx tauri dev
```

### Portable Windows Executable

```powershell
.\scripts\build-app.ps1
```

Outputs `KeepFlow.exe` at the repository root with embedded frontend assets (`custom-protocol`).
