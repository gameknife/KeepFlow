---
title: 安装与更新
description: 在 Windows 与 macOS 上安装知脉 KeepFlow，第一次打开怎么用，以及如何更新、换电脑和从源码构建。
---

# 安装与更新

## 下载

| 系统 | 文件 | 怎么用 |
| :--- | :--- | :--- |
| Windows 10 / 11（x64） | [KeepFlow-windows-x64.exe](https://github.com/gameknife/KeepFlow/releases/latest/download/KeepFlow-windows-x64.exe) | 放进一个可写的文件夹，双击打开 |
| macOS 11+（Apple 芯片与 Intel） | [KeepFlow-macos-universal.dmg](https://github.com/gameknife/KeepFlow/releases/latest/download/KeepFlow-macos-universal.dmg) | 打开后把应用拖进「应用程序」 |

Windows 版使用系统自带的 WebView2，不需要安装程序。旧版本和校验文件在 [GitHub Releases](https://github.com/gameknife/KeepFlow/releases)。

::: tip macOS 第一次打开
应用还没有经过 Apple 公证。请在「访达」里右键点按 KeepFlow，再选「打开」。如果仍提示「已损坏」，在终端执行：

```bash
xattr -cr /Applications/KeepFlow.app
```
:::

## 第一次打开

1. 打开 **设置 → 工作区与 AI 源**，填上放代码的文件夹，例如 `D:\code`。
2. 知脉会找出其中的 Git 仓库，并读取 Claude Code、Codex 与 Antigravity 的会话记录。第一次索引的时间取决于会话多少，之后只读新增部分。
3. 想看 PR 和 Issue，就在 **设置 → GitHub 连接** 填入访问令牌。细节见 [项目与会话来源](./workspace-and-sources)。

## 更新

启动时会检查新版本，点「更新并重启」就会原地替换，数据不受影响。下载的文件会先校验签名，对不上就不会安装。每个版本改了什么，见 [更新日志](/changelog)。

## 数据放在哪

Windows 版的数据放在程序旁边的 `.private/`，导出的海报在 `分享图片/`。其中 `.private/github/` 存有 GitHub 令牌，把应用分享给别人时只发 `KeepFlow.exe`，不要带上这个文件夹。

## 从源码构建

需要 Node.js 22、Rust stable，以及放在同一级目录的 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit)。

```bash
git clone https://github.com/gameknife/keep-suite-kit.git
git clone https://github.com/gameknife/KeepFlow.git
cd keep-suite-kit && npm install && npm run build
cd ../KeepFlow && npm install
npx tauri dev
```

提交前运行：

```bash
npm run build
npm run test:rust  # Rust 测试（日志解析、Git 关联、同步合并）
```

打包成单个程序，Windows 用 PowerShell，macOS 与 Linux 用 `./scripts/build-app.sh`：

```powershell
.\scripts\build-app.ps1
```
