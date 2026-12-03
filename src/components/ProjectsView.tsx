import { useMemo, useState } from "react";
import {
  ArrowLeft,
  Check,
  Cloud,
  Code2,
  Copy,
  ExternalLink,
  FileCode2,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  LayoutGrid,
  List,
  MessageSquareText,
  Pin,
  Plus,
  RefreshCw,
  ScanSearch,
  Settings2,
  Terminal,
  Trash2,
} from "lucide-react";
import {
  computeTokenStats,
  flowApi,
  formatPercent,
  formatRelativeTime,
  formatShortDateTime,
  formatTokens,
  formatTokenTooltip,
  LIFECYCLE_LABEL,
  maskPath,
  maskProjectLabel,
  maskText,
  SOURCE_META,
} from "../api";
import type {
  GhIssueRecord,
  GhPrRecord,
  ProjectCardView,
  ProjectWorkspaceDetail,
} from "../types";

interface Props {
  projects: ProjectCardView[];
  selectedWorkspace: ProjectWorkspaceDetail | null;
  loadingWorkspace: boolean;
  privacyMasked: boolean;
  onSelectProject: (projectId: string) => void;
  onBackToList: () => void;
  onScanRoot: (rootPath: string) => Promise<void>;
  onOpenProjectEditor: (card?: ProjectCardView) => void;
  onRefreshProject: (projectId: string) => Promise<void>;
  onSyncProjectGithub: (projectId: string) => Promise<void>;
  onOpenSession: (sessionId: string) => void;
  onOpenCreateIssue: (projectId: string) => void;
  onOpenCreatePr: (projectId: string) => void;
  onOpenIssueDetail: (issue: GhIssueRecord) => void;
  onOpenPrDetail: (pr: GhPrRecord) => void;
  onOpenNoteEditor: (projectId: string) => void;
  onToast: (msg: string, isError?: boolean) => void;
}

type WsTab = "timeline" | "sessions" | "issues" | "prs" | "git" | "notes";

