# 知脉 · KeepFlow

面向 AI 结对开发时代的本地优先研发中枢与开发手记原生桌面应用，隶属于 **知系 · Keep Suite** 产品家族，共享 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit) 视觉规范、品牌固化资产、无边框悬浮窗口壳层、签名原位自动更新器与端到端加密 COS 同步引擎。

- **产品官网与文档**：[https://gameknife.github.io/KeepFlow/](https://gameknife.github.io/KeepFlow/)
- **下载最新安装包**：[GitHub Releases](https://github.com/gameknife/KeepFlow/releases)（Windows 单文件免安装 `.exe` / macOS 通用 `.dmg`）

## 界面预览（纸本浅色 · 晨曦暖金）

![知脉 KeepFlow 桌面端浅色界面](docs/screenshots/keepflow-desktop-light.png)

> 以上预览使用脱敏示例数据，默认采用 **晨曦暖金 (`warm`)** 纸本浅色，支持在浅色 / 暖夜深色与 4 套知系共享色板间自由切换。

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
| **自动更新** | `keep-tauri-core` 内置 minisign 签名校验与原位原子替换（支持 Windows `.exe` / macOS `.app`） |

## 核心能力

- **全项目归集与本地 Git 实时脉搏**：一键扫描本地开发目录自动匹配 GitHub `owner/repo`；实时感知当前分支、未提交改动、领先/落后提交、Stash 与近一年提交热力图；支持一键打开终端、IDE、目录与 `git pull`。
- **三端 AI 会话聚合与秒级检索（Claude Code / Codex / Antigravity）**：
  - 严格只读增量索引 `~/.claude/projects/`、`~/.codex/sessions/` 与 `~/.gemini/antigravity/conversation_summaries.db`（无锁副本安全读取）及 `transcript.jsonl`；
  - 支持跨盘符历史别名路径归属、Antigravity 子代理折叠与 Markdown 产物预览、SQLite FTS5 全文秒搜、对话完整回放、以及「会话 ↔ Git Commit」自动软关联；
  - 项目页内置 **「上次停在哪」上下文续接卡**，一键复制项目简报给 AI 或在终端中 `claude --resume` / `codex resume` 续接现场。
- **GitHub 工程协作闭环**：基于 ETag 条件缓存的离线友好同步；支持跨仓收件箱集中查看/新建/评论/关闭 Issue，审阅 PR 变更 Diff 与 CI Checks、一键 Squash/Merge/Rebase，以及基于本地分支提交与关联 AI 会话自动草拟 PR 描述。
- **全局盘点、研发手记与纸本分享海报**：双轨年度热力图（综合 / Git 提交 / AI 会话 / 关闭协作，点击日期下钻）、项目投入分布、灵感手记一键转 GitHub Issue、Markdown 周报导出、一键隐私脱敏、以及纸本浅色 / 暖夜深色 `1080 × 1440` PNG 手记海报导出至 `分享图片/`。
- **签名原位自动更新与多机 COS 加密同步**：启动后自动检测 GitHub Releases 新版本（也可在「设置 → 关于与更新」手动检查），校验 `minisign` 签名后原位替换重启；支持通过腾讯云 COS 端到端加密同步项目状态、手记与压缩加密的人/AI 对话正文。

## 下载与自动更新

- **Windows 10/11 (x64)**：从 [Releases](https://github.com/gameknife/KeepFlow/releases/latest) 下载 `KeepFlow-windows-x64.exe`，放入任意可写目录双击即用。
- **macOS 11+ (Apple Silicon & Intel)**：下载 `KeepFlow-macos-universal.dmg`，拖入「应用程序」后在 Finder 中右键 →「打开」（若提示已损坏可执行 `xattr -cr /Applications/KeepFlow.app`）。
- 推送 `v*` 标签或手动触发 `Release Desktop` 工作流会自动构建双端安装包、生成签名与 `latest.json` 并发布 GitHub Release。

## 构建与校验

```powershell
# 准备同级共享套件 keep-suite-kit
# git clone https://github.com/gameknife/keep-suite-kit.git ../keep-suite-kit
# cd ../keep-suite-kit && npm install && npm run build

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

| 产品 | 定位 | 默认色板 | 平台 | 官网 / 仓库 |
| :--- | :--- | :--- | :--- | :--- |
| **知脉 · KeepFlow** | AI 结对研发中枢（Git / GitHub / 三端会话盘点） | 晨曦暖金 (`warm`) | 纯桌面 App | [官网](https://gameknife.github.io/KeepFlow/) · [gameknife/KeepFlow](https://github.com/gameknife/KeepFlow) |
| **知序 · KeepDesk** | 一屏个人工作台（项目 / 服务 / 行情 / 资讯） | 极光蓝调 (`cobalt`) | 纯桌面 App | [官网](https://gameknife.github.io/KeepDesk/) · [gameknife/KeepDesk](https://github.com/gameknife/KeepDesk) |
| **知衡 · KeepWise** | 个人资产与财富管理 | 翡翠私行 (`emerald`) | 桌面 + Android | [官网](https://gameknife.github.io/KeepWise/) · [gameknife/KeepWise](https://github.com/gameknife/KeepWise) |
| **知律 · KeepPace** | 个人健康手记（Fitbit / Google Health） | 森系苔绿 (`sage`) | 桌面 + Android | [官网](https://gameknife.github.io/KeepPace/) · [gameknife/KeepPace](https://github.com/gameknife/KeepPace) |
| **Keep Suite Kit** | 共享品牌资产、Design Tokens、UI 与 COS 同步引擎 | 4 套共享色板 | 跨工程共享 | [gameknife/keep-suite-kit](https://github.com/gameknife/keep-suite-kit) |
