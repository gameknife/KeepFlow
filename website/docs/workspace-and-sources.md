---
title: 项目与会话来源
description: 设置代码文件夹、三家 AI 会话的读取位置与 GitHub 连接，以及使用定时续接和演进手记。
---

# 项目与会话来源

## 本地代码根目录与 Git 扫描

在 **设置 → 工作区与 AI 源** 中填入你的本地开发根目录（每行一个路径，如 `D:\code` 或 `~/workspace`）：

- KeepFlow 会递归扫描二级目录内的 Git 仓库，自动识别 `origin` 远端对应的 GitHub `owner/repo`；
- 实时读取当前分支、领先/落后提交、暂存与未跟踪文件、Stash 以及近一年提交热力图；
- 支持设置默认编辑器（VS Code / Cursor / 文件管理器）、默认终端（Windows Terminal / PowerShell / CMD）与停滞项目提醒天数。

## 三端 AI 会话只读聚合

KeepFlow 以严格只读的方式增量索引本机主流 AI 结对工具日志，默认路径如下（可在设置中按需调整）：

| AI 工具 | 默认扫描路径 | 特色支持 |
| :--- | :--- | :--- |
| **Claude Code** | `~/.claude/projects/` | 对话回放、Token 缓存命中率、一键 `claude --resume` |
| **Codex** | `~/.codex/sessions/` | 普通与压缩日志（`.jsonl`、`.jsonl.zst`）、会话摘要与工具分组、一键 `codex resume` |
| **Antigravity** | `~/.gemini/antigravity/` | 无锁副本读取 `conversation_summaries.db`、`transcript.jsonl`、子代理折叠与 Markdown 产物预览 |

- **跨盘符路径别名**：若历史会话记录在旧目录或不同盘符，可在项目编辑面板添加路径别名，自动合并归属。
- **会话 ↔ Git Commit 自动关联**：依据项目归属与会话时间窗自动建立软关联，在项目时间轴与会话详情中双向直达。

## GitHub 工程协作连接

在 **设置 → GitHub 连接** 中粘贴一个带 `repo`（或 Fine-grained Issues / Pull Requests / Contents Read+Write）权限的 Personal Access Token：

- 使用 ETag 条件请求缓存，离线也可浏览全部已同步的 PR、Issue 与 Releases，极大节省 API 配额；
- 支持跨仓查看 PR Diff 与 CI Checks、一键 Squash / Merge / Rebase、以及结合本地分支提交与关联 AI 会话自动草拟 PR 描述；
- 支持在复盘手记中将灵感条目一键转化为指定仓库的 GitHub Issue。

## 额度限制与定时续接

Claude Code、Codex 与 Antigravity 触发额度限制时，知脉会在会话详情里标出来，并读取预计恢复的时间。

1. 打开那场会话，查看 **已触限 · 定时续接**。
2. 选择执行方式（自动、桌面版或 CLI）、时间，以及到点要发送的话。
3. 保持知脉运行。到时间后它会把指令发给对应的工具，结果显示在同一个位置。

电脑休眠或知脉退出时不会发送。

## 演进手记

**演进** 页面把一个项目从第一次提交到现在的过程排成时间轴：

- 自动挑出关键节点，附上当时的提示词、提交和改动量；
- 每个节点都能选用或舍弃，也能改写标题、写批注和配图；
- 可以按子目录或时间范围筛选，整理成某个专题；
- 完成后复制为 Markdown，或导出长图、竖卡和横版封面。

原始提示词会出现在成品里，分享前请逐条看过，或在导出时关掉「原始 Prompt 引用」。
