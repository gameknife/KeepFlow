# 知脉 KeepFlow

**通代码之脉，续思维之流。**

写给和 AI 一起写代码的人。好几个仓库、三个 AI 工具、一堆聊到一半的会话，知脉把它们接成一条时间线：上次停在哪、当时怎么想的、下一步做什么，打开就知道。

[官网](https://gameknife.github.io/KeepFlow/) · [下载](https://github.com/gameknife/KeepFlow/releases/latest) · [更新日志](CHANGELOG.md) · [我的故事](https://gameknife.github.io/KeepFlow/story)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="website/public/screenshots/today-dark.webp">
  <img src="website/public/screenshots/today-light.webp" alt="知脉的今日页面">
</picture>

<sub>截图均为演示数据。</sub>

## 能做什么

- **接上昨天的自己**：项目页第一句话就是「上次停在哪」，一键回到终端续聊，或把上下文复制给另一个 AI。
- **三家会话一起搜**：只读索引 Claude Code、Codex 与 Antigravity，完整回放，并自动对应当时的提交。
- **额度用完自动继续**：识别三家工具的限额提示与恢复时间，到点替你把「继续」发过去。
- **演进手记**：把一个项目从第一行提交到今天的过程整理成图文，导出 Markdown、长图、竖卡或横版封面。
- **跨仓库协作**：所有仓库的 PR、Issue 与版本收进一个收件箱，看改动、查检查、合并都在这里。
- **复盘与海报**：年度热力图、按项目的投入分布、Markdown 周报与纸本海报。

## 下载

| 系统 | 文件 |
| :--- | :--- |
| Windows 10 / 11（x64） | [KeepFlow-windows-x64.exe](https://github.com/gameknife/KeepFlow/releases/latest/download/KeepFlow-windows-x64.exe)，单文件，双击打开 |
| macOS 11+（Apple 芯片与 Intel） | [KeepFlow-macos-universal.dmg](https://github.com/gameknife/KeepFlow/releases/latest/download/KeepFlow-macos-universal.dmg)，拖进「应用程序」 |

macOS 版还没有经过 Apple 公证，第一次打开请在「访达」里右键点按，再选「打开」。之后有新版本时，应用会校验签名并原地更新。详见 [安装与更新](https://gameknife.github.io/KeepFlow/docs/getting-started)。

## 隐私

- 会话日志和数据库都以只读方式打开，不加锁、不改写
- GitHub 令牌只存在本机的 `.private/github/`，从不参与同步
- 多设备同步是可选的，数据先在本机加密，再放进你自己的腾讯云 COS

技术细节见 [同步与隐私](https://gameknife.github.io/KeepFlow/docs/sync-and-privacy)。

## 从源码构建

需要 Node.js 22、Rust stable，以及放在同一级目录的 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit)。

```bash
git clone https://github.com/gameknife/keep-suite-kit.git
git clone https://github.com/gameknife/KeepFlow.git
cd keep-suite-kit && npm install && npm run build
cd ../KeepFlow && npm install
npx tauri dev
```

检查与打包：

```bash
npm run build
npm run test:rust
./scripts/build-app.sh          # Windows 用 .\scripts\build-app.ps1
```

### 目录结构

```text
src/                前端：React 19、TypeScript、Vite
src-tauri/          本机部分：Rust、Tauri 2、SQLite
scripts/            打包与检查脚本
website/            官网内容
CHANGELOG.md        更新日志，也是发布说明的来源
```


### 规格

| 项目 | 说明 |
| :--- | :--- |
| 本地存储 | `.private/app/keepflow.sqlite`（SQLite，FTS5 全文索引） |
| 应用标识 | `com.gameknife.keepflow` |
| 同步通道 | `keepflow-sync/{workspace_id}`，分享码 `kflsync1_`，快照 `.kflsnap` |
| 默认色板 | `warm` |

### 发布

1. 同步 `package.json`、`src-tauri/Cargo.toml` 与 `src-tauri/tauri.conf.json` 的版本号，在 `CHANGELOG.md` 顶部写好这一版。
2. 推送同名标签，例如 `v1.2.3`。GitHub Actions 会构建、签名并发布，说明取自更新日志。

官网在推送到 `main` 后自动更新。

## 知系 Keep Suite

四个应用各管一件事，共用同一套界面、更新机制和加密同步，都建立在 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit) 上。

| 应用 | 管什么 | 去哪看 |
| :--- | :--- | :--- |
| **知脉 KeepFlow** | 本地代码、三家 AI 会话与 GitHub 协作 | [官网](https://gameknife.github.io/KeepFlow/) · [源码](https://github.com/gameknife/KeepFlow) |
| **知衡 KeepWise** | 净资产、投资收益、收支与财务自由度 | [官网](https://gameknife.github.io/KeepWise/) · [源码](https://github.com/gameknife/KeepWise) |
| **知律 KeepPace** | 手环里的步数、睡眠与路线 | [官网](https://gameknife.github.io/KeepPace/) · [源码](https://github.com/gameknife/KeepPace) |
| **知序 KeepDesk** | 待办、材料、常用网站与行情 | [官网](https://gameknife.github.io/KeepDesk/) · [源码](https://github.com/gameknife/KeepDesk) |
