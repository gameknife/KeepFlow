---
title: 本地优先与 COS 加密同步
description: KeepFlow 本机 SQLite 存储结构、GitHub Token 严格隔离策略以及多机加密对话正文同步机制
---

# 本地优先与 COS 加密同步

## 本地数据目录与隐私边界

所有运行数据默认保存在应用所在目录（Windows 便携版）或应用数据目录的 `.private/` 下：

- **主数据库与 FTS5 索引**：`.private/app/keepflow.sqlite`
- **GitHub 凭据**：`.private/github/token.json`（**严格本机留存，永不纳入 COS 同步**）
- **同步配置与锁状态**：`.private/sync/`
- **Windows WebView2 隔离缓存**：`.private/webview/`
- **导出手记海报**：`分享图片/`（`1080 × 1440` PNG）

所有对 Claude Code / Codex / Antigravity 数据目录的访问均为**严格只读**，SQLite 类数据源先复制无锁临时副本后再解析，绝不干扰正在运行的 AI 工具。

## 多机腾讯云 COS 端到端加密同步

基于共享 crate `keep-sync-cos`，使用独立通道 `keepflow-sync/{workspace_id}`（分享码前缀 `kflsync1_`，快照扩展名 `.kflsnap`），与知序、知衡、知律完全隔离：

- **端到端加密**：使用 `Argon2id`（按 `keepflow-sync-key::{workspace_id}` 派生密钥）+ `XChaCha20-Poly1305` 加密快照与分片对象 + `BLAKE3` 完整性校验，云端桶中只存密文。
- **同步范围可控**：
  - **纳入同步**：逻辑项目清单、分组、进度、待办清单、研发手记，以及（可选开启的）三端 AI 会话元数据与压缩加密后的人/AI 对话正文；
  - **严格排除**：GitHub Token、各台电脑的本机磁盘路径绑定、以及原始工具调用输出与大日志文件。
- **多机合并与标记**：支持为每台设备命名（如「主力台式 / MacBook Pro」），跨设备混合回看时自动标注会话来源机器并支持按需解密拉取远端对话正文。
