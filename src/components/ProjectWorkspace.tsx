import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  ArrowLeft,
  Check,
  Code2,
  Copy,
  CornerDownRight,
  Ellipsis,
  FolderOpen,
  GitBranch,
  Github,
  GitPullRequest,
  PenLine,
  Play,
  Plus,
  RefreshCw,
  Route,
  Settings2,
  Terminal,
  Trash2,
} from "lucide-react";
import {
  computeTokenStats,
  flowApi,
  formatClock,
  formatDayHeading,
  formatTokens,
  formatWhen,
  localDayKey,
  maskPath,
  maskProjectLabel,
  maskText,
  parseTimestamp,
  plainTitle,
  SOURCE_META,
} from "../api";
import type {
  AiSessionSummary,
  DevNoteRecord,
  GhIssueRecord,
  GhPrRecord,
  GitCommitRecord,
  ProjectCardView,
  ProjectWorkspaceDetail,
  TimelineEvent,
} from "../types";

const TIMELINE_PAGE = 40;
const NEST_PREVIEW = 3;
const FILES_PREVIEW = 8;
const STASH_WARN = 10;

const LIFECYCLE_TAG: Record<string, string> = {
  idea: "构想",
  paused: "搁置",
  archived: "归档",
};

type Tab = "timeline" | "sessions" | "commits" | "issues" | "prs";

function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** git status 的人话缩写：M 修改、A 已暂存、? 未跟踪。 */
function fileMark(status: string): { mark: string; tone: string; label: string } {
  if (status === "untracked") return { mark: "?", tone: "is-new", label: "未跟踪" };
  if (status === "staged") return { mark: "A", tone: "is-staged", label: "已暂存" };
  if (status === "staged+modified") return { mark: "M", tone: "is-mod", label: "已暂存，之后又有修改" };
  return { mark: "M", tone: "is-mod", label: "已修改" };
}

/** 续接命令只显示前两个词，完整命令放在 title 里。 */
function shortCommand(cmd: string): string {
  return cmd.split(/\s+/).slice(0, 2).join(" ");
}

function byNewest<T>(items: T[], at: (x: T) => string | null | undefined): T[] {
  return [...items].sort((a, b) => parseTimestamp(at(b)) - parseTimestamp(at(a)));
}

/** 右栏的一节：标题 + 内容，节与节之间一条细线。 */
function RailSection({ title, aside, children }: { title: string; aside?: ReactNode; children: ReactNode }) {
  return (
    <section className="kf-ws-rail-sec" aria-label={title}>
      <div className="kf-ws-rail-head">
        <h3>{title}</h3>
        {aside}
      </div>
      {children}
    </section>
  );
}

function Kv({ k, children }: { k: string; children: ReactNode }) {
  return (
    <div className="kf-ws-kv">
      <span>{k}</span>
      <span>{children}</span>
    </div>
  );
}

interface Props {
  workspace: ProjectWorkspaceDetail;
  loading: boolean;
  privacyMasked: boolean;
  onBack: () => void;
  onRefreshProject: (projectId: string) => Promise<void>;
  onSyncProjectGithub: (projectId: string) => Promise<void>;
  onOpenProjectEditor: (card: ProjectCardView) => void;
  onOpenSession: (sessionId: string) => void;
  onOpenCreateIssue: (projectId: string) => void;
  onOpenCreatePr: (projectId: string) => void;
  onOpenIssueDetail: (issue: GhIssueRecord) => void;
  onOpenPrDetail: (pr: GhPrRecord) => void;
  onOpenNoteEditor: (projectId: string, note?: DevNoteRecord) => void;
  onOpenChronicle: (projectId: string) => void;
  onToast: (msg: string, isError?: boolean) => void;
}

