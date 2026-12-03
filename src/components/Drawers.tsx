import { useEffect, useState } from "react";
import {
  CheckCircle2,
  ExternalLink,
  FileCode2,
  GitMerge,
  GitPullRequest,
  Send,
  Sparkles,
  Trash2,
  X,
  XCircle,
} from "lucide-react";
import { FocusSheet } from "@keep-suite/ui";
import { flowApi, formatShortDateTime, maskPath, maskText } from "../api";
import type {
  DevNoteRecord,
  GhComment,
  GhIssueRecord,
  GhPrDetail,
  GhPrRecord,
  ProjectCardView,
} from "../types";
import { SessionDetailPanel } from "./SessionDetailPanel";

// ── 1. AI Session Detail Sheet（其他页面点开会话时用；会话页本身是右栏常驻） ──

export function SessionDetailDrawer({
  sessionId,
  privacyMasked,
  onClose,
  onOpenProject,
  onCreateIssueFromSession,
  onToast,
}: {
  sessionId: string | null;
  privacyMasked: boolean;
  onClose: () => void;
  onOpenProject?: (projectId: string) => void;
  onCreateIssueFromSession: (projectId: string, title: string, body: string) => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  return (
    <FocusSheet open={Boolean(sessionId)} onClose={onClose} variant="focus" maxWidth={860}>
      <SessionDetailPanel
        variant="sheet"
        sessionId={sessionId}
        privacyMasked={privacyMasked}
        onClose={onClose}
        onOpenProject={onOpenProject}
        onCreateIssueFromSession={onCreateIssueFromSession}
        onToast={onToast}
      />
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
            <h2 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>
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
                  <summary style={{ cursor: "pointer", display: "flex", justifyContent: "space-between", fontSize: 13 }}>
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
            <h2 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>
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
          <h2 style={{ margin: 0, fontSize: 16 }}>发起 GitHub Issue</h2>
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
          <h2 style={{ margin: 0, fontSize: 16 }}>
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
          <h2 style={{ margin: 0, fontSize: 16 }}>{card ? "编辑项目" : "添加新项目"}</h2>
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
          <h2 style={{ margin: 0, fontSize: 16 }}>{note ? "编辑手记" : "记一条研发手记"}</h2>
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
