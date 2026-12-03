import { useEffect, useMemo, useRef, useState } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Cloud,
  Copy,
  ExternalLink,
  FileCode2,
  FileText,
  GitCommitHorizontal,
  GitMerge,
  GitPullRequest,
  Loader2,
  Plus,
  Send,
  Sparkles,
  Terminal,
  Trash2,
  Wrench,
  X,
  XCircle,
} from "lucide-react";
import { FocusSheet } from "@keep-suite/ui";
import {
  computeTokenStats,
  flowApi,
  formatPercent,
  formatShortDateTime,
  formatTokens,
  formatTokenTooltip,
  maskPath,
  maskText,
  SOURCE_META,
} from "../api";
import type {
  AiSessionDetail,
  AiToolCallDetail,
  DevNoteRecord,
  GhComment,
  GhIssueRecord,
  GhPrDetail,
  GhPrRecord,
  ProjectCardView,
} from "../types";
import { MarkdownContent } from "./MarkdownContent";

function isLongMessage(text: string): boolean {
  return text.length > 900 || text.split("\n").length > 14;
}

// ── 1. AI Session Detail Drawer ──

export function SessionDetailDrawer({
  sessionId,
  privacyMasked,
  onClose,
  onCreateIssueFromSession,
  onToast,
}: {
  sessionId: string | null;
  privacyMasked: boolean;
  onClose: () => void;
  onCreateIssueFromSession: (projectId: string, title: string, body: string) => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [detail, setDetail] = useState<AiSessionDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [activeArtifact, setActiveArtifact] = useState<{ name: string; content: string } | null>(
    null,
  );
  const [replayMode, setReplayMode] = useState<"compact" | "dialogue">("compact");
  const [expandedToolGroups, setExpandedToolGroups] = useState<Record<number, boolean>>({});
  const [loadingToolGroups, setLoadingToolGroups] = useState<Record<number, boolean>>({});
  const [toolGroupCache, setToolGroupCache] = useState<Record<number, AiToolCallDetail[]>>({});
  const [expandedMessages, setExpandedMessages] = useState<Record<number, boolean>>({});
  const [commitsOpen, setCommitsOpen] = useState(false);
  const [filesOpen, setFilesOpen] = useState(false);
  const activeSessionRef = useRef<string | null>(sessionId);
  activeSessionRef.current = sessionId;

  useEffect(() => {
    setExpandedToolGroups({});
    setLoadingToolGroups({});
    setToolGroupCache({});
    setExpandedMessages({});
    setCommitsOpen(false);
    setFilesOpen(false);
    if (!sessionId) {
      setDetail(null);
      setActiveArtifact(null);
      return;
    }
    let alive = true;
    setLoading(true);
    setActiveArtifact(null);
    flowApi
      .getSessionDetail(sessionId)
      .then((d) => {
        if (alive) setDetail(d);
      })
      .catch((e) => {
        if (alive) onToast(`读取会话失败: ${String(e)}`, true);
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [sessionId]);

  const s = detail?.session;
  const sm = s ? SOURCE_META[s.source] ?? SOURCE_META.claude : SOURCE_META.claude;
  const tokenStats = useMemo(
    () =>
      s
        ? computeTokenStats(s.tokenInput, s.tokenCacheRead, s.tokenCacheWrite, s.tokenOutput)
        : null,
    [s],
  );

  const replayStats = useMemo(() => {
    const msgs = detail?.messages ?? [];
    let dialogueCount = 0;
    let totalToolCalls = 0;
    let toolGroups = 0;
    for (const m of msgs) {
      if (m.role === "tool_group") {
        toolGroups += 1;
        totalToolCalls += m.toolCount || 0;
      } else {
        dialogueCount += 1;
      }
    }
    return { dialogueCount, totalToolCalls, toolGroups };
  }, [detail]);

  const visibleMessages = useMemo(() => {
    const msgs = (detail?.messages ?? []).map((m, origIdx) => ({ m, origIdx }));
    if (replayMode === "dialogue") {
      return msgs.filter(({ m }) => m.role !== "tool_group");
    }
    return msgs;
  }, [detail, replayMode]);

  const handleToggleToolGroup = async (groupIndex: number) => {
    const targetSid = sessionId;
    if (!targetSid) return;
    if (expandedToolGroups[groupIndex]) {
      setExpandedToolGroups((prev) => ({ ...prev, [groupIndex]: false }));
      return;
    }
    setExpandedToolGroups((prev) => ({ ...prev, [groupIndex]: true }));
    if (groupIndex in toolGroupCache) {
      return;
    }
    setLoadingToolGroups((prev) => ({ ...prev, [groupIndex]: true }));
    try {
      const items = await flowApi.getSessionToolGroup(targetSid, groupIndex);
      if (activeSessionRef.current !== targetSid) return;
      setToolGroupCache((prev) => ({ ...prev, [groupIndex]: items }));
    } catch (e) {
      if (activeSessionRef.current !== targetSid) return;
      onToast(`读取工具调用详情失败: ${String(e)}`, true);
      setExpandedToolGroups((prev) => ({ ...prev, [groupIndex]: false }));
    } finally {
      if (activeSessionRef.current === targetSid) {
        setLoadingToolGroups((prev) => ({ ...prev, [groupIndex]: false }));
      }
    }
  };

  return (
    <FocusSheet open={Boolean(sessionId)} onClose={onClose} variant="focus" maxWidth={860}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <div style={{ minWidth: 0 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 6, flexWrap: "wrap" }}>
              <span className={`kf-pill ${sm.className}`}>{sm.label}</span>
              {s && !s.isLocal && (
                <span className="kf-pill is-accent" title="此会话由其他设备经 COS 端到端加密同步（仅含人/AI 对话正文）">
                  <Cloud size={11} />
                  来自 {privacyMasked ? "同步设备" : s.originMachineName || "其他设备"}
                </span>
              )}
              {s?.model && <span className="kf-pill ks-mono">{s.model}</span>}
              {s?.gitBranch && <span className="kf-pill ks-mono">{s.gitBranch}</span>}
              {tokenStats && tokenStats.total > 0 && (
                <span
                  className={`kf-pill ks-mono ${
                    (tokenStats.cacheHitRate ?? 0) >= 50 ? "is-good" : ""
                  }`}
                  title={formatTokenTooltip(tokenStats)}
                >
                  总 {formatTokens(tokenStats.total)}
                  {tokenStats.cacheHitRate !== null
                    ? ` · 缓存命中 ${formatPercent(tokenStats.cacheHitRate)}`
                    : ""}
                </span>
              )}
            </div>
            <h2 style={{ margin: 0, fontSize: 17, fontWeight: 600 }}>
              {loading
                ? "正在加载对话脉络…"
                : s
                ? maskText(s.title, privacyMasked, `${sm.label} 会话详情`)
                : ""}
            </h2>
            {s && (
              <div className="kf-card-sub ks-mono" style={{ marginTop: 4 }}>
                {formatShortDateTime(s.startedAt)} ~ {formatShortDateTime(s.endedAt)}
                {s.cwd ? ` · ${maskPath(s.cwd, privacyMasked)}` : ""}
              </div>
            )}
          </div>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="kf-sheet-body">
          {s && (
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              {s.resumeCommand && (
                <>
                  <button
                    type="button"
                    className="kf-btn is-sm is-primary"
                    onClick={async () => {
                      try {
                        await navigator.clipboard.writeText(s.resumeCommand!);
                        onToast(`已复制续接命令：${s.resumeCommand}`);
                      } catch {
                        onToast("复制失败", true);
                      }
                    }}
                  >
                    <Copy size={12} /> 复制续接命令
                  </button>
                  {s.cwd && (
                    <button
                      type="button"
                      className="kf-btn is-sm"
                      onClick={() => void flowApi.openProjectTerminal(s.cwd, s.resumeCommand)}
                    >
                      <Terminal size={12} /> 终端中续接
                    </button>
                  )}
                </>
              )}
              {s.projectId && (
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() =>
                    onCreateIssueFromSession(
                      s.projectId!,
                      s.title,
                      `来源：${sm.label} 会话 \`${s.externalId}\`\n\n摘要：${s.summary || s.title}`,
                    )
                  }
                >
                  <Plus size={12} /> 从此会话发起 Issue
                </button>
              )}
            </div>
          )}

          {tokenStats && tokenStats.total > 0 && (
            <div className="kf-token-strip" title={formatTokenTooltip(tokenStats)}>
              <div className="kf-token-cell">
                <span className="kf-token-label">总消耗（含缓存）</span>
                <span className="kf-token-val ks-mono ks-tnum">
                  {formatTokens(tokenStats.total)}
                </span>
                <span className="kf-token-sub ks-mono">
                  输入 {formatTokens(tokenStats.input)} · 输出 {formatTokens(tokenStats.output)}
                </span>
              </div>
              <div className="kf-token-cell">
                <span className="kf-token-label">缓存命中</span>
                <span className="kf-token-val ks-mono ks-tnum">
                  {formatTokens(tokenStats.cacheRead)}
                </span>
                <span className="kf-token-sub ks-mono">
                  命中率 {formatPercent(tokenStats.cacheHitRate)}
                </span>
              </div>
              <div className="kf-token-cell">
                <span className="kf-token-label">未命中输入</span>
                <span className="kf-token-val ks-mono ks-tnum">
                  {formatTokens(tokenStats.uncachedInput)}
                </span>
                <span className="kf-token-sub ks-mono">
                  {tokenStats.cacheWrite > 0
                    ? `含缓存写入 ${formatTokens(tokenStats.cacheWrite)}`
                    : "新上下文输入"}
                </span>
              </div>
              <div className="kf-token-cell">
                <span className="kf-token-label">非缓存净消耗</span>
                <span className="kf-token-val ks-mono ks-tnum">
                  {formatTokens(tokenStats.uncachedTotal)}
                </span>
                <span className="kf-token-sub ks-mono">
                  未命中输入 + 输出 {formatTokens(tokenStats.output)}
                </span>
              </div>
            </div>
          )}

          {detail && detail.linkedCommitDetails.length > 0 && (
            <div className={`kf-collapse-panel ${commitsOpen ? "is-open" : ""}`}>
              <button
                type="button"
                className="kf-collapse-trigger"
                onClick={() => setCommitsOpen((v) => !v)}
              >
                <span className="kf-collapse-left">
                  {commitsOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                  <GitCommitHorizontal size={13} />
                  <span>关联 Git 提交</span>
                  <span className="kf-pill is-git ks-tnum">
                    {detail.linkedCommitDetails.length}
                  </span>
                </span>
                <span className="kf-collapse-action">{commitsOpen ? "收起" : "点击展开"}</span>
              </button>
              {commitsOpen && (
                <div className="kf-collapse-body">
                  <div className="kf-list">
                    {detail.linkedCommitDetails.map((c) => (
                      <div key={c.hash} className="kf-row-item">
                        <div className="kf-row-main">
                          <div className="kf-row-title">
                            <GitCommitHorizontal size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                            <span className="ks-mono" style={{ color: "var(--ks-accent-text)", marginRight: 6 }}>
                              {c.shortHash}
                            </span>
                            {maskText(c.subject, privacyMasked, "关联提交")}
                          </div>
                        </div>
                        <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)", flexShrink: 0 }}>
                          +{c.additions} / -{c.deletions}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}

          {s && s.artifacts.length > 0 && (
            <div>
              <div className="kf-card-sub" style={{ marginBottom: 6, fontWeight: 600 }}>
                Antigravity 产出物文档 ({s.artifacts.length})
              </div>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {s.artifacts.map((a) => (
                  <button
                    key={a.path}
                    type="button"
                    className={`kf-btn is-sm ${activeArtifact?.name === a.name ? "is-primary" : ""}`}
                    onClick={async () => {
                      if (activeArtifact?.name === a.name) {
                        setActiveArtifact(null);
                        return;
                      }
                      try {
                        const md = await flowApi.readSessionArtifact(a.path);
                        setActiveArtifact({ name: a.name, content: md });
                      } catch (e) {
                        onToast(`读取产物失败: ${String(e)}`, true);
                      }
                    }}
                  >
                    <FileText size={12} /> {a.name}
                  </button>
                ))}
              </div>
              {activeArtifact && (
                <div className="kf-msg" style={{ marginTop: 10 }}>
                  <div className="kf-msg-head">
                    <span>{activeArtifact.name}</span>
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      onClick={() => setActiveArtifact(null)}
                    >
                      收起
                    </button>
                  </div>
                  {privacyMasked ? (
                    <div className="kf-msg-body">产物文档已脱敏</div>
                  ) : (
                    <MarkdownContent content={activeArtifact.content} forceMarkdown />
                  )}
                </div>
              )}
            </div>
          )}

          {s && s.modifiedFiles.length > 0 && (
            <div className={`kf-collapse-panel ${filesOpen ? "is-open" : ""}`}>
              <button
                type="button"
                className="kf-collapse-trigger"
                onClick={() => setFilesOpen((v) => !v)}
              >
                <span className="kf-collapse-left">
                  {filesOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                  <FileCode2 size={13} />
                  <span>涉及修改的文件</span>
                  <span className="kf-pill ks-tnum">{s.modifiedFiles.length}</span>
                </span>
                <span className="kf-collapse-action">{filesOpen ? "收起" : "点击展开"}</span>
              </button>
              {filesOpen && (
                <div className="kf-collapse-body">
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    {s.modifiedFiles.map((f) => (
                      <span key={f} className="kf-pill ks-mono">
                        {maskPath(f, privacyMasked)}
                      </span>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}

          {detail && detail.childSessions.length > 0 && (
            <div>
              <div className="kf-card-sub" style={{ marginBottom: 6, fontWeight: 600 }}>
                子代理会话 ({detail.childSessions.length})
              </div>
              <div className="kf-list">
                {detail.childSessions.map((ch) => {
                  const chTok = computeTokenStats(
                    ch.tokenInput,
                    ch.tokenCacheRead,
                    ch.tokenCacheWrite,
                    ch.tokenOutput,
                  );
                  return (
                    <div key={ch.id} className="kf-row-item">
                      <div className="kf-row-main">
                        <div className="kf-row-title">
                          {maskText(ch.title, privacyMasked, "子代理任务")}
                        </div>
                        <div className="kf-row-sub">
                          <span>{ch.turnCount} 轮</span>
                          {chTok.total > 0 && (
                            <span className="ks-mono">
                              {formatTokens(chTok.total)} tok
                              {chTok.cacheHitRate !== null
                                ? ` · 命中 ${formatPercent(chTok.cacheHitRate)}`
                                : ""}
                            </span>
                          )}
                          <span>{formatShortDateTime(ch.endedAt)}</span>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          <div>
            <div className="kf-replay-head">
              <div className="kf-card-sub" style={{ fontWeight: 600, margin: 0 }}>
                对话脉络回放（{replayStats.dialogueCount} 条对话
                {replayStats.totalToolCalls > 0
                  ? ` · ${replayStats.totalToolCalls} 次工具调用已收纳`
                  : ""}
                ）
              </div>
              {replayStats.totalToolCalls > 0 && (
                <div className="kf-segmented" aria-label="对话脉络显示模式">
                  <button
                    type="button"
                    className={`kf-seg-btn ${replayMode === "compact" ? "is-active" : ""}`}
                    onClick={() => setReplayMode("compact")}
                  >
                    含工具收纳
                  </button>
                  <button
                    type="button"
                    className={`kf-seg-btn ${replayMode === "dialogue" ? "is-active" : ""}`}
                    onClick={() => setReplayMode("dialogue")}
                  >
                    仅看对话
                  </button>
                </div>
              )}
            </div>

            {loading ? (
              <div className="kf-empty">正在读取本机或 COS 云端对话正文…</div>
            ) : !detail || visibleMessages.length === 0 ? (
              <div className="kf-empty">
                {replayMode === "dialogue" && replayStats.totalToolCalls > 0
                  ? "该会话当前仅包含工具调用记录，可切换「含工具收纳」按需查看。"
                  : s && !s.isLocal && !s.hasCloudDialogue
                  ? "该远端会话暂未在原设备上传对话正文，请在原设备同步后再试。"
                  : "未找到原始对话正文或当前会话仅包含元数据摘要。"}
              </div>
            ) : (
              <div className="kf-msg-list">
                {visibleMessages.map(({ m, origIdx }) => {
                  if (m.role === "tool_group" && m.toolGroupIndex !== null) {
                    const gIdx = m.toolGroupIndex;
                    const isLocalSession = Boolean(s?.isLocal);
                    const isOpen = isLocalSession && Boolean(expandedToolGroups[gIdx]);
                    const isLoadingGroup = isLocalSession && Boolean(loadingToolGroups[gIdx]);
                    const loadedItems = toolGroupCache[gIdx];
                    const topTools = m.toolSummary.slice(0, 4);
                    const moreCount = Math.max(0, m.toolSummary.length - topTools.length);

                    return (
                      <div key={`tg-${gIdx}`} className={`kf-tool-fold ${isOpen ? "is-open" : ""}`}>
                        <button
                          type="button"
                          className="kf-tool-fold-trigger"
                          disabled={!isLocalSession}
                          style={!isLocalSession ? { cursor: "default", opacity: 0.85 } : undefined}
                          onClick={() => {
                            if (isLocalSession) void handleToggleToolGroup(gIdx);
                          }}
                        >
                          <span className="kf-tool-fold-left">
                            {isLocalSession ? (
                              isLoadingGroup ? (
                                <Loader2 size={12} className="ks-spin" />
                              ) : isOpen ? (
                                <ChevronDown size={13} />
                              ) : (
                                <ChevronRight size={13} />
                              )
                            ) : null}
                            <Wrench size={11.5} />
                            <span style={{ fontWeight: 500 }}>
                              已收纳 {m.toolCount} 次连续工具调用
                            </span>
                            <span className="kf-tool-fold-tags">
                              {topTools.map((t) => (
                                <span key={t.name} className="kf-tool-mini-tag ks-mono">
                                  {t.name}
                                  {t.count > 1 ? ` ×${t.count}` : ""}
                                </span>
                              ))}
                              {moreCount > 0 && (
                                <span className="kf-tool-mini-tag ks-mono">+{moreCount}</span>
                              )}
                            </span>
                          </span>
                          <span
                            className="kf-tool-fold-action"
                            style={!isLocalSession ? { color: "var(--ks-muted)" } : undefined}
                          >
                            {!isLocalSession
                              ? "云端仅同步对话正文"
                              : isLoadingGroup
                              ? "读取日志中…"
                              : isOpen
                              ? "收起"
                              : loadedItems
                              ? "展开"
                              : "按需读取"}
                          </span>
                        </button>

                        {isOpen && (
                          <div className="kf-tool-fold-body">
                            {isLoadingGroup ? (
                              <div className="kf-card-sub" style={{ padding: "8px 4px" }}>
                                正在从原始会话日志即时读取工具调用详情…
                              </div>
                            ) : !loadedItems || loadedItems.length === 0 ? (
                              <div className="kf-card-sub" style={{ padding: "8px 4px" }}>
                                未在原始日志中读取到可展示的工具详情。
                              </div>
                            ) : (
                              <div className="kf-tool-detail-list">
                                {loadedItems.map((tc, j) => (
                                  <details key={`${tc.name}-${j}`} className="kf-tool-detail-item">
                                    <summary className="kf-tool-detail-summary">
                                      <span className="ks-mono kf-tool-seq">#{j + 1}</span>
                                      <span className="kf-pill ks-mono">{tc.name}</span>
                                      <span className="kf-tool-summary-text ks-mono">
                                        {maskText(
                                          tc.summary || tc.name,
                                          privacyMasked,
                                          "工具参数已脱敏",
                                        )}
                                      </span>
                                      {tc.timestamp && (
                                        <span
                                          className="ks-mono"
                                          style={{
                                            fontSize: 11,
                                            color: "var(--ks-muted)",
                                            flexShrink: 0,
                                          }}
                                        >
                                          {formatShortDateTime(tc.timestamp)}
                                        </span>
                                      )}
                                    </summary>
                                    <div className="kf-tool-detail-content">
                                      {tc.arguments && (
                                        <div>
                                          <div className="kf-tool-section-label">调用参数</div>
                                          <pre className="kf-tool-pre">
                                            {maskText(
                                              tc.arguments,
                                              privacyMasked,
                                              "参数内容已启用隐私脱敏",
                                            )}
                                          </pre>
                                        </div>
                                      )}
                                      {tc.output && (
                                        <div>
                                          <div className="kf-tool-section-label">返回输出</div>
                                          <pre className="kf-tool-pre">
                                            {maskText(
                                              tc.output,
                                              privacyMasked,
                                              "输出内容已启用隐私脱敏",
                                            )}
                                          </pre>
                                        </div>
                                      )}
                                    </div>
                                  </details>
                                ))}
                              </div>
                            )}
                          </div>
                        )}
                      </div>
                    );
                  }

                  const displayText = maskText(
                    m.text,
                    privacyMasked,
                    "对话正文已启用隐私脱敏",
                  );
                  const canClamp = !privacyMasked && isLongMessage(displayText);
                  const isExpanded = Boolean(expandedMessages[origIdx]);

                  return (
                    <div
                      key={`msg-${origIdx}`}
                      className={`kf-msg ${m.role === "user" ? "is-user" : ""}`}
                    >
                      <div className="kf-msg-head">
                        <span>{m.role === "user" ? "你" : sm.label}</span>
                        {m.timestamp && (
                          <span className="ks-mono">{formatShortDateTime(m.timestamp)}</span>
                        )}
                      </div>
                      {displayText && (
                        <>
                          {privacyMasked ? (
                            <div className="kf-msg-body">{displayText}</div>
                          ) : (
                            <MarkdownContent
                              content={displayText}
                              className={canClamp && !isExpanded ? "is-clamped" : ""}
                            />
                          )}
                          {canClamp && (
                            <button
                              type="button"
                              className="kf-msg-expand-btn"
                              onClick={() =>
                                setExpandedMessages((prev) => ({
                                  ...prev,
                                  [origIdx]: !prev[origIdx],
                                }))
                              }
                            >
                              {isExpanded ? "收起内容" : "展开全文"}
                            </button>
                          )}
                        </>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </FocusSheet>
  );
}

// ── 2. Pull Request Detail & Merge Drawer ──

export function PrDetailDrawer({
  pr,
  privacyMasked,
  onClose,
  onChanged,
  onToast,
}: {
  pr: GhPrRecord | null;
  privacyMasked: boolean;
  onClose: () => void;
  onChanged: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [detail, setDetail] = useState<GhPrDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [commentText, setCommentText] = useState("");
  const [mergeMethod, setMergeMethod] = useState<"squash" | "merge" | "rebase">("squash");
  const [merging, setMerging] = useState(false);
  const [posting, setPosting] = useState(false);

  useEffect(() => {
    if (!pr) {
      setDetail(null);
      return;
    }
    let alive = true;
    setLoading(true);
    flowApi
      .githubGetPrDetail(pr.projectId, pr.number)
      .then((d) => {
        if (alive) setDetail(d);
      })
      .catch(() => {
        if (alive) setDetail({ pr, files: [], comments: [] });
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [pr]);

  const active = detail?.pr ?? pr;

  const handleMerge = async () => {
    if (!active) return;
    setMerging(true);
    try {
      const msg = await flowApi.githubMergePr(active.projectId, active.number, mergeMethod);
      onToast(msg);
      onChanged();
      onClose();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setMerging(false);
    }
  };

  const handleComment = async () => {
    if (!active || !commentText.trim()) return;
    setPosting(true);
    try {
      const c = await flowApi.githubPostComment(active.projectId, active.number, commentText.trim());
      setDetail((prev) => (prev ? { ...prev, comments: [...prev.comments, c] } : prev));
      setCommentText("");
      onToast("评论已发表");
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setPosting(false);
    }
  };

  return (
    <FocusSheet open={Boolean(pr)} onClose={onClose} variant="focus" maxWidth={920}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <div style={{ minWidth: 0 }}>
            <div style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 6, flexWrap: "wrap" }}>
              <span className="kf-pill is-accent ks-mono">#{active?.number}</span>
              <span className={`kf-pill ${active?.state === "open" ? "is-good" : ""}`}>
                {active?.state}
              </span>
              <span className="kf-pill ks-mono">
                {active?.headBranch} → {active?.baseBranch}
              </span>
              {active && (
                <button
                  type="button"
                  className="kf-btn is-ghost is-sm"
                  onClick={() => void flowApi.openExternal(active.htmlUrl)}
                >
                  GitHub 打开 <ExternalLink size={12} />
                </button>
              )}
            </div>
            <h2 style={{ margin: 0, fontSize: 17, fontWeight: 600 }}>
              {active ? maskText(active.title, privacyMasked, `Pull Request #${active.number}`) : ""}
            </h2>
          </div>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="kf-sheet-body">
          {active?.body && (
            <div className="kf-msg">
              <div className="kf-msg-head">
                <span>PR 描述 · @{active.author}</span>
                <span className="ks-mono">{formatShortDateTime(active.createdAt)}</span>
              </div>
              <div className="kf-msg-body">{maskText(active.body, privacyMasked, "PR 描述已脱敏")}</div>
            </div>
          )}

          {active && active.checks.length > 0 && (
            <div>
              <div className="kf-card-sub" style={{ marginBottom: 6, fontWeight: 600 }}>
                CI Checks ({active.checks.length})
              </div>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {active.checks.map((ch, i) => (
                  <span
                    key={`${ch.name}-${i}`}
                    className={`kf-pill ${
                      ch.conclusion === "success"
                        ? "is-good"
                        : ch.conclusion === "failure"
                        ? "is-warn"
                        : "is-accent"
                    }`}
                  >
                    {ch.conclusion === "success" ? (
                      <CheckCircle2 size={11} />
                    ) : ch.conclusion === "failure" ? (
                      <XCircle size={11} />
                    ) : null}
                    {ch.name}
                  </span>
                ))}
              </div>
            </div>
          )}

          <div>
            <div className="kf-card-sub" style={{ marginBottom: 8, fontWeight: 600 }}>
              <FileCode2 size={13} style={{ marginRight: 5, verticalAlign: -2 }} />
              变更文件 ({detail?.files.length ?? 0})
              {loading && " · 正在拉取 Diff…"}
            </div>
            <div className="kf-list">
              {(detail?.files ?? []).map((f) => (
                <details key={f.filename} className="kf-msg" style={{ padding: "10px 12px" }}>
                  <summary style={{ cursor: "pointer", display: "flex", justifyContent: "space-between", fontSize: 12.5 }}>
                    <span className="ks-mono">{maskPath(f.filename, privacyMasked)}</span>
                    <span className="ks-mono">
                      <span style={{ color: "var(--ks-good-text)" }}>+{f.additions}</span>{" "}
                      <span style={{ color: "var(--ks-warn-text)" }}>-{f.deletions}</span>
                    </span>
                  </summary>
                  {f.patch && !privacyMasked && (
                    <div className="kf-diff-block" style={{ marginTop: 8 }}>
                      {f.patch.split("\n").slice(0, 120).map((line, i) => (
                        <div
                          key={i}
                          className={`kf-diff-line ${
                            line.startsWith("+") && !line.startsWith("+++")
                              ? "is-add"
                              : line.startsWith("-") && !line.startsWith("---")
                              ? "is-del"
                              : line.startsWith("@@")
                              ? "is-hunk"
                              : ""
                          }`}
                        >
                          {line}
                        </div>
                      ))}
                    </div>
                  )}
                </details>
              ))}
            </div>
          </div>

          <div>
            <div className="kf-card-sub" style={{ marginBottom: 8, fontWeight: 600 }}>
              评论 ({detail?.comments.length ?? 0})
            </div>
            <div className="kf-msg-list" style={{ marginBottom: 10 }}>
              {(detail?.comments ?? []).map((c) => (
                <div key={c.id} className="kf-msg">
                  <div className="kf-msg-head">
                    <span>@{c.author}</span>
                    <span className="ks-mono">{formatShortDateTime(c.createdAt)}</span>
                  </div>
                  <div className="kf-msg-body">{c.body}</div>
                </div>
              ))}
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                className="kf-input"
                placeholder="发表评论…"
                value={commentText}
                onChange={(e) => setCommentText(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleComment();
                }}
              />
              <button
                type="button"
                className="kf-btn"
                disabled={posting || !commentText.trim()}
                onClick={() => void handleComment()}
              >
                <Send size={13} /> 发送
              </button>
            </div>
          </div>
        </div>

        {active?.state === "open" && (
          <div className="kf-sheet-foot" style={{ justifyContent: "space-between" }}>
            <select
              className="kf-select"
              style={{ width: 180 }}
              value={mergeMethod}
              onChange={(e) => setMergeMethod(e.target.value as "squash" | "merge" | "rebase")}
            >
              <option value="squash">Squash and merge</option>
              <option value="merge">Create a merge commit</option>
              <option value="rebase">Rebase and merge</option>
            </select>
            <button
              type="button"
              className="kf-btn is-primary"
              disabled={merging}
              onClick={() => void handleMerge()}
            >
              <GitMerge size={14} /> {merging ? "正在合并…" : "确认合并 PR"}
            </button>
          </div>
        )}
      </div>
    </FocusSheet>
  );
}

// ── 3. Issue Detail Drawer ──

export function IssueDetailDrawer({
  issue,
  privacyMasked,
  onClose,
  onChanged,
  onToast,
}: {
  issue: GhIssueRecord | null;
  privacyMasked: boolean;
  onClose: () => void;
  onChanged: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [comments, setComments] = useState<GhComment[]>([]);
  const [commentText, setCommentText] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!issue) {
      setComments([]);
      return;
    }
    let alive = true;
    flowApi
      .githubListIssueComments(issue.projectId, issue.number)
      .then((list) => {
        if (alive) setComments(list);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [issue]);

  const handleToggleState = async () => {
    if (!issue) return;
    setBusy(true);
    try {
      const next = issue.state === "open" ? "closed" : "open";
      await flowApi.githubUpdateIssueState(issue.projectId, issue.number, next);
      onToast(next === "closed" ? `Issue #${issue.number} 已关闭` : `Issue #${issue.number} 已重开`);
      onChanged();
      onClose();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };

  const handleComment = async () => {
    if (!issue || !commentText.trim()) return;
    setBusy(true);
    try {
      const c = await flowApi.githubPostComment(issue.projectId, issue.number, commentText.trim());
      setComments((prev) => [...prev, c]);
      setCommentText("");
      onToast("评论已发表");
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <FocusSheet open={Boolean(issue)} onClose={onClose} variant="focus" maxWidth={780}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <div>
            <div style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 6 }}>
              <span className="kf-pill is-accent ks-mono">#{issue?.number}</span>
              <span className={`kf-pill ${issue?.state === "open" ? "is-good" : ""}`}>
                {issue?.state === "open" ? "开放" : "已关闭"}
              </span>
              {issue && (
                <button
                  type="button"
                  className="kf-btn is-ghost is-sm"
                  onClick={() => void flowApi.openExternal(issue.htmlUrl)}
                >
                  GitHub 打开 <ExternalLink size={12} />
                </button>
              )}
            </div>
            <h2 style={{ margin: 0, fontSize: 17, fontWeight: 600 }}>
              {issue ? maskText(issue.title, privacyMasked, `Issue #${issue.number}`) : ""}
            </h2>
          </div>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="kf-sheet-body">
          {issue && (
            <div className="kf-msg">
              <div className="kf-msg-head">
                <span>@{issue.author}</span>
                <span className="ks-mono">{formatShortDateTime(issue.createdAt)}</span>
              </div>
              <div className="kf-msg-body">
                {issue.body ? maskText(issue.body, privacyMasked, "Issue 内容已脱敏") : "（无详细描述）"}
              </div>
            </div>
          )}

          <div>
            <div className="kf-card-sub" style={{ marginBottom: 8, fontWeight: 600 }}>
              评论 ({comments.length})
            </div>
            <div className="kf-msg-list" style={{ marginBottom: 10 }}>
              {comments.map((c) => (
                <div key={c.id} className="kf-msg">
                  <div className="kf-msg-head">
                    <span>@{c.author}</span>
                    <span className="ks-mono">{formatShortDateTime(c.createdAt)}</span>
                  </div>
                  <div className="kf-msg-body">{c.body}</div>
                </div>
              ))}
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                className="kf-input"
                placeholder="写一条进展评论…"
                value={commentText}
                onChange={(e) => setCommentText(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleComment();
                }}
              />
              <button
                type="button"
                className="kf-btn"
                disabled={busy || !commentText.trim()}
                onClick={() => void handleComment()}
              >
                <Send size={13} /> 评论
              </button>
            </div>
          </div>
        </div>

        {issue && (
          <div className="kf-sheet-foot">
            <button
              type="button"
              className="kf-btn"
              disabled={busy}
              onClick={() => void handleToggleState()}
            >
              {issue.state === "open" ? "关闭此 Issue" : "重新打开 Issue"}
            </button>
          </div>
        )}
      </div>
    </FocusSheet>
  );
}

// ── 4. Create Issue Drawer ──

export function CreateIssueDrawer({
  open,
  projects,
  defaultProjectId,
  initialTitle,
  initialBody,
  sourceNoteId,
  onClose,
  onCreated,
  onToast,
}: {
  open: boolean;
  projects: ProjectCardView[];
  defaultProjectId?: string;
  initialTitle?: string;
  initialBody?: string;
  sourceNoteId?: string;
  onClose: () => void;
  onCreated: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const ghProjects = projects.filter((p) => p.project.githubRepo);
  const [projectId, setProjectId] = useState("");
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [labels, setLabels] = useState("");
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) return;
    setProjectId(defaultProjectId || ghProjects[0]?.project.id || "");
    setTitle(initialTitle || "");
    setBody(initialBody || "");
    setLabels("");
  }, [open, defaultProjectId, initialTitle, initialBody]);

  const handleSubmit = async () => {
    if (!projectId || !title.trim()) return;
    setSubmitting(true);
    try {
      const created = await flowApi.githubCreateIssue({
        projectId,
        title: title.trim(),
        body,
        labels: labels
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        sourceNoteId: sourceNoteId ?? null,
      });
      onToast(`已成功发起 Issue #${created.number}`);
      onCreated();
      onClose();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <FocusSheet open={open} onClose={onClose} variant="modal" maxWidth={620}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <h2 style={{ margin: 0, fontSize: 17 }}>发起 GitHub Issue</h2>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>
        <div className="kf-sheet-body">
          {ghProjects.length === 0 ? (
            <div className="kf-empty">请先将至少一个项目绑定 GitHub 仓库（owner/repo）。</div>
          ) : (
            <>
              <div className="kf-field">
                <label>目标项目</label>
                <select
                  className="kf-select"
                  value={projectId}
                  onChange={(e) => setProjectId(e.target.value)}
                >
                  {ghProjects.map((p) => (
                    <option key={p.project.id} value={p.project.id}>
                      {p.project.name} ({p.project.githubRepo})
                    </option>
                  ))}
                </select>
              </div>
              <div className="kf-field">
                <label>标题</label>
                <input
                  className="kf-input"
                  placeholder="简要描述问题、需求或里程碑事项…"
                  value={title}
                  onChange={(e) => setTitle(e.target.value)}
                />
              </div>
              <div className="kf-field">
                <label>详细说明（支持 Markdown）</label>
                <textarea
                  className="kf-textarea"
                  style={{ minHeight: 150 }}
                  placeholder="补充背景、复现步骤或预期行为…"
                  value={body}
                  onChange={(e) => setBody(e.target.value)}
                />
              </div>
              <div className="kf-field">
                <label>标签（英文逗号分隔，可选）</label>
                <input
                  className="kf-input"
                  placeholder="enhancement, bug"
                  value={labels}
                  onChange={(e) => setLabels(e.target.value)}
                />
              </div>
            </>
          )}
        </div>
        <div className="kf-sheet-foot">
          <button type="button" className="kf-btn" onClick={onClose}>
            取消
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={submitting || !projectId || !title.trim()}
            onClick={() => void handleSubmit()}
          >
            {submitting ? "正在提交…" : "发布 Issue"}
          </button>
        </div>
      </div>
    </FocusSheet>
  );
}

// ── 5. Create PR Drawer (with Auto-Draft from Commits + AI Sessions) ──

export function CreatePrDrawer({
  open,
  projects,
  defaultProjectId,
  onClose,
  onCreated,
  onToast,
}: {
  open: boolean;
  projects: ProjectCardView[];
  defaultProjectId?: string;
  onClose: () => void;
  onCreated: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const ghProjects = projects.filter((p) => p.project.githubRepo);
  const [projectId, setProjectId] = useState("");
  const [headBranch, setHeadBranch] = useState("");
  const [baseBranch, setBaseBranch] = useState("main");
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [draft, setDraft] = useState(false);
  const [busy, setBusy] = useState(false);

  const loadDraft = async (pid: string) => {
    if (!pid) return;
    try {
      const sug = await flowApi.githubSuggestPrDraft(pid);
      setHeadBranch(sug.headBranch);
      setBaseBranch(sug.baseBranch);
      setTitle(sug.title);
      setBody(sug.body);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    if (!open) return;
    const pid = defaultProjectId || ghProjects[0]?.project.id || "";
    setProjectId(pid);
    setDraft(false);
    if (pid) void loadDraft(pid);
  }, [open, defaultProjectId]);

  const handleSubmit = async () => {
    if (!projectId || !title.trim() || !headBranch.trim() || !baseBranch.trim()) return;
    setBusy(true);
    try {
      const created = await flowApi.githubCreatePr({
        projectId,
        title: title.trim(),
        body,
        headBranch: headBranch.trim(),
        baseBranch: baseBranch.trim(),
        draft,
      });
      onToast(`已发起 PR #${created.number}`);
      onCreated();
      onClose();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <FocusSheet open={open} onClose={onClose} variant="modal" maxWidth={680}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <h2 style={{ margin: 0, fontSize: 17 }}>
            <GitPullRequest size={16} style={{ marginRight: 6, verticalAlign: -2 }} />
            发起 Pull Request
          </h2>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>
        <div className="kf-sheet-body">
          <div className="kf-field">
            <label>目标项目</label>
            <div style={{ display: "flex", gap: 8 }}>
              <select
                className="kf-select"
                value={projectId}
                onChange={(e) => {
                  setProjectId(e.target.value);
                  void loadDraft(e.target.value);
                }}
              >
                {ghProjects.map((p) => (
                  <option key={p.project.id} value={p.project.id}>
                    {p.project.name} ({p.project.githubRepo})
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="kf-btn"
                onClick={() => void loadDraft(projectId)}
              >
                <Sparkles size={13} /> 重生草稿
              </button>
            </div>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div className="kf-field">
              <label>源分支 (Head)</label>
              <input
                className="kf-input ks-mono"
                value={headBranch}
                onChange={(e) => setHeadBranch(e.target.value)}
              />
            </div>
            <div className="kf-field">
              <label>目标分支 (Base)</label>
              <input
                className="kf-input ks-mono"
                value={baseBranch}
                onChange={(e) => setBaseBranch(e.target.value)}
              />
            </div>
          </div>

          <div className="kf-field">
            <label>PR 标题</label>
            <input className="kf-input" value={title} onChange={(e) => setTitle(e.target.value)} />
          </div>

          <div className="kf-field">
            <label>PR 说明（已自动融合分支提交与近期 AI 会话摘要）</label>
            <textarea
              className="kf-textarea"
              style={{ minHeight: 170 }}
              value={body}
              onChange={(e) => setBody(e.target.value)}
            />
          </div>

          <label style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input type="checkbox" checked={draft} onChange={(e) => setDraft(e.target.checked)} />
            以 Draft PR（草稿）形式创建
          </label>
        </div>
        <div className="kf-sheet-foot">
          <button type="button" className="kf-btn" onClick={onClose}>
            取消
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={busy || !projectId || !title.trim()}
            onClick={() => void handleSubmit()}
          >
            {busy ? "正在创建…" : "创建 Pull Request"}
          </button>
        </div>
      </div>
    </FocusSheet>
  );
}

// ── 6. Project Editor Drawer ──

export function ProjectEditorDrawer({
  open,
  card,
  onClose,
  onSaved,
  onDeleted,
  onToast,
}: {
  open: boolean;
  card?: ProjectCardView;
  onClose: () => void;
  onSaved: () => void;
  onDeleted: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [groupName, setGroupName] = useState("个人项目");
  const [lifecycleStatus, setLifecycleStatus] = useState("active");
  const [githubRepo, setGithubRepo] = useState("");
  const [localPath, setLocalPath] = useState("");
  const [aliasText, setAliasText] = useState("");
  const [progressMode, setProgressMode] = useState("auto");
  const [progressValue, setProgressValue] = useState(0);
  const [pinned, setPinned] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setName(card?.project.name ?? "");
    setDescription(card?.project.description ?? "");
    setGroupName(card?.project.groupName ?? "个人项目");
    setLifecycleStatus(card?.project.lifecycleStatus ?? "active");
    setGithubRepo(card?.project.githubRepo ?? "");
    setLocalPath(card?.primaryPath ?? "");
    setAliasText((card?.aliasPaths ?? []).join("\n"));
    setProgressMode(card?.project.progressMode ?? "auto");
    setProgressValue(card?.project.progressValue ?? 0);
    setPinned(card?.project.pinned ?? false);
  }, [open, card]);

  const handleSave = async () => {
    if (!name.trim()) return;
    setSaving(true);
    try {
      await flowApi.upsertProject({
        id: card?.project.id ?? null,
        name: name.trim(),
        description: description.trim(),
        groupName: groupName.trim() || "默认分组",
        lifecycleStatus,
        githubRepo: githubRepo.trim() || null,
        localPath: localPath.trim() || null,
        aliasPaths: aliasText
          .split("\n")
          .map((s) => s.trim())
          .filter(Boolean),
        progressMode,
        progressValue,
        pinned,
      });
      onToast(card ? "项目配置已更新" : "已添加新项目");
      onSaved();
      onClose();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setSaving(false);
    }
  };

  return (
    <FocusSheet open={open} onClose={onClose} variant="modal" maxWidth={620}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <h2 style={{ margin: 0, fontSize: 17 }}>{card ? "编辑项目" : "添加新项目"}</h2>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>
        <div className="kf-sheet-body">
          <div style={{ display: "grid", gridTemplateColumns: "1.3fr 1fr", gap: 10 }}>
            <div className="kf-field">
              <label>项目名称</label>
              <input className="kf-input" value={name} onChange={(e) => setName(e.target.value)} />
            </div>
            <div className="kf-field">
              <label>分组</label>
              <input
                className="kf-input"
                placeholder="例如：知系套件"
                value={groupName}
                onChange={(e) => setGroupName(e.target.value)}
              />
            </div>
          </div>

          <div className="kf-field">
            <label>简介</label>
            <input
              className="kf-input"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div className="kf-field">
              <label>GitHub 仓库（owner/repo）</label>
              <input
                className="kf-input ks-mono"
                placeholder="gameknife/KeepFlow"
                value={githubRepo}
                onChange={(e) => setGithubRepo(e.target.value)}
              />
            </div>
            <div className="kf-field">
              <label>生命周期状态</label>
              <select
                className="kf-select"
                value={lifecycleStatus}
                onChange={(e) => setLifecycleStatus(e.target.value)}
              >
                <option value="active">活跃开发</option>
                <option value="maintenance">稳定维护</option>
                <option value="idea">构想中</option>
                <option value="paused">暂时搁置</option>
                <option value="archived">已归档</option>
              </select>
            </div>
          </div>

          <div className="kf-field">
            <label>本机主路径</label>
            <input
              className="kf-input ks-mono"
              placeholder="P:\github\KeepFlow"
              value={localPath}
              onChange={(e) => setLocalPath(e.target.value)}
            />
          </div>

          <div className="kf-field">
            <label>历史 / 别名路径（每行一条，用于关联曾迁移盘符的旧 AI 会话）</label>
            <textarea
              className="kf-textarea ks-mono"
              style={{ minHeight: 68 }}
              placeholder="D:\github\KeepFlow"
              value={aliasText}
              onChange={(e) => setAliasText(e.target.value)}
            />
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10, alignItems: "end" }}>
            <div className="kf-field">
              <label>进度计算方式</label>
              <select
                className="kf-select"
                value={progressMode}
                onChange={(e) => setProgressMode(e.target.value)}
              >
                <option value="auto">自动（里程碑优先，其次待办）</option>
                <option value="checklist">仅按待办清单</option>
                <option value="manual">手工设定百分比</option>
              </select>
            </div>
            <div className="kf-field">
              <label>手工进度 ({progressValue}%)</label>
              <input
                type="range"
                min={0}
                max={100}
                value={progressValue}
                onChange={(e) => setProgressValue(Number(e.target.value))}
              />
            </div>
          </div>

          <label style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input type="checkbox" checked={pinned} onChange={(e) => setPinned(e.target.checked)} />
            置顶展示在项目库前排
          </label>
        </div>

        <div className="kf-sheet-foot" style={{ justifyContent: "space-between" }}>
          {card ? (
            <button
              type="button"
              className="kf-btn is-danger"
              onClick={async () => {
                await flowApi.deleteProject(card.project.id);
                onToast("已从项目库移除（不会删除本地磁盘文件）");
                onDeleted();
                onClose();
              }}
            >
              <Trash2 size={13} /> 从项目库移除
            </button>
          ) : (
            <span />
          )}
          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="kf-btn" onClick={onClose}>
              取消
            </button>
            <button
              type="button"
              className="kf-btn is-primary"
              disabled={saving || !name.trim()}
              onClick={() => void handleSave()}
            >
              {saving ? "保存中…" : "保存"}
            </button>
          </div>
        </div>
      </div>
    </FocusSheet>
  );
}

// ── 7. Dev Note Editor Drawer ──

export function NoteEditorDrawer({
  open,
  projects,
  defaultProjectId,
  note,
  onClose,
  onSaved,
  onToast,
}: {
  open: boolean;
  projects: ProjectCardView[];
  defaultProjectId?: string;
  note?: DevNoteRecord;
  onClose: () => void;
  onSaved: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [projectId, setProjectId] = useState("");
  const [kind, setKind] = useState("note");
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setProjectId(note?.projectId ?? defaultProjectId ?? "");
    setKind(note?.kind ?? "note");
    setTitle(note?.title ?? "");
    setContent(note?.content ?? "");
  }, [open, note, defaultProjectId]);

  const handleSave = async () => {
    if (!title.trim()) return;
    setSaving(true);
    try {
      await flowApi.upsertDevNote({
        id: note?.id ?? null,
        projectId: projectId || null,
        kind,
        title: title.trim(),
        content,
        tags: [],
      });
      onToast("研发手记已保存");
      onSaved();
      onClose();
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setSaving(false);
    }
  };

  return (
    <FocusSheet open={open} onClose={onClose} variant="modal" maxWidth={580}>
      <div className="kf-sheet-wrap">
        <div className="kf-sheet-head">
          <h2 style={{ margin: 0, fontSize: 17 }}>{note ? "编辑手记" : "记一条研发手记"}</h2>
          <button type="button" className="kf-btn is-ghost is-sm" onClick={onClose}>
            <X size={16} />
          </button>
        </div>
        <div className="kf-sheet-body">
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div className="kf-field">
              <label>关联项目（可选）</label>
              <select
                className="kf-select"
                value={projectId}
                onChange={(e) => setProjectId(e.target.value)}
              >
                <option value="">全局手记</option>
                {projects.map((p) => (
                  <option key={p.project.id} value={p.project.id}>
                    {p.project.name}
                  </option>
                ))}
              </select>
            </div>
            <div className="kf-field">
              <label>类型</label>
              <select className="kf-select" value={kind} onChange={(e) => setKind(e.target.value)}>
                <option value="note">开发随记</option>
                <option value="idea">功能灵感</option>
                <option value="adr">架构决策 (ADR)</option>
              </select>
            </div>
          </div>
          <div className="kf-field">
            <label>标题</label>
            <input
              className="kf-input"
              placeholder="一句概括想法或结论…"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
            />
          </div>
          <div className="kf-field">
            <label>内容</label>
            <textarea
              className="kf-textarea"
              style={{ minHeight: 150 }}
              placeholder="记录踩坑原因、取舍依据或下一步计划…"
              value={content}
              onChange={(e) => setContent(e.target.value)}
            />
          </div>
        </div>
        <div className="kf-sheet-foot">
          <button type="button" className="kf-btn" onClick={onClose}>
            取消
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={saving || !title.trim()}
            onClick={() => void handleSave()}
          >
            {saving ? "保存中…" : "保存手记"}
          </button>
        </div>
      </div>
    </FocusSheet>
  );
}
