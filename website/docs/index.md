---
title: 文档总览
description: 知脉 · KeepFlow 使用手册、安装更新指南、三端 AI 会话聚合、COS 端到端加密同步与架构说明
---

# 知脉 · KeepFlow 文档手册

欢迎阅读 **知脉 · KeepFlow** 官方文档。KeepFlow 是一款面向 AI 结对开发时代的本地优先研发中枢与开发手记原生桌面应用，隶属于 **知系 · Keep Suite** 产品家族。

## 文档导航

- **[安装、更新与构建指南](./getting-started)**：Windows 单文件便携运行、macOS 通用包安装、签名原位自动更新与源码构建。
- **[三端 AI 会话与 GitHub 配置](./workspace-and-sources)**：本地代码根目录扫描、Claude Code / Codex / Antigravity 只读索引路径与 GitHub PAT 协作连接。
- **[本地优先与 COS 加密同步](./sync-and-privacy)**：本机 SQLite 存储结构、凭据隔离边界与多机加密会话同步机制。
- **[架构设计与套件集成](./architecture)**：Tauri 2 + SQLite FTS5 技术栈、会话 ↔ Git 软关联机制以及与 `keep-suite-kit` 的集成。

## 常用开发命令速查

```bash
# 1. 准备同级共享套件 keep-suite-kit
git clone https://github.com/gameknife/keep-suite-kit.git ../keep-suite-kit
cd ../keep-suite-kit && npm install && npm run build

# 2. 开发、构建与 Rust 单元测试
cd ../KeepFlow && npm install
npm run build
npm run test:rust
npx tauri dev
```
