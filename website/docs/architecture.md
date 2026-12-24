---
title: 技术架构
description: KeepFlow 的目录结构、数据流动与测试，以及和 Keep Suite 共用的部分。
---

# 技术架构

## 目录结构

```text
src/                前端：React 19、TypeScript、Vite
src-tauri/          本机部分：Rust、Tauri 2、SQLite
scripts/            打包与检查脚本
website/            这个网站的内容
CHANGELOG.md        更新日志，也是发布说明的来源
```

## 数据怎么流动

| 文件 | 负责什么 |
| :--- | :--- |
| `git_scanner.rs` | 找出仓库，读取分支、改动与提交，打开终端和编辑器 |
| `sessions.rs` | 只读解析 Claude Code、Codex 与 Antigravity 的会话 |
| `session_resume.rs` | 识别额度限制，到点续接会话 |
| `store.rs` | SQLite 存储、全文搜索，按时间对应会话与提交 |
| `github.rs` | 带缓存的 PR、Issue、检查与合并 |
| `sync.rs` | 多台设备之间的合并与加密对话同步 |

会话日志只读不写。属于数据库的来源会先复制一份再读取，不影响正在运行的工具。

```bash
npm run test:rust    # 日志解析、Git 对应、额度识别与同步合并
```

## 与套件共用的部分

知衡、知律、知脉与知序共用 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit)，每个仓库只保留自己的功能：

| 模块 | 提供什么 |
| :--- | :--- |
| `@keep-suite/brand` | 图标与字标 |
| `@keep-suite/tokens` | 色板、字号、圆角与内置衬线字体 |
| `@keep-suite/ui` | 窗口外壳、侧栏、页面封面、同步面板与更新提示 |
| `@keep-suite/site` | 这个网站的外观与版式 |
| `keep-tauri-core` | 数据位置、窗口、签名校验与原地更新 |
| `keep-sync-cos` | 端到端加密同步 |
| GitHub 工作流 | 检查、发布与网站部署 |
