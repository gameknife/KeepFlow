import { useEffect, useMemo, useState } from "react";
import {
  Cloud,
  FileCode2,
  GitCommitHorizontal,
  Layers,
  MessageSquareText,
  RefreshCw,
  Search,
  Sparkles,
  Zap,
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
  SOURCE_META,
} from "../api";
import type { AiSessionSummary, ProjectCardView } from "../types";

interface Props {
  projects: ProjectCardView[];
  privacyMasked: boolean;
  refreshToken: number;
  onOpenSession: (sessionId: string) => void;
  onRescanSessions: () => Promise<void>;
}

export function SessionsView({
  projects,
  privacyMasked,
  refreshToken,
  onOpenSession,
  onRescanSessions,
}: Props) {
  const [query, setQuery] = useState("");
  const [source, setSource] = useState("all");
  const [projectId, setProjectId] = useState("all");
  const [deviceFilter, setDeviceFilter] = useState("all");
  const [sessions, setSessions] = useState<AiSessionSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [rescanning, setRescanning] = useState(false);

  useEffect(() => {
    let alive = true;
    const timer = window.setTimeout(async () => {
      setLoading(true);
      try {
        const list = await flowApi.searchSessions({
          query: query.trim() || undefined,
          source: source === "all" ? undefined : source,
          projectId: projectId === "all" ? undefined : projectId,
          limit: 300,
        });
        if (alive) setSessions(list);
      } catch {
        if (alive) setSessions([]);
      } finally {
        if (alive) setLoading(false);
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

  const filteredSessions = useMemo(() => {
    if (deviceFilter === "all") return sessions;
    if (deviceFilter === "__local__") return sessions.filter((s) => s.isLocal);
    if (deviceFilter === "__remote__") return sessions.filter((s) => !s.isLocal);
    return sessions.filter((s) => s.originMachineId === deviceFilter);
  }, [sessions, deviceFilter]);

  const tokenOverview = useMemo(() => {
    let sumIn = 0;
    let sumCr = 0;
    let sumCw = 0;
    let sumOut = 0;
    let metered = 0;
    for (const s of filteredSessions) {
      sumIn += s.tokenInput || 0;
      sumCr += s.tokenCacheRead || 0;
      sumCw += s.tokenCacheWrite || 0;
      sumOut += s.tokenOutput || 0;
      if ((s.tokenInput || 0) + (s.tokenOutput || 0) > 0) {
        metered += 1;
      }
    }
    return {
      stats: computeTokenStats(sumIn, sumCr, sumCw, sumOut),
      metered,
    };
  }, [filteredSessions]);

  const agg = tokenOverview.stats;

  return (
    <div className="flow-container">
      <header className="flow-hero">
        <div>
          <h1 className="flow-serif-title">AI 协作编年史</h1>
          <p className="flow-subtitle">
            统一归集本机 Claude Code · Codex · Antigravity 会话，精准区分缓存命中与实际消耗
          </p>
        </div>
        <div className="flow-actions">
          <button
            type="button"
            className="kf-btn is-primary"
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
            {rescanning ? "全量重扫中…" : "重新索引三端会话"}
          </button>
        </div>
      </header>

      <section className="kf-card" style={{ padding: "14px 16px" }}>
        <div style={{ display: "flex", gap: 10, flexWrap: "wrap", alignItems: "center" }}>
          <div style={{ position: "relative", flex: "1 1 260px" }}>
            <Search
              size={14}
              style={{
                position: "absolute",
                left: 11,
                top: "50%",
                transform: "translateY(-50%)",
                color: "var(--ks-muted)",
              }}
            />
            <input
              className="kf-input"
              style={{ paddingLeft: 32 }}
              placeholder="全文搜索对话主题、代码方案或目录关键词…"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>

          <div className="kf-segmented">
            {(
              [
                ["all", "全部来源"],
                ["claude", "Claude Code"],
                ["codex", "Codex"],
                ["antigravity", "Antigravity"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`kf-seg-btn ${source === id ? "is-active" : ""}`}
                onClick={() => setSource(id)}
              >
                {label}
              </button>
            ))}
          </div>

          <select
            className="kf-select"
            style={{ width: "auto", minWidth: 160, height: 34, padding: "0 10px" }}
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
              className="kf-select"
              style={{ width: "auto", minWidth: 132, height: 34, padding: "0 10px" }}
              value={deviceFilter}
              onChange={(e) => setDeviceFilter(e.target.value)}
            >
              <option value="all">全部设备</option>
              <option value="__local__">仅本机</option>
              <option value="__remote__">其他设备（云端）</option>
              {devices.map(([mid, name]) => (
                <option key={mid} value={mid}>
                  {privacyMasked ? "同步设备" : name}
                </option>
              ))}
            </select>
          )}
        </div>
      </section>

      {filteredSessions.length > 0 && (
        <section className="kf-kpi-grid" aria-label="当前筛选会话 Token 与缓存统计">
          <div className="kf-kpi-card">
            <div className="kf-kpi-label">
              <span>总 Token 消耗（含缓存）</span>
              <Layers size={14} />
            </div>
            <div className="kf-kpi-val ks-tnum">{formatTokens(agg.total)}</div>
            <div className="kf-kpi-foot ks-mono">
              <span>输入 {formatTokens(agg.input)}</span>
              <span>·</span>
              <span>输出 {formatTokens(agg.output)}</span>
            </div>
          </div>

          <div className="kf-kpi-card">
            <div className="kf-kpi-label">
              <span>缓存命中 Token</span>
              <Zap size={14} />
            </div>
            <div className="kf-kpi-val ks-tnum">{formatTokens(agg.cacheRead)}</div>
            <div className="kf-kpi-foot ks-mono">
              <span>未命中输入 {formatTokens(agg.uncachedInput)}</span>
              {agg.cacheWrite > 0 && <span>· 写入 {formatTokens(agg.cacheWrite)}</span>}
            </div>
          </div>

          <div className="kf-kpi-card">
            <div className="kf-kpi-label">
              <span>非缓存净消耗</span>
              <Sparkles size={14} />
            </div>
            <div className="kf-kpi-val ks-tnum">{formatTokens(agg.uncachedTotal)}</div>
            <div className="kf-kpi-foot ks-mono">
              <span>新输入 + 输出（不含缓存读取）</span>
            </div>
          </div>

          <div className="kf-kpi-card">
            <div className="kf-kpi-label">
              <span>缓存命中率</span>
              <span className="ks-mono" style={{ fontSize: 11.5 }}>
                {tokenOverview.metered}/{filteredSessions.length} 场计量
              </span>
            </div>
            <div className="kf-kpi-val ks-tnum">{formatPercent(agg.cacheHitRate)}</div>
            <div className="kf-kpi-foot" style={{ flexDirection: "column", alignItems: "stretch", gap: 4 }}>
              <div className="kf-progress-track">
                <div
                  className="kf-progress-fill"
                  style={{ width: `${Math.min(100, Math.max(0, agg.cacheHitRate ?? 0))}%` }}
                />
              </div>
            </div>
          </div>
        </section>
      )}

      <section className="kf-card">
        <div className="kf-card-head">
          <h3 className="kf-card-title">
            <Sparkles size={15} />
            匹配会话（{filteredSessions.length}）
          </h3>
          {loading && <span className="kf-card-sub">检索中…</span>}
        </div>

        {filteredSessions.length === 0 ? (
          <div className="kf-empty">
            {query.trim()
              ? "没有找到包含该关键词的历史会话。"
              : "暂无已索引的 AI 会话，点击右上角「重新索引三端会话」或检查设置中的本机日志路径。"}
          </div>
        ) : (
          <div className="kf-list">
            {filteredSessions.map((s, idx) => {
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
                    {s.summary && (
                      <div
                        style={{
                          fontSize: 12.5,
                          color: "var(--ks-text-2)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {maskText(s.summary, privacyMasked, "点击右侧抽屉回看对话脉络")}
                      </div>
                    )}
                    <div className="kf-row-sub">
                      <span className={`kf-pill ${sm.className}`}>{sm.label}</span>
                      {s.projectName ? (
                        <span className="kf-pill is-accent">
                          {maskProjectLabel(s.projectName, privacyMasked, false, idx + 1)}
                        </span>
                      ) : (
                        <span className="kf-pill">未归属</span>
                      )}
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
                                tok.cacheHitRate >= 50
                                  ? "is-good"
                                  : tok.cacheHitRate > 0
                                  ? "is-accent"
                                  : ""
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
                  <span
                    className="ks-mono"
                    style={{ fontSize: 11.5, color: "var(--ks-muted)", flexShrink: 0 }}
                  >
                    {formatRelativeTime(s.endedAt)}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
