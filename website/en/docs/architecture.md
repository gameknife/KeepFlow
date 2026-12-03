---
title: Architecture & Suite Kit
description: KeepFlow Tauri 2 + Rust + SQLite FTS5 architecture and keep-suite-kit shared integration
---

# Architecture & Suite Kit

## Desktop Stack

KeepFlow is built with **Tauri 2 + React 19 + TypeScript 5.8 + Vite 7 + Rust + SQLite (FTS5)**:

- **`git_scanner.rs`**: Windowless Git discovery, `porcelain=v2` workspace pulse, `--numstat` commit history and editor/terminal launching.
- **`sessions.rs`**: Read-only incremental parsers for Claude Code JSONL, Codex rollout JSONL and Antigravity lock-free DB copies, transcripts and artifacts.
- **`store.rs`**: Bundled `rusqlite` with FTS5 full-text search, session ↔ commit soft-linking, dual-track annual heatmap aggregation and path alias normalization.
- **`github.rs`**: ETag-cached GitHub REST client for cross-repo PR diffs, CI checks, merges, issue comments and AI-assisted PR drafts.
- **`sync.rs`**: Multi-machine snapshot reconciliation and `KSBL` encrypted blob batch syncing via `keep-sync-cos`.

## Shared keep-suite-kit Integration

- `@keep-suite/brand`: Vector SVG wordmarks (outlined glyphs) and desktop app icons.
- `@keep-suite/tokens`: Paper Light / Warm Night Dark themes × 4 shared palettes (KeepFlow defaults to `warm` Warm Ochre Gold) and embedded `Keep Serif`.
- `@keep-suite/ui`: 34px frameless `OverlayTitlebar`, `BrandLockup`, `UtilityCluster`, `FocusSheet`, `CosSyncPanel`, and signed `UpdatePrompt` / `useAppUpdate`.
- `keep-tauri-core` & `keep-sync-cos`: Portable path anchoring, WebView2 isolation, safe external URL opener, minisign in-place updater and encrypted COS sync engine.
