import { useState } from "react";
import { maskText, SOURCE_META } from "../api";
import type { ChronicleDayPoint, ProjectChronicle } from "../types";
import { formatLinesCompact } from "../utils/chroniclePoster";

interface CurveProps {
  chronicle: ProjectChronicle;
}

export function EvolutionCurveChart({ chronicle }: CurveProps) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const series = chronicle.dailySeries;

  if (series.length === 0) {
    return <div className="kf-empty">该范围内暂无按日演进记录。</div>;
  }

  const W = 760;
  const H = 228;
  const padL = 12;
  const padR = 12;
  const padT = 18;
  const padB = 28;
  const chartW = W - padL - padR;
  const chartH = H - padT - padB;

  const n = series.length;
  const slotW = chartW / Math.max(1, n);
  const barW = Math.max(5, Math.min(26, slotW * 0.56));
  const maxSess = Math.max(
    1,
    ...series.map((d) => d.claudeSessions + d.codexSessions + d.antigravitySessions),
  );
  const maxCum = Math.max(1, ...series.map((d) => d.cumulativeAdditions));

  const pts = series.map((d, i) => ({
    x: padL + (n === 1 ? chartW / 2 : (chartW * i) / (n - 1)),
    y: padT + chartH - (d.cumulativeAdditions / maxCum) * (chartH * 0.88),
  }));

  const linePath = pts
    .map((pt, i) => `${i === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(" ");
  const areaPath =
    pts.length >= 2
      ? `${linePath} L${pts[pts.length - 1].x.toFixed(1)},${(padT + chartH).toFixed(1)} L${pts[0].x.toFixed(1)},${(padT + chartH).toFixed(1)} Z`
      : "";

  const hovered: ChronicleDayPoint | null = hoverIdx !== null ? series[hoverIdx] ?? null : null;

  const tickIndices =
    n <= 5
      ? series.map((_, i) => i)
      : Array.from(new Set([0, Math.floor((n - 1) / 3), Math.floor(((n - 1) * 2) / 3), n - 1]));

  return (
    <div className="kf-chr-chart-wrap">
      <div className="kf-chr-chart-head">
        <div className="kf-chr-legend">
          <span className="kf-pill is-claude">Claude</span>
          <span className="kf-pill is-codex">Codex</span>
          <span className="kf-pill is-ag">AGY</span>
          <span className="kf-chr-legend-line">
            <i /> 累计新增代码 (+{formatLinesCompact(chronicle.totalAdditions)})
          </span>
        </div>
        <div className="kf-chr-hover-readout ks-mono">
          {hovered ? (
            <>
              <strong>Day {hovered.dayIndex}</strong> · {hovered.date} · {hovered.commits} 提交 · +
              {hovered.additions.toLocaleString()} / −{hovered.deletions.toLocaleString()} · AI{" "}
              {hovered.claudeSessions + hovered.codexSessions + hovered.antigravitySessions} 场
            </>
          ) : (
            <span>悬停柱条查看每日代码与多 Agent 明细</span>
          )}
        </div>
      </div>

      <svg
        className="kf-chr-svg"
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label="项目代码累计增长与三端 AI 协作柱状图"
        onMouseLeave={() => setHoverIdx(null)}
      >
        <defs>
          <linearGradient id="kfChrArea" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="var(--ks-accent)" stopOpacity="0.22" />
            <stop offset="100%" stopColor="var(--ks-accent)" stopOpacity="0.01" />
          </linearGradient>
        </defs>

        {[0, 1, 2, 3].map((i) => {
          const gy = padT + (chartH / 3) * i;
          return (
            <line
              key={i}
              x1={padL}
              x2={padL + chartW}
              y1={gy}
              y2={gy}
              stroke="var(--ks-hairline)"
              strokeWidth="1"
            />
          );
        })}

        {series.map((d, idx) => {
          const cx = padL + slotW * idx + slotW / 2;
          const bx = cx - barW / 2;
          let curY = padT + chartH;
          const stacks: Array<[number, string, string]> = [
            [d.claudeSessions, "var(--kf-claude)", "cl"],
            [d.codexSessions, "var(--kf-codex)", "cx"],
            [d.antigravitySessions, "var(--kf-ag)", "ag"],
          ];
          return (
            <g
              key={d.date}
              className="kf-chr-bar-col"
              onMouseEnter={() => setHoverIdx(idx)}
            >
              {d.parallelAgentCount >= 2 && (
                <rect
                  x={padL + slotW * idx + 1}
                  y={padT}
                  width={Math.max(2, slotW - 2)}
                  height={chartH}
                  fill="var(--ks-accent-soft)"
                  opacity={hoverIdx === idx ? 0.9 : 0.45}
                  rx={3}
                />
              )}
              {hoverIdx === idx && (
                <rect
                  x={padL + slotW * idx}
                  y={padT}
                  width={slotW}
                  height={chartH}
                  fill="var(--ks-surface-hover)"
                  opacity={0.4}
                />
              )}
              {stacks.map(([cnt, color, k]) => {
                if (cnt <= 0) return null;
                const sh = Math.max(4, (cnt / maxSess) * (chartH * 0.62));
                const ry = curY - sh;
                curY = ry;
                return (
                  <rect
                    key={k}
                    x={bx}
                    y={ry}
                    width={barW}
                    height={Math.max(2, sh - 1.5)}
                    rx={3}
                    fill={color}
                    opacity={hoverIdx === null || hoverIdx === idx ? 0.92 : 0.55}
                  />
                );
              })}
              {/* Invisible hit target across full column */}
              <rect
                x={padL + slotW * idx}
                y={padT}
                width={slotW}
                height={chartH}
                fill="transparent"
              />
            </g>
          );
        })}

        {areaPath && <path d={areaPath} fill="url(#kfChrArea)" pointerEvents="none" />}
        {linePath && (
          <path
            d={linePath}
            fill="none"
            stroke="var(--ks-accent)"
            strokeWidth="2.4"
            strokeLinejoin="round"
            pointerEvents="none"
          />
        )}
        {hoverIdx !== null && pts[hoverIdx] && (
          <circle
            cx={pts[hoverIdx].x}
            cy={pts[hoverIdx].y}
            r={4.5}
            fill="var(--ks-accent)"
            stroke="var(--ks-surface)"
            strokeWidth={2}
            pointerEvents="none"
          />
        )}

        {tickIndices.map((ti) => {
          const d = series[ti];
          const tx = padL + (n === 1 ? chartW / 2 : (chartW * ti) / (n - 1));
          const anchor = ti === 0 ? "start" : ti === n - 1 ? "end" : "middle";
          return (
            <text
              key={d.date}
              x={tx}
              y={H - 7}
              textAnchor={anchor}
              fill="var(--ks-muted)"
              fontSize="11"
              fontFamily="var(--ks-font-mono)"
            >
              D{d.dayIndex} {d.date.slice(5)}
            </text>
          );
        })}
      </svg>
    </div>
  );
}

interface SwimlaneProps {
  chronicle: ProjectChronicle;
  privacyMasked: boolean;
  onOpenSession: (sessionId: string) => void;
}

export function MultiAgentSwimlane({
  chronicle,
  privacyMasked,
  onOpenSession,
}: SwimlaneProps) {
  const spanDays = Math.max(1, chronicle.totalSpanDays);
  const lanes = [
    { key: "claude", label: "Claude Code", cls: "is-claude" },
    { key: "codex", label: "Codex", cls: "is-codex" },
    { key: "antigravity", label: "Antigravity", cls: "is-ag" },
  ];

  if (chronicle.swimlane.length === 0) {
    return <div className="kf-empty">该范围内暂无 AI 会话记录。</div>;
  }

  return (
    <div className="kf-swim-wrap">
      <div className="kf-swim-meta">
        <span>点击任意会话胶囊可直达完整人机对话回放</span>
        {chronicle.parallelDays > 0 && (
          <span className="kf-pill is-accent ks-mono">
            高亮背景 = 多 Agent 并行日（共 {chronicle.parallelDays} 天 · 峰值 {chronicle.peakConcurrency} 路并发）
          </span>
        )}
      </div>

      <div className="kf-swim-board">
        {/* Parallel day background highlight bands */}
        <div className="kf-swim-bands" aria-hidden="true">
          {chronicle.dailySeries.map((d) =>
            d.parallelAgentCount >= 2 ? (
              <div
                key={d.date}
                className={`kf-swim-band ${d.parallelAgentCount >= 3 ? "is-tri" : ""}`}
                style={{
                  left: `${((d.dayIndex - 1) / spanDays) * 100}%`,
                  width: `${Math.max(2, (1 / spanDays) * 100)}%`,
                }}
                title={`Day ${d.dayIndex} (${d.date})：${d.parallelAgentCount} 个 Agent 并行推进`}
              />
            ) : null,
          )}
        </div>

        {lanes.map((lane) => {
          const blocks = chronicle.swimlane.filter((b) => b.source === lane.key);
          const count = chronicle.sessionsBySource[lane.key] ?? 0;
          return (
            <div key={lane.key} className="kf-swim-row">
              <div className="kf-swim-label">
                <span className={`kf-pill ${lane.cls}`}>{lane.label}</span>
                <span className="kf-swim-cnt ks-mono">{count}</span>
              </div>
              <div className="kf-swim-track">
                {blocks.length === 0 ? (
                  <span className="kf-swim-empty-hint">未参与</span>
                ) : (
                  blocks.map((blk) => {
                    const leftPct =
                      spanDays <= 1
                        ? 50
                        : Math.min(96, Math.max(2, ((blk.dayIndex - 0.5) / spanDays) * 100));
                    const wPx = Math.max(10, Math.min(32, 8 + blk.turnCount * 2.5));
                    const tip = [
                      `${SOURCE_META[blk.source]?.label ?? blk.source} · Day ${blk.dayIndex} (${blk.dayKey})`,
                      maskText(blk.title, privacyMasked, "AI 协作会话"),
                      `${blk.turnCount} 轮对话${blk.linkedCommitCount > 0 ? ` · 关联 ${blk.linkedCommitCount} 提交 (+${blk.linkedAdditions})` : ""}`,
                    ].join("\n");
                    return (
                      <button
                        key={blk.sessionId}
                        type="button"
                        className={`kf-swim-pill ${lane.cls} ${blk.linkedCommitCount > 0 ? "has-commit" : ""}`}
                        style={{ left: `${leftPct}%`, width: `${wPx}px` }}
                        title={tip}
                        onClick={() => onOpenSession(blk.sessionId)}
                      />
                    );
                  })
                )}
              </div>
            </div>
          );
        })}

        <div className="kf-swim-axis ks-mono">
          <span>
            Day 1 · {chronicle.firstDate.slice(5)}
          </span>
          {chronicle.totalSpanDays > 2 && (
            <span>
              Day {Math.ceil(chronicle.totalSpanDays / 2)}
            </span>
          )}
          <span>
            Day {chronicle.totalSpanDays} · {chronicle.lastDate.slice(5)}
          </span>
        </div>
      </div>
    </div>
  );
}
