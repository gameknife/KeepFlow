import {
  AlertCircle,
  FolderGit2,
  GitCommitHorizontal,
  GitPullRequest,
  Plus,
  RefreshCw,
  Sparkles,
} from "lucide-react";
import { chineseDateLabel } from "@keep-suite/ui";
import {
  formatRelativeTime,
  maskProjectLabel,
  maskText,
  SOURCE_META,
} from "../api";
import type { DashboardOverview } from "../types";
import { HeatmapCard } from "./HeatmapCard";

interface Props {
  data: DashboardOverview | null;
  scanning: boolean;
  privacyMasked: boolean;
  onScanAll: () => void;
  onOpenNewIssue: () => void;
  onOpenNewNote: () => void;
  onOpenProject: (projectId: string) => void;
  onOpenSession: (sessionId: string) => void;
  onGoCollab: () => void;
}

function MiniSparkline({ values }: { values: number[] }) {
  const max = Math.max(1, ...values);
  const w = 112;
  const h = 28;
  const pts = values
    .map((v, i) => {
      const x = values.length > 1 ? (i / (values.length - 1)) * w : w / 2;
      const y = h - 3 - (v / max) * (h - 6);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  return (
    <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} aria-hidden="true">
      <polyline
        fill="none"
        stroke="var(--ks-accent)"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        points={pts}
      />
    </svg>
  );
}

export function OverviewView({
  data,
  scanning,
  privacyMasked,
  onScanAll,
  onOpenNewIssue,
  onOpenNewNote,
  onOpenProject,
  onOpenSession,
  onGoCollab,
}: Props) {
  const todayLabel = chineseDateLabel(new Date());

  if (!data) {
    return (
      <div className="flow-container">
        <div className="kf-card kf-empty">正在载入知脉总览…</div>
      </div>
    );
  }

  const claude7 = data.sessionsBySource7d["claude"] ?? 0;
  const codex7 = data.sessionsBySource7d["codex"] ?? 0;
  const ag7 = data.sessionsBySource7d["antigravity"] ?? 0;

  return (
    <div className="flow-container">
      <header className="flow-hero">
        <div>
          <div className="flow-date-eyebrow">{todayLabel}</div>
          <h1 className="flow-serif-title">{data.greeting}</h1>
          <p className="flow-subtitle">{data.briefing}</p>
        </div>
        <div className="flow-actions">
          <button type="button" className="kf-btn" onClick={onOpenNewNote}>
            <Plus size={14} /> 记手记
          </button>
          <button type="button" className="kf-btn" onClick={onOpenNewIssue}>
            <GitPullRequest size={14} /> 发起 Issue
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={scanning}
            onClick={onScanAll}
          >
            <RefreshCw size={14} className={scanning ? "ks-spin" : ""} />
            {scanning ? "正在盘点…" : "立即盘点"}
          </button>
        </div>
      </header>

      <section className="kf-kpi-grid">
        <div className="kf-kpi-card">
          <div className="kf-kpi-label">
            <span>归集项目</span>
            <FolderGit2 size={15} />
          </div>
          <div className="kf-kpi-val ks-tnum">
            {data.activeProjects}
            <span style={{ fontSize: 14, fontWeight: 500, color: "var(--ks-muted)", marginLeft: 5 }}>
              / {data.totalProjects}
            </span>
          </div>
          <div className="kf-kpi-foot">
            {data.dirtyProjects > 0 ? (
              <span className="kf-pill is-warn">{data.dirtyProjects} 仓有未提交改动</span>
            ) : (
              <span className="kf-pill is-good">工作区整洁</span>
            )}
          </div>
        </div>

        <div className="kf-kpi-card">
          <div className="kf-kpi-label">
            <span>近 7 日 Git 提交</span>
            <GitCommitHorizontal size={15} />
          </div>
          <div style={{ display: "flex", alignItems: "flex-end", justifyContent: "space-between", gap: 8 }}>
            <div className="kf-kpi-val ks-tnum">{data.commits7d}</div>
            <MiniSparkline values={data.commitsSparkline7d} />
          </div>
          <div className="kf-kpi-foot">跨本地全部已扫描仓库统计</div>
        </div>

        <div className="kf-kpi-card">
          <div className="kf-kpi-label">
            <span>近 7 日 AI 协作</span>
            <Sparkles size={15} />
          </div>
          <div className="kf-kpi-val ks-tnum">{data.sessions7d}</div>
          <div className="kf-kpi-foot">
            <span className="kf-pill is-claude">Claude {claude7}</span>
            <span className="kf-pill is-codex">Codex {codex7}</span>
            <span className="kf-pill is-ag">AGY {ag7}</span>
          </div>
        </div>

        <div className="kf-kpi-card" style={{ cursor: "pointer" }} onClick={onGoCollab}>
          <div className="kf-kpi-label">
            <span>GitHub 协作待办</span>
            <GitPullRequest size={15} />
          </div>
          <div className="kf-kpi-val ks-tnum">
            {data.openPrs}
            <span style={{ fontSize: 13.5, fontWeight: 500, color: "var(--ks-muted)", marginLeft: 5 }}>
              PR · {data.openIssues} Issue
            </span>
          </div>
          <div className="kf-kpi-foot">
            {data.githubAuth.configured ? (
              <span className="kf-pill is-good">
                已连 @{privacyMasked ? "•••" : data.githubAuth.username ?? "GitHub"}
              </span>
            ) : (
              <span className="kf-pill">未配置 GitHub Token</span>
            )}
          </div>
        </div>
      </section>

      <HeatmapCard
        days={data.heatmap}
        privacyMasked={privacyMasked}
        onSelectProject={onOpenProject}
        onSelectSession={onOpenSession}
      />

      <section className="kf-two-col">
        <div className="kf-card">
          <div className="kf-card-head">
            <div>
              <h3 className="kf-card-title">
                <AlertCircle size={15} />
                需要关注
              </h3>
              <p className="kf-card-sub">脏工作区、挂起 PR 与长时间停滞项目的温和提醒</p>
            </div>
          </div>

          {data.attention.length === 0 ? (
            <div className="kf-empty" style={{ padding: "26px 12px" }}>
              <span>目前所有项目节奏稳定，没有待处理提醒。</span>
              {data.totalProjects === 0 && (
                <button type="button" className="kf-btn is-primary is-sm" onClick={onScanAll}>
                  立即扫描本地仓库与 AI 会话
                </button>
              )}
            </div>
          ) : (
            <div className="kf-list">
              {data.attention.map((item, idx) => (
                <div
                  key={item.id}
                  className="kf-row-item is-clickable"
                  onClick={() => onOpenProject(item.projectId)}
                >
                  <div className="kf-row-main">
                    <div className="kf-row-title">
                      {maskProjectLabel(item.projectName, privacyMasked, false, idx + 1)} · {item.title}
                    </div>
                    <div className="kf-row-sub">
                      <span>{maskText(item.detail, privacyMasked, "点击进入项目查看详情")}</span>
                    </div>
                  </div>
                  <span
                    className={`kf-pill ${
                      item.severity === "warn"
                        ? "is-warn"
                        : item.severity === "good"
                        ? "is-good"
                        : "is-accent"
                    }`}
                  >
                    {item.kind === "dirty_repo"
                      ? "未提交"
                      : item.kind === "ci_failed"
                      ? "CI 失败"
                      : item.kind === "open_pr"
                      ? "待合并"
                      : item.kind === "unpushed"
                      ? "待推送"
                      : "久未推进"}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="kf-card">
          <div className="kf-card-head">
            <div>
              <h3 className="kf-card-title">近期跨项目脉络</h3>
              <p className="kf-card-sub">Git 提交、三端 AI 协作与研发手记统一时间流</p>
            </div>
          </div>

          {data.recentEvents.length === 0 ? (
            <div className="kf-empty" style={{ padding: "26px 12px" }}>
              点击右上角「立即盘点」，自动归集本地仓库和 Claude / Codex / Antigravity 会话历史。
            </div>
          ) : (
            <div className="kf-list">
              {data.recentEvents.slice(0, 10).map((ev, idx) => {
                const sm = SOURCE_META[ev.source ?? "git"] ?? SOURCE_META.git;
                return (
                  <div
                    key={ev.id}
                    className="kf-row-item is-clickable"
                    onClick={() => {
                      if (ev.kind === "session") {
                        onOpenSession(ev.refId);
                      } else if (ev.projectId) {
                        onOpenProject(ev.projectId);
                      }
                    }}
                  >
                    <div className="kf-row-main">
                      <div className="kf-row-title">
                        {maskText(ev.title, privacyMasked, `${sm.short} 动态 #${idx + 1}`)}
                      </div>
                      <div className="kf-row-sub">
                        <span className={`kf-pill ${sm.className}`}>{sm.short}</span>
                        {ev.projectName && (
                          <span>{maskProjectLabel(ev.projectName, privacyMasked, false, idx + 1)}</span>
                        )}
                        <span className="ks-mono">{ev.subtitle}</span>
                      </div>
                    </div>
                    <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)", flexShrink: 0 }}>
                      {formatRelativeTime(ev.timestamp)}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
