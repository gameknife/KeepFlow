import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Cloud,
  Copy,
  FileCode2,
  FileText,
  GitBranch,
  GitCommitHorizontal,
  Loader2,
  Play,
  Plus,
  Wrench,
  X,
} from "lucide-react";
import {
  computeTokenStats,
  flowApi,
  formatPercent,
  formatShortDateTime,
  formatTokens,
  formatTokenTooltip,
  maskPath,
  maskProjectLabel,
  maskText,
  parseTimestamp,
  plainTitle,
  SOURCE_META,
  type TokenBreakdown,
} from "../api";
import { describeToolGroup, toolLabel } from "../toolLabels";
import type { AiSessionDetail, AiToolCallDetail } from "../types";
import { MarkdownContent } from "./MarkdownContent";

const AI_NAME: Record<string, string> = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
};

function isLongMessage(text: string): boolean {
  return text.length > 900 || text.split("\n").length > 14;
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function sameLocalDay(a: number, b: number): boolean {
  const x = new Date(a);
  const y = new Date(b);
  return (
    x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate()
  );
}

/** 「12-03 11:33 – 11:36」，跨天时两头都带日期。 */
function formatRange(startIso: string, endIso: string): string {
  const a = parseTimestamp(startIso);
  const b = parseTimestamp(endIso);
  if (!a || !b) return `${formatShortDateTime(startIso)} – ${formatShortDateTime(endIso)}`;
  const end = new Date(b);
  const endText = sameLocalDay(a, b)
    ? `${pad2(end.getHours())}:${pad2(end.getMinutes())}`
    : formatShortDateTime(endIso);
  return `${formatShortDateTime(startIso)} – ${endText}`;
}

/** 消息时间：和会话开始同一天只显示时分。 */
function messageTime(iso: string, sessionStart: number): string {
  const ts = parseTimestamp(iso);
  if (!ts) return "";
  const d = new Date(ts);
  if (sessionStart && sameLocalDay(ts, sessionStart)) {
    return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  }
  return formatShortDateTime(iso);
}

function TokenBar({ stats }: { stats: TokenBreakdown }) {
  const seg = (v: number) => ({ flex: `${v} 0 0`, minWidth: v > 0 ? 3 : 0 });
  return (
    <div className="kf-tokbar" title={formatTokenTooltip(stats)}>
      <div
        className="kf-tokbar-track"
        role="img"
        aria-label={`缓存命中 ${formatTokens(stats.cacheRead)}，新输入 ${formatTokens(
          stats.uncachedInput,
        )}，输出 ${formatTokens(stats.output)}`}
      >
        {stats.cacheRead > 0 && <span className="is-cache" style={seg(stats.cacheRead)} />}
        {stats.uncachedInput > 0 && <span className="is-input" style={seg(stats.uncachedInput)} />}
        {stats.output > 0 && <span className="is-output" style={seg(stats.output)} />}
      </div>
      <div className="kf-tokbar-legend">
        <span>
          <i className="is-cache" />
          缓存命中 {formatTokens(stats.cacheRead)}
          {stats.cacheHitRate !== null ? ` · ${formatPercent(stats.cacheHitRate)}` : ""}
        </span>
        <span>
          <i className="is-input" />
          新输入 {formatTokens(stats.uncachedInput)}
        </span>
        <span>
          <i className="is-output" />
          输出 {formatTokens(stats.output)}
        </span>
        <span className="kf-tokbar-net">净消耗 {formatTokens(stats.uncachedTotal)}</span>
      </div>
    </div>
  );
}

interface Props {
  sessionId: string | null;
  privacyMasked: boolean;
  /** pane：会话页右栏；sheet：其他页面弹出的浮层 */
  variant: "pane" | "sheet";
  onClose?: () => void;
  onOpenProject?: (projectId: string) => void;
  onCreateIssueFromSession: (projectId: string, title: string, body: string) => void;
  onToast: (msg: string, isError?: boolean) => void;
}

export function SessionDetailPanel({
  sessionId,
  privacyMasked,
  variant,
  onClose,
  onOpenProject,
  onCreateIssueFromSession,
  onToast,
}: Props) {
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
  const bodyRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setExpandedToolGroups({});
    setLoadingToolGroups({});
    setToolGroupCache({});
    setExpandedMessages({});
    setCommitsOpen(false);
    setFilesOpen(false);
    setActiveArtifact(null);
    if (bodyRef.current) bodyRef.current.scrollTop = 0;
    if (!sessionId) {
      setDetail(null);
      return;
    }
    let alive = true;
    setLoading(true);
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

  // 切换会话后、新详情到达前，不要显示上一场会话的内容
  const s = detail && detail.session.id === sessionId ? detail.session : null;
  const sm = s ? SOURCE_META[s.source] ?? SOURCE_META.claude : SOURCE_META.claude;
  const aiName = s ? AI_NAME[s.source] ?? sm.label : "AI";
  const sessionStart = s ? parseTimestamp(s.startedAt) : 0;

  const tokenStats = useMemo(
    () =>
      s
        ? computeTokenStats(s.tokenInput, s.tokenCacheRead, s.tokenCacheWrite, s.tokenOutput)
        : null,
    [s],
  );

  const replayStats = useMemo(() => {
    let dialogueCount = 0;
    let totalToolCalls = 0;
    for (const m of s ? detail?.messages ?? [] : []) {
      if (m.role === "tool_group") totalToolCalls += m.toolCount || 0;
      else dialogueCount += 1;
    }
    return { dialogueCount, totalToolCalls };
  }, [detail, s]);

  const visibleMessages = useMemo(() => {
    const msgs = (s ? detail?.messages ?? [] : []).map((m, origIdx) => ({ m, origIdx }));
    return replayMode === "dialogue" ? msgs.filter(({ m }) => m.role !== "tool_group") : msgs;
  }, [detail, s, replayMode]);

  const handleToggleToolGroup = async (groupIndex: number) => {
    const targetSid = sessionId;
    if (!targetSid) return;
    if (expandedToolGroups[groupIndex]) {
      setExpandedToolGroups((prev) => ({ ...prev, [groupIndex]: false }));
      return;
    }
    setExpandedToolGroups((prev) => ({ ...prev, [groupIndex]: true }));
    if (groupIndex in toolGroupCache) return;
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

  const handleCopyResume = async () => {
    if (!s?.resumeCommand) return;
    try {
      await navigator.clipboard.writeText(s.resumeCommand);
      onToast(`已复制续接命令：${s.resumeCommand}`);
    } catch {
      onToast("复制失败", true);
    }
  };

  const canResumeHere = Boolean(s && s.isLocal && s.resumeCommand && s.cwd);

  // 首问只在标题不是它时才单独列出（自定义标题、Antigravity 生成的标题）
  const recap = (() => {
    if (!s) return { ask: "", answer: "" };
    const titleHead = plainTitle(s.title).replace(/…$/, "").slice(0, 24);
    const ask = s.firstPrompt ? plainTitle(s.firstPrompt) : "";
    const answer = s.summary ? plainTitle(s.summary) : "";
    return {
      ask: ask && !ask.startsWith(titleHead) ? ask : "",
      answer: answer && answer !== ask && answer !== plainTitle(s.title) ? answer : "",
    };
  })();

  if (!sessionId) {
    return (
      <div className={`kf-sd is-${variant}`}>
        <div className="kf-sd-empty">从左侧选一场会话，在这里回看对话。</div>
      </div>
    );
  }

  return (
    <div className={`kf-sd is-${variant}`}>
      <header className="kf-sd-head">
        <div className="kf-sd-meta">
          {s ? (
            <>
              <span className="kf-sd-src">
                <span className={`flow-dot ${sm.className}`} aria-hidden="true" />
                {sm.label}
              </span>
              {s.model && <span className="kf-sd-dim ks-mono">{s.model}</span>}
              {s.gitBranch && (
                <span className="kf-sd-dim ks-mono">
                  <GitBranch size={13} aria-hidden="true" />
                  {s.gitBranch}
                </span>
              )}
              {s.projectId && s.projectName ? (
                onOpenProject ? (
                  <button
                    type="button"
                    className="kf-link-btn"
                    onClick={() => onOpenProject(s.projectId!)}
                  >
                    {maskProjectLabel(s.projectName, privacyMasked)}
                  </button>
                ) : (
                  <span>{maskProjectLabel(s.projectName, privacyMasked)}</span>
                )
              ) : (
                <span className="kf-sd-dim">未归属项目</span>
              )}
              {!s.isLocal && (
                <span
                  className="kf-sd-dim"
                  title="此会话由其他设备经 COS 端到端加密同步（仅含人/AI 对话正文）"
                >
                  <Cloud size={13} aria-hidden="true" />
                  来自 {privacyMasked ? "同步设备" : s.originMachineName || "其他设备"}
                </span>
              )}
            </>
          ) : (
            <span className="kf-sd-dim">正在读取…</span>
          )}
          {onClose && (
            <button type="button" className="kf-icon-btn kf-sd-close" aria-label="关闭" onClick={onClose}>
              <X size={16} />
            </button>
          )}
        </div>

        <h2 className="kf-sd-title">
          {s ? maskText(plainTitle(s.title), privacyMasked, `${sm.label} 会话`) : " "}
        </h2>
        {s && (
          <div className="kf-sd-when ks-mono">
            {formatRange(s.startedAt, s.endedAt)}
            {s.cwd ? ` · ${maskPath(s.cwd, privacyMasked)}` : ""}
          </div>
        )}

        {s && !privacyMasked && (recap.ask || recap.answer) && (
          <dl className="kf-sd-recap">
            {recap.ask && (
              <div>
                <dt>首问</dt>
                <dd>{recap.ask}</dd>
              </div>
            )}
            {recap.answer && (
              <div>
                <dt>末答</dt>
                <dd>{recap.answer}</dd>
              </div>
            )}
          </dl>
        )}

        {s && (s.resumeCommand || s.projectId) && (
          <div className="kf-sd-actions">
            {canResumeHere && (
              <button
                type="button"
                className="kf-btn is-primary is-sm"
                title={s.resumeCommand ?? undefined}
                onClick={() =>
                  flowApi
                    .openProjectTerminal(s.cwd, s.resumeCommand)
                    .catch((e) => onToast(`打开终端失败: ${String(e)}`, true))
                }
              >
                <Play size={12} /> 在终端续接
              </button>
            )}
            {s.resumeCommand && (
              <button
                type="button"
                className={`kf-btn is-sm ${canResumeHere ? "" : "is-primary"}`}
                onClick={() => void handleCopyResume()}
              >
                <Copy size={12} /> 复制续接命令
              </button>
            )}
            {s.projectId && (
              <button
                type="button"
                className="kf-btn is-ghost is-sm"
                onClick={() =>
                  onCreateIssueFromSession(
                    s.projectId!,
                    plainTitle(s.title),
                    [
                      `来源：${sm.label} 会话 \`${s.externalId}\``,
                      `首问：${plainTitle(s.firstPrompt || s.title)}`,
                      s.summary ? `末答：${plainTitle(s.summary)}` : "",
                    ]
                      .filter(Boolean)
                      .join("\n\n"),
                  )
                }
              >
                <Plus size={12} /> 转为 Issue
              </button>
            )}
          </div>
        )}

        {tokenStats && tokenStats.total > 0 && <TokenBar stats={tokenStats} />}
      </header>

      <div className="kf-sd-body" ref={bodyRef}>
        {detail && s && detail.linkedCommitDetails.length > 0 && (
          <div className={`kf-collapse-panel ${commitsOpen ? "is-open" : ""}`}>
            <button
              type="button"
              className="kf-collapse-trigger"
              onClick={() => setCommitsOpen((v) => !v)}
            >
              <span className="kf-collapse-left">
                {commitsOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                <GitCommitHorizontal size={13} />
                <span>关联提交 {detail.linkedCommitDetails.length} 个</span>
              </span>
              <span className="kf-collapse-action">{commitsOpen ? "收起" : "展开"}</span>
            </button>
            {commitsOpen && (
              <div className="kf-collapse-body">
                <div className="kf-list">
                  {detail.linkedCommitDetails.map((c) => (
                    <div key={c.hash} className="kf-row-item">
                      <div className="kf-row-main">
                        <div className="kf-row-title">
                          <span className="ks-mono" style={{ color: "var(--ks-accent-text)", marginRight: 8 }}>
                            {c.shortHash}
                          </span>
                          {maskText(c.subject, privacyMasked, "关联提交")}
                        </div>
                      </div>
                      <span className="ks-mono" style={{ fontSize: 12, color: "var(--ks-muted)", flexShrink: 0 }}>
                        +{c.additions} / -{c.deletions}
                      </span>
                    </div>
                  ))}
                </div>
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
                <span>改动了 {s.modifiedFiles.length} 个文件</span>
              </span>
              <span className="kf-collapse-action">{filesOpen ? "收起" : "展开"}</span>
            </button>
            {filesOpen && (
              <div className="kf-collapse-body">
                <div className="kf-file-list ks-mono">
                  {s.modifiedFiles.map((f) => (
                    <span key={f}>{maskPath(f, privacyMasked)}</span>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        {s && s.artifacts.length > 0 && (
          <div>
            <div className="kf-sd-label">Antigravity 产出的文档 {s.artifacts.length} 份</div>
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

        {detail && s && detail.childSessions.length > 0 && (
          <div>
            <div className="kf-sd-label">子代理 {detail.childSessions.length} 个</div>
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
                        {maskText(plainTitle(ch.title), privacyMasked, "子代理任务")}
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

        <section aria-label="对话回放">
          <div className="kf-replay-head">
            <span className="kf-replay-title">
              对话回放
              {s && (
                <span className="kf-sd-dim">
                  {" "}
                  · {replayStats.dialogueCount} 条消息
                  {replayStats.totalToolCalls > 0 ? ` · ${replayStats.totalToolCalls} 次工具调用` : ""}
                </span>
              )}
            </span>
            {replayStats.totalToolCalls > 0 && (
              <div className="kf-segmented" aria-label="对话回放显示方式">
                <button
                  type="button"
                  className={`kf-seg-btn ${replayMode === "dialogue" ? "is-active" : ""}`}
                  aria-pressed={replayMode === "dialogue"}
                  onClick={() => setReplayMode("dialogue")}
                >
                  仅对话
                </button>
                <button
                  type="button"
                  className={`kf-seg-btn ${replayMode === "compact" ? "is-active" : ""}`}
                  aria-pressed={replayMode === "compact"}
                  onClick={() => setReplayMode("compact")}
                >
                  含工具
                </button>
              </div>
            )}
          </div>

          {loading || !s ? (
            <div className="kf-empty">正在读取本机或云端的对话正文…</div>
          ) : visibleMessages.length === 0 ? (
            <div className="kf-empty">
              {replayMode === "dialogue" && replayStats.totalToolCalls > 0
                ? "这场会话只有工具调用记录，切到「含工具」可以查看。"
                : !s.isLocal && !s.hasCloudDialogue
                ? "原设备还没有上传这场会话的对话正文，在原设备同步后再看。"
                : "没有找到对话正文，这场会话只有元数据。"}
            </div>
          ) : (
            <div className="kf-turn-list">
              {visibleMessages.map(({ m, origIdx }) => {
                if (m.role === "tool_group" && m.toolGroupIndex !== null) {
                  const gIdx = m.toolGroupIndex;
                  const isLocalSession = s.isLocal;
                  const isOpen = isLocalSession && Boolean(expandedToolGroups[gIdx]);
                  const isLoadingGroup = isLocalSession && Boolean(loadingToolGroups[gIdx]);
                  const loadedItems = toolGroupCache[gIdx];
                  const phrase =
                    m.toolSummary.length > 0
                      ? describeToolGroup(m.toolSummary)
                      : `${m.toolCount} 次工具调用`;

                  return (
                    <div key={`tg-${gIdx}`} className={`kf-tool-fold ${isOpen ? "is-open" : ""}`}>
                      <button
                        type="button"
                        className="kf-tool-fold-trigger"
                        disabled={!isLocalSession}
                        title={m.toolSummary.map((t) => `${t.name} ×${t.count}`).join("\n")}
                        style={!isLocalSession ? { cursor: "default" } : undefined}
                        onClick={() => {
                          if (isLocalSession) void handleToggleToolGroup(gIdx);
                        }}
                      >
                        <span className="kf-tool-fold-left">
                          {isLocalSession &&
                            (isLoadingGroup ? (
                              <Loader2 size={13} className="ks-spin" />
                            ) : isOpen ? (
                              <ChevronDown size={13} />
                            ) : (
                              <ChevronRight size={13} />
                            ))}
                          <Wrench size={13} aria-hidden="true" />
                          <span>{phrase}</span>
                        </span>
                        <span className="kf-tool-fold-action">
                          {!isLocalSession
                            ? "云端只同步对话正文"
                            : isLoadingGroup
                            ? "读取中…"
                            : isOpen
                            ? "收起"
                            : "展开"}
                        </span>
                      </button>

                      {isOpen && (
                        <div className="kf-tool-fold-body">
                          {isLoadingGroup ? (
                            <div className="kf-card-sub" style={{ padding: "8px 2px" }}>
                              正在从原始会话日志读取工具调用详情…
                            </div>
                          ) : !loadedItems || loadedItems.length === 0 ? (
                            <div className="kf-card-sub" style={{ padding: "8px 2px" }}>
                              原始日志里没有可展示的工具详情。
                            </div>
                          ) : (
                            <div className="kf-tool-detail-list">
                              {loadedItems.map((tc, j) => (
                                <details key={`${tc.name}-${j}`} className="kf-tool-detail-item">
                                  <summary className="kf-tool-detail-summary">
                                    <span className="kf-tool-kind" title={tc.name}>
                                      {toolLabel(tc.name)}
                                    </span>
                                    <span className="kf-tool-summary-text ks-mono">
                                      {maskText(tc.summary || tc.name, privacyMasked, "工具参数已脱敏")}
                                    </span>
                                    {tc.timestamp && (
                                      <span className="kf-tool-seq ks-mono">
                                        {messageTime(tc.timestamp, sessionStart)}
                                      </span>
                                    )}
                                  </summary>
                                  <div className="kf-tool-detail-content">
                                    {tc.arguments && (
                                      <div>
                                        <div className="kf-tool-section-label">调用参数 · {tc.name}</div>
                                        <pre className="kf-tool-pre">
                                          {maskText(tc.arguments, privacyMasked, "参数内容已启用隐私脱敏")}
                                        </pre>
                                      </div>
                                    )}
                                    {tc.output && (
                                      <div>
                                        <div className="kf-tool-section-label">返回输出</div>
                                        <pre className="kf-tool-pre">
                                          {maskText(tc.output, privacyMasked, "输出内容已启用隐私脱敏")}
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

                const displayText = maskText(m.text, privacyMasked, "对话正文已启用隐私脱敏");
                const canClamp = !privacyMasked && isLongMessage(displayText);
                const isExpanded = Boolean(expandedMessages[origIdx]);
                const isUser = m.role === "user";
                const when = m.timestamp ? messageTime(m.timestamp, sessionStart) : "";

                return (
                  <div key={`msg-${origIdx}`} className={`kf-turn ${isUser ? "is-user" : ""}`}>
                    <div className="kf-turn-head">
                      {!isUser && <span className={`flow-dot ${sm.className}`} aria-hidden="true" />}
                      <span>
                        {isUser ? "你" : aiName}
                        {when ? ` · ${when}` : ""}
                      </span>
                    </div>
                    {displayText && (
                      <div className="kf-turn-body">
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
                              setExpandedMessages((prev) => ({ ...prev, [origIdx]: !prev[origIdx] }))
                            }
                          >
                            {isExpanded ? "收起" : "展开全文"}
                          </button>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
