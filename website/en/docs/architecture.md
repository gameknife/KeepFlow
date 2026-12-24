---
title: Architecture
description: How KeepFlow is laid out, how data flows, how it is tested and what it shares with the Keep Suite.
---

# Architecture

## Layout

```text
src/                Frontend: React 19, TypeScript, Vite
src-tauri/          Native side: Rust, Tauri 2, SQLite
scripts/            Packaging and checks
website/            The content of this website
CHANGELOG.md        Release notes, used on GitHub and here
```

## How data flows

| File | Responsibility |
| :--- | :--- |
| `git_scanner.rs` | Finds repositories, reads branches, changes and commits, opens terminals and editors |
| `sessions.rs` | Reads Claude Code, Codex and Antigravity sessions |
| `session_resume.rs` | Recognises usage limits and resumes sessions on time |
| `store.rs` | SQLite storage, full-text search, matching sessions to commits by time |
| `github.rs` | Cached pull requests, issues, checks and merges |
| `sync.rs` | Merging between devices and encrypted conversation sync |

Session logs are never written to. Database sources are copied before reading, so running tools are not disturbed.

```bash
npm run test:rust    # log parsing, Git matching, limits and sync merging
```

## Shared with the suite

KeepWise, KeepPace, KeepFlow and KeepDesk all build on [keep-suite-kit](https://github.com/gameknife/keep-suite-kit), so each repository only holds its own features:

| Module | Provides |
| :--- | :--- |
| `@keep-suite/brand` | Icons and wordmarks |
| `@keep-suite/tokens` | Palettes, type scale, radii and the bundled serif |
| `@keep-suite/ui` | Window shell, sidebar, page covers, sync panel and update prompt |
| `@keep-suite/site` | The look and layout of this website |
| `keep-tauri-core` | Data locations, windows, signature checks and in-place updates |
| `keep-sync-cos` | End-to-end encrypted sync |
| GitHub workflows | Checks, releases and website deployment |