export function ProjectsView({
  projects,
  selectedWorkspace,
  loadingWorkspace,
  privacyMasked,
  onSelectProject,
  onBackToList,
  onScanRoot,
  onOpenProjectEditor,
  onRefreshProject,
  onSyncProjectGithub,
  onOpenSession,
  onOpenCreateIssue,
  onOpenCreatePr,
  onOpenIssueDetail,
  onOpenPrDetail,
  onOpenNoteEditor,
  onToast,
}: Props) {
  const [groupFilter, setGroupFilter] = useState("all");
  const [statusFilter, setStatusFilter] = useState("all");
  const [layout, setLayout] = useState<"grid" | "list">("grid");
  const [scanInput, setScanInput] = useState("");
  const [showScanBar, setShowScanBar] = useState(false);
  const [scanningRoot, setScanningRoot] = useState(false);

  const [wsTab, setWsTab] = useState<WsTab>("timeline");
  const [newTodoText, setNewTodoText] = useState("");
  const [pulling, setPulling] = useState(false);
  const [syncingGh, setSyncingGh] = useState(false);

  const groups = useMemo(() => {
    const set = new Set<string>();
    projects.forEach((p) => set.add(p.project.groupName || "默认分组"));
    return ["all", ...Array.from(set)];
  }, [projects]);

  const filtered = useMemo(() => {
    return projects.filter((p) => {
      if (groupFilter !== "all" && p.project.groupName !== groupFilter) return false;
      if (statusFilter !== "all" && p.project.lifecycleStatus !== statusFilter) return false;
      return true;
    });
  }, [projects, groupFilter, statusFilter]);

  const handleScanSubmit = async () => {
    const trimmed = scanInput.trim();
    if (!trimmed) return;
    setScanningRoot(true);
    try {
      await onScanRoot(trimmed);
      setScanInput("");
      setShowScanBar(false);
    } finally {
      setScanningRoot(false);
    }
  };

  // ── Detail Workspace View ──
  if (selectedWorkspace) {
    const { card } = selectedWorkspace;
    const { project, git, primaryPath } = card;
    const lastSession = selectedWorkspace.sessions[0] ?? null;
    const lastCommit = selectedWorkspace.recentCommits[0] ?? null;
    const openTodos = selectedWorkspace.checklist.filter((c) => !c.done);
    const dirtyTotal = git ? git.stagedCount + git.modifiedCount + git.untrackedCount : 0;

    const handleCopyContext = async () => {
      try {
        await navigator.clipboard.writeText(selectedWorkspace.resumeContextMarkdown);
        onToast("已复制项目上下文简报，可直接粘贴给 Claude / Codex / Antigravity");
      } catch {
        onToast("复制剪贴板失败", true);
      }
    };

    const handleAddTodo = async () => {
      const t = newTodoText.trim();
      if (!t) return;
      try {
        await flowApi.upsertChecklistItem(project.id, null, t, false);
        setNewTodoText("");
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

    return (
      <div className="flow-container">
        <header className="flow-hero">
          <div style={{ minWidth: 0 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 6 }}>
              <button type="button" className="kf-btn is-ghost is-sm" onClick={onBackToList}>
                <ArrowLeft size={14} /> 返回项目库
              </button>
              <span className="kf-pill">{project.groupName}</span>
              <span className="kf-pill is-accent">
                {LIFECYCLE_LABEL[project.lifecycleStatus] ?? project.lifecycleStatus}
              </span>
              {git && (
                <span className="kf-pill ks-mono">
                  <GitBranch size={11} /> {git.branch}
                  {git.ahead > 0 ? ` ↑${git.ahead}` : ""}
                  {git.behind > 0 ? ` ↓${git.behind}` : ""}
                </span>
              )}
              {dirtyTotal > 0 && <span className="kf-pill is-warn">{dirtyTotal} 未提交</span>}
            </div>
            <h1 className="flow-serif-title">
              {maskProjectLabel(project.name, privacyMasked, project.isPrivate)}
            </h1>
            <p className="flow-subtitle" style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
              {project.githubRepo && (
                <a
                  href="#github"
                  style={{ color: "var(--ks-accent-text)", textDecoration: "none", display: "inline-flex", alignItems: "center", gap: 4 }}
                  onClick={(e) => {
                    e.preventDefault();
                    void flowApi.openExternal(`https://github.com/${project.githubRepo}`);
                  }}
                >
                  <span className="ks-mono">
                    {privacyMasked ? "owner/private-repo" : project.githubRepo}
                  </span>
                  <ExternalLink size={12} />
                </a>
              )}
              {primaryPath && <span className="ks-mono">{maskPath(primaryPath, privacyMasked)}</span>}
            </p>
          </div>

          <div className="flow-actions">
            {primaryPath && (
              <>
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() => void flowApi.openProjectTerminal(primaryPath)}
                >
                  <Terminal size={13} /> 终端
                </button>
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() => void flowApi.openProjectEditor(primaryPath)}
                >
                  <Code2 size={13} /> IDE
                </button>
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() => void flowApi.openProjectFolder(primaryPath)}
                >
                  <FolderOpen size={13} /> 目录
                </button>
              </>
            )}
            {project.githubRepo && (
              <>
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() => onOpenCreateIssue(project.id)}
                >
                  <Plus size={13} /> Issue
                </button>
                <button
                  type="button"
                  className="kf-btn is-sm is-primary"
                  onClick={() => onOpenCreatePr(project.id)}
                >
                  <GitPullRequest size={13} /> 发起 PR
                </button>
              </>
            )}
            <button
              type="button"
              className="kf-btn is-sm"
              disabled={syncingGh}
              onClick={async () => {
                setSyncingGh(true);
                try {
                  await onRefreshProject(project.id);
                  if (project.githubRepo) {
                    await onSyncProjectGithub(project.id);
                  }
                } finally {
                  setSyncingGh(false);
                }
              }}
            >
              <RefreshCw size={13} className={syncingGh ? "ks-spin" : ""} /> 刷新
            </button>
            <button
              type="button"
              className="kf-btn is-sm"
              onClick={() => onOpenProjectEditor(card)}
            >
              <Settings2 size={13} /> 编辑
            </button>
          </div>
        </header>

        {/* 上次停在哪 · Context Resume Card */}
        <section className="kf-resume-card">
          <div className="kf-card-head" style={{ marginBottom: 4 }}>
            <span style={{ fontWeight: 600, fontSize: 14, color: "var(--ks-hero-text)" }}>
              上次停在哪 · 项目上下文续接
            </span>
            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" className="kf-btn is-sm" onClick={() => void handleCopyContext()}>
                <Copy size={12} /> 复制上下文给 AI
              </button>
              {lastSession?.resumeCommand && primaryPath && (
                <button
                  type="button"
                  className="kf-btn is-sm is-primary"
                  onClick={() =>
                    void flowApi.openProjectTerminal(primaryPath, lastSession.resumeCommand)
                  }
                >
                  <Terminal size={12} /> 续接最近会话
                </button>
              )}
            </div>
          </div>

          <div className="kf-resume-row">
            <span className="kf-resume-label">最后提交</span>
            <span>
              {lastCommit ? (
                <>
                  <span className="ks-mono" style={{ color: "var(--ks-accent-text)", marginRight: 6 }}>
                    {lastCommit.shortHash}
                  </span>
                  {maskText(lastCommit.subject, privacyMasked, "最近提交记录")}
                  <span style={{ color: "var(--ks-muted)", marginLeft: 8, fontSize: 12 }}>
                    ({formatRelativeTime(lastCommit.committedAt)})
                  </span>
                </>
              ) : (
                <span style={{ color: "var(--ks-muted)" }}>暂无本地提交记录</span>
              )}
            </span>
          </div>

          <div className="kf-resume-row">
            <span className="kf-resume-label">最近会话</span>
            <span>
              {lastSession ? (
                <span
                  style={{ cursor: "pointer", textDecoration: "underline dotted" }}
                  onClick={() => onOpenSession(lastSession.id)}
                >
                  <span
                    className={`kf-pill ${(SOURCE_META[lastSession.source] ?? SOURCE_META.claude).className}`}
                    style={{ marginRight: 6 }}
                  >
                    {(SOURCE_META[lastSession.source] ?? SOURCE_META.claude).short}
                  </span>
                  {maskText(lastSession.title, privacyMasked, "最近 AI 协作对话")}
                  <span style={{ color: "var(--ks-muted)", marginLeft: 8, fontSize: 12 }}>
                    · {lastSession.turnCount} 轮 · {formatRelativeTime(lastSession.endedAt)}
                  </span>
                </span>
              ) : (
                <span style={{ color: "var(--ks-muted)" }}>暂未匹配到关联的 AI 会话</span>
              )}
            </span>
          </div>

          <div className="kf-resume-row">
            <span className="kf-resume-label">焦点待办</span>
            <span>
              {openTodos.length > 0 ? (
                openTodos
                  .slice(0, 3)
                  .map((t) => `☐ ${t.text}`)
                  .join("   ")
              ) : (
                <span style={{ color: "var(--ks-muted)" }}>
                  暂无未完成待办 · 进度 {card.computedProgress}%
                </span>
              )}
            </span>
          </div>
        </section>

        {/* Sub-view Tabs */}
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
          <div className="kf-segmented">
            {(
              [
                ["timeline", `脉络时间轴 (${selectedWorkspace.timeline.length})`],
                ["sessions", `AI 会话 (${selectedWorkspace.sessions.length})`],
                ["issues", `Issues (${selectedWorkspace.issues.filter((i) => i.state === "open").length})`],
                ["prs", `PRs (${selectedWorkspace.prs.filter((p) => p.state === "open").length})`],
                ["git", `本地工作区 (${dirtyTotal})`],
                ["notes", `手记与待办 (${selectedWorkspace.checklist.length + selectedWorkspace.notes.length})`],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`kf-seg-btn ${wsTab === id ? "is-active" : ""}`}
                onClick={() => setWsTab(id)}
              >
                {label}
              </button>
            ))}
          </div>
          {loadingWorkspace && <span className="kf-card-sub">正在刷新…</span>}
        </div>

        {/* Tab Body */}
        {wsTab === "timeline" && (
          <section className="kf-card">
            {selectedWorkspace.timeline.length === 0 ? (
              <div className="kf-empty">暂无脉络记录，点击上方「刷新」采集本地提交与 GitHub 动态。</div>
            ) : (
              <div className="kf-list">
                {selectedWorkspace.timeline.map((ev, idx) => {
                  const sm = SOURCE_META[ev.source ?? "git"] ?? SOURCE_META.git;
                  return (
                    <div
                      key={ev.id}
                      className={`kf-row-item ${ev.kind === "session" ? "is-clickable" : ""}`}
                      onClick={() => {
                        if (ev.kind === "session") onOpenSession(ev.refId);
                      }}
                    >
                      <div className="kf-row-main">
                        <div className="kf-row-title">
                          {maskText(ev.title, privacyMasked, `${sm.short} 事件 #${idx + 1}`)}
                        </div>
                        <div className="kf-row-sub">
                          <span className={`kf-pill ${sm.className}`}>{sm.short}</span>
                          <span className="ks-mono">{ev.subtitle}</span>
                        </div>
                      </div>
                      <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)", flexShrink: 0 }}>
                        {formatShortDateTime(ev.timestamp)}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        )}

        {wsTab === "sessions" && (
          <section className="kf-card">
            {selectedWorkspace.sessions.length === 0 ? (
              <div className="kf-empty">
                该目录下尚未发现 Claude Code / Codex / Antigravity 会话。若项目曾迁移路径，可在「编辑」中添加历史别名路径。
              </div>
            ) : (
              <div className="kf-list">
                {selectedWorkspace.sessions.map((s, idx) => {
                  const sm = SOURCE_META[s.source] ?? SOURCE_META.claude;
                  const tok = computeTokenStats(
                    s.tokenInput,
                    s.tokenCacheRead,
                    s.tokenCacheWrite,
                    s.tokenOutput,
                  );
                  const tooltip = tok.total > 0 ? formatTokenTooltip(tok) : undefined;
                  return (
                    <div
                      key={s.id}
                      className="kf-row-item is-clickable"
                      onClick={() => onOpenSession(s.id)}
                    >
                      <div className="kf-row-main">
                        <div className="kf-row-title">
                          <MessageSquareText size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                          {maskText(s.title, privacyMasked, `${sm.label} 会话 #${idx + 1}`)}
                        </div>
                        <div className="kf-row-sub">
                          <span className={`kf-pill ${sm.className}`}>{sm.label}</span>
                          {!s.isLocal && (
                            <span className="kf-pill" title="通过 COS 端到端加密同步自其他设备">
                              <Cloud size={10.5} />
                              {privacyMasked ? "云端设备" : s.originMachineName || "其他设备"}
                            </span>
                          )}
                          <span>{s.turnCount} 轮</span>
                          {tok.total > 0 && (
                            <>
                              <span className="ks-mono" title={tooltip}>
                                总 {formatTokens(tok.total)} · 净 {formatTokens(tok.uncachedTotal)}
                              </span>
                              {tok.cacheHitRate !== null && (
                                <span
                                  className={`kf-pill ks-mono ${
                                    tok.cacheHitRate >= 50 ? "is-good" : ""
                                  }`}
                                  title={tooltip}
                                >
                                  命中 {formatPercent(tok.cacheHitRate)}
                                </span>
                              )}
                            </>
                          )}
                          {s.modifiedFiles.length > 0 && (
                            <span className="kf-inline-metric">
                              <FileCode2 size={11.5} />
                              改动 {s.modifiedFiles.length} 文件
                            </span>
                          )}
                          {s.linkedCommits.length > 0 && (
                            <span className="kf-inline-metric">
                              <GitCommitHorizontal size={11.5} />
                              {s.linkedCommits.length} 提交
                            </span>
                          )}
                        </div>
                      </div>
                      <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)", flexShrink: 0 }}>
                        {formatRelativeTime(s.endedAt)}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        )}

        {wsTab === "issues" && (
          <section className="kf-card">
            <div className="kf-card-head">
              <h3 className="kf-card-title">项目 Issues</h3>
              {project.githubRepo && (
                <button
                  type="button"
                  className="kf-btn is-sm is-primary"
                  onClick={() => onOpenCreateIssue(project.id)}
                >
                  <Plus size={13} /> 发起 Issue
                </button>
              )}
            </div>
            {selectedWorkspace.issues.length === 0 ? (
              <div className="kf-empty">暂无缓存的 Issue，点击右上角「刷新」从 GitHub 同步。</div>
            ) : (
              <div className="kf-list">
                {selectedWorkspace.issues.map((issue) => (
                  <div
                    key={issue.number}
                    className="kf-row-item is-clickable"
                    onClick={() => onOpenIssueDetail(issue)}
                  >
                    <div className="kf-row-main">
                      <div className="kf-row-title">
                        <span className="ks-mono" style={{ color: "var(--ks-muted)", marginRight: 6 }}>
                          #{issue.number}
                        </span>
                        {maskText(issue.title, privacyMasked, `Issue #${issue.number}`)}
                      </div>
                      <div className="kf-row-sub">
                        <span className={`kf-pill ${issue.state === "open" ? "is-good" : ""}`}>
                          {issue.state === "open" ? "开放" : "已关闭"}
                        </span>
                        {issue.labels.map((lb) => (
                          <span key={lb.name} className="kf-pill">
                            {lb.name}
                          </span>
                        ))}
                        {issue.milestone && <span className="kf-pill is-accent">{issue.milestone}</span>}
                        <span>{issue.commentsCount} 评论</span>
                      </div>
                    </div>
                    <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)" }}>
                      {formatRelativeTime(issue.updatedAt)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </section>
        )}

        {wsTab === "prs" && (
          <section className="kf-card">
            <div className="kf-card-head">
              <h3 className="kf-card-title">Pull Requests</h3>
              {project.githubRepo && (
                <button
                  type="button"
                  className="kf-btn is-sm is-primary"
                  onClick={() => onOpenCreatePr(project.id)}
                >
                  <GitPullRequest size={13} /> 从当前分支发起 PR
                </button>
              )}
            </div>
            {selectedWorkspace.prs.length === 0 ? (
              <div className="kf-empty">暂无 Pull Request。</div>
            ) : (
              <div className="kf-list">
                {selectedWorkspace.prs.map((pr) => (
                  <div
                    key={pr.number}
                    className="kf-row-item is-clickable"
                    onClick={() => onOpenPrDetail(pr)}
                  >
                    <div className="kf-row-main">
                      <div className="kf-row-title">
                        <span className="ks-mono" style={{ color: "var(--ks-muted)", marginRight: 6 }}>
                          #{pr.number}
                        </span>
                        {maskText(pr.title, privacyMasked, `Pull Request #${pr.number}`)}
                      </div>
                      <div className="kf-row-sub">
                        <span
                          className={`kf-pill ${
                            pr.state === "merged"
                              ? "is-accent"
                              : pr.state === "open"
                              ? "is-good"
                              : ""
                          }`}
                        >
                          {pr.state === "merged" ? "已合并" : pr.state === "open" ? "开放" : "已关闭"}
                        </span>
                        <span className="ks-mono">
                          {pr.headBranch} → {pr.baseBranch}
                        </span>
                        {pr.ciStatus !== "unknown" && (
                          <span
                            className={`kf-pill ${
                              pr.ciStatus === "success"
                                ? "is-good"
                                : pr.ciStatus === "failure"
                                ? "is-warn"
                                : "is-accent"
                            }`}
                          >
                            CI: {pr.ciStatus}
                          </span>
                        )}
                      </div>
                    </div>
                    <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)" }}>
                      {formatRelativeTime(pr.updatedAt)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </section>
        )}

        {wsTab === "git" && (
          <section className="kf-two-col">
            <div className="kf-card">
              <div className="kf-card-head">
                <div>
                  <h3 className="kf-card-title">本地工作区状态</h3>
                  <p className="kf-card-sub ks-mono">
                    {git ? `${git.branch} · Stash ${git.stashCount}` : "未绑定本地 Git 路径"}
                  </p>
                </div>
                {primaryPath && (
                  <button
                    type="button"
                    className="kf-btn is-sm"
                    disabled={pulling}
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
                )}
              </div>
              {!git || git.dirtyFiles.length === 0 ? (
                <div className="kf-empty" style={{ padding: "20px 10px" }}>
                  工作区干净，没有未提交文件。
                </div>
              ) : (
                <div className="kf-list">
                  {git.dirtyFiles.map((f, i) => (
                    <div key={`${f.path}-${i}`} className="kf-row-item">
                      <span className="ks-mono" style={{ fontSize: 12.5, wordBreak: "break-all" }}>
                        {maskPath(f.path, privacyMasked)}
                      </span>
                      <span
                        className={`kf-pill ${
                          f.status.includes("staged") ? "is-good" : "is-warn"
                        }`}
                      >
                        {f.status}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div className="kf-card">
              <div className="kf-card-head">
                <h3 className="kf-card-title">
                  <GitCommitHorizontal size={15} /> 最近提交 ({selectedWorkspace.recentCommits.length})
                </h3>
              </div>
              <div className="kf-list">
                {selectedWorkspace.recentCommits.slice(0, 20).map((c) => (
                  <div key={c.hash} className="kf-row-item">
                    <div className="kf-row-main">
                      <div className="kf-row-title">{maskText(c.subject, privacyMasked, "Commit")}</div>
                      <div className="kf-row-sub ks-mono">
                        <span style={{ color: "var(--ks-accent-text)" }}>{c.shortHash}</span>
                        <span>{c.author}</span>
                        <span style={{ color: "var(--ks-good-text)" }}>+{c.additions}</span>
                        <span style={{ color: "var(--ks-warn-text)" }}>-{c.deletions}</span>
                      </div>
                    </div>
                    <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)" }}>
                      {formatRelativeTime(c.committedAt)}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          </section>
        )}

        {wsTab === "notes" && (
          <section className="kf-two-col">
            <div className="kf-card">
              <div className="kf-card-head">
                <h3 className="kf-card-title">项目待办清单</h3>
                <span className="kf-card-sub ks-tnum">
                  已完成 {card.checklistDone} / {card.checklistTotal}
                </span>
              </div>
              <div style={{ display: "flex", gap: 8, marginBottom: 12 }}>
                <input
                  className="kf-input"
                  placeholder="写一条下一步待办，回车添加…"
                  value={newTodoText}
                  onChange={(e) => setNewTodoText(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void handleAddTodo();
                  }}
                />
                <button type="button" className="kf-btn is-primary" onClick={() => void handleAddTodo()}>
                  添加
                </button>
              </div>
              <div className="kf-list">
                {selectedWorkspace.checklist.map((item) => (
                  <div key={item.id} className="kf-row-item" style={{ alignItems: "center" }}>
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      style={{ flex: 1, justifyContent: "flex-start", textAlign: "left", height: "auto", padding: "4px 6px" }}
                      onClick={() => void handleToggleTodo(item.id, item.text, item.done)}
                    >
                      <span
                        style={{
                          width: 16,
                          height: 16,
                          borderRadius: 5,
                          border: "1.5px solid var(--ks-accent)",
                          background: item.done ? "var(--ks-accent)" : "transparent",
                          color: "var(--ks-on-accent)",
                          display: "grid",
                          placeItems: "center",
                          flexShrink: 0,
                        }}
                      >
                        {item.done && <Check size={11} />}
                      </span>
                      <span
                        style={{
                          textDecoration: item.done ? "line-through" : "none",
                          color: item.done ? "var(--ks-muted)" : "var(--ks-text)",
                          whiteSpace: "normal",
                        }}
                      >
                        {item.text}
                      </span>
                    </button>
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      title="删除待办"
                      onClick={() => void handleDeleteTodo(item.id)}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                ))}
              </div>
            </div>

            <div className="kf-card">
              <div className="kf-card-head">
                <h3 className="kf-card-title">项目手记与决策</h3>
                <button
                  type="button"
                  className="kf-btn is-sm is-primary"
                  onClick={() => onOpenNoteEditor(project.id)}
                >
                  <Plus size={13} /> 新建手记
                </button>
              </div>
              {selectedWorkspace.notes.length === 0 ? (
                <div className="kf-empty" style={{ padding: "22px 10px" }}>
                  记录架构决策（ADR）、踩坑总结或待发酵灵感，随时可一键转为 GitHub Issue。
                </div>
              ) : (
                <div className="kf-list">
                  {selectedWorkspace.notes.map((n) => (
                    <div key={n.id} className="kf-row-item">
                      <div className="kf-row-main">
                        <div className="kf-row-title">{n.title}</div>
                        <div style={{ fontSize: 12.5, color: "var(--ks-text-2)", whiteSpace: "pre-wrap" }}>
                          {maskText(n.content, privacyMasked, "手记正文已脱敏")}
                        </div>
                        <div className="kf-row-sub">
                          <span className="kf-pill is-accent">{n.kind}</span>
                          <span>{formatRelativeTime(n.updatedAt)}</span>
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>
        )}
      </div>
    );
  }

  // ── Project Library List View ──
  return (
    <div className="flow-container">
      <header className="flow-hero">
        <div>
          <h1 className="flow-serif-title">项目库</h1>
          <p className="flow-subtitle">
            共归集 {projects.length} 个项目 · 支持扫描本地开发目录自动匹配 GitHub 与三端 AI 会话
          </p>
        </div>
        <div className="flow-actions">
          <button
            type="button"
            className="kf-btn"
            onClick={() => setShowScanBar((v) => !v)}
          >
            <ScanSearch size={14} /> 扫描本地目录
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            onClick={() => onOpenProjectEditor(undefined)}
          >
            <Plus size={14} /> 添加项目
          </button>
        </div>
      </header>

      {showScanBar && (
        <section className="kf-card" style={{ display: "flex", gap: 10, alignItems: "center" }}>
          <input
            className="kf-input ks-mono"
            placeholder="输入本地代码根目录路径，例如 P:\github"
            value={scanInput}
            onChange={(e) => setScanInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleScanSubmit();
            }}
          />
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={scanningRoot || !scanInput.trim()}
            onClick={() => void handleScanSubmit()}
          >
            {scanningRoot ? "扫描中…" : "开始扫描并导入"}
          </button>
        </section>
      )}

      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <div className="kf-segmented">
            {groups.map((g) => (
              <button
                key={g}
                type="button"
                className={`kf-seg-btn ${groupFilter === g ? "is-active" : ""}`}
                onClick={() => setGroupFilter(g)}
              >
                {g === "all" ? "全部分组" : g}
              </button>
            ))}
          </div>

          <select
            className="kf-select"
            style={{ width: "auto", height: 34, padding: "0 10px" }}
            value={statusFilter}
            onChange={(e) => setStatusFilter(e.target.value)}
          >
            <option value="all">全部状态</option>
            <option value="active">活跃开发</option>
            <option value="maintenance">稳定维护</option>
            <option value="idea">构想中</option>
            <option value="paused">暂时搁置</option>
            <option value="archived">已归档</option>
          </select>
        </div>

        <div className="kf-segmented">
          <button
            type="button"
            className={`kf-seg-btn ${layout === "grid" ? "is-active" : ""}`}
            onClick={() => setLayout("grid")}
            title="卡片网格"
          >
            <LayoutGrid size={14} />
          </button>
          <button
            type="button"
            className={`kf-seg-btn ${layout === "list" ? "is-active" : ""}`}
            onClick={() => setLayout("list")}
            title="紧凑清单"
          >
            <List size={14} />
          </button>
        </div>
      </div>

      {filtered.length === 0 ? (
        <section className="kf-card kf-empty">
          <span>当前筛选下没有项目。点击上方「扫描本地目录」即可一键归集所有本地仓库。</span>
        </section>
      ) : layout === "grid" ? (
        <section className="kf-project-grid">
          {filtered.map((card, idx) => {
            const { project, git } = card;
            const dirty = git ? git.stagedCount + git.modifiedCount + git.untrackedCount : 0;
            return (
              <article
                key={project.id}
                className="kf-project-card"
                onClick={() => onSelectProject(project.id)}
              >
                <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 8 }}>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      {project.pinned && <Pin size={12} style={{ color: "var(--ks-accent)" }} />}
                      <span style={{ fontWeight: 600, fontSize: 15.5, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {maskProjectLabel(project.name, privacyMasked, project.isPrivate, idx + 1)}
                      </span>
                    </div>
                    <div className="kf-card-sub" style={{ marginTop: 3 }}>
                      {project.description
                        ? maskText(project.description, privacyMasked, "本地与 GitHub 研发项目")
                        : project.githubRepo
                        ? privacyMasked
                          ? "owner/private-repo"
                          : project.githubRepo
                        : maskPath(card.primaryPath, privacyMasked)}
                    </div>
                  </div>
                  <span className="kf-pill is-accent">
                    {LIFECYCLE_LABEL[project.lifecycleStatus] ?? project.lifecycleStatus}
                  </span>
                </div>

                <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                  {git && (
                    <span className="kf-pill ks-mono">
                      <GitBranch size={11} /> {git.branch}
                    </span>
                  )}
                  {dirty > 0 && <span className="kf-pill is-warn">{dirty} 未提交</span>}
                  {card.openPrs > 0 && <span className="kf-pill is-good">{card.openPrs} PR</span>}
                  {card.openIssues > 0 && <span className="kf-pill">{card.openIssues} Issue</span>}
                  {card.aiSources.map((src) => {
                    const sm = SOURCE_META[src];
                    if (!sm) return null;
                    return (
                      <span key={src} className={`kf-pill ${sm.className}`}>
                        {sm.short}
                      </span>
                    );
                  })}
                </div>

                <div>
                  <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11.5, color: "var(--ks-muted)", marginBottom: 5 }}>
                    <span>进度 {card.computedProgress}%</span>
                    <span className="ks-tnum">
                      7 日提交 {card.commits7d} · AI 会话 {card.totalSessions}
                    </span>
                  </div>
                  <div className="kf-progress-track">
                    <div className="kf-progress-fill" style={{ width: `${card.computedProgress}%` }} />
                  </div>
                </div>

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 11.5, color: "var(--ks-muted)" }}>
                  <span>{project.groupName}</span>
                  <span>{formatRelativeTime(card.lastActivityAt)}</span>
                </div>
              </article>
            );
          })}
        </section>
      ) : (
        <section className="kf-card">
          <div className="kf-list">
            {filtered.map((card, idx) => {
              const { project, git } = card;
              const dirty = git ? git.stagedCount + git.modifiedCount + git.untrackedCount : 0;
              return (
                <div
                  key={project.id}
                  className="kf-row-item is-clickable"
                  onClick={() => onSelectProject(project.id)}
                >
                  <div className="kf-row-main">
                    <div className="kf-row-title">
                      {maskProjectLabel(project.name, privacyMasked, project.isPrivate, idx + 1)}
                    </div>
                    <div className="kf-row-sub">
                      <span className="kf-pill">{project.groupName}</span>
                      {git && <span className="ks-mono">{git.branch}</span>}
                      {dirty > 0 && <span className="kf-pill is-warn">{dirty} 未提交</span>}
                      <span>PR {card.openPrs} · Issue {card.openIssues} · AI {card.totalSessions}</span>
                    </div>
                  </div>
                  <span className="ks-mono" style={{ fontSize: 12, color: "var(--ks-muted)" }}>
                    {formatRelativeTime(card.lastActivityAt)}
                  </span>
                </div>
              );
            })}
          </div>
        </section>
      )}
    </div>
  );
}
