import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ArrowUpRight,
  ChevronRight,
  Copy,
  GitCommitHorizontal,
  MessageSquareText,
  PenLine,
  Play,
  RefreshCw,
} from "lucide-react";
import { chineseDateLabel } from "@keep-suite/ui";
import {
  flowApi,
  formatClock,
  formatDayHeading,
  formatRelativeTime,
  isTauriRuntime,
  localDayKey,
  maskProjectLabel,
  maskText,
  parseTimestamp,
  plainTitle,
  SOURCE_META,
} from "../api";
import type {
  AiSessionSummary,
  DashboardOverview,
  ProjectCardView,
  TimelineEvent,
} from "../types";

interface Props {
  data: DashboardOverview | null;
  projects: ProjectCardView[];
  refreshToken: number;
  scanning: boolean;
  privacyMasked: boolean;
  onScanAll: () => void;
  onOpenNewNote: () => void;
  onOpenProject: (projectId: string) => void;
  onOpenSession: (sessionId: string) => void;
  onGoSessions: () => void;
  onGoCollab: () => void;
  onOpenGithubSettings: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}

const RESUME_LIMIT = 3;
const ATTENTION_PREVIEW = 6;
const TIMELINE_PREVIEW = 12;
const WEEKDAYS = ["日", "一", "二", "三", "四", "五", "六"];

type TimelineFilter = "all" | "commit" | "session";

interface AttentionGroup {
  projectId: string;
  projectName: string;
  warn: boolean;
  parts: string[];
  branch: string | null;
}

interface TimelineDay {
  key: string;
  label: string;
  items: { ev: TimelineEvent; ts: number }[];
}

/** 近 7 日提交的峰值说明，例如「周二最多 · 41 次」。数组从 6 天前排到今天。 */
function commitPeakLabel(values: number[]): string {
  const max = Math.max(0, ...values);
  if (max === 0) return "近 7 日没有提交";
  const idx = values.lastIndexOf(max);
  const daysAgo = values.length - 1 - idx;
  if (daysAgo === 0) return `今天最多 · ${max} 次`;
  if (daysAgo === 1) return `昨天最多 · ${max} 次`;
  const d = new Date();
  d.setDate(d.getDate() - daysAgo);
  return `星期${WEEKDAYS[d.getDay()]}最多 · ${max} 次`;
}

function MiniBars({ values }: { values: number[] }) {
  const max = Math.max(1, ...values);
  return (
    <div className="kf-mini-bars" aria-hidden="true">
      {values.map((v, i) => (
        <span
          key={i}
          className={v === 0 ? "is-zero" : i === values.length - 1 ? "is-today" : ""}
          style={{ height: v === 0 ? 3 : Math.max(4, Math.round((28 * v) / max)) }}
        />
      ))}
    </div>
  );
}

function SourceStack({ claude, codex, ag }: { claude: number; codex: number; ag: number }) {
  if (claude + codex + ag === 0) return null;
  return (
    <div
      className="kf-source-stack"
      role="img"
      aria-label={`Claude ${claude}，Codex ${codex}，Antigravity ${ag}`}
    >
      {claude > 0 && <span className="is-claude" style={{ flex: claude }} />}
      {codex > 0 && <span className="is-codex" style={{ flex: codex }} />}
      {ag > 0 && <span className="is-ag" style={{ flex: ag }} />}
    </div>
  );
}

function SectionHead({
  title,
  count,
  right,
}: {
  title: string;
  count?: number;
  right?: ReactNode;
}) {
  return (
    <div className="kf-sec-head">
      <h2>
        {title}
        {count !== undefined && <span className="kf-sec-count ks-tnum">{count}</span>}
      </h2>
      {right}
    </div>
  );
}

