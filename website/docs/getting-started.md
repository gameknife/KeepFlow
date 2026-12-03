---
title: 安装、更新与构建指南
description: KeepFlow Windows 免安装单文件、macOS 通用包首次打开、原位自动更新与本地构建指南
---

# 安装、更新与构建指南

## 下载运行

前往 [GitHub Releases](https://github.com/gameknife/KeepFlow/releases) 下载对应平台的预编译产物：

- **Windows 10/11 (x64)**：下载 `KeepFlow-windows-x64.exe`，放入任意可写文件夹双击即用（免安装，依赖系统内置 Microsoft Edge WebView2 Runtime）。
- **macOS 11+ (Apple 芯片 & Intel)**：下载 `KeepFlow-macos-universal.dmg`，将 `KeepFlow.app` 拖入「应用程序」文件夹。

> **macOS 首次打开提示**：应用暂未经过 Apple 公证。请在「访达」中右键点击 `KeepFlow.app` → 选择「打开」；如系统仍提示“已损坏”，请在终端执行：
>
> ```bash
> xattr -cr /Applications/KeepFlow.app
> ```

## 内置签名自动更新

KeepFlow 内置基于 `keep-tauri-core` 的原位自动更新器：

- 启动后自动检查 GitHub Releases 的 `latest.json` 清单，也可以在 **设置 → 关于与更新** 中随时点击「检查更新」；
- 下载完成后使用编译内置的知系发布公钥校验 `minisign` 签名，未通过校验绝不安装；
- **Windows**：将新版本写入同目录并原子重命名替换运行中的 `.exe`，下次启动自动清理 `.old` 残留；
- **macOS**：将签名 `.app.tar.gz` 解压至同目录后通过两次原子重命名替换 `.app` 包，全程保留本地数据。

## 从源码构建

### 前置依赖

- Node.js 20+、Rust stable 工具链
- 同级目录检出共享套件仓库 [keep-suite-kit](https://github.com/gameknife/keep-suite-kit)：

```bash
git clone https://github.com/gameknife/keep-suite-kit.git ../keep-suite-kit
cd ../keep-suite-kit && npm install && npm run build
```

### 本地开发与校验

```bash
npm install

# 前端构建检查
npm run build

# Rust 单元测试（SQLite FTS5、三端 AI 样本解析、GitHub 解析与 COS 合并）
npm run test:rust

# 启动桌面开发模式
npx tauri dev
```

### 构建 Windows 单文件便携版

```powershell
.\scripts\build-app.ps1
```

产物输出为仓库根目录的 `KeepFlow.exe`（已开启 `custom-protocol` 内嵌前端资源）。
