# 知脉 · KeepFlow

面向 AI 结对开发时代的本地优先研发中枢与开发手记原生桌面应用，隶属于 **知系 · Keep Suite** 产品家族，共享 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit) 视觉规范、品牌固化资产、无边框悬浮窗口壳层与端到端加密 COS 同步引擎。

## 产品规格

| 属性 | 说明 |
| :--- | :--- |
| **产品名** | 知脉 · `KeepFlow`（`通代码之脉 · 续思维之流`） |
| **Bundle ID** | `com.gameknife.keepflow` |
| **技术栈** | Tauri 2 + React 19 + TypeScript 5.8 + Vite 7 + Rust + SQLite (FTS5) |
| **默认主题** | 晨曦暖金（`warm`），支持 玉瓷浅色 / 曜石深色 × 4 套共享色板切换 |
| **目标平台** | Windows / macOS / Linux 纯桌面单文件便携 App |
| **核心存储** | `.private/app/keepflow.sqlite`（SQLite + FTS5 全文索引） |
| **凭据隔离** | `.private/github/token.json`（严格本机留存，永不纳入 COS 同步） |
| **COS 同步通道** | `keepflow-sync/{workspace_id}` · 分享码前缀 `kflsync1_` · 快照 `.kflsnap` |

## 核心能力

- **全项目归集与本地 Git 实时脉搏**：一键扫描本地开发目录自动匹配 GitHub `owner/repo`；实时感知当前分支、未提交改动、领先/落后提交、Stash 与近一年提交热力图；支持一键打开终端、IDE、目录与 `git pull`。
- **三端 AI 会话聚合与秒级检索（Claude Code / Codex / Antigravity）**：
  - 严格只读增量索引 `~/.claude/projects/`、`~/.codex/sessions/` 与 `~/.gemini/antigravity/conversation_summaries.db`（无锁副本安全读取）及 `transcript.jsonl`；
  - 支持跨盘符历史别名路径归属、Antigravity 子代理折叠与 Markdown 产物预览、SQLite FTS5 全文秒搜、对话完整回放、以及「会话 ↔ Git Commit」自动软关联；
  - 项目页内置 **「上次停在哪」上下文续接卡**，一键复制项目简报给 AI 或在终端中 `claude --resume` / `codex resume` 续接现场。
- **GitHub 工程协作闭环**：基于 ETag 条件缓存的离线友好同步；支持跨仓收件箱集中查看/新建/评论/关闭 Issue，审阅 PR 变更 Diff 与 CI Checks、一键 Squash/Merge/Rebase，以及基于本地分支提交与关联 AI 会话自动草拟 PR 描述。
- **全局盘点、研发手记与纸本分享海报**：双轨年度热力图（综合 / Git 提交 / AI 会话 / 关闭协作，点击日期下钻）、项目投入分布、灵感手记一键转 GitHub Issue、Markdown 周报导出、一键隐私脱敏、以及纸本浅色 / 暖夜深色 `1080 × 1440` PNG 手记海报导出至 `分享图片/`。

## 构建与校验

```powershell
# 前端构建检查
npm run build

# Rust 单元测试（含 SQLite FTS5、三端 AI 样本解析、GitHub URL 解析与 COS 合并）
npm run test:rust

# 启动桌面开发模式
npx tauri dev

# 构建 Windows 单文件便携版 KeepFlow.exe
.\scripts\build-app.ps1
```

## 知系 · Keep Suite 产品家族

| 产品 | 定位 | 默认色板 | 平台 | 仓库 |
| :--- | :--- | :--- | :--- | :--- |
| **知序 · KeepDesk** | 一屏个人工作台（项目 / 服务 / 行情 / 资讯） | 极光蓝调 (`cobalt`) | 纯桌面 App | [gameknife/KeepDesk](https://github.com/gameknife/KeepDesk) |
| **知衡 · KeepWise** | 个人资产与财富管理 | 翡翠私行 (`emerald`) | 桌面 + Android | [gameknife/KeepWise](https://github.com/gameknife/KeepWise) |
| **知律 · KeepPace** | 个人健康手记（Fitbit / Google Health） | 森系苔绿 (`sage`) | 桌面 + Android | [gameknife/KeepPace](https://github.com/gameknife/KeepPace) |
| **知脉 · KeepFlow** | AI 结对研发中枢（Git / GitHub / 三端会话盘点） | 晨曦暖金 (`warm`) | 纯桌面 App | [gameknife/KeepFlow](https://github.com/gameknife/KeepFlow) |
| **Keep Suite Kit** | 共享品牌资产、Design Tokens、UI 与 COS 同步引擎 | 4 套共享色板 | 跨工程共享 | [gameknife/keep-suite-kit](https://github.com/gameknife/keep-suite-kit) |