export function OverviewView({
  data,
  projects,
  refreshToken,
  scanning,
  privacyMasked,
  onScanAll,
  onOpenNewNote,
  onOpenProject,
  onOpenSession,
  onGoSessions,
  onGoCollab,
  onOpenGithubSettings,
  onToast,
}: Props) {
  const todayLabel = chineseDateLabel(new Date());
  const [recentSessions, setRecentSessions] = useState<AiSessionSummary[]>([]);
  const [attentionExpanded, setAttentionExpanded] = useState(false);
  const [tlFilter, setTlFilter] = useState<TimelineFilter>("all");
  const [tlExpanded, setTlExpanded] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let alive = true;
    flowApi
      .searchSessions({ limit: 80 })
      .then((rows) => {
        if (alive) setRecentSessions(rows);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [refreshToken]);

  // 每个项目只取最近一场会话，按会话结束时间取前三个项目
  const resumeItems = useMemo(() => {
    const cards = new Map(projects.map((c) => [c.project.id, c]));
    const sorted = [...recentSessions].sort(
      (a, b) => parseTimestamp(b.endedAt) - parseTimestamp(a.endedAt),
    );
    const seen = new Set<string>();
    const out: { session: AiSessionSummary; card: ProjectCardView | null }[] = [];
    for (const s of sorted) {
      if (!s.projectId || seen.has(s.projectId)) continue;
      seen.add(s.projectId);
      out.push({ session: s, card: cards.get(s.projectId) ?? null });
      if (out.length === RESUME_LIMIT) break;
    }
    return out;
  }, [recentSessions, projects]);

  // 同一项目的多条提醒合成一行
  const attentionGroups = useMemo(() => {
    const map = new Map<string, AttentionGroup>();
    for (const item of data?.attention ?? []) {
      let g = map.get(item.projectId);
      if (!g) {
        g = {
          projectId: item.projectId,
          projectName: item.projectName,
          warn: false,
          parts: [],
          branch: null,
        };
        map.set(item.projectId, g);
      }
      if (item.severity === "warn") g.warn = true;
      g.parts.push(item.title);
      const branch = /^分支 (.+)$/.exec(item.detail);
      if (branch && !g.branch) g.branch = branch[1];
    }
    return [...map.values()].sort((a, b) => Number(b.warn) - Number(a.warn));
  }, [data]);

  const { timelineDays, timelineHidden } = useMemo(() => {
    const all = (data?.recentEvents ?? [])
      .filter((ev) => tlFilter === "all" || ev.kind === tlFilter)
      .map((ev) => ({ ev, ts: parseTimestamp(ev.timestamp) }))
      .sort((a, b) => b.ts - a.ts);
    const items = tlExpanded ? all : all.slice(0, TIMELINE_PREVIEW);
    const days: TimelineDay[] = [];
    for (const it of items) {
      const key = localDayKey(it.ts);
      let day = days[days.length - 1];
      if (!day || day.key !== key) {
        day = { key, label: formatDayHeading(it.ts), items: [] };
        days.push(day);
      }
      day.items.push(it);
    }
    return { timelineDays: days, timelineHidden: all.length - items.length };
  }, [data, tlFilter, tlExpanded]);

  if (!data) {
    return (
      <div className="flow-container">
        <div className="kf-empty">正在载入今日…</div>
      </div>
    );
  }

  const claude7 = data.sessionsBySource7d["claude"] ?? 0;
  const codex7 = data.sessionsBySource7d["codex"] ?? 0;
  const ag7 = data.sessionsBySource7d["antigravity"] ?? 0;
  const movingProjects =
    projects.length > 0
      ? projects.filter((c) => c.commits7d > 0 || c.sessions7d > 0).length
      : data.activeProjects;
  const githubReady = data.githubAuth.configured;

  const handleResume = (session: AiSessionSummary, card: ProjectCardView | null) => {
    const cwd = session.cwd || card?.primaryPath;
    if (!session.resumeCommand || !cwd) return;
    flowApi
      .openProjectTerminal(cwd, session.resumeCommand)
      .catch((e) => onToast(`打开终端失败: ${String(e)}`, true));
  };

  const handleCopyContext = async (projectId: string) => {
    try {
      const ws = await flowApi.getProjectWorkspace(projectId);
      await navigator.clipboard.writeText(ws.resumeContextMarkdown);
      onToast("已复制项目上下文简报，可直接粘贴给 Claude / Codex / Antigravity");
    } catch (e) {
      onToast(`复制上下文失败: ${String(e)}`, true);
    }
  };

  const visibleAttention = attentionExpanded
    ? attentionGroups
    : attentionGroups.slice(0, ATTENTION_PREVIEW);
  const hiddenAttention = attentionGroups.length - visibleAttention.length;

  let tlIndex = 0;

  return (
    <div className="flow-container">
      <header className="flow-hero">
        <div>
          <div className="flow-date-eyebrow">{todayLabel}</div>
          <h1 className="flow-serif-title">{data.greeting}</h1>
          <p className="flow-subtitle">{data.briefing}</p>
        </div>
        <div className="flow-actions">
          <button type="button" className="kf-btn is-ghost" onClick={onOpenNewNote}>
            <PenLine size={14} /> 记一笔
          </button>
          <button type="button" className="kf-btn" disabled={scanning} onClick={onScanAll}>
            <RefreshCw size={14} className={scanning ? "ks-spin" : ""} />
            {scanning ? "正在盘点…" : "盘点"}
          </button>
        </div>
      </header>

      {/* 继续上次的工作 */}
      <section aria-label="继续上次的工作">
        <SectionHead
          title="继续上次的工作"
          right={
            <button type="button" className="kf-link-btn" onClick={onGoSessions}>
              全部会话 →
            </button>
          }
        />
        {resumeItems.length === 0 ? (
          <div className="kf-resume-empty">
            {data.totalProjects === 0 ? (
              <>
                <span>还没有归集任何项目。盘点一次，知脉会找到本机的仓库和 AI 会话。</span>
                <button
                  type="button"
                  className="kf-btn is-primary is-sm"
                  disabled={scanning}
                  onClick={onScanAll}
                >
                  立即盘点
                </button>
              </>
            ) : (
              <span>还没有和项目对上的 AI 会话。在项目目录里开一场会话，这里就会出现续接入口。</span>
            )}
          </div>
        ) : (
          <div className="kf-resume-grid">
            {resumeItems.map(({ session, card }, idx) => {
              const sm = SOURCE_META[session.source] ?? SOURCE_META.claude;
              const projectId = session.projectId as string;
              const name = maskProjectLabel(
                card?.project.name ?? session.projectName ?? "未命名项目",
                privacyMasked,
                card?.project.isPrivate ?? false,
                idx + 1,
              );
              const branch = card?.git?.branch ?? session.gitBranch;
              const commitHash = card?.git?.lastCommitHash?.slice(0, 7) ?? null;
              const commitSubject = card?.git?.lastCommitSubject ?? null;
              const canResume =
                session.isLocal && !!session.resumeCommand && !!(session.cwd || card?.primaryPath);
              return (
                <article key={session.id} className="kf-resume-tile">
                  <div className="kf-resume-tile-head">
                    <button
                      type="button"
                      className="kf-resume-tile-name"
                      title="打开项目工作台"
                      onClick={() => onOpenProject(projectId)}
                    >
                      {name}
                    </button>
                    {branch && <span className="kf-resume-tile-branch ks-mono">{branch}</span>}
                    <span className="kf-resume-tile-when">{formatRelativeTime(session.endedAt)}</span>
                  </div>

                  <button
                    type="button"
                    className="kf-resume-tile-session"
                    title="查看这场会话"
                    onClick={() => onOpenSession(session.id)}
                  >
                    <span className="kf-resume-tile-src">
                      <span className={`kf-pill ${sm.className}`}>{sm.label}</span>
                      <span>
                        · {session.turnCount} 轮
                        {!session.isLocal && session.originMachineName
                          ? ` · 来自 ${session.originMachineName}`
                          : ""}
                      </span>
                    </span>
                    <span className="kf-resume-tile-title">
                      {maskText(plainTitle(session.title), privacyMasked, "最近一场 AI 协作")}
                    </span>
                  </button>

                  {commitHash && (
                    <div className="kf-resume-tile-commit">
                      <GitCommitHorizontal size={14} />
                      <span className="ks-mono">{commitHash}</span>
                      <span>{maskText(commitSubject ?? "", privacyMasked, "最近提交")}</span>
                    </div>
                  )}

                  <div className="kf-resume-tile-actions">
                    {canResume ? (
                      <button
                        type="button"
                        className="kf-btn is-primary is-sm"
                        title={session.resumeCommand ?? undefined}
                        onClick={() => handleResume(session, card)}
                      >
                        <Play size={12} /> 续接会话
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="kf-btn is-sm"
                        onClick={() => onOpenSession(session.id)}
                      >
                        <MessageSquareText size={12} /> 查看会话
                      </button>
                    )}
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      onClick={() => void handleCopyContext(projectId)}
                    >
                      <Copy size={12} /> 复制上下文
                    </button>
                    <button
                      type="button"
                      className="kf-icon-btn"
                      title="打开项目工作台"
                      aria-label="打开项目工作台"
                      onClick={() => onOpenProject(projectId)}
                    >
                      <ArrowUpRight size={15} />
                    </button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      {/* 近 7 日：一条细线隔开的统计条 */}
      <section className="kf-kpi-grid is-ruled" aria-label="近 7 日数据">
        <div className="kf-kpi-card">
          <div className="kf-kpi-label">推进中的项目</div>
          <div className="kf-kpi-val ks-tnum">
            {movingProjects}
            <span className="kf-kpi-suffix">/ {data.totalProjects}</span>
          </div>
          <div className="kf-kpi-foot">近 7 日有提交或会话</div>
        </div>

        <div className="kf-kpi-card">
          <div className="kf-kpi-label">近 7 日提交</div>
          <div className="kf-kpi-row">
            <div className="kf-kpi-val ks-tnum">{data.commits7d}</div>
            <MiniBars values={data.commitsSparkline7d} />
          </div>
          <div className="kf-kpi-foot">{commitPeakLabel(data.commitsSparkline7d)}</div>
        </div>

        <div className="kf-kpi-card">
          <div className="kf-kpi-label">近 7 日 AI 会话</div>
          <div className="kf-kpi-row">
            <div className="kf-kpi-val ks-tnum">{data.sessions7d}</div>
            <SourceStack claude={claude7} codex={codex7} ag={ag7} />
          </div>
          <div className="kf-kpi-foot">
            <span className="kf-pill is-claude">Claude {claude7}</span>
            <span className="kf-pill is-codex">Codex {codex7}</span>
            <span className="kf-pill is-ag">Antigravity {ag7}</span>
          </div>
        </div>

        {githubReady ? (
          <div
            className="kf-kpi-card is-clickable"
            role="button"
            tabIndex={0}
            onClick={onGoCollab}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                onGoCollab();
              }
            }}
          >
            <div className="kf-kpi-label">GitHub 待处理</div>
            <div className="kf-kpi-val ks-tnum">
              {data.openPrs}
              <span className="kf-kpi-suffix">PR · {data.openIssues} Issue</span>
            </div>
            <div className="kf-kpi-foot">
              已连接 @{privacyMasked ? "•••" : data.githubAuth.username ?? "GitHub"}
            </div>
          </div>
        ) : (
          <div className="kf-kpi-card">
            <div className="kf-kpi-label">GitHub 待处理</div>
            <div className="kf-kpi-val">—</div>
            <div className="kf-kpi-foot">
              <span>尚未连接</span>
              <button type="button" className="kf-link-btn is-xs" onClick={onOpenGithubSettings}>
                去连接
              </button>
            </div>
          </div>
        )}
      </section>

      <div className="kf-today-cols">
        {/* 待处理：按项目合并 */}
        <section aria-label="待处理" style={{ minWidth: 0 }}>
          <SectionHead title="待处理" count={attentionGroups.length} />
          {attentionGroups.length === 0 ? (
            <p className="kf-quiet-note">所有项目节奏平稳，没有需要处理的事。</p>
          ) : (
            <>
              <div className="kf-attn-list">
                {visibleAttention.map((g, idx) => (
                  <button
                    key={g.projectId}
                    type="button"
                    className="kf-attn-row"
                    onClick={() => onOpenProject(g.projectId)}
                  >
                    <span className={`kf-attn-dot ${g.warn ? "is-warn" : ""}`} aria-hidden="true" />
                    <span className="kf-attn-main">
                      <span className="kf-attn-name">
                        {maskProjectLabel(g.projectName, privacyMasked, false, idx + 1)}
                      </span>
                      <span className="kf-attn-detail">
                        {[...g.parts, g.branch].filter(Boolean).join(" · ")}
                      </span>
                    </span>
                    <ChevronRight size={16} className="kf-attn-chev" aria-hidden="true" />
                  </button>
                ))}
              </div>
              {attentionGroups.length > ATTENTION_PREVIEW && (
                <button
                  type="button"
                  className="kf-link-btn kf-list-more"
                  onClick={() => setAttentionExpanded((v) => !v)}
                >
                  {attentionExpanded ? "收起" : `还有 ${hiddenAttention} 个项目`}
                </button>
              )}
            </>
          )}
        </section>

        {/* 最近脉络：按天分组 */}
        <section aria-label="最近脉络" style={{ minWidth: 0 }}>
          <SectionHead
            title="最近脉络"
            right={
              <div className="kf-tl-tabs" role="tablist" aria-label="脉络筛选">
                {(
                  [
                    ["all", "全部"],
                    ["commit", "提交"],
                    ["session", "会话"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    role="tab"
                    aria-selected={tlFilter === id}
                    className={`kf-tl-tab ${tlFilter === id ? "is-active" : ""}`}
                    onClick={() => setTlFilter(id)}
                  >
                    {label}
                  </button>
                ))}
              </div>
            }
          />
          {timelineDays.length === 0 ? (
            <p className="kf-quiet-note">
              {data.recentEvents.length === 0
                ? "盘点后，这里会按天列出提交、AI 会话和手记。"
                : "这个筛选下最近没有记录。"}
            </p>
          ) : (
            <div className="kf-tl-list">
              {timelineDays.map((day) => (
                <div key={day.key}>
                  <div className="kf-tl-day">{day.label}</div>
                  {day.items.map(({ ev, ts }, i) => {
                    tlIndex += 1;
                    const sm = SOURCE_META[ev.source ?? "git"] ?? SOURCE_META.git;
                    const project = ev.projectName
                      ? maskProjectLabel(ev.projectName, privacyMasked, false, tlIndex)
                      : "未归属";
                    const meta = [project, ev.kind === "session" ? sm.label : null, ev.subtitle]
                      .filter(Boolean)
                      .join(" · ");
                    return (
                      <button
                        // 同一提交可能挂在两个重复项目下，id 会撞车，带上项目与序号保证 key 唯一
                        key={`${ev.id}:${ev.projectId ?? "-"}:${i}`}
                        type="button"
                        className="kf-tl-row"
                        onClick={() => {
                          if (ev.kind === "session") onOpenSession(ev.refId);
                          else if (ev.projectId) onOpenProject(ev.projectId);
                        }}
                      >
                        <span className="kf-tl-time ks-mono">{formatClock(ts)}</span>
                        <span className="kf-tl-mark" aria-hidden="true">
                          {ev.kind === "commit" ? (
                            <span className="kf-tl-commit" />
                          ) : (
                            <span className={`flow-dot ${ev.kind === "session" ? sm.className : ""}`} />
                          )}
                        </span>
                        <span className="kf-tl-main">
                          <span className="kf-tl-title">
                            {maskText(plainTitle(ev.title), privacyMasked, `${sm.short} 动态 #${tlIndex}`)}
                          </span>
                          <span className="kf-tl-meta">{meta}</span>
                        </span>
                      </button>
                    );
                  })}
                </div>
              ))}
            </div>
          )}
          {(timelineHidden > 0 || tlExpanded) && (
            <button
              type="button"
              className="kf-link-btn kf-list-more"
              onClick={() => setTlExpanded((v) => !v)}
            >
              {tlExpanded ? "收起" : `再看 ${timelineHidden} 条`}
            </button>
          )}
        </section>
      </div>
    </div>
  );
}