export function ProjectWorkspace({
  workspace,
  loading,
  privacyMasked,
  onBack,
  onRefreshProject,
  onSyncProjectGithub,
  onOpenProjectEditor,
  onOpenSession,
  onOpenCreateIssue,
  onOpenCreatePr,
  onOpenIssueDetail,
  onOpenPrDetail,
  onOpenNoteEditor,
  onOpenChronicle,
  onToast,
}: Props) {
  const { card } = workspace;
  const { project, git, primaryPath } = card;

  const [tab, setTab] = useState<Tab>("timeline");
  const [tlLimit, setTlLimit] = useState(TIMELINE_PAGE);
  const [openNests, setOpenNests] = useState<Record<string, boolean>>({});
  const [filesExpanded, setFilesExpanded] = useState(false);
  const [showDoneTodos, setShowDoneTodos] = useState(false);
  const [newTodo, setNewTodo] = useState("");
  const [pulling, setPulling] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [syncingGh, setSyncingGh] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const moreRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!moreOpen) return;
    const onDown = (e: MouseEvent) => {
      if (moreRef.current && !moreRef.current.contains(e.target as Node)) setMoreOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMoreOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [moreOpen]);

  // 后端按文本排序，各端时间格式不一，统一按真实时间重排
  const sessions = useMemo(() => byNewest(workspace.sessions, (s) => s.endedAt), [workspace.sessions]);
  const commits = useMemo(
    () => byNewest(workspace.recentCommits, (c) => c.committedAt),
    [workspace.recentCommits],
  );
  const sessionById = useMemo(() => new Map(sessions.map((s) => [s.id, s])), [sessions]);
  const commitByHash = useMemo(() => {
    const m = new Map<string, GitCommitRecord>();
    for (const c of commits) {
      m.set(c.hash, c);
      m.set(c.shortHash, c);
    }
    return m;
  }, [commits]);
  const findCommit = (ref: string) =>
    commitByHash.get(ref) ?? commits.find((c) => c.hash.startsWith(ref) || ref.startsWith(c.hash));

  const openTodos = workspace.checklist.filter((c) => !c.done);
  const doneTodos = workspace.checklist.filter((c) => c.done);
  const dirtyTotal = git ? git.stagedCount + git.modifiedCount + git.untrackedCount : 0;
  const openIssues = workspace.issues.filter((i) => i.state === "open");
  const openPrs = workspace.prs.filter((p) => p.state === "open");

  const lastSession = sessions[0] ?? null;
  const lastCommit = commits[0] ?? null;
  const resumable = sessions.find((s) => s.isLocal && s.resumeCommand) ?? null;
  const resumeCwd = resumable ? resumable.cwd || primaryPath : null;

  const projectName = maskProjectLabel(project.name, privacyMasked, project.isPrivate);
  const repoLabel = project.githubRepo ? (privacyMasked ? "owner/repo" : project.githubRepo) : null;

  // ── 上次停在哪：用几句话讲清楚现在的状态 ──
  const narrative: ReactNode[] = [];
  if (lastSession) {
    const sm = SOURCE_META[lastSession.source] ?? SOURCE_META.claude;
    narrative.push(
      <span key="s">
        {formatWhen(lastSession.endedAt)}，你在 {sm.label} 里推进了「
        {maskText(plainTitle(lastSession.title), privacyMasked, "一场 AI 会话")}」
        {lastSession.linkedCommits.length > 0
          ? `，期间关联了 ${lastSession.linkedCommits.length} 个提交`
          : ""}
        。
      </span>,
    );
  }
  if (lastCommit) {
    narrative.push(
      <span key="c">
        本仓库最近一次提交停在 {formatWhen(lastCommit.committedAt)}（
        <span className="kf-ws-hash">{lastCommit.shortHash}</span>）。
      </span>,
    );
  }
  if (git) {
    const tail: string[] = [];
    if (git.behind > 0) tail.push(`比远端落后 ${git.behind} 个提交`);
    if (git.ahead > 0) tail.push(`有 ${git.ahead} 个提交还没推送`);
    if (git.stashCount >= STASH_WARN) tail.push(`Stash 积压了 ${git.stashCount} 条`);
    const head = dirtyTotal > 0 ? `工作区还留着 ${dirtyTotal} 处未提交改动` : "工作区是干净的";
    narrative.push(<span key="g">{[head, ...tail].join("，")}。</span>);
  }
  if (openTodos.length > 0) {
    narrative.push(<span key="t">还有 {openTodos.length} 条待办没做完。</span>);
  }
  if (!lastSession && !lastCommit) {
    narrative.unshift(<span key="none">这个项目还没有记录到提交或 AI 会话。</span>);
  }

  // ── 时间轴按天分组 ──
  const timeline = useMemo(
    () =>
      workspace.timeline
        .map((ev) => ({ ev, ts: parseTimestamp(ev.timestamp) }))
        .sort((a, b) => b.ts - a.ts),
    [workspace.timeline],
  );
  const timelineDays = useMemo(() => {
    const out: Array<{ key: string; label: string; items: Array<{ ev: TimelineEvent; ts: number }> }> = [];
    for (const row of timeline.slice(0, tlLimit)) {
      const key = row.ts ? localDayKey(row.ts) : "unknown";
      const last = out[out.length - 1];
      if (last && last.key === key) last.items.push(row);
      else out.push({ key, label: row.ts ? formatDayHeading(row.ts) : "时间未知", items: [row] });
    }
    return out;
  }, [timeline, tlLimit]);

  const runRefresh = async () => {
    setRefreshing(true);
    try {
      await onRefreshProject(project.id);
      if (project.githubRepo) await onSyncProjectGithub(project.id);
    } finally {
      setRefreshing(false);
    }
  };

  const handleCopyContext = async () => {
    try {
      await navigator.clipboard.writeText(workspace.resumeContextMarkdown);
      onToast("已复制项目上下文，可直接粘贴给 Claude / Codex / Antigravity");
    } catch {
      onToast("复制失败", true);
    }
  };

  const handleAddTodo = async () => {
    const text = newTodo.trim();
    if (!text) return;
    try {
      await flowApi.upsertChecklistItem(project.id, null, text, false);
      setNewTodo("");
      await onRefreshProject(project.id);
    } catch (e) {
      onToast(`新增待办失败: ${String(e)}`, true);
    }
  };

  const handleToggleTodo = async (id: string, text: string, done: boolean) => {
    try {
      await flowApi.upsertChecklistItem(project.id, id, text, !done);
      await onRefreshProject(project.id);
    } catch (e) {
      onToast(`更新待办失败: ${String(e)}`, true);
    }
  };

  const handleDeleteTodo = async (id: string) => {
    try {
      await flowApi.deleteChecklistItem(id);
      await onRefreshProject(project.id);
    } catch (e) {
      onToast(`删除待办失败: ${String(e)}`, true);
    }
  };

  const openCommitOnGithub = (hash: string) => {
    if (project.githubRepo) void flowApi.openExternal(`https://github.com/${project.githubRepo}/commit/${hash}`);
  };

  const sessionMeta = (s: AiSessionSummary) => {
    const sm = SOURCE_META[s.source] ?? SOURCE_META.claude;
    const tok = computeTokenStats(s.tokenInput, s.tokenCacheRead, s.tokenCacheWrite, s.tokenOutput);
    return [sm.label, `${s.turnCount} 轮`, tok.total > 0 ? `${formatTokens(tok.total)} tok` : null]
      .filter(Boolean)
      .join(" · ");
  };

  // ── 时间轴里一行 ──
  const renderEvent = (ev: TimelineEvent, ts: number, idx: number) => {
    const sm = SOURCE_META[ev.source ?? "git"] ?? SOURCE_META.git;
    const session = ev.kind === "session" ? sessionById.get(ev.refId) : undefined;
    const title = maskText(plainTitle(ev.title), privacyMasked, `${sm.label} 动态`);
    const meta = session ? sessionMeta(session) : ev.subtitle;

    let onClick: (() => void) | undefined;
    if (ev.kind === "session") onClick = () => onOpenSession(ev.refId);
    else if (ev.kind === "commit" && project.githubRepo) onClick = () => openCommitOnGithub(ev.refId);
    else if (ev.kind === "pr") {
      const pr = workspace.prs.find((p) => String(p.number) === ev.refId);
      if (pr) onClick = () => onOpenPrDetail(pr);
    } else if (ev.kind === "issue") {
      const issue = workspace.issues.find((i) => String(i.number) === ev.refId);
      if (issue) onClick = () => onOpenIssueDetail(issue);
    } else if (ev.kind === "note") {
      const note = workspace.notes.find((n) => n.id === ev.refId);
      if (note) onClick = () => onOpenNoteEditor(project.id, note);
    }

    const inner = (
      <>
        <span className="kf-tl-time ks-mono">{ts ? formatClock(ts) : ""}</span>
        <span className="kf-tl-mark" aria-hidden="true">
          {ev.kind === "commit" ? (
            <span className="kf-tl-commit" />
          ) : (
            <span className={`flow-dot ${ev.kind === "session" ? sm.className : ""}`} />
          )}
        </span>
        <span className="kf-tl-main">
          <span className="kf-tl-title">{title}</span>
          <span className="kf-tl-meta">{meta}</span>
        </span>
      </>
    );

    const nestKey = `${ev.id}:${idx}`;
    const linked = ev.kind === "session" ? ev.linkedRefs : [];
    const nestOpen = Boolean(openNests[nestKey]);
    const nestShown = nestOpen ? linked : linked.slice(0, NEST_PREVIEW);

    return (
      <div key={nestKey} className="kf-ws-tl-item">
        {onClick ? (
          <button
            type="button"
            className="kf-tl-row"
            onClick={onClick}
            title={ev.kind === "commit" ? "在 GitHub 上查看这个提交" : undefined}
          >
            {inner}
          </button>
        ) : (
          <div className="kf-tl-row is-static">{inner}</div>
        )}
        {linked.length > 0 && (
          <div className="kf-ws-nest">
            <span className="kf-ws-nest-head">
              <CornerDownRight size={14} aria-hidden="true" />
              会话期间关联 {linked.length} 个提交
            </span>
            {nestShown.map((ref) => {
              const c = findCommit(ref);
              return (
                <div key={ref} className="kf-ws-nest-row">
                  <span className="kf-ws-hash">{c?.shortHash ?? ref.slice(0, 8)}</span>
                  <span className="kf-ws-nest-subj">
                    {c ? maskText(c.subject, privacyMasked, "关联提交") : "不在最近 60 个提交里"}
                  </span>
                  {c && (
                    <span className="kf-ws-nest-diff ks-mono">
                      +{c.additions} −{c.deletions}
                    </span>
                  )}
                </div>
              );
            })}
            {linked.length > NEST_PREVIEW && (
              <button
                type="button"
                className="kf-link-btn is-xs"
                onClick={() => setOpenNests((prev) => ({ ...prev, [nestKey]: !nestOpen }))}
              >
                {nestOpen ? "收起" : `展开其余 ${linked.length - NEST_PREVIEW} 个`}
              </button>
            )}
          </div>
        )}
      </div>
    );
  };

  const tabs: Array<[Tab, string, number | null]> = [
    ["timeline", "脉络", null],
    ["sessions", "会话", sessions.length],
    ["commits", "提交", commits.length],
    ["issues", "Issue", openIssues.length],
    ["prs", "PR", openPrs.length],
  ];

  const dirtyFiles = git?.dirtyFiles ?? [];
  const filesShown = filesExpanded ? dirtyFiles : dirtyFiles.slice(0, FILES_PREVIEW);
  const lifecycle = LIFECYCLE_TAG[project.lifecycleStatus];

  return (
    <div className="flow-container">
      <header className="kf-ws-head">
        <div className="kf-ws-head-main">
          <nav className="kf-ws-crumb" aria-label="面包屑">
            <button type="button" className="kf-ws-crumb-back" onClick={onBack}>
              <ArrowLeft size={14} /> 项目
            </button>
            <span aria-hidden="true">/</span>
            <span>{project.groupName || "未分组"}</span>
            {loading && <span className="kf-ws-loading">正在刷新…</span>}
          </nav>
          <h1 className="flow-serif-title kf-ws-title">
            {projectName}
            {lifecycle && <span className="kf-tag">{lifecycle}</span>}
          </h1>
          <div className="kf-ws-meta">
            {repoLabel && (
              <button
                type="button"
                className="kf-ws-meta-link ks-mono"
                title="在 GitHub 打开"
                onClick={() => void flowApi.openExternal(`https://github.com/${project.githubRepo}`)}
              >
                <Github size={14} aria-hidden="true" />
                {repoLabel}
              </button>
            )}
            {primaryPath && (
              <span className="ks-mono">
                <FolderOpen size={14} aria-hidden="true" />
                {maskPath(primaryPath, privacyMasked)}
              </span>
            )}
            {git && (
              <span className="ks-mono">
                <GitBranch size={14} aria-hidden="true" />
                {git.branch}
              </span>
            )}
          </div>
        </div>

        <div className="kf-ws-head-actions">
          {primaryPath && (
            <div className="kf-btn-group" role="group" aria-label="打开于">
              <button type="button" onClick={() => void flowApi.openProjectTerminal(primaryPath)}>
                <Terminal size={15} /> 终端
              </button>
              <button type="button" onClick={() => void flowApi.openProjectEditor(primaryPath)}>
                <Code2 size={15} /> IDE
              </button>
              <button type="button" onClick={() => void flowApi.openProjectFolder(primaryPath)}>
                <FolderOpen size={15} /> 目录
              </button>
            </div>
          )}
          <button
            type="button"
            className="kf-btn is-sm"
            title="查看该项目从 0 到 1 的多 Agent 演进手记与导出海报"
            onClick={() => onOpenChronicle(project.id)}
          >
            <Route size={14} /> 演进手记
          </button>
          <button
            type="button"
            className="kf-icon-btn is-boxed"
            title={project.githubRepo ? "刷新 Git 状态并同步 GitHub" : "刷新 Git 状态"}
            aria-label="刷新"
            disabled={refreshing}
            onClick={() => void runRefresh()}
          >
            <RefreshCw size={15} className={refreshing ? "ks-spin" : ""} />
          </button>
          <div className="kf-menu-anchor" ref={moreRef}>
            <button
              type="button"
              className="kf-icon-btn is-boxed"
              aria-label="更多操作"
              aria-haspopup="menu"
              aria-expanded={moreOpen}
              onClick={() => setMoreOpen((v) => !v)}
            >
              <Ellipsis size={16} />
            </button>
            {moreOpen && (
              <div className="kf-menu" role="menu">
                {project.githubRepo && (
                  <>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setMoreOpen(false);
                        onOpenCreateIssue(project.id);
                      }}
                    >
                      <Plus size={14} /> 发起 Issue
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setMoreOpen(false);
                        onOpenCreatePr(project.id);
                      }}
                    >
                      <GitPullRequest size={14} /> 发起 PR
                    </button>
                  </>
                )}
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMoreOpen(false);
                    onOpenNoteEditor(project.id);
                  }}
                >
                  <PenLine size={14} /> 记一笔手记
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMoreOpen(false);
                    onOpenProjectEditor(card);
                  }}
                >
                  <Settings2 size={14} /> 编辑项目
                </button>
              </div>
            )}
          </div>
        </div>
      </header>

      <section className="kf-ws-hero" aria-label="上次停在哪">
        <div className="kf-ws-hero-text">
          <span className="kf-ws-eyebrow">上次停在哪</span>
          <p className="kf-ws-story">{narrative}</p>
          {dirtyFiles.length > 0 && (
            <div className="kf-ws-chips">
              <span className="kf-ws-chips-label">未提交</span>
              {dirtyFiles.slice(0, 6).map((f) => (
                <span key={f.path} className="kf-ws-chip ks-mono" title={maskPath(f.path, privacyMasked)}>
                  {privacyMasked ? "•••" : basename(f.path)}
                </span>
              ))}
              {dirtyFiles.length > 6 && <span className="kf-ws-chips-label">等 {dirtyFiles.length} 个</span>}
            </div>
          )}
        </div>
        <div className="kf-ws-hero-actions">
          {resumable && resumeCwd ? (
            <>
              <button
                type="button"
                className="kf-btn is-primary kf-ws-hero-btn"
                title={resumable.resumeCommand ?? undefined}
                onClick={() =>
                  flowApi
                    .openProjectTerminal(resumeCwd, resumable.resumeCommand)
                    .catch((e) => onToast(`打开终端失败: ${String(e)}`, true))
                }
              >
                <Play size={14} /> 在终端续接会话
              </button>
              <button type="button" className="kf-btn kf-ws-hero-btn" onClick={() => void handleCopyContext()}>
                <Copy size={14} /> 复制上下文给 AI
              </button>
              <span className="kf-ws-hero-cap ks-mono" title={resumable.resumeCommand ?? undefined}>
                {shortCommand(resumable.resumeCommand ?? "")}
                {resumable.gitBranch ? ` · ${resumable.gitBranch}` : ""}
              </span>
            </>
          ) : (
            <>
              <button
                type="button"
                className="kf-btn is-primary kf-ws-hero-btn"
                onClick={() => void handleCopyContext()}
              >
                <Copy size={14} /> 复制上下文给 AI
              </button>
              <span className="kf-ws-hero-cap">没有能在本机续接的会话</span>
            </>
          )}
        </div>
      </section>

      <div className="kf-ws-body">
        <div className="kf-ws-main">
          <div className="kf-ws-tabs" role="tablist" aria-label="项目内容">
            {tabs.map(([id, label, n]) => (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={tab === id}
                className={`kf-lib-tab ${tab === id ? "is-active" : ""}`}
                onClick={() => setTab(id)}
              >
                {label}
                {n !== null && n > 0 && <span className="ks-tnum">{n}</span>}
              </button>
            ))}
          </div>

          {tab === "timeline" &&
            (timeline.length === 0 ? (
              <p className="kf-quiet-note">还没有记录。点右上角刷新，采集本地提交和 GitHub 动态。</p>
            ) : (
              <>
                <div className="kf-tl-list">
                  {timelineDays.map((day) => (
                    <div key={day.key}>
                      <div className="kf-tl-day">{day.label}</div>
                      {day.items.map(({ ev, ts }, i) => renderEvent(ev, ts, i))}
                    </div>
                  ))}
                </div>
                {timeline.length > tlLimit && (
                  <button
                    type="button"
                    className="kf-link-btn kf-list-more"
                    onClick={() => setTlLimit((n) => n + TIMELINE_PAGE)}
                  >
                    再看 {Math.min(TIMELINE_PAGE, timeline.length - tlLimit)} 条
                  </button>
                )}
              </>
            ))}

          {tab === "sessions" &&
            (sessions.length === 0 ? (
              <p className="kf-quiet-note">
                这个目录下还没有找到 AI 会话。如果项目换过路径，可以在「编辑项目」里补上旧路径。
              </p>
            ) : (
              <div className="kf-tl-list">
                {sessions.map((s) => {
                  const sm = SOURCE_META[s.source] ?? SOURCE_META.claude;
                  return (
                    <button key={s.id} type="button" className="kf-ws-row" onClick={() => onOpenSession(s.id)}>
                      <span className={`flow-dot ${sm.className}`} aria-hidden="true" />
                      <span className="kf-ws-row-main">
                        <span className="kf-ws-row-title">
                          {maskText(plainTitle(s.title), privacyMasked, `${sm.label} 会话`)}
                        </span>
                        <span className="kf-ws-row-meta">
                          {sessionMeta(s)}
                          {s.linkedCommits.length > 0 ? ` · ${s.linkedCommits.length} 个提交` : ""}
                          {!s.isLocal
                            ? ` · 来自 ${privacyMasked ? "同步设备" : s.originMachineName || "其他设备"}`
                            : ""}
                        </span>
                      </span>
                      <span className="kf-ws-row-when">{formatWhen(s.endedAt)}</span>
                    </button>
                  );
                })}
              </div>
            ))}

          {tab === "commits" &&
            (commits.length === 0 ? (
              <p className="kf-quiet-note">还没有采集到本地提交。</p>
            ) : (
              <div className="kf-tl-list">
                {commits.map((c) => {
                  const body = (
                    <>
                      <span className="kf-ws-hash">{c.shortHash}</span>
                      <span className="kf-ws-row-main">
                        <span className="kf-ws-row-title">{maskText(c.subject, privacyMasked, "提交")}</span>
                        <span className="kf-ws-row-meta ks-mono">
                          {privacyMasked ? "" : `${c.author} · `}+{c.additions} −{c.deletions}
                        </span>
                      </span>
                      <span className="kf-ws-row-when">{formatWhen(c.committedAt)}</span>
                    </>
                  );
                  return project.githubRepo ? (
                    <button
                      key={c.hash}
                      type="button"
                      className="kf-ws-row"
                      title="在 GitHub 上查看这个提交"
                      onClick={() => openCommitOnGithub(c.hash)}
                    >
                      {body}
                    </button>
                  ) : (
                    <div key={c.hash} className="kf-ws-row is-static">
                      {body}
                    </div>
                  );
                })}
              </div>
            ))}

          {tab === "issues" &&
            (workspace.issues.length === 0 ? (
              <p className="kf-quiet-note">
                {project.githubRepo ? "本地还没有这个仓库的 Issue，同步后会出现在这里。" : "这个项目没有绑定 GitHub 仓库。"}
              </p>
            ) : (
              <div className="kf-tl-list">
                {workspace.issues.map((issue) => (
                  <button
                    key={issue.number}
                    type="button"
                    className="kf-ws-row"
                    onClick={() => onOpenIssueDetail(issue)}
                  >
                    <span className={`flow-dot ${issue.state === "open" ? "is-ok" : ""}`} aria-hidden="true" />
                    <span className="kf-ws-row-main">
                      <span className="kf-ws-row-title">
                        <span className="kf-ws-num">#{issue.number}</span>
                        {maskText(issue.title, privacyMasked, `Issue #${issue.number}`)}
                      </span>
                      <span className="kf-ws-row-meta">
                        {[
                          issue.state === "open" ? "开放" : "已关闭",
                          ...issue.labels.map((l) => l.name),
                          issue.milestone,
                          issue.commentsCount > 0 ? `${issue.commentsCount} 条评论` : null,
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </span>
                    </span>
                    <span className="kf-ws-row-when">{formatWhen(issue.updatedAt)}</span>
                  </button>
                ))}
              </div>
            ))}

          {tab === "prs" &&
            (workspace.prs.length === 0 ? (
              <p className="kf-quiet-note">
                {project.githubRepo ? "本地还没有这个仓库的 Pull Request。" : "这个项目没有绑定 GitHub 仓库。"}
              </p>
            ) : (
              <div className="kf-tl-list">
                {workspace.prs.map((pr) => (
                  <button key={pr.number} type="button" className="kf-ws-row" onClick={() => onOpenPrDetail(pr)}>
                    <span
                      className={`flow-dot ${pr.state === "open" ? "is-ok" : ""} ${
                        pr.ciStatus === "failure" ? "is-warn" : ""
                      }`}
                      aria-hidden="true"
                    />
                    <span className="kf-ws-row-main">
                      <span className="kf-ws-row-title">
                        <span className="kf-ws-num">#{pr.number}</span>
                        {maskText(pr.title, privacyMasked, `Pull Request #${pr.number}`)}
                      </span>
                      <span className="kf-ws-row-meta">
                        {[
                          pr.state === "merged" ? "已合并" : pr.state === "open" ? "开放" : "已关闭",
                          `${pr.headBranch} → ${pr.baseBranch}`,
                          pr.ciStatus === "failure"
                            ? "CI 未通过"
                            : pr.ciStatus === "success"
                            ? "CI 通过"
                            : pr.ciStatus === "pending"
                            ? "CI 运行中"
                            : null,
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </span>
                    </span>
                    <span className="kf-ws-row-when">{formatWhen(pr.updatedAt)}</span>
                  </button>
                ))}
              </div>
            ))}
        </div>

        <aside className="kf-ws-rail" aria-label="项目侧栏">
          <RailSection
            title="工作区"
            aside={
              primaryPath && git ? (
                <button
                  type="button"
                  className="kf-btn is-sm"
                  disabled={pulling}
                  title="git pull --ff-only"
                  onClick={async () => {
                    setPulling(true);
                    try {
                      const msg = await flowApi.gitPullProject(project.id);
                      onToast(msg.trim() || "git pull --ff-only 完成");
                      await onRefreshProject(project.id);
                    } catch (e) {
                      onToast(String(e), true);
                    } finally {
                      setPulling(false);
                    }
                  }}
                >
                  <RefreshCw size={12} className={pulling ? "ks-spin" : ""} /> git pull
                </button>
              ) : undefined
            }
          >
            {!git ? (
              <p className="kf-ws-rail-note">
                {primaryPath ? "这个目录不是 Git 仓库，或还没有扫描。" : "还没有绑定本地目录。"}
              </p>
            ) : (
              <>
                <Kv k="分支">
                  <span className="ks-mono">{git.branch}</span>
                </Kv>
                <Kv k="远端">
                  {git.ahead === 0 && git.behind === 0 ? (
                    <>
                      <Check size={14} className="kf-lib-ok" aria-hidden="true" />
                      已同步
                    </>
                  ) : (
                    [git.ahead > 0 ? `领先 ${git.ahead}` : null, git.behind > 0 ? `落后 ${git.behind}` : null]
                      .filter(Boolean)
                      .join(" · ")
                  )}
                </Kv>
                {git.stashCount > 0 && (
                  <Kv k="Stash">
                    {git.stashCount >= STASH_WARN && <span className="flow-dot is-warn" aria-hidden="true" />}
                    {git.stashCount} 条{git.stashCount >= STASH_WARN ? " · 积压较多" : ""}
                  </Kv>
                )}
                <Kv k="未提交">{dirtyTotal > 0 ? `${dirtyTotal} 处` : "无"}</Kv>
                {dirtyFiles.length > 0 && (
                  <div className="kf-ws-files">
                    {filesShown.map((f, i) => {
                      const fm = fileMark(f.status);
                      return (
                        <div key={`${f.path}-${i}`} className="kf-ws-file" title={`${fm.label} · ${f.path}`}>
                          <span className={`kf-ws-file-mark ${fm.tone}`}>{fm.mark}</span>
                          <span className="kf-ws-file-path ks-mono">{maskPath(f.path, privacyMasked)}</span>
                        </div>
                      );
                    })}
                    {dirtyFiles.length > FILES_PREVIEW && (
                      <button
                        type="button"
                        className="kf-link-btn is-xs"
                        onClick={() => setFilesExpanded((v) => !v)}
                      >
                        {filesExpanded ? "收起" : `其余 ${dirtyFiles.length - FILES_PREVIEW} 个文件`}
                      </button>
                    )}
                  </div>
                )}
              </>
            )}
          </RailSection>

          <RailSection
            title="待办"
            aside={
              card.checklistTotal > 0 ? (
                <span className="kf-ws-rail-count ks-tnum">
                  {card.checklistDone} / {card.checklistTotal}
                </span>
              ) : undefined
            }
          >
            <label className="kf-ws-todo-input">
              <Plus size={14} aria-hidden="true" />
              <span className="kf-sr-only">新增待办</span>
              <input
                type="text"
                placeholder="写下下一步…"
                value={newTodo}
                onChange={(e) => setNewTodo(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleAddTodo();
                }}
              />
            </label>
            {openTodos.length === 0 && doneTodos.length === 0 ? (
              <p className="kf-ws-rail-note">回车添加。没做完的待办会写进「上次停在哪」。</p>
            ) : (
              <div className="kf-ws-todos">
                {[...openTodos, ...(showDoneTodos ? doneTodos : [])].map((item) => (
                  <div key={item.id} className={`kf-ws-todo ${item.done ? "is-done" : ""}`}>
                    <button
                      type="button"
                      className="kf-ws-check"
                      role="checkbox"
                      aria-checked={item.done}
                      aria-label={item.text}
                      onClick={() => void handleToggleTodo(item.id, item.text, item.done)}
                    >
                      {item.done && <Check size={11} />}
                    </button>
                    <span className="kf-ws-todo-text">{item.text}</span>
                    <button
                      type="button"
                      className="kf-icon-btn kf-ws-todo-del"
                      aria-label={`删除待办：${item.text}`}
                      onClick={() => void handleDeleteTodo(item.id)}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                ))}
                {doneTodos.length > 0 && (
                  <button
                    type="button"
                    className="kf-link-btn is-xs"
                    onClick={() => setShowDoneTodos((v) => !v)}
                  >
                    {showDoneTodos ? "隐藏已完成" : `已完成 ${doneTodos.length} 条`}
                  </button>
                )}
              </div>
            )}
          </RailSection>

          <RailSection
            title="手记"
            aside={
              <button type="button" className="kf-link-btn" onClick={() => onOpenNoteEditor(project.id)}>
                记一笔
              </button>
            }
          >
            {workspace.notes.length === 0 ? (
              <p className="kf-ws-rail-note">还没有手记。记下一个决策或踩坑，之后可以一键转成 Issue。</p>
            ) : (
              <div className="kf-ws-notes">
                {workspace.notes.slice(0, 5).map((n) => (
                  <button
                    key={n.id}
                    type="button"
                    className="kf-ws-note"
                    onClick={() => onOpenNoteEditor(project.id, n)}
                  >
                    <span className="kf-ws-note-title">{maskText(n.title, privacyMasked, "手记")}</span>
                    <span className="kf-ws-note-when">{formatWhen(n.updatedAt)}</span>
                  </button>
                ))}
                {workspace.notes.length > 5 && (
                  <span className="kf-ws-rail-note">还有 {workspace.notes.length - 5} 篇，在「复盘」里查看全部。</span>
                )}
              </div>
            )}
          </RailSection>

          <RailSection title="GitHub">
            {!project.githubRepo ? (
              <>
                <p className="kf-ws-rail-note">这个项目没有绑定 GitHub 仓库。</p>
                <div>
                  <button type="button" className="kf-link-btn" onClick={() => onOpenProjectEditor(card)}>
                    在项目设置里绑定
                  </button>
                </div>
              </>
            ) : workspace.issues.length === 0 && workspace.prs.length === 0 ? (
              <>
                <p className="kf-ws-rail-note">尚未同步 Issue / PR。</p>
                <div>
                  <button
                    type="button"
                    className="kf-btn is-ghost is-sm kf-ws-flush"
                    disabled={syncingGh}
                    onClick={async () => {
                      setSyncingGh(true);
                      try {
                        await onSyncProjectGithub(project.id);
                      } finally {
                        setSyncingGh(false);
                      }
                    }}
                  >
                    <RefreshCw size={13} className={syncingGh ? "ks-spin" : ""} /> 同步此仓库
                  </button>
                </div>
              </>
            ) : (
              <>
                <Kv k="开放 Issue">{openIssues.length}</Kv>
                <Kv k="开放 PR">{openPrs.length}</Kv>
                {workspace.milestones
                  .filter((m) => m.state === "open")
                  .slice(0, 2)
                  .map((m) => (
                    <Kv key={m.number} k={m.title}>
                      {m.closedIssues} / {m.closedIssues + m.openIssues}
                    </Kv>
                  ))}
                <div className="kf-ws-gh-actions">
                  <button type="button" className="kf-link-btn" onClick={() => onOpenCreateIssue(project.id)}>
                    发起 Issue
                  </button>
                  <button type="button" className="kf-link-btn" onClick={() => onOpenCreatePr(project.id)}>
                    发起 PR
                  </button>
                </div>
              </>
            )}
          </RailSection>
        </aside>
      </div>
    </div>
  );
}
