---
title: 三端 AI 会话与 GitHub 配置
description: 配置本地代码扫描根目录、Claude Code / Codex / Antigravity 只读索引路径以及 GitHub PAT 协作收件箱
---

# 三端 AI 会话与 GitHub 配置

## 本地代码根目录与 Git 扫描

在 **设置 → 工作区与 AI 源** 中填入你的本地开发根目录（每行一个路径，如 `P:\github` 或 `~/workspace`）：

- KeepFlow 会递归扫描二级目录内的 Git 仓库，自动识别 `origin` 远端对应的 GitHub `owner/repo`；
- 实时读取当前分支、领先/落后提交、暂存与未跟踪文件、Stash 以及近一年提交热力图；
- 支持设置默认编辑器（VS Code / Cursor / 文件管理器）、默认终端（Windows Terminal / PowerShell / CMD）与停滞项目提醒天数。

## 三端 AI 会话只读聚合

KeepFlow 以严格只读的方式增量索引本机主流 AI 结对工具日志，默认路径如下（可在设置中按需调整）：

| AI 工具 | 默认扫描路径 | 特色支持 |
| :--- | :--- | :--- |
| **Claude Code** | `~/.claude/projects/` | 对话回放、Token 缓存命中率、一键 `claude --resume` |
| **Codex** | `~/.codex/sessions/` | 会话摘要与工具分组、一键 `codex resume` |
| **Antigravity** | `~/.gemini/antigravity/` | 无锁副本读取 `conversation_summaries.db`、`transcript.jsonl`、子代理折叠与 Markdown 产物预览 |

- **跨盘符路径别名**：若历史会话记录在旧目录或不同盘符，可在项目编辑面板添加路径别名，自动合并归属。
- **会话 ↔ Git Commit 自动关联**：依据项目归属与会话时间窗自动建立软关联，在项目时间轴与会话详情中双向直达。

## GitHub 工程协作连接

在 **设置 → GitHub 连接** 中粘贴一个带 `repo`（或 Fine-grained Issues / Pull Requests / Contents Read+Write）权限的 Personal Access Token：

- 使用 ETag 条件请求缓存，离线也可浏览全部已同步的 PR、Issue 与 Releases，极大节省 API 配额；
- 支持跨仓查看 PR Diff 与 CI Checks、一键 Squash / Merge / Rebase、以及结合本地分支提交与关联 AI 会话自动草拟 PR 描述；
- 支持在复盘手记中将灵感条目一键转化为指定仓库的 GitHub Issue。
