import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Check, Download, ExternalLink, KeyRound, RefreshCw, X } from "lucide-react";
import {
  SUITE_PALETTE_OPTIONS,
  type SuiteAppearance,
  type ThemeMode,
} from "@keep-suite/tokens";
import {
  CosSyncPanel,
  FocusSheet,
  type AppUpdateController,
  type CosSyncController,
  type UpdateInfo,
} from "@keep-suite/ui";
import pkg from "../../package.json";
import { flowApi, flowUpdateApi, isTauriRuntime } from "../api";
import type { AppSettings, GhAuthStatus } from "../types";

export type SettingsTab = "workspace" | "github" | "appearance" | "sync" | "about";

interface Props {
  open: boolean;
  initialTab: SettingsTab;
  appearance: SuiteAppearance;
  onChangeAppearance: (next: SuiteAppearance) => void;
  sync: CosSyncController;
  update: AppUpdateController;
  githubAuth: GhAuthStatus | null;
  onClose: () => void;
  onSettingsSaved: () => void;
  onGithubAuthChanged: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}

export function SettingsSheet({
  open,
  initialTab,
  appearance,
  onChangeAppearance,
  sync,
  update,
  githubAuth,
  onClose,
  onSettingsSaved,
  onGithubAuthChanged,
  onToast,
}: Props) {
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [rootsText, setRootsText] = useState("");
  const [saving, setSaving] = useState(false);

  const [ghToken, setGhToken] = useState("");
  const [ghBusy, setGhBusy] = useState(false);

  const [appVersion, setAppVersion] = useState<string>(pkg.version);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [checkedUpdate, setCheckedUpdate] = useState<UpdateInfo | null>(null);
  const [updateHint, setUpdateHint] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setTab(initialTab);
    if (isTauriRuntime()) {
      getVersion()
        .then((v) => setAppVersion(v))
        .catch(() => {});
    }
    flowApi
      .getSettings()
      .then((s) => {
        setSettings(s);
        setRootsText(s.scanRoots.join("\n"));
      })
      .catch(() => {});
  }, [open, initialTab]);

  const handleCheckUpdate = async () => {
    if (!isTauriRuntime()) {
      setUpdateHint("仅桌面原生构建支持自动检查更新。");
      return;
    }
    setCheckingUpdate(true);
    setUpdateHint(null);
    try {
      const info = await update.checkNow();
      setCheckedUpdate(info);
      if (info) {
        setUpdateHint(`发现新版本 v${info.version}，可立即原位更新。`);
      } else {
        setUpdateHint("当前已是最新版本。");
      }
    } catch (e) {
      setUpdateHint(`检查更新失败：${String(e)}`);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const openLink = (url: string) => {
    if (isTauriRuntime()) {
      void flowApi.openExternal(url).catch(() => {});
    } else {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  };

  const handleSaveSettings = async () => {
    if (!settings) return;
    setSaving(true);
    try {
      await flowApi.saveSettings({
        ...settings,
        scanRoots: rootsText
          .split("\n")
          .map((s) => s.trim())
          .filter(Boolean),
      });
      onToast("工作区与 AI 日志路径已保存");
      onSettingsSaved();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setSaving(false);
    }
  };

  const handleSaveGhToken = async () => {
    if (!ghToken.trim()) return;
    setGhBusy(true);
    try {
      const auth = await flowApi.githubSaveToken(ghToken.trim());
      setGhToken("");
      onToast(`GitHub 已连接：@${auth.username ?? ""}`);
      onGithubAuthChanged();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setGhBusy(false);
    }
  };

  return (
    <FocusSheet open={open} onClose={onClose} variant="focus" maxWidth={740}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <div>
            <h2 style={{ margin: 0, fontSize: 16 }}>知脉设置</h2>
            <p className="kf-card-sub">本地目录、AI 会话源（Claude Code / Codex / Antigravity）、GitHub 与 COS 同步</p>
          </div>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div style={{ padding: "12px 22px 0" }}>
          <div className="kf-segmented">
            {(
              [
                ["workspace", "工作区与 AI 源"],
                ["github", "GitHub 连接"],
                ["appearance", "外观主题"],
                ["sync", "COS 加密同步"],
                ["about", "关于与更新"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`kf-seg-btn ${tab === id ? "is-active" : ""}`}
                onClick={() => setTab(id)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="kf-sheet-body">
          {tab === "workspace" && settings && (
            <>
              <div className="kf-field">
                <label>自动扫描的本地代码根目录（每行一个路径）</label>
                <textarea
                  className="kf-textarea ks-mono"
                  style={{ minHeight: 82 }}
                  placeholder={"P:\\github\nD:\\workspace"}
                  value={rootsText}
                  onChange={(e) => setRootsText(e.target.value)}
                />
              </div>

              <div className="kf-field">
                <label>Claude Code 目录</label>
                <input
                  className="kf-input ks-mono"
                  value={settings.claudeDir}
                  onChange={(e) => setSettings({ ...settings, claudeDir: e.target.value })}
                />
              </div>

              <div className="kf-field">
                <label>Codex 目录</label>
                <input
                  className="kf-input ks-mono"
                  value={settings.codexDir}
                  onChange={(e) => setSettings({ ...settings, codexDir: e.target.value })}
                />
              </div>

              <div className="kf-field">
                <label>Antigravity 数据目录</label>
                <input
                  className="kf-input ks-mono"
                  value={settings.antigravityDir}
                  onChange={(e) => setSettings({ ...settings, antigravityDir: e.target.value })}
                />
              </div>

              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
                <div className="kf-field">
                  <label>默认编辑器</label>
                  <select
                    className="kf-select"
                    value={settings.preferredEditor}
                    onChange={(e) =>
                      setSettings({ ...settings, preferredEditor: e.target.value })
                    }
                  >
                    <option value="code">VS Code (code)</option>
                    <option value="cursor">Cursor</option>
                    <option value="explorer">系统文件管理器</option>
                  </select>
                </div>
                <div className="kf-field">
                  <label>默认终端</label>
                  <select
                    className="kf-select"
                    value={settings.preferredTerminal}
                    onChange={(e) =>
                      setSettings({ ...settings, preferredTerminal: e.target.value })
                    }
                  >
                    <option value="wt">Windows Terminal</option>
                    <option value="pwsh">PowerShell</option>
                    <option value="cmd">命令提示符 (CMD)</option>
                  </select>
                </div>
                <div className="kf-field">
                  <label>停滞提醒阈值（天）</label>
                  <input
                    type="number"
                    min={3}
                    max={180}
                    className="kf-input"
                    value={settings.staleDaysThreshold}
                    onChange={(e) =>
                      setSettings({
                        ...settings,
                        staleDaysThreshold: Math.max(3, Number(e.target.value) || 14),
                      })
                    }
                  />
                </div>
              </div>

              <div style={{ display: "flex", justifyContent: "flex-end" }}>
                <button
                  type="button"
                  className="kf-btn is-primary"
                  disabled={saving}
                  onClick={() => void handleSaveSettings()}
                >
                  {saving ? "保存中…" : "保存路径设置"}
                </button>
              </div>
            </>
          )}

          {tab === "github" && (
            <>
              <div className="kf-msg">
                <div className="kf-msg-head">
                  <span>当前连接状态</span>
                  <span className={`kf-pill ${githubAuth?.configured ? "is-good" : ""}`}>
                    {githubAuth?.configured ? `已连接 @${githubAuth.username ?? ""}` : "未连接"}
                  </span>
                </div>
                <div className="kf-msg-body" style={{ fontSize: 13, color: "var(--ks-text-2)" }}>
                  Token 严格保存在同目录 `.private/github/token.json`，<strong>永不纳入 COS 同步</strong>。
                  建议使用带 `repo`（或 Fine-grained Issues/Pull Requests/Contents Read+Write）权限的 Personal Access Token。
                  {githubAuth?.rateRemaining != null && (
                    <div className="ks-mono" style={{ marginTop: 6 }}>
                      API 剩余配额：{githubAuth.rateRemaining} / {githubAuth.rateLimit ?? 5000}
                    </div>
                  )}
                </div>
              </div>

              <div className="kf-field">
                <label>GitHub Personal Access Token</label>
                <div style={{ display: "flex", gap: 8 }}>
                  <input
                    type="password"
                    className="kf-input ks-mono"
                    placeholder="ghp_... 或 github_pat_..."
                    value={ghToken}
                    onChange={(e) => setGhToken(e.target.value)}
                  />
                  <button
                    type="button"
                    className="kf-btn is-primary"
                    disabled={ghBusy || !ghToken.trim()}
                    onClick={() => void handleSaveGhToken()}
                  >
                    <KeyRound size={14} /> {ghBusy ? "校验中…" : "验证并保存"}
                  </button>
                </div>
              </div>

              {githubAuth?.configured && (
                <div>
                  <button
                    type="button"
                    className="kf-btn is-danger is-sm"
                    onClick={async () => {
                      await flowApi.githubClearToken();
                      onToast("已清除本机 GitHub Token");
                      onGithubAuthChanged();
                    }}
                  >
                    断开并清除本地 Token
                  </button>
                </div>
              )}
            </>
          )}

          {tab === "appearance" && (
            <>
              <div className="kf-field">
                <label>明暗模式</label>
                <div className="kf-segmented">
                  {(
                    [
                      ["light", "玉瓷浅色"],
                      ["dark", "曜石深色"],
                      ["system", "跟随系统"],
                    ] as Array<[ThemeMode, string]>
                  ).map(([mode, label]) => (
                    <button
                      key={mode}
                      type="button"
                      className={`kf-seg-btn ${appearance.themeMode === mode ? "is-active" : ""}`}
                      onClick={() => onChangeAppearance({ ...appearance, themeMode: mode })}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="kf-field">
                <label>知系共享色板（知脉默认：晨曦暖金）</label>
                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                  {SUITE_PALETTE_OPTIONS.map((opt) => {
                    const active = appearance.palette === opt.id;
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        className="kf-row-item is-clickable"
                        style={{
                          textAlign: "left",
                          borderColor: active ? "var(--ks-active-border)" : "var(--ks-hairline)",
                          background: active ? "var(--ks-accent-soft)" : "var(--ks-surface-subtle)",
                        }}
                        onClick={() => onChangeAppearance({ ...appearance, palette: opt.id })}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                          <span
                            style={{
                              width: 22,
                              height: 22,
                              borderRadius: 7,
                              background: opt.swatch,
                              flexShrink: 0,
                              display: "grid",
                              placeItems: "center",
                              color: "#fff",
                            }}
                          >
                            {active && <Check size={13} />}
                          </span>
                          <div>
                            <div style={{ fontWeight: 600, fontSize: 14 }}>{opt.label}</div>
                            <div style={{ fontSize: 12, color: "var(--ks-muted)" }}>
                              {opt.description}
                            </div>
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>
            </>
          )}

          {tab === "sync" && (
            <>
              {settings && (
                <div className="kf-card" style={{ padding: "14px 16px" }}>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 10,
                      marginBottom: 10,
                    }}
                  >
                    <span style={{ fontSize: 14, fontWeight: 600 }}>
                      多机 AI 会话同步设置
                    </span>
                    <button
                      type="button"
                      className="kf-btn is-sm is-primary"
                      disabled={saving}
                      onClick={() => void handleSaveSettings()}
                    >
                      {saving ? "保存中…" : "保存同步选项"}
                    </button>
                  </div>

                  <div style={{ display: "grid", gridTemplateColumns: "1fr", gap: 10 }}>
                    <div className="kf-field">
                      <label>本机设备名称（多机混合查看时标记会话来源）</label>
                      <input
                        className="kf-input"
                        placeholder="例如：公司台式 / 家里电脑 / 笔记本"
                        value={settings.deviceName}
                        onChange={(e) =>
                          setSettings({ ...settings, deviceName: e.target.value })
                        }
                      />
                    </div>

                    <label
                      style={{
                        display: "flex",
                        alignItems: "flex-start",
                        gap: 8,
                        fontSize: 13,
                        color: "var(--ks-text)",
                        cursor: "pointer",
                      }}
                    >
                      <input
                        type="checkbox"
                        checked={settings.syncAiSessions}
                        style={{ marginTop: 2, accentColor: "var(--ks-accent)" }}
                        onChange={(e) =>
                          setSettings({ ...settings, syncAiSessions: e.target.checked })
                        }
                      />
                      <span>
                        <strong>同步三端 AI 会话到 COS（仅人/AI 对话正文）</strong>
                        <div style={{ fontSize: 12, color: "var(--ks-muted)", marginTop: 2 }}>
                          按会话增量压缩并进行端到端加密（XChaCha20-Poly1305）上传，支持跨设备全文检索与按需回看；不同步原始工具输出、命令行日志与本地磁盘路径。
                        </div>
                      </span>
                    </label>
                  </div>
                </div>
              )}

              <CosSyncPanel
                appId="keepflow"
                sync={sync}
                payloadSummary="逻辑项目清单、分组、进度、待办清单、研发手记，以及三端 AI 会话元数据与人/AI 对话正文（压缩加密分片，独立通道 keepflow-sync）"
                excludeSummary=".private/github/ Token、各电脑本机路径绑定、以及原始 AI 工具输出与大日志文件"
              />
            </>
          )}

          {tab === "about" && (() => {
            const available = update.update ?? checkedUpdate;
            const pct =
              update.progress && update.progress.total
                ? Math.min(100, Math.round((update.progress.downloaded / update.progress.total) * 100))
                : null;
            return (
              <>
                <div className="kf-card" style={{ padding: "16px 18px" }}>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                      flexWrap: "wrap",
                    }}
                  >
                    <div>
                      <div style={{ fontSize: 15, fontWeight: 700 }}>知脉 · KeepFlow</div>
                      <div style={{ fontSize: 12.5, color: "var(--ks-muted)", marginTop: 3 }}>
                        当前版本 <span className="ks-mono">v{appVersion}</span> · 知系 Keep Suite 桌面研发中枢
                      </div>
                    </div>
                    <div style={{ display: "flex", gap: 8 }}>
                      <button
                        type="button"
                        className="kf-btn is-sm"
                        disabled={checkingUpdate || update.phase === "installing"}
                        onClick={() => void handleCheckUpdate()}
                      >
                        <RefreshCw size={13} className={checkingUpdate ? "ks-spin" : ""} />
                        {checkingUpdate ? "检查中…" : "检查更新"}
                      </button>
                      {available && (
                        <button
                          type="button"
                          className="kf-btn is-sm is-primary"
                          disabled={update.phase === "installing"}
                          onClick={() => void update.install()}
                        >
                          <Download size={13} />
                          {update.phase === "installing"
                            ? pct !== null
                              ? `下载中 ${pct}%`
                              : "正在更新…"
                            : `更新至 v${available.version}`}
                        </button>
                      )}
                    </div>
                  </div>

                  {(updateHint || available || update.error) && (
                    <div
                      style={{
                        marginTop: 12,
                        padding: "10px 12px",
                        borderRadius: 10,
                        background: update.error ? "var(--ks-warn-bg)" : "var(--ks-surface-subtle)",
                        color: update.error ? "var(--ks-warn-text)" : "var(--ks-text-2)",
                        fontSize: 13,
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 10,
                        flexWrap: "wrap",
                      }}
                    >
                      <span>
                        {update.error
                          ? update.error
                          : updateHint ?? `检测到新版本 v${available?.version}，可点击按钮原位更新并重启。`}
                      </span>
                      {available && (
                        <button
                          type="button"
                          className="kf-btn is-ghost is-sm"
                          onClick={() => void flowUpdateApi.openNotes?.().catch(() => {})}
                        >
                          <ExternalLink size={12} /> 更新说明
                        </button>
                      )}
                    </div>
                  )}

                  <div style={{ fontSize: 12.5, color: "var(--ks-muted)", marginTop: 12, lineHeight: 1.7 }}>
                    应用启动后会自动检查 GitHub Releases 的 <span className="ks-mono">latest.json</span>，
                    下载前校验知系发布密钥的 minisign 签名；Windows 单文件版与 macOS 应用包均支持原位原子替换并保留本地数据。
                  </div>
                </div>

                <div className="kf-card" style={{ padding: "14px 18px" }}>
                  <div style={{ fontSize: 13.5, fontWeight: 600, marginBottom: 10 }}>项目链接</div>
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
                    <button
                      type="button"
                      className="kf-btn is-sm"
                      onClick={() => openLink("https://gameknife.github.io/KeepFlow/")}
                    >
                      <ExternalLink size={13} /> 产品官网与文档
                    </button>
                    <button
                      type="button"
                      className="kf-btn is-sm"
                      onClick={() => openLink("https://github.com/gameknife/KeepFlow")}
                    >
                      <ExternalLink size={13} /> GitHub 仓库
                    </button>
                    <button
                      type="button"
                      className="kf-btn is-sm"
                      onClick={() => openLink("https://github.com/gameknife/KeepFlow/releases")}
                    >
                      <ExternalLink size={13} /> 全部版本与更新日志
                    </button>
                  </div>
                </div>
              </>
            );
          })()}
        </div>
      </div>
    </FocusSheet>
  );
}
