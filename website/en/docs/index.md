---
title: Docs Overview
description: Documentation for KeepFlow — installation, built-in updates, unified AI session indexing, encrypted COS sync and architecture
---

# KeepFlow Documentation

Welcome to the official documentation for **KeepFlow (知脉)** — a local-first engineering hub and developer journal for the AI pair-coding era, part of the **Keep Suite** family.

## Contents

- **[Install, Updates & Build](./getting-started)**: Portable Windows `.exe`, universal macOS `.dmg`, signed in-place auto-updates and building from source.
- **[AI Sessions & GitHub Setup](./workspace-and-sources)**: Local Git repository scanning, read-only indexing for Claude Code / Codex / Antigravity and GitHub PAT inbox setup.
- **[Privacy & Encrypted COS Sync](./sync-and-privacy)**: Local SQLite data layout, credential isolation and encrypted multi-machine dialogue sync.
- **[Architecture & Suite Kit](./architecture)**: Tauri 2 + Rust + SQLite FTS5 internals and integration with `keep-suite-kit`.

## Quick Commands

```bash
# 1. Prepare sibling keep-suite-kit
git clone https://github.com/gameknife/keep-suite-kit.git ../keep-suite-kit
cd ../keep-suite-kit && npm install && npm run build

# 2. Develop, build and run Rust unit tests
cd ../KeepFlow && npm install
npm run build
npm run test:rust
npx tauri dev
```
