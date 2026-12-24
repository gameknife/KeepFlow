import { useEffect, useState } from "react";
import {
  CheckCircle2,
  CircleDot,
  Clock,
  ExternalLink,
  GitPullRequest,
  Plus,
  RefreshCw,
  Tag,
  XCircle,
} from "lucide-react";
import { CoverPlate } from "@keep-suite/ui";
import {
  flowApi,
  formatRelativeTime,
  maskProjectLabel,
  maskText,
} from "../api";
import type {
  GhAuthStatus,
  GhIssueRecord,
  GhPrRecord,
  GhReleaseRecord,
  ProjectCardView,
} from "../types";

interface Props {
  projects: ProjectCardView[];
  githubAuth: GhAuthStatus | null;
  privacyMasked: boolean;
  refreshToken: number;
  onSyncGithubAll: () => Promise<void>;
  onOpenSettingsGithub: () => void;
  onOpenCreateIssue: (projectId?: string) => void;
  onOpenCreatePr: (projectId?: string) => void;
  onOpenIssueDetail: (issue: GhIssueRecord) => void;
  onOpenPrDetail: (pr: GhPrRecord) => void;
}

export function CollabView({
  projects,
  githubAuth,
  privacyMasked,
  refreshToken,
  onSyncGithubAll,
  onOpenSettingsGithub,
  onOpenCreateIssue,
  onOpenCreatePr,
  onOpenIssueDetail,
  onOpenPrDetail,
}: Props) {
  const [tab, setTab] = useState<"prs" | "issues" | "releases">("prs");
  const [projectId, setProjectId] = useState("all");
  const [stateFilter, setStateFilter] = useState("open");
  const [prs, setPrs] = useState<GhPrRecord[]>([]);
  const [issues, setIssues] = useState<GhIssueRecord[]>([]);
  const [releases, setReleases] = useState<GhReleaseRecord[]>([]);
  const [syncing, setSyncing] = useState(false);

  useEffect(() => {
    let alive = true;
    const pid = projectId === "all" ? undefined : projectId;
    const st = stateFilter === "all" ? undefined : stateFilter;
    Promise.all([
      flowApi.listGithubPrs(pid, st),
      flowApi.listGithubIssues(pid, st),
      flowApi.listGithubReleases(),
    ])
      .then(([pList, iList, rList]) => {
        if (!alive) return;
        setPrs(pList);
        setIssues(iList);
        setReleases(rList);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [projectId, stateFilter, refreshToken]);

  const ghProjects = projects.filter((p) => p.project.githubRepo);

  const renderCiBadge = (ci: string) => {
    if (ci === "success") {
      return (
        <span className="kf-pill is-good">
          <CheckCircle2 size={11} /> CI 通过
        </span>
      );
    }
    if (ci === "failure") {
      return (
        <span className="kf-pill is-warn">
          <XCircle size={11} /> CI 失败
        </span>
      );
    }
    if (ci === "pending") {
      return (
        <span className="kf-pill is-accent">
          <Clock size={11} /> CI 运行中
        </span>
      );
    }
    return null;
  };

  return (
    <div className="ks-page">
      <CoverPlate
        variant="page"
        title="GitHub 协作收件箱"
        sub={
          <>
            跨 {ghProjects.length} 个已绑定 GitHub 仓库集中处理 Pull Requests、Issues 与 Releases
          </>
        }
        actions={
          <>
            {!githubAuth?.configured && (
              <button type="button" className="kf-btn" onClick={onOpenSettingsGithub}>
                连接 GitHub Token
              </button>
            )}
            <button
              type="button"
              className="kf-btn"
              onClick={() => onOpenCreatePr(projectId === "all" ? undefined : projectId)}
            >
              <GitPullRequest size={14} /> 发起 PR
            </button>
            <button
              type="button"
              className="kf-btn is-primary"
              onClick={() => onOpenCreateIssue(projectId === "all" ? undefined : projectId)}
            >
              <Plus size={14} /> 发起 Issue
            </button>
            <button
              type="button"
              className="kf-btn"
              disabled={syncing}
              onClick={async () => {
                setSyncing(true);
                try {
                  await onSyncGithubAll();
                } finally {
                  setSyncing(false);
                }
              }}
            >
              <RefreshCw size={14} className={syncing ? "ks-spin" : ""} />
              {syncing ? "同步中…" : "同步 GitHub"}
            </button>
          </>
        }
      />

      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
        <div className="kf-segmented">
          <button
            type="button"
            className={`kf-seg-btn ${tab === "prs" ? "is-active" : ""}`}
            onClick={() => setTab("prs")}
          >
            Pull Requests ({prs.length})
          </button>
          <button
            type="button"
            className={`kf-seg-btn ${tab === "issues" ? "is-active" : ""}`}
            onClick={() => setTab("issues")}
          >
            Issues ({issues.length})
          </button>
          <button
            type="button"
            className={`kf-seg-btn ${tab === "releases" ? "is-active" : ""}`}
            onClick={() => setTab("releases")}
          >
            近期版本 ({releases.length})
          </button>
        </div>

        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <select
            className="kf-select"
            style={{ width: "auto", height: 34, padding: "0 10px" }}
            value={projectId}
            onChange={(e) => setProjectId(e.target.value)}
          >
            <option value="all">全部仓库</option>
            {ghProjects.map((p, idx) => (
              <option key={p.project.id} value={p.project.id}>
                {maskProjectLabel(p.project.name, privacyMasked, p.project.isPrivate, idx + 1)}
              </option>
            ))}
          </select>

          {tab !== "releases" && (
            <div className="kf-segmented">
              {(
                [
                  ["open", "开放"],
                  ["all", "全部"],
                  [tab === "prs" ? "merged" : "closed", tab === "prs" ? "已合并" : "已关闭"],
                ] as const
              ).map(([st, lb]) => (
                <button
                  key={st}
                  type="button"
                  className={`kf-seg-btn ${stateFilter === st ? "is-active" : ""}`}
                  onClick={() => setStateFilter(st)}
                >
                  {lb}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {tab === "prs" && (
        <section className="kf-card">
          {prs.length === 0 ? (
            <div className="kf-empty">
              暂无符合条件的 Pull Request。点击右上角「同步 GitHub」拉取最新状态。
            </div>
          ) : (
            <div className="kf-list">
              {prs.map((pr, idx) => (
                <div
                  key={`${pr.projectId}-${pr.number}`}
                  className="kf-row-item is-clickable"
                  onClick={() => onOpenPrDetail(pr)}
                >
                  <div className="kf-row-main">
                    <div className="kf-row-title">
                      <GitPullRequest size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                      <span className="ks-mono" style={{ color: "var(--ks-muted)", marginRight: 6 }}>
                        #{pr.number}
                      </span>
                      {maskText(pr.title, privacyMasked, `Pull Request #${pr.number}`)}
                    </div>
                    <div className="kf-row-sub">
                      <span className="kf-pill is-accent">
                        {maskProjectLabel(pr.projectName, privacyMasked, false, idx + 1)}
                      </span>
                      <span className="ks-mono">
                        {pr.headBranch} → {pr.baseBranch}
                      </span>
                      {pr.draft && <span className="kf-pill">Draft</span>}
                      {renderCiBadge(pr.ciStatus)}
                      {(pr.additions > 0 || pr.deletions > 0) && (
                        <span className="ks-mono">
                          <span style={{ color: "var(--ks-good-text)" }}>+{pr.additions}</span>{" "}
                          <span style={{ color: "var(--ks-warn-text)" }}>-{pr.deletions}</span>
                        </span>
                      )}
                    </div>
                  </div>
                  <span className="ks-mono" style={{ fontSize: 12, color: "var(--ks-muted)", flexShrink: 0 }}>
                    {formatRelativeTime(pr.updatedAt)}
                  </span>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {tab === "issues" && (
        <section className="kf-card">
          {issues.length === 0 ? (
            <div className="kf-empty">暂无符合条件的 Issue。</div>
          ) : (
            <div className="kf-list">
              {issues.map((issue, idx) => (
                <div
                  key={`${issue.projectId}-${issue.number}`}
                  className="kf-row-item is-clickable"
                  onClick={() => onOpenIssueDetail(issue)}
                >
                  <div className="kf-row-main">
                    <div className="kf-row-title">
                      <CircleDot size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                      <span className="ks-mono" style={{ color: "var(--ks-muted)", marginRight: 6 }}>
                        #{issue.number}
                      </span>
                      {maskText(issue.title, privacyMasked, `Issue #${issue.number}`)}
                    </div>
                    <div className="kf-row-sub">
                      <span className="kf-pill is-accent">
                        {maskProjectLabel(issue.projectName, privacyMasked, false, idx + 1)}
                      </span>
                      <span className={`kf-pill ${issue.state === "open" ? "is-good" : ""}`}>
                        {issue.state === "open" ? "开放" : "已关闭"}
                      </span>
                      {issue.labels.map((lb) => (
                        <span key={lb.name} className="kf-pill">
                          {lb.name}
                        </span>
                      ))}
                      {issue.milestone && <span className="kf-pill">{issue.milestone}</span>}
                      <span>{issue.commentsCount} 评论</span>
                    </div>
                  </div>
                  <span className="ks-mono" style={{ fontSize: 12, color: "var(--ks-muted)", flexShrink: 0 }}>
                    {formatRelativeTime(issue.updatedAt)}
                  </span>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {tab === "releases" && (
        <section className="kf-card">
          {releases.length === 0 ? (
            <div className="kf-empty">暂无版本发布记录。</div>
          ) : (
            <div className="kf-list">
              {releases.map((rel, idx) => (
                <div
                  key={`${rel.projectId}-${rel.tagName}`}
                  className="kf-row-item is-clickable"
                  onClick={() => void flowApi.openExternal(rel.htmlUrl)}
                >
                  <div className="kf-row-main">
                    <div className="kf-row-title">
                      <Tag size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                      {maskProjectLabel(rel.projectName, privacyMasked, false, idx + 1)} · {rel.tagName}
                    </div>
                    <div className="kf-row-sub">
                      <span>{rel.name}</span>
                      <span className="ks-mono">{formatRelativeTime(rel.publishedAt)}</span>
                    </div>
                  </div>
                  <ExternalLink size={14} style={{ color: "var(--ks-muted)" }} />
                </div>
              ))}
            </div>
          )}
        </section>
      )}
    </div>
  );
}
