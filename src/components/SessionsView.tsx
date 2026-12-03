import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Cloud, RefreshCw, Search } from "lucide-react";
import {
  computeTokenStats,
  flowApi,
  formatPercent,
  formatTokens,
  maskProjectLabel,
  maskText,
  parseTimestamp,
  plainTitle,
  SOURCE_META,
} from "../api";
import type { AiSessionSummary, ProjectCardView, SourceStatus } from "../types";
import { SessionDetailPanel } from "./SessionDetailPanel";

const LIST_LIMIT = 300;

const SOURCE_CHIPS: Array<[string, string]> = [
  ["all", "全部"],
  ["claude", "Claude"],
  ["codex", "Codex"],
  ["antigravity", "Antigravity"],
];

const WEEKDAY = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

// 离开会话页再回来时，仍然停在上次看的那一场
let lastSelectedId: string | null = null;
// Ctrl+K 信号已处理到哪一次；挂载时只响应新的按键
let handledFocusSignal = 0;

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function dayKey(ts: number): string {
  const d = new Date(ts);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

function dayLabel(ts: number): string {
  if (!ts) return "时间未知";
  const d = new Date(ts);
  const today = new Date();
  const startOfToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
  const startOfDay = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((startOfToday - startOfDay) / 86_400_000);
  if (diffDays === 0) return "今天";
  if (diffDays === 1) return "昨天";
  const base = `${d.getMonth() + 1} 月 ${d.getDate()} 日 ${WEEKDAY[d.getDay()]}`;
  return d.getFullYear() === today.getFullYear() ? base : `${d.getFullYear()} 年 ${base}`;
}

function clockTime(ts: number): string {
  if (!ts) return "";
  const d = new Date(ts);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

interface Props {
  projects: ProjectCardView[];
  aiSources: SourceStatus[];
  privacyMasked: boolean;
  refreshToken: number;
  /** 每按一次 Ctrl+K 加一，用来把焦点放进搜索框 */
  searchFocusSignal: number;
  onOpenProject: (projectId: string) => void;
  onCreateIssueFromSession: (projectId: string, title: string, body: string) => void;
  onRescanSessions: () => Promise<void>;
  onToast: (msg: string, isError?: boolean) => void;
}

export function SessionsView({
  projects,
  aiSources,
  privacyMasked,
  refreshToken,
  searchFocusSignal,
  onOpenProject,
  onCreateIssueFromSession,
  onRescanSessions,
  onToast,
}: Props) {
  const [query, setQuery] = useState("");
  const [source, setSource] = useState("all");
  const [projectId, setProjectId] = useState("all");
  const [deviceFilter, setDeviceFilter] = useState("all");
  const [sessions, setSessions] = useState<AiSessionSummary[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [rescanning, setRescanning] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(lastSelectedId);
  const searchRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    lastSelectedId = selectedId;
  }, [selectedId]);

  useEffect(() => {
    if (searchFocusSignal > handledFocusSignal) {
      handledFocusSignal = searchFocusSignal;
      searchRef.current?.focus();
      searchRef.current?.select();
    }
  }, [searchFocusSignal]);

  useEffect(() => {
    let alive = true;
    const timer = window.setTimeout(async () => {
      setLoading(true);
      try {
        const list = await flowApi.searchSessions({
          query: query.trim() || undefined,
          source: source === "all" ? undefined : source,
          projectId: projectId === "all" ? undefined : projectId,
          limit: LIST_LIMIT,
        });
        if (alive) setSessions(list);
      } catch {
        if (alive) setSessions([]);
      } finally {
        if (alive) {
          setLoading(false);
          setLoaded(true);
        }
      }
    }, 160);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [query, source, projectId, refreshToken]);

  const devices = useMemo(() => {
    const map = new Map<string, string>();
    for (const s of sessions) {
      if (s.originMachineId) {
        map.set(s.originMachineId, s.originMachineName || "未命名设备");
      }
    }
    return Array.from(map.entries());
  }, [sessions]);

  // 后端按文本排序，各端时间戳格式不一，这里按真实时间重排
  const visible = useMemo(() => {
    const byDevice =
      deviceFilter === "all"
        ? sessions
        : deviceFilter === "__local__"
        ? sessions.filter((s) => s.isLocal)
        : deviceFilter === "__remote__"
        ? sessions.filter((s) => !s.isLocal)
        : sessions.filter((s) => s.originMachineId === deviceFilter);
    return byDevice
      .map((s) => ({ s, ts: parseTimestamp(s.endedAt) || parseTimestamp(s.startedAt) }))
      .sort((a, b) => b.ts - a.ts);
  }, [sessions, deviceFilter]);

  const groups = useMemo(() => {
    const out: Array<{ key: string; label: string; items: typeof visible }> = [];
    for (const row of visible) {
      const key = row.ts ? dayKey(row.ts) : "unknown";
      const last = out[out.length - 1];
      if (last && last.key === key) last.items.push(row);
      else out.push({ key, label: dayLabel(row.ts), items: [row] });
    }
    return out;
  }, [visible]);

  const tokenAgg = useMemo(() => {
    let sumIn = 0;
    let sumCr = 0;
    let sumCw = 0;
    let sumOut = 0;
    for (const { s } of visible) {
      sumIn += s.tokenInput || 0;
      sumCr += s.tokenCacheRead || 0;
      sumCw += s.tokenCacheWrite || 0;
      sumOut += s.tokenOutput || 0;
    }
    return computeTokenStats(sumIn, sumCr, sumCw, sumOut);
  }, [visible]);

  // 选中项不在当前结果里时，自动落到第一场
  useEffect(() => {
    if (!loaded) return;
    if (visible.length === 0) {
      if (selectedId !== null) setSelectedId(null);
      return;
    }
    if (!selectedId || !visible.some(({ s }) => s.id === selectedId)) {
      setSelectedId(visible[0].s.id);
    }
  }, [visible, loaded, selectedId]);

  // 选中项变化时保证它在列表可视区内
  useEffect(() => {
    if (!selectedId || !listRef.current) return;
    const list = listRef.current;
    const el = list.querySelector<HTMLElement>(`[data-sid="${CSS.escape(selectedId)}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "nearest" });
    // 用方向键在列表里移动时，焦点跟着选中项走，避免焦点框停在旧的一行
    if (list.contains(document.activeElement) && document.activeElement !== el) {
      el.focus({ preventScroll: true });
    }
  }, [selectedId, loaded]);

  const moveSelection = (delta: number) => {
    if (visible.length === 0) return;
    const idx = visible.findIndex(({ s }) => s.id === selectedId);
    const next = Math.min(visible.length - 1, Math.max(0, (idx < 0 ? 0 : idx + delta)));
    setSelectedId(visible[next].s.id);
  };

  const onSideKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    if ((e.target as HTMLElement).tagName === "SELECT") return;
    e.preventDefault();
    moveSelection(e.key === "ArrowDown" ? 1 : -1);
  };

  const subtitle = useMemo(() => {
    const parts = aiSources
      .filter((src) => src.available || src.sessionCount > 0)
      .map((src) => `${SOURCE_META[src.source]?.label ?? src.source} ${src.sessionCount}`);
    const total = aiSources.reduce((n, src) => n + (src.sessionCount || 0), 0);
    if (parts.length === 0) return "Claude Code · Codex · Antigravity 的对话都汇总在这里";
    return [`${total} 场`, ...parts].join(" · ");
  }, [aiSources]);

  return (
    <div className="flow-container is-fill">
      <header className="flow-hero">
        <div>
          <h1 className="flow-serif-title">会话</h1>
          <p className="flow-subtitle">{subtitle}</p>
        </div>
        <div className="flow-actions">
          <button
            type="button"
            className="kf-btn"
            disabled={rescanning}
            onClick={async () => {
              setRescanning(true);
              try {
                await onRescanSessions();
              } finally {
                setRescanning(false);
              }
            }}
          >
            <RefreshCw size={14} className={rescanning ? "ks-spin" : ""} />
            {rescanning ? "正在重新索引…" : "重新索引"}
          </button>
        </div>
      </header>

      <section className="kf-sess-pane" aria-label="会话浏览">
        <div className="kf-sess-side" onKeyDown={onSideKeyDown}>
          <div className="kf-sess-tools">
            <label className="kf-sess-search">
              <Search size={15} aria-hidden="true" />
              <span className="kf-sr-only">搜索会话</span>
              <input
                ref={searchRef}
                type="text"
                placeholder="搜索对话内容、目录、关键词…"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              <kbd className="kf-kbd">Ctrl K</kbd>
            </label>

            <div className="kf-chip-row" role="group" aria-label="按来源筛选">
              {SOURCE_CHIPS.map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className={`kf-chip ${source === id ? "is-active" : ""}`}
                  aria-pressed={source === id}
                  onClick={() => setSource(id)}
                >
                  {id !== "all" && (
                    <span className={`flow-dot ${SOURCE_META[id]?.className ?? ""}`} aria-hidden="true" />
                  )}
                  {label}
                </button>
              ))}
            </div>

            <div className="kf-sess-sum">
              <span
                className="kf-sess-sum-text"
                title={visible.length >= LIST_LIMIT ? `列表只显示最近 ${LIST_LIMIT} 场，用搜索找更早的会话` : undefined}
              >
                {loading && !loaded
                  ? "正在读取…"
                  : `${visible.length >= LIST_LIMIT ? `${LIST_LIMIT}+` : visible.length} 场`}
                {tokenAgg.total > 0 && ` · ${formatTokens(tokenAgg.total)} tok`}
                {tokenAgg.cacheHitRate !== null && ` · 命中 ${formatPercent(tokenAgg.cacheHitRate)}`}
              </span>
              <span className="kf-sess-sum-filters">
                <select
                  className="kf-mini-select"
                  aria-label="按项目筛选"
                  value={projectId}
                  onChange={(e) => setProjectId(e.target.value)}
                >
                  <option value="all">全部项目</option>
                  <option value="__unmatched__">未归属项目</option>
                  {projects.map((p, idx) => (
                    <option key={p.project.id} value={p.project.id}>
                      {maskProjectLabel(p.project.name, privacyMasked, p.project.isPrivate, idx + 1)}
                    </option>
                  ))}
                </select>
                {devices.length > 1 && (
                  <select
                    className="kf-mini-select"
                    aria-label="按设备筛选"
                    value={deviceFilter}
                    onChange={(e) => setDeviceFilter(e.target.value)}
                  >
                    <option value="all">全部设备</option>
                    <option value="__local__">仅本机</option>
                    <option value="__remote__">其他设备</option>
                    {devices.map(([mid, name]) => (
                      <option key={mid} value={mid}>
                        {privacyMasked ? "同步设备" : name}
                      </option>
                    ))}
                  </select>
                )}
              </span>
            </div>
          </div>

          <div className="kf-sess-list" ref={listRef}>
            {loaded && visible.length === 0 ? (
              <div className="kf-sess-list-empty">
                {query.trim()
                  ? "没有找到包含这个关键词的会话。"
                  : "还没有索引到 AI 会话。点右上角「重新索引」，或到设置里检查本机日志路径。"}
              </div>
            ) : (
              groups.map((g) => (
                <div key={g.key} role="group" aria-label={g.label}>
                  <div className="kf-sess-day">{g.label}</div>
                  {g.items.map(({ s, ts }, idx) => {
                    const sm = SOURCE_META[s.source] ?? SOURCE_META.claude;
                    const title = maskText(plainTitle(s.title), privacyMasked, `${sm.label} 会话`);
                    // 第二行放末答；没有回答时退回首问（标题是自定义标题时才有用）
                    const summary = plainTitle(s.summary || s.firstPrompt || "");
                    const showSummary = !privacyMasked && summary && summary !== plainTitle(s.title);
                    const tok = s.tokenInput + s.tokenOutput;
                    const active = s.id === selectedId;
                    return (
                      <button
                        key={s.id}
                        type="button"
                        data-sid={s.id}
                        className={`kf-sess-row ${active ? "is-active" : ""}`}
                        aria-current={active ? "true" : undefined}
                        onClick={() => setSelectedId(s.id)}
                      >
                        <span className="kf-sess-row-top">
                          <span className={`flow-dot ${sm.className}`} aria-label={sm.label} />
                          <span className="kf-sess-row-title">{title}</span>
                          <span className="kf-sess-row-time ks-mono">{clockTime(ts)}</span>
                        </span>
                        {showSummary && <span className="kf-sess-row-sum">{summary}</span>}
                        <span className="kf-sess-row-meta">
                          <span>
                            {s.projectName
                              ? maskProjectLabel(s.projectName, privacyMasked, false, idx + 1)
                              : "未归属"}
                          </span>
                          <span>{s.turnCount} 轮</span>
                          {tok > 0 && <span>{formatTokens(tok)}</span>}
                          {s.childCount > 0 && <span>子代理 {s.childCount}</span>}
                          {!s.isLocal && (
                            <span className="kf-sess-row-remote">
                              <Cloud size={12} aria-hidden="true" />
                              {privacyMasked ? "同步设备" : s.originMachineName || "其他设备"}
                            </span>
                          )}
                        </span>
                      </button>
                    );
                  })}
                </div>
              ))
            )}
          </div>
        </div>

        <div className="kf-sess-main">
          <SessionDetailPanel
            variant="pane"
            sessionId={selectedId}
            privacyMasked={privacyMasked}
            onOpenProject={onOpenProject}
            onCreateIssueFromSession={onCreateIssueFromSession}
            onToast={onToast}
          />
        </div>
      </section>
    </div>
  );
}
