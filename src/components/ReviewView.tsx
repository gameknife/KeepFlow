import { useEffect, useState } from "react";
import {
  ArrowUpRight,
  BookOpen,
  Copy,
  Image as ImageIcon,
  Plus,
  Trash2,
} from "lucide-react";
import {
  computeTokenStats,
  flowApi,
  formatPercent,
  formatRelativeTime,
  formatTokens,
  formatTokenTooltip,
  maskProjectLabel,
  maskText,
} from "../api";
import type { DevNoteRecord, HeatmapDay, ProjectCardView, ReviewReport } from "../types";
import { HeatmapCard } from "./HeatmapCard";

interface Props {
  projects: ProjectCardView[];
  heatmap: HeatmapDay[];
  privacyMasked: boolean;
  refreshToken: number;
  onOpenProject: (projectId: string) => void;
  onOpenSession: (sessionId: string) => void;
  onOpenNoteEditor: (projectId?: string, note?: DevNoteRecord) => void;
  onConvertNoteToIssue: (note: DevNoteRecord) => void;
  onRefreshAll: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}

export function ReviewView({
  projects,
  heatmap,
  privacyMasked,
  refreshToken,
  onOpenProject,
  onOpenSession,
  onOpenNoteEditor,
  onConvertNoteToIssue,
  onRefreshAll,
  onToast,
}: Props) {
  const [rangeDays, setRangeDays] = useState<number>(30);
  const [report, setReport] = useState<ReviewReport | null>(null);
  const [posterTheme, setPosterTheme] = useState<"light" | "dark">("light");
  const [exporting, setExporting] = useState(false);

  useEffect(() => {
    let alive = true;
    flowApi
      .getReviewReport(rangeDays)
      .then((r) => {
        if (alive) setReport(r);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [rangeDays, refreshToken]);

  const handleCopyMarkdown = async () => {
    if (!report) return;
    try {
      await navigator.clipboard.writeText(report.markdownSummary);
      onToast("已复制 Markdown 盘点报告到剪贴板");
    } catch {
      onToast("复制失败", true);
    }
  };

  const handleExportPoster = async () => {
    if (!report) return;
    setExporting(true);
    try {
      const canvas = document.createElement("canvas");
      canvas.width = 1080;
      canvas.height = 1440;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("Canvas 初始化失败");

      const isDark = posterTheme === "dark";
      const bg = isDark ? "#1a1612" : "#f4efe5";
      const cardBg = isDark ? "#241f19" : "#fcf9f3";
      const plateBg = isDark ? "#2f281f" : "#eee2cf";
      const ink = isDark ? "#efe8dc" : "#2b241b";
      const muted = isDark ? "#a99f90" : "#6b6152";
      const accent = isDark ? "#dcb98c" : "#8a5526";
      const border = isDark ? "rgba(236,222,200,0.14)" : "rgba(84,64,36,0.14)";

      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, 1080, 1440);

      // Subtle paper plate top band
      ctx.fillStyle = plateBg;
      roundRect(ctx, 64, 68, 952, 290, 28);
      ctx.fill();

      ctx.fillStyle = accent;
      ctx.font = '600 26px "Segoe UI Variable", "Microsoft YaHei UI", sans-serif';
      ctx.fillText("知脉 · KEEPFLOW  研发手记", 112, 132);

      ctx.fillStyle = ink;
      ctx.font = '600 58px "Keep Serif", "Noto Serif SC", "Songti SC", serif';
      ctx.fillText(`近 ${report.rangeDays} 日工程盘点`, 112, 224);

      ctx.fillStyle = muted;
      ctx.font = '400 26px ui-monospace, Consolas, monospace';
      ctx.fillText(`${report.fromDate}  —  ${report.toDate}`, 112, 286);

      // 4 Stat Cards
      const stats = [
        { label: "Git 提交", val: String(report.totalCommits) },
        { label: "AI 协作会话", val: String(report.totalSessions) },
        { label: "合并 PR", val: String(report.totalMergedPrs) },
        { label: "关闭 Issue", val: String(report.totalClosedIssues) },
      ];
      stats.forEach((st, i) => {
        const col = i % 2;
        const row = Math.floor(i / 2);
        const x = 64 + col * 488;
        const y = 398 + row * 170;
        ctx.fillStyle = cardBg;
        roundRect(ctx, x, y, 464, 146, 22);
        ctx.fill();
        ctx.strokeStyle = border;
        ctx.lineWidth = 2;
        ctx.stroke();

        ctx.fillStyle = muted;
        ctx.font = '500 24px "Segoe UI Variable", "Microsoft YaHei UI", sans-serif';
        ctx.fillText(st.label, x + 36, y + 52);

        ctx.fillStyle = ink;
        ctx.font = '700 54px "Segoe UI Variable", sans-serif';
        ctx.fillText(st.val, x + 36, y + 116);
      });

      // AI Source breakdown card
      ctx.fillStyle = cardBg;
      roundRect(ctx, 64, 756, 952, 148, 22);
      ctx.fill();
      ctx.strokeStyle = border;
      ctx.stroke();

      ctx.fillStyle = muted;
      ctx.font = '500 24px "Segoe UI Variable", "Microsoft YaHei UI", sans-serif';
      ctx.fillText("三端 AI 结对分布", 104, 808);

      const cl = report.sessionsBySource["claude"] ?? 0;
      const cx = report.sessionsBySource["codex"] ?? 0;
      const ag = report.sessionsBySource["antigravity"] ?? 0;
      ctx.font = '600 30px "Segoe UI Variable", sans-serif';
      ctx.fillStyle = isDark ? "#e4a182" : "#b8633e";
      ctx.fillText(`Claude Code  ${cl}`, 104, 868);
      ctx.fillStyle = isDark ? "#8ec9b4" : "#2f6b57";
      ctx.fillText(`Codex  ${cx}`, 424, 868);
      ctx.fillStyle = isDark ? "#a6b8e8" : "#46609c";
      ctx.fillText(`Antigravity  ${ag}`, 690, 868);

      // Top Projects card
      ctx.fillStyle = cardBg;
      roundRect(ctx, 64, 932, 952, 396, 22);
      ctx.fill();
      ctx.strokeStyle = border;
      ctx.stroke();

      ctx.fillStyle = muted;
      ctx.font = '500 24px "Segoe UI Variable", "Microsoft YaHei UI", sans-serif';
      ctx.fillText("核心投入项目", 104, 984);

      const top = report.projectEfforts.slice(0, 5);
      const maxScore = Math.max(1, ...top.map((r) => r.commits + r.sessions * 2));
      top.forEach((row, i) => {
        const y = 1042 + i * 54;
        const label = privacyMasked ? `研发项目 #${i + 1}` : row.projectName;
        ctx.fillStyle = ink;
        ctx.font = '600 25px "Segoe UI Variable", "Microsoft YaHei UI", sans-serif';
        ctx.fillText(label.slice(0, 22), 104, y);

        const barW = Math.max(24, ((row.commits + row.sessions * 2) / maxScore) * 380);
        ctx.fillStyle = accent;
        roundRect(ctx, 430, y - 20, barW, 20, 10);
        ctx.fill();

        ctx.fillStyle = muted;
        ctx.font = '500 21px ui-monospace, Consolas, monospace';
        ctx.fillText(`${row.commits}c · ${row.sessions}ai`, 830, y - 2);
      });

      // Footer
      ctx.fillStyle = muted;
      ctx.font = '400 22px "Keep Serif", "Noto Serif SC", serif';
      ctx.fillText("通代码之脉 · 续思维之流  |  知系 · Keep Suite", 104, 1384);

      const dataUrl = canvas.toDataURL("image/png");
      const filename = `KeepFlow-review-${report.toDate}-${posterTheme}.png`;
      const savedPath = await flowApi.savePosterPng(filename, dataUrl);
      onToast(`研发手记海报已保存至 ${savedPath}`);
    } catch (e) {
      onToast(`导出海报失败: ${String(e)}`, true);
    } finally {
      setExporting(false);
    }
  };

  const maxEffort = Math.max(
    1,
    ...(report?.projectEfforts.map((r) => r.commits + r.sessions * 2) ?? [1]),
  );

  return (
    <div className="flow-container">
      <header className="flow-hero">
        <div>
          <h1 className="flow-serif-title">研发盘点与手记</h1>
          <p className="flow-subtitle">
            按阶段回顾各项目投入占比、人机协作分布与工程思考，一键导出周报或纸本手记海报
          </p>
        </div>
        <div className="flow-actions">
          <div className="kf-segmented">
            {[
              [7, "近 7 日"],
              [30, "近 30 日"],
              [90, "近 90 日"],
              [365, "全年"],
            ].map(([d, label]) => (
              <button
                key={d}
                type="button"
                className={`kf-seg-btn ${rangeDays === d ? "is-active" : ""}`}
                onClick={() => setRangeDays(Number(d))}
              >
                {label}
              </button>
            ))}
          </div>
          <button type="button" className="kf-btn" onClick={() => void handleCopyMarkdown()}>
            <Copy size={14} /> 复制周报 MD
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={exporting || !report}
            onClick={() => void handleExportPoster()}
          >
            <ImageIcon size={14} /> {exporting ? "绘制中…" : "导出手记海报"}
          </button>
        </div>
      </header>

      {report && (
        <>
          <section className="kf-kpi-grid">
            <div className="kf-kpi-card">
              <div className="kf-kpi-label">阶段 Git 提交</div>
              <div className="kf-kpi-val ks-tnum">{report.totalCommits}</div>
              <div className="kf-kpi-foot ks-mono">
                {report.fromDate} ~ {report.toDate}
              </div>
            </div>
            <div className="kf-kpi-card">
              <div className="kf-kpi-label">AI 协作总场次</div>
              <div className="kf-kpi-val ks-tnum">{report.totalSessions}</div>
              <div className="kf-kpi-foot">
                <span className="kf-pill is-claude">Claude {report.sessionsBySource["claude"] ?? 0}</span>
                <span className="kf-pill is-codex">Codex {report.sessionsBySource["codex"] ?? 0}</span>
                <span className="kf-pill is-ag">AGY {report.sessionsBySource["antigravity"] ?? 0}</span>
              </div>
            </div>
            <div className="kf-kpi-card">
              <div className="kf-kpi-label">协作交付</div>
              <div className="kf-kpi-val ks-tnum">
                {report.totalMergedPrs}
                <span style={{ fontSize: 14, fontWeight: 500, color: "var(--ks-muted)", marginLeft: 6 }}>
                  PR 合并 · {report.totalClosedIssues} Issue 关闭
                </span>
              </div>
              <div className="kf-kpi-foot">基于已同步的 GitHub 缓存统计</div>
            </div>
            {(() => {
              const rTok = computeTokenStats(
                report.totalTokenInput,
                report.totalTokenCacheRead,
                report.totalTokenCacheWrite,
                report.totalTokenOutput,
              );
              return (
                <div className="kf-kpi-card" title={rTok.total > 0 ? formatTokenTooltip(rTok) : undefined}>
                  <div className="kf-kpi-label">
                    <span>记录 Token 用量</span>
                    {rTok.cacheHitRate !== null && (
                      <span className="kf-pill is-good ks-mono">
                        命中 {formatPercent(rTok.cacheHitRate)}
                      </span>
                    )}
                  </div>
                  <div className="kf-kpi-val ks-tnum">{formatTokens(report.totalTokens)}</div>
                  <div className="kf-kpi-foot">
                    {rTok.total > 0 && (
                      <span className="ks-mono">净耗 {formatTokens(rTok.uncachedTotal)} ·</span>
                    )}
                    海报：
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      style={{ height: 22, padding: "0 6px" }}
                      onClick={() => setPosterTheme((t) => (t === "light" ? "dark" : "light"))}
                    >
                      {posterTheme === "light" ? "纸本浅色" : "暖夜深色"}
                    </button>
                  </div>
                </div>
              );
            })()}
          </section>

          {/* 年度热力图从今日页移到这里：它是回顾用的，不是每天打开要先看的 */}
          {heatmap.length > 0 && (
            <HeatmapCard
              days={heatmap}
              privacyMasked={privacyMasked}
              onSelectProject={onOpenProject}
              onSelectSession={onOpenSession}
            />
          )}

          <section className="kf-two-col">
            <div className="kf-card">
              <div className="kf-card-head">
                <div>
                  <h3 className="kf-card-title">项目投入分布</h3>
                  <p className="kf-card-sub">综合提交与 AI 会话权重排序</p>
                </div>
              </div>
              {report.projectEfforts.length === 0 ? (
                <div className="kf-empty">该时间窗口内暂无活跃项目记录。</div>
              ) : (
                <div className="kf-list">
                  {report.projectEfforts.map((row, idx) => {
                    const pct = Math.max(
                      6,
                      Math.round(((row.commits + row.sessions * 2) / maxEffort) * 100),
                    );
                    return (
                      <div key={row.projectId} className="kf-row-item" style={{ flexDirection: "column", gap: 7 }}>
                        <div style={{ display: "flex", justifyContent: "space-between", width: "100%", alignItems: "center" }}>
                          <span style={{ fontWeight: 600, fontSize: 14 }}>
                            {maskProjectLabel(row.projectName, privacyMasked, false, idx + 1)}
                          </span>
                          <span className="ks-mono" style={{ fontSize: 12, color: "var(--ks-muted)" }}>
                            {row.commits} 提交 · {row.sessions} 会话
                            {row.mergedPrs > 0 ? ` · ${row.mergedPrs} PR` : ""}
                          </span>
                        </div>
                        <div className="kf-progress-track" style={{ width: "100%" }}>
                          <div className="kf-progress-fill" style={{ width: `${pct}%` }} />
                        </div>
                        <div className="kf-row-sub">
                          <span className="kf-pill">{row.groupName}</span>
                          {row.claudeSessions > 0 && <span className="kf-pill is-claude">Claude {row.claudeSessions}</span>}
                          {row.codexSessions > 0 && <span className="kf-pill is-codex">Codex {row.codexSessions}</span>}
                          {row.antigravitySessions > 0 && <span className="kf-pill is-ag">AGY {row.antigravitySessions}</span>}
                          {row.tokens > 0 && (() => {
                            const pt = computeTokenStats(
                              row.tokenInput,
                              row.tokenCacheRead,
                              row.tokenCacheWrite,
                              row.tokenOutput,
                            );
                            return (
                              <span className="ks-mono" title={formatTokenTooltip(pt)}>
                                {formatTokens(pt.total)} tok
                                {pt.cacheHitRate !== null
                                  ? ` · 净 ${formatTokens(pt.uncachedTotal)} · 命中 ${formatPercent(pt.cacheHitRate)}`
                                  : ""}
                              </span>
                            );
                          })()}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            <div className="kf-card">
              <div className="kf-card-head">
                <div>
                  <h3 className="kf-card-title">
                    <BookOpen size={15} />
                    研发手记与灵感库
                  </h3>
                  <p className="kf-card-sub">随手记下的灵感可一键升格为 GitHub Issue</p>
                </div>
                <button
                  type="button"
                  className="kf-btn is-sm is-primary"
                  onClick={() => onOpenNoteEditor(undefined, undefined)}
                >
                  <Plus size={13} /> 记一条
                </button>
              </div>
              {report.notes.length === 0 ? (
                <div className="kf-empty">还没有写下研发手记。记录一条架构思考或下一步灵感吧。</div>
              ) : (
                <div className="kf-list">
                  {report.notes.map((n, idx) => {
                    const hasGh = projects.some(
                      (p) => p.project.id === n.projectId && Boolean(p.project.githubRepo),
                    );
                    return (
                      <div key={n.id} className="kf-row-item">
                        <div className="kf-row-main">
                          <div className="kf-row-title">{n.title}</div>
                          <div style={{ fontSize: 13, color: "var(--ks-text-2)", whiteSpace: "pre-wrap" }}>
                            {maskText(n.content, privacyMasked, "手记正文已脱敏")}
                          </div>
                          <div className="kf-row-sub">
                            <span className="kf-pill is-accent">{n.kind}</span>
                            {n.projectName && (
                              <span className="kf-pill">
                                {maskProjectLabel(n.projectName, privacyMasked, false, idx + 1)}
                              </span>
                            )}
                            <span>{formatRelativeTime(n.updatedAt)}</span>
                            {n.linkedIssueUrl && (
                              <button
                                type="button"
                                className="kf-btn is-ghost is-sm"
                                style={{ height: 22, padding: "0 6px" }}
                                onClick={() => void flowApi.openExternal(n.linkedIssueUrl!)}
                              >
                                已关联 Issue <ArrowUpRight size={11} />
                              </button>
                            )}
                          </div>
                        </div>
                        <div style={{ display: "flex", gap: 4 }}>
                          {hasGh && !n.linkedIssueUrl && (
                            <button
                              type="button"
                              className="kf-btn is-sm"
                              title="转为 GitHub Issue"
                              onClick={() => onConvertNoteToIssue(n)}
                            >
                              转 Issue
                            </button>
                          )}
                          <button
                            type="button"
                            className="kf-btn is-ghost is-sm"
                            title="删除"
                            onClick={async () => {
                              await flowApi.deleteDevNote(n.id);
                              onRefreshAll();
                            }}
                          >
                            <Trash2 size={13} />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </section>
        </>
      )}
    </div>
  );
}

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}
