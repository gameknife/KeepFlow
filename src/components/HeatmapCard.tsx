import { useMemo, useState } from "react";
import { CalendarDays, GitCommitHorizontal, MessageSquareText, X } from "lucide-react";
import { flowApi, formatShortDateTime, maskProjectLabel, maskText, SOURCE_META } from "../api";
import type { HeatmapDay, TimelineEvent } from "../types";

type HeatMetric = "total" | "commits" | "sessions" | "closed";

interface Props {
  days: HeatmapDay[];
  privacyMasked: boolean;
  onSelectProject?: (projectId: string) => void;
  onSelectSession?: (sessionId: string) => void;
}

export function HeatmapCard({
  days,
  privacyMasked,
  onSelectProject,
  onSelectSession,
}: Props) {
  const [metric, setMetric] = useState<HeatMetric>("total");
  const [selectedDay, setSelectedDay] = useState<string | null>(null);
  const [dayEvents, setDayEvents] = useState<TimelineEvent[]>([]);
  const [loadingDay, setLoadingDay] = useState(false);

  const valueOf = (d: HeatmapDay): number => {
    switch (metric) {
      case "commits":
        return d.commits;
      case "sessions":
        return d.sessions;
      case "closed":
        return d.closedItems;
      default:
        return d.totalScore;
    }
  };

  const { maxVal, activeDays, streak } = useMemo(() => {
    let maxV = 0;
    let act = 0;
    let cur = 0;
    let best = 0;
    for (const d of days) {
      const v = valueOf(d);
      if (v > maxV) maxV = v;
      if (v > 0) {
        act += 1;
        cur += 1;
        if (cur > best) best = cur;
      } else {
        cur = 0;
      }
    }
    return { maxVal: maxV, activeDays: act, streak: best };
  }, [days, metric]);

  const levelFor = (v: number): number => {
    if (v <= 0 || maxVal <= 0) return 0;
    const ratio = v / maxVal;
    if (ratio <= 0.25) return 1;
    if (ratio <= 0.5) return 2;
    if (ratio <= 0.78) return 3;
    return 4;
  };

  const handleClickDay = async (day: HeatmapDay) => {
    if (selectedDay === day.date) {
      setSelectedDay(null);
      setDayEvents([]);
      return;
    }
    setSelectedDay(day.date);
    setLoadingDay(true);
    try {
      const evs = await flowApi.listDayEvents(day.date);
      setDayEvents(evs);
    } catch {
      setDayEvents([]);
    } finally {
      setLoadingDay(false);
    }
  };

  return (
    <section className="kf-card">
      <div className="kf-card-head">
        <div>
          <h3 className="kf-card-title">
            <CalendarDays size={16} />
            年度研发热力图
          </h3>
          <p className="kf-card-sub ks-tnum">
            近 52 周活跃 {activeDays} 天 · 最长连续 {streak} 天 · 点击任意日期回看当日脉络
          </p>
        </div>
        <div className="kf-segmented" role="tablist" aria-label="热力图指标">
          {(
            [
              ["total", "综合"],
              ["commits", "Git 提交"],
              ["sessions", "AI 会话"],
              ["closed", "关闭协作"],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              className={`kf-seg-btn ${metric === id ? "is-active" : ""}`}
              onClick={() => setMetric(id)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      <div className="kf-heat-scroll">
        <div className="kf-heat-grid">
          {days.map((d) => {
            const v = valueOf(d);
            const lvl = levelFor(v);
            const tip = `${d.date} · 提交 ${d.commits} · AI 会话 ${d.sessions} · 关闭协作 ${d.closedItems}`;
            return (
              <button
                key={d.date}
                type="button"
                title={tip}
                aria-label={tip}
                className={`kf-heat-cell ${lvl > 0 ? `lvl-${lvl}` : ""} ${
                  selectedDay === d.date ? "is-selected" : ""
                }`}
                onClick={() => void handleClickDay(d)}
              />
            );
          })}
        </div>
      </div>

      <div className="kf-heat-legend">
        <span>{days[0]?.date ?? ""} ~ {days[days.length - 1]?.date ?? ""}</span>
        <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          少
          <span className="kf-heat-cell" style={{ cursor: "default" }} />
          <span className="kf-heat-cell lvl-1" style={{ cursor: "default" }} />
          <span className="kf-heat-cell lvl-2" style={{ cursor: "default" }} />
          <span className="kf-heat-cell lvl-3" style={{ cursor: "default" }} />
          <span className="kf-heat-cell lvl-4" style={{ cursor: "default" }} />
          多
        </span>
      </div>

      {selectedDay && (
        <div
          style={{
            marginTop: 14,
            paddingTop: 14,
            borderTop: "1px solid var(--ks-hairline)",
          }}
        >
          <div className="kf-card-head" style={{ marginBottom: 10 }}>
            <span style={{ fontSize: 13, fontWeight: 600 }}>
              {selectedDay} 当日研发记录（{dayEvents.length} 项）
            </span>
            <button
              type="button"
              className="kf-btn is-ghost is-sm"
              onClick={() => {
                setSelectedDay(null);
                setDayEvents([]);
              }}
            >
              <X size={13} /> 收起
            </button>
          </div>

          {loadingDay ? (
            <div className="kf-card-sub">正在读取当日记录…</div>
          ) : dayEvents.length === 0 ? (
            <div className="kf-card-sub">该日期暂无缓存的提交或 AI 会话记录。</div>
          ) : (
            <div className="kf-list">
              {dayEvents.map((ev, idx) => {
                const sm = SOURCE_META[ev.source ?? "git"] ?? SOURCE_META.git;
                return (
                  <div
                    key={ev.id}
                    className="kf-row-item is-clickable"
                    onClick={() => {
                      if (ev.kind === "session" && onSelectSession) {
                        onSelectSession(ev.refId);
                      } else if (ev.projectId && onSelectProject) {
                        onSelectProject(ev.projectId);
                      }
                    }}
                  >
                    <div className="kf-row-main">
                      <div className="kf-row-title">
                        {ev.kind === "session" ? (
                          <MessageSquareText size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                        ) : (
                          <GitCommitHorizontal size={13} style={{ marginRight: 6, verticalAlign: -2 }} />
                        )}
                        {maskText(ev.title, privacyMasked, `${sm.short} 协作记录 #${idx + 1}`)}
                      </div>
                      <div className="kf-row-sub">
                        <span className={`kf-pill ${sm.className}`}>{sm.short}</span>
                        {ev.projectName && (
                          <span>{maskProjectLabel(ev.projectName, privacyMasked, false, idx + 1)}</span>
                        )}
                        <span className="ks-mono">{ev.subtitle}</span>
                      </div>
                    </div>
                    <span className="ks-mono" style={{ fontSize: 11.5, color: "var(--ks-muted)" }}>
                      {formatShortDateTime(ev.timestamp)}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
