---
title: 架构设计与套件集成
description: KeepFlow Tauri 2 + Rust + SQLite FTS5 架构与 keep-suite-kit 共享套件集成说明
---

# 架构设计与套件集成

## 整体技术架构

KeepFlow 采用 **Tauri 2 + React 19 + TypeScript 5.8 + Vite 7 + Rust + SQLite (FTS5)** 纯原生桌面架构：

- **`git_scanner.rs`**：无弹窗异步扫描本地 Git 仓库、`porcelain=v2` 实时工作区脉搏、`--numstat` 提交历史与终端/编辑器唤起。
- **`sessions.rs`**：三端只读增量解析器（Claude Code JSONL、Codex rollout JSONL、Antigravity 无锁数据库副本 + `transcript.jsonl` + Markdown Artifacts）。
- **`store.rs`**：嵌入式 `rusqlite`（bundled SQLite + FTS5 全文索引）、时间窗会话↔提交软关联、年度双轨热力图聚合与跨盘符路径别名归一。
- **`github.rs`**：带 ETag 条件缓存的 GitHub REST 客户端，支持跨仓 PR Diff / CI Checks / Merge / Issue 评论与基于提交+会话的 PR 草稿生成。
- **`sync.rs`**：接入 `keep-sync-cos` 的多机状态快照合并与 `KSBL` 加密分片对话批量同步。

## 与 keep-suite-kit 的协同

- `@keep-suite/brand`：提供思源宋体 + Inter 矢量 SVG 品牌字标与全平台应用图标。
- `@keep-suite/tokens`：提供森系手记纸本浅色 / 暖夜深色 × 4 套共享色板（KeepFlow 默认 `warm` 晨曦暖金）与内置 `Keep Serif` 衬线字体。
- `@keep-suite/ui`：提供 34px 留空悬浮标题栏 `OverlayTitlebar`、`BrandLockup`、`UtilityCluster`、`FocusSheet`、`CosSyncPanel` 与签名更新组件 `UpdatePrompt` / `useAppUpdate`。
- `keep-tauri-core` & `keep-sync-cos`：提供便携路径解析、WebView2 隔离、安全外链校验、原位签名自动更新与端到端加密同步引擎。
