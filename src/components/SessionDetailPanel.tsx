import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Clock,
  Cloud,
  Copy,
  FileCode2,
  FileText,
  GitBranch,
  GitCommitHorizontal,
  Loader2,
  Play,
  Plus,
  RefreshCw,
  Send,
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
import type {
  AiSessionDetail,
  AiToolCallDetail,
  ScheduledResumeJob,
  SessionLimitStatus,
} from "../types";
import { MarkdownContent } from "./MarkdownContent";

const AI_NAME: Record<string, string> = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
};

const DEFAULT_CONTINUE_PROMPT = "额度已恢复，请继续之前中断的任务。";

function toLocalDateTimeInputValue(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}T${pad2(
    d.getHours(),
  )}:${pad2(d.getMinutes())}`;
}

function defaultResumeInputValue(resetsAt: string | null | undefined): string {
  const resetMs = resetsAt ? parseTimestamp(resetsAt) : 0;
  const now = Date.now();
  if (resetMs > now + 30_000) {
    // 恢复时间后多留 2 分钟余量，避免边界误差
    return toLocalDateTimeInputValue(resetMs + 2 * 60_000);
  }
  return toLocalDateTimeInputValue(now + 30 * 60_000);
}

function formatCountdown(targetIso: string, nowMs: number): string {
  const target = parseTimestamp(targetIso);
  if (!target) return "";
  const diffSec = Math.max(0, Math.floor((target - nowMs) / 1000));
  if (diffSec === 0) return "即将触发";
  const h = Math.floor(diffSec / 3600);
  const m = Math.floor((diffSec % 3600) / 60);
  const s = diffSec % 60;
  if (h > 0) return `剩余 ${h} 小时 ${m} 分`;
  if (m > 0) return `剩余 ${m} 分 ${s} 秒`;
  return `剩余 ${s} 秒`;
}

function clientKindLabel(kind: string): string {
  if (kind === "desktop") return "桌面版";
  if (kind === "cli") return "CLI";
  return "自动识别";
}

function modeLabel(mode: string): string {
  if (mode === "desktop") return "桌面版";
  if (mode === "cli") return "CLI";
  return "自动";
}

function jobStatusLabel(status: string): string {
  switch (status) {
    case "pending":
      return "待触发";
    case "running":
      return "执行中";
    case "succeeded":
      return "已通知继续";
    case "failed":
      return "执行失败";
    case "cancelled":
      return "已取消";
    default:
      return status;
  }
}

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
  const [limitStatus, setLimitStatus] = useState<SessionLimitStatus | null>(null);
  const [scheduledJob, setScheduledJob] = useState<ScheduledResumeJob | null>(null);
  const [limitPanelOpen, setLimitPanelOpen] = useState(false);
  const [editingSchedule, setEditingSchedule] = useState(false);
  const [checkingLimit, setCheckingLimit] = useState(false);
  const [savingSchedule, setSavingSchedule] = useState(false);
  const [triggeringNow, setTriggeringNow] = useState(false);
  const [targetMode, setTargetMode] = useState<"auto" | "desktop" | "cli">("auto");
  const [scheduledAtInput, setScheduledAtInput] = useState("");
  const [continuePrompt, setContinuePrompt] = useState(DEFAULT_CONTINUE_PROMPT);
  const [nowTick, setNowTick] = useState(() => Date.now());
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
    setLimitStatus(null);
    setScheduledJob(null);
    setLimitPanelOpen(false);
    setEditingSchedule(false);
    setContinuePrompt(DEFAULT_CONTINUE_PROMPT);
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
        if (!alive) return;
        setDetail(d);
        setLimitStatus(d.limitStatus ?? null);
        setScheduledJob(d.scheduledResume ?? null);
        const recMode = d.limitStatus?.recommendedMode;
        setTargetMode(recMode === "desktop" || recMode === "cli" ? recMode : "auto");
        setScheduledAtInput(defaultResumeInputValue(d.limitStatus?.resetsAt));
        if (d.scheduledResume?.prompt) {
          setContinuePrompt(d.scheduledResume.prompt);
        }
        if (d.limitStatus?.isLimited || d.scheduledResume) {
          setLimitPanelOpen(true);
        }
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

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    flowApi
      .onSessionResumeUpdated((job) => {
        if (job.sessionId !== activeSessionRef.current) return;
        setScheduledJob(job.status === "cancelled" ? null : job);
        setLimitPanelOpen(true);
        if (job.status === "succeeded") {
          setEditingSchedule(false);
          onToast(job.lastResult || "已定时通知会话继续执行");
          flowApi
            .checkSessionLimit(job.sessionId)
            .then((st) => {
              if (activeSessionRef.current === job.sessionId) setLimitStatus(st);
            })
            .catch(() => {});
        } else if (job.status === "failed") {
          onToast(`定时续接失败: ${job.lastResult || "未知错误"}`, true);
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    if (scheduledJob?.status !== "pending") return;
    setNowTick(Date.now());
    const id = window.setInterval(() => setNowTick(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [scheduledJob?.status, scheduledJob?.id]);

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
  const supportsLimitCheck = Boolean(
    s && s.isLocal && (s.source === "codex" || s.source === "claude" || s.source === "antigravity"),
  );

  const handleRecheckLimit = async () => {
    if (!s) return;
    setCheckingLimit(true);
    setLimitPanelOpen(true);
    try {
      const st = await flowApi.checkSessionLimit(s.id);
      if (activeSessionRef.current !== s.id) return;
      setLimitStatus(st);
      if (st.resetsAt) {
        setScheduledAtInput(defaultResumeInputValue(st.resetsAt));
      }
      if (st.recommendedMode === "desktop" || st.recommendedMode === "cli") {
        setTargetMode(st.recommendedMode);
      }
      onToast(
        st.isLimited
          ? `检测到额度限制${st.resetsAt ? `，预计 ${formatShortDateTime(st.resetsAt)} 恢复` : ""}`
          : "检查完成：当前未处于额度限制状态",
      );
    } catch (e) {
      onToast(`检查 Limit 状态失败: ${String(e)}`, true);
    } finally {
      if (activeSessionRef.current === s.id) setCheckingLimit(false);
    }
  };

  const handleScheduleResume = async () => {
    if (!s) return;
    const parsed = new Date(scheduledAtInput);
    if (Number.isNaN(parsed.getTime())) {
      onToast("请先选择有效的定时时间", true);
      return;
    }
    setSavingSchedule(true);
    try {
      const job = await flowApi.scheduleSessionResume({
        sessionId: s.id,
        targetMode,
        scheduledAt: parsed.toISOString(),
        prompt: continuePrompt.trim() || DEFAULT_CONTINUE_PROMPT,
      });
      if (activeSessionRef.current !== s.id) return;
      setScheduledJob(job);
      setEditingSchedule(false);
      onToast(`已设定定时续接：${formatShortDateTime(job.scheduledAt)}`);
    } catch (e) {
      onToast(`设定定时续接失败: ${String(e)}`, true);
    } finally {
      if (activeSessionRef.current === s.id) setSavingSchedule(false);
    }
  };

  const handleCancelSchedule = async () => {
    if (!scheduledJob) return;
    try {
      await flowApi.cancelSessionResume(scheduledJob.id);
      setScheduledJob(null);
      setEditingSchedule(false);
      onToast("已取消定时续接");
    } catch (e) {
      onToast(`取消定时失败: ${String(e)}`, true);
    }
  };

  const handleTriggerNow = async () => {
    if (!s) return;
    setTriggeringNow(true);
    try {
      const job = await flowApi.triggerSessionResumeNow(
        s.id,
        targetMode,
        continuePrompt.trim() || DEFAULT_CONTINUE_PROMPT,
      );
      if (activeSessionRef.current !== s.id) return;
      setScheduledJob(job);
      setEditingSchedule(false);
      if (job.status === "succeeded") {
        onToast(job.lastResult || "已通知会话继续执行");
      } else if (job.status === "failed") {
        onToast(`续接失败: ${job.lastResult || "未知错误"}`, true);
      }
    } catch (e) {
      onToast(`立即续接失败: ${String(e)}`, true);
    } finally {
      if (activeSessionRef.current === s.id) setTriggeringNow(false);
    }
  };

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

        {s && (s.resumeCommand || s.projectId || supportsLimitCheck) && (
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
            {supportsLimitCheck && (
              <button
                type="button"
                className={`kf-btn is-sm ${
                  limitStatus?.isLimited || scheduledJob?.status === "pending"
                    ? "is-warn-outline"
                    : ""
                }`}
                onClick={() => {
                  if (!limitPanelOpen) {
                    setLimitPanelOpen(true);
                    if (!limitStatus) void handleRecheckLimit();
                  } else {
                    setLimitPanelOpen(false);
                  }
                }}
              >
                {limitStatus?.isLimited ? (
                  <AlertTriangle size={12} />
                ) : (
                  <Clock size={12} />
                )}
                {scheduledJob?.status === "pending"
                  ? `定时续接 · ${formatShortDateTime(scheduledJob.scheduledAt).slice(6)}`
                  : limitStatus?.isLimited
                  ? "已触限 · 定时续接"
                  : "Limit / 定时续接"}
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
        {s && supportsLimitCheck && limitPanelOpen && (
          <section
            className={`kf-limit-card ${
              limitStatus?.isLimited
                ? "is-limited"
                : scheduledJob?.status === "pending" || scheduledJob?.status === "running"
                ? "is-scheduled"
                : ""
            }`}
            aria-label="额度限制检查与定时继续"
          >
            <div className="kf-limit-head">
              <div className="kf-limit-status">
                {limitStatus?.isLimited ? (
                  <AlertTriangle size={14} className="kf-limit-icon is-warn" />
                ) : (
                  <CheckCircle2 size={14} className="kf-limit-icon is-ok" />
                )}
                <span className="kf-limit-title">
                  {limitStatus?.isLimited
                    ? limitStatus.reason || "检测到额度限制"
                    : limitStatus?.hadLimitHistory
                    ? "曾触发额度限制（已恢复）"
                    : "当前未触发额度限制"}
                </span>
                {limitStatus && (
                  <span className="kf-pill">
                    {sm.short} · {clientKindLabel(limitStatus.clientKind)}
                  </span>
                )}
                {limitStatus?.isLimited && limitStatus.resetsAt && (
                  <span className="kf-pill is-warn ks-mono">
                    预计 {formatShortDateTime(limitStatus.resetsAt)} 恢复
                  </span>
                )}
              </div>
              <button
                type="button"
                className="kf-btn is-ghost is-sm"
                disabled={checkingLimit}
                onClick={() => void handleRecheckLimit()}
              >
                <RefreshCw size={12} className={checkingLimit ? "ks-spin" : ""} />
                {checkingLimit ? "检查中…" : "重新检查"}
              </button>
            </div>

            {limitStatus?.isLimited && limitStatus.rawMessage && !privacyMasked && (
              <div className="kf-limit-raw">{limitStatus.rawMessage}</div>
            )}

            {limitStatus && !limitStatus.detectedCliAvailable && (
              <div className="kf-limit-hint">
                未检测到本机 {sm.label} CLI 可执行文件，定时触发时可能无法自动通知继续。
              </div>
            )}

            {scheduledJob && !editingSchedule && (
              <div className={`kf-limit-job is-${scheduledJob.status}`}>
                <div className="kf-limit-job-row">
                  <span
                    className={`kf-pill ${
                      scheduledJob.status === "pending" || scheduledJob.status === "running"
                        ? "is-accent"
                        : scheduledJob.status === "failed"
                        ? "is-warn"
                        : ""
                    }`}
                  >
                    {jobStatusLabel(scheduledJob.status)}
                  </span>
                  <span className="ks-mono kf-limit-job-time">
                    {formatShortDateTime(scheduledJob.scheduledAt)}
                    {scheduledJob.status === "pending"
                      ? ` · ${formatCountdown(scheduledJob.scheduledAt, nowTick)}`
                      : ""}
                  </span>
                  <span className="kf-sd-dim">模式：{modeLabel(scheduledJob.targetMode)}</span>
                </div>
                {!privacyMasked && (
                  <div className="kf-limit-job-prompt">继续指令：{scheduledJob.prompt}</div>
                )}
                {scheduledJob.lastResult && (
                  <div className="kf-limit-job-result">{scheduledJob.lastResult}</div>
                )}
                <div className="kf-limit-job-actions">
                  {scheduledJob.status === "pending" && (
                    <>
                      <button
                        type="button"
                        className="kf-btn is-sm"
                        onClick={() => setEditingSchedule(true)}
                      >
                        修改时间
                      </button>
                      <button
                        type="button"
                        className="kf-btn is-sm"
                        disabled={triggeringNow}
                        onClick={() => void handleTriggerNow()}
                      >
                        <Send size={12} /> {triggeringNow ? "发送中…" : "立即继续"}
                      </button>
                      <button
                        type="button"
                        className="kf-btn is-danger is-sm"
                        onClick={() => void handleCancelSchedule()}
                      >
                        取消定时
                      </button>
                    </>
                  )}
                  {(scheduledJob.status === "succeeded" || scheduledJob.status === "failed") && (
                    <button
                      type="button"
                      className="kf-btn is-sm"
                      onClick={() => {
                        setScheduledAtInput(defaultResumeInputValue(limitStatus?.resetsAt));
                        setEditingSchedule(true);
                      }}
                    >
                      重新定时
                    </button>
                  )}
                </div>
              </div>
            )}

            {(!scheduledJob || editingSchedule) && (
              <div className="kf-limit-form">
                <div className="kf-limit-form-row">
                  <label className="kf-limit-field">
                    <span>执行方式</span>
                    <div className="kf-segmented">
                      {(
                        [
                          ["auto", "自动"],
                          ["desktop", "桌面版"],
                          ["cli", "CLI"],
                        ] as const
                      ).map(([val, label]) => (
                        <button
                          key={val}
                          type="button"
                          className={`kf-seg-btn ${targetMode === val ? "is-active" : ""}`}
                          onClick={() => setTargetMode(val)}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </label>

                  <label className="kf-limit-field is-grow">
                    <span>定时时间</span>
                    <input
                      type="datetime-local"
                      className="kf-limit-input ks-mono"
                      value={scheduledAtInput}
                      onChange={(e) => setScheduledAtInput(e.target.value)}
                    />
                  </label>
                </div>

                <div className="kf-limit-quick">
                  {limitStatus?.resetsAt && parseTimestamp(limitStatus.resetsAt) > Date.now() && (
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      onClick={() =>
                        setScheduledAtInput(defaultResumeInputValue(limitStatus.resetsAt))
                      }
                    >
                      恢复后 +2 分
                    </button>
                  )}
                  <button
                    type="button"
                    className="kf-btn is-ghost is-sm"
                    onClick={() =>
                      setScheduledAtInput(toLocalDateTimeInputValue(Date.now() + 15 * 60_000))
                    }
                  >
                    +15 分钟
                  </button>
                  <button
                    type="button"
                    className="kf-btn is-ghost is-sm"
                    onClick={() =>
                      setScheduledAtInput(toLocalDateTimeInputValue(Date.now() + 30 * 60_000))
                    }
                  >
                    +30 分钟
                  </button>
                  <button
                    type="button"
                    className="kf-btn is-ghost is-sm"
                    onClick={() =>
                      setScheduledAtInput(toLocalDateTimeInputValue(Date.now() + 60 * 60_000))
                    }
                  >
                    +1 小时
                  </button>
                </div>

                <label className="kf-limit-field">
                  <span>到点发送的继续指令</span>
                  <input
                    type="text"
                    className="kf-limit-input"
                    value={continuePrompt}
                    onChange={(e) => setContinuePrompt(e.target.value)}
                    placeholder={DEFAULT_CONTINUE_PROMPT}
                  />
                </label>

                <div className="kf-limit-submit-row">
                  <button
                    type="button"
                    className="kf-btn is-primary is-sm"
                    disabled={savingSchedule || triggeringNow}
                    onClick={() => void handleScheduleResume()}
                  >
                    <Clock size={12} /> {savingSchedule ? "保存中…" : "定时通知继续"}
                  </button>
                  <button
                    type="button"
                    className="kf-btn is-sm"
                    disabled={savingSchedule || triggeringNow}
                    onClick={() => void handleTriggerNow()}
                  >
                    <Send size={12} /> {triggeringNow ? "发送中…" : "立即通知继续"}
                  </button>
                  {editingSchedule && (
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      onClick={() => setEditingSchedule(false)}
                    >
                      取消编辑
                    </button>
                  )}
                  <span className="kf-sd-dim kf-limit-keepalive">
                    KeepFlow 保持运行时将按时自动投递
                  </span>
                </div>
              </div>
            )}
          </section>
        )}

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
