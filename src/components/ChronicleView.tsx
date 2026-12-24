import { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  CheckSquare,
  Copy,
  Image as ImageIcon,
  Layers,
  MessageSquareText,
  PenLine,
  RefreshCw,
  Save,
  Search,
  Sparkles,
  Square,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import {
  computeTokenStats,
  flowApi,
  formatPercent,
  formatTokens,
  maskProjectLabel,
  maskText,
  SOURCE_META,
} from "../api";
import type {
  ChronicleMilestoneOverride,
  ProjectCardView,
  ProjectChronicle,
} from "../types";
import {
  buildChronicleMarkdown,
  formatLinesCompact,
  resizeImageFileToDataUrl,
  resolveMilestone,
  type PosterTheme,
} from "../utils/chroniclePoster";
import { EvolutionCurveChart, MultiAgentSwimlane } from "./ChronicleCharts";
import { ChroniclePosterModal } from "./ChroniclePosterModal";

const PHASE_PRESETS = [
  "架构起盘",
  "渲染与镜头",
  "核心玩法",
  "视觉与场景",
  "沉浸体验",
  "性能与打磨",
  "打包交付",
];

interface Props {
  projects: ProjectCardView[];
  initialProjectId?: string | null;
  privacyMasked: boolean;
  resolvedTheme: PosterTheme;
  refreshToken: number;
  onOpenSession: (sessionId: string) => void;
  onRefreshProjectGit: (projectId: string) => Promise<void>;
  onToast: (msg: string, isError?: boolean) => void;
}

function defaultStoryTitle(ch: ProjectChronicle): string {
  const focus = ch.scopeKeyword.trim() || ch.projectName;
  return `从 0 到 1：${focus} 构建演进实录`;
}

function defaultStorySubtitle(ch: ProjectChronicle): string {
  const activeAgents = ["claude", "codex", "antigravity"].filter(
    (k) => (ch.sessionsBySource[k] ?? 0) > 0,
  ).length;
  const parts: string[] = [];
  if (ch.totalSpanDays > 0) parts.push(`历时 ${ch.totalSpanDays} 天`);
  if (activeAgents >= 2) {
    parts.push(`${activeAgents} 端 AI Agent 协同`);
  } else if (ch.totalSessions > 0) {
    parts.push(`${ch.totalSessions} 场 AI 协作`);
  }
  if (ch.totalAdditions > 0) parts.push(`累计 +${formatLinesCompact(ch.totalAdditions)} 行代码`);
  if (ch.totalCommits > 0) parts.push(`${ch.totalCommits} 次提交`);
  return parts.join(" · ");
}

export function ChronicleView({
  projects,
  initialProjectId,
  privacyMasked,
  resolvedTheme,
  refreshToken,
  onOpenSession,
  onRefreshProjectGit,
  onToast,
}: Props) {
  const sortedProjects = useMemo(() => {
    return [...projects].sort((a, b) => {
      const sa = a.totalSessions * 3 + a.commits7d * 4 + (a.project.pinned ? 50 : 0);
      const sb = b.totalSessions * 3 + b.commits7d * 4 + (b.project.pinned ? 50 : 0);
      return sb - sa;
    });
  }, [projects]);

  const [selectedProjectId, setSelectedProjectId] = useState<string>(() => {
    if (initialProjectId) return initialProjectId;
    return sortedProjects[0]?.project.id ?? "";
  });

  useEffect(() => {
    if (initialProjectId) {
      setSelectedProjectId(initialProjectId);
    }
  }, [initialProjectId]);

  useEffect(() => {
    if (!selectedProjectId && sortedProjects.length > 0) {
      setSelectedProjectId(sortedProjects[0].project.id);
    }
  }, [selectedProjectId, sortedProjects]);

  const [scopeInput, setScopeInput] = useState("");
  const [appliedScope, setAppliedScope] = useState("");
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [loading, setLoading] = useState(false);
  const [refreshingGit, setRefreshingGit] = useState(false);
  const [chronicle, setChronicle] = useState<ProjectChronicle | null>(null);

  // Curated story state
  const [storyTitle, setStoryTitle] = useState("");
  const [storySubtitle, setStorySubtitle] = useState("");
  const [storySummary, setStorySummary] = useState("");
  const [coverImageId, setCoverImageId] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [overrides, setOverrides] = useState<Record<string, ChronicleMilestoneOverride>>({});
  const [imageCache, setImageCache] = useState<Record<string, string>>({});
  const [dirty, setDirty] = useState(false);
  const [savingDraft, setSavingDraft] = useState(false);

  // UI state
  const [onlySelected, setOnlySelected] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [posterOpen, setPosterOpen] = useState(false);

  const coverFileRef = useRef<HTMLInputElement | null>(null);
  const milestoneFileRef = useRef<HTMLInputElement | null>(null);
  const pendingUploadMilestoneId = useRef<string | null>(null);

  // Reset scope when switching project
  const handleSelectProject = (pid: string) => {
    setSelectedProjectId(pid);
    setScopeInput("");
    setAppliedScope("");
    setFromDate("");
    setToDate("");
    setEditingId(null);
  };

  // Load chronicle data from Rust backend
  useEffect(() => {
    if (!selectedProjectId) return;
    let alive = true;
    setLoading(true);
    flowApi
      .getProjectChronicle({
        projectId: selectedProjectId,
        scopeKeyword: appliedScope || null,
        fromDate: fromDate || null,
        toDate: toDate || null,
      })
      .then((ch) => {
        if (!alive) return;
        setChronicle(ch);
        if (ch.draft) {
          setStoryTitle(ch.draft.title || defaultStoryTitle(ch));
          setStorySubtitle(ch.draft.subtitle || defaultStorySubtitle(ch));
          setStorySummary(ch.draft.summary || "");
          setCoverImageId(ch.draft.coverImageId ?? null);
          const validIds = new Set(ch.milestones.map((m) => m.id));
          const restored = ch.draft.selectedMilestoneIds.filter((id) => validIds.has(id));
          setSelectedIds(
            restored.length > 0
              ? restored
              : ch.milestones.filter((m) => m.autoSelected).map((m) => m.id),
          );
          setOverrides(ch.draft.overrides || {});
        } else {
          setStoryTitle(defaultStoryTitle(ch));
          setStorySubtitle(defaultStorySubtitle(ch));
          setStorySummary("");
          setCoverImageId(null);
          setSelectedIds(ch.milestones.filter((m) => m.autoSelected).map((m) => m.id));
          setOverrides({});
        }
        setDirty(false);
      })
      .catch((e) => {
        if (alive) onToast(`加载演进叙事失败: ${String(e)}`, true);
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [selectedProjectId, appliedScope, fromDate, toDate, refreshToken, onToast]);

  // Hydrate stored local screenshots for cover + milestones
  useEffect(() => {
    const needed = new Set<string>();
    if (coverImageId && !imageCache[coverImageId]) needed.add(coverImageId);
    for (const ov of Object.values(overrides)) {
      if (ov.imageId && !imageCache[ov.imageId]) needed.add(ov.imageId);
    }
    if (needed.size === 0) return;
    let alive = true;
    Promise.all(
      Array.from(needed).map(async (id) => {
        try {
          const dataUrl = await flowApi.loadChronicleImage(id);
          return [id, dataUrl] as const;
        } catch {
          return null;
        }
      }),
    ).then((entries) => {
      if (!alive) return;
      const patch: Record<string, string> = {};
      for (const e of entries) {
        if (e) patch[e[0]] = e[1];
      }
      if (Object.keys(patch).length > 0) {
        setImageCache((prev) => ({ ...prev, ...patch }));
      }
    });
    return () => {
      alive = false;
    };
  }, [coverImageId, overrides, imageCache]);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const resolvedMilestones = useMemo(() => {
    if (!chronicle) return [];
    return chronicle.milestones.map((m) => resolveMilestone(m, overrides[m.id]));
  }, [chronicle, overrides]);

  const selectedResolved = useMemo(
    () => resolvedMilestones.filter((m) => selectedSet.has(m.raw.id)),
    [resolvedMilestones, selectedSet],
  );

  const visibleMilestones = useMemo(
    () => (onlySelected ? selectedResolved : resolvedMilestones),
    [onlySelected, selectedResolved, resolvedMilestones],
  );

  const toggleMilestone = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
    setDirty(true);
  };

  const updateOverride = (id: string, patch: Partial<ChronicleMilestoneOverride>) => {
    setOverrides((prev) => ({
      ...prev,
      [id]: { ...(prev[id] ?? {}), ...patch },
    }));
    setDirty(true);
  };

  const handleUploadImageFile = async (
    file: File,
    target: { kind: "cover" } | { kind: "milestone"; id: string },
  ) => {
    try {
      const dataUrl = await resizeImageFileToDataUrl(file, 1440, 0.88);
      const imageId = await flowApi.saveChronicleImage(dataUrl);
      setImageCache((prev) => ({ ...prev, [imageId]: dataUrl }));
      if (target.kind === "cover") {
        setCoverImageId(imageId);
        setDirty(true);
        onToast("封面实机配图已添加");
      } else {
        updateOverride(target.id, { imageId });
        onToast("里程碑配图已添加");
      }
    } catch (e) {
      onToast(`添加配图失败: ${String(e)}`, true);
    }
  };

  const handleSaveDraft = async () => {
    if (!chronicle) return;
    setSavingDraft(true);
    try {
      await flowApi.saveChronicleDraft({
        projectId: chronicle.projectId,
        scopeKeyword: chronicle.scopeKeyword,
        title: storyTitle,
        subtitle: storySubtitle,
        summary: storySummary,
        coverImageId,
        selectedMilestoneIds: selectedIds,
        overrides,
      });
      setDirty(false);
      onToast("策展草稿已保存到本地");
    } catch (e) {
      onToast(`保存草稿失败: ${String(e)}`, true);
    } finally {
      setSavingDraft(false);
    }
  };

  const handleResetDraft = async () => {
    if (!chronicle) return;
    try {
      await flowApi.deleteChronicleDraft(chronicle.projectId, chronicle.scopeKeyword);
      setStoryTitle(defaultStoryTitle(chronicle));
      setStorySubtitle(defaultStorySubtitle(chronicle));
      setStorySummary("");
      setCoverImageId(null);
      setSelectedIds(chronicle.milestones.filter((m) => m.autoSelected).map((m) => m.id));
      setOverrides({});
      setDirty(false);
      onToast("已恢复默认演进策展");
    } catch (e) {
      onToast(`重置草稿失败: ${String(e)}`, true);
    }
  };

  const handleCopyMarkdown = async () => {
    if (!chronicle) return;
    const md = buildChronicleMarkdown({
      chronicle,
      title: storyTitle,
      subtitle: storySubtitle,
      summary: storySummary,
      selectedMilestones: selectedResolved,
      showPrompts: true,
      privacyMasked,
    });
    try {
      await navigator.clipboard.writeText(md);
      onToast("已复制从 0 到 1 演进叙事 Markdown 到剪贴板");
    } catch {
      onToast("复制失败", true);
    }
  };

  const handleRefreshGitHistory = async () => {
    if (!selectedProjectId) return;
    setRefreshingGit(true);
    try {
      await onRefreshProjectGit(selectedProjectId);
      onToast("已刷新该项目完整 Git 提交历史");
    } catch (e) {
      onToast(`刷新 Git 历史失败: ${String(e)}`, true);
    } finally {
      setRefreshingGit(false);
    }
  };

  const claudeCnt = chronicle?.sessionsBySource["claude"] ?? 0;
  const codexCnt = chronicle?.sessionsBySource["codex"] ?? 0;
  const agyCnt = chronicle?.sessionsBySource["antigravity"] ?? 0;
  const totalAi = Math.max(1, claudeCnt + codexCnt + agyCnt);

  return (
    <div className="flow-container">
      {/* Hidden file pickers for screenshots */}
      <input
        ref={coverFileRef}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void handleUploadImageFile(file, { kind: "cover" });
        }}
      />
      <input
        ref={milestoneFileRef}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          const mid = pendingUploadMilestoneId.current;
          e.target.value = "";
          if (file && mid) void handleUploadImageFile(file, { kind: "milestone", id: mid });
        }}
      />

      {/* Page Hero */}
      <header className="flow-hero">
        <div>
          <div className="flow-date-eyebrow">VIBE CODING · 构建演进叙事</div>
          <h1 className="flow-serif-title">项目演进手记</h1>
          <p className="flow-subtitle">
            串联多 Agent 协作轨迹、关键 Prompt 意图、Git 代码增长与实机画面，把从 0 到 1 的创造过程策展为高清长图海报
          </p>
        </div>
        <div className="flow-actions">
          <button
            type="button"
            className="kf-btn"
            disabled={!chronicle || savingDraft}
            onClick={() => void handleSaveDraft()}
            title="将当前的标题、勾选节点与配图保存为本地草稿"
          >
            <Save size={14} /> {savingDraft ? "保存中…" : dirty ? "保存策展 *" : "已保存策展"}
          </button>
          <button
            type="button"
            className="kf-btn"
            disabled={!chronicle}
            onClick={() => void handleCopyMarkdown()}
          >
            <Copy size={14} /> 复制 MD
          </button>
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={!chronicle || (chronicle.totalCommits === 0 && chronicle.totalSessions === 0)}
            onClick={() => setPosterOpen(true)}
          >
            <ImageIcon size={14} /> 预览与导出海报
          </button>
        </div>
      </header>

      {/* Scope & Project Selector Bar */}
      <section className="kf-card kf-chr-filter-card">
        <div className="kf-chr-filter-row">
          <div className="kf-chr-field">
            <label htmlFor="chr-proj-select">目标项目</label>
            <select
              id="chr-proj-select"
              className="kf-select"
              value={selectedProjectId}
              onChange={(e) => handleSelectProject(e.target.value)}
            >
              {sortedProjects.map((card, i) => (
                <option key={card.project.id} value={card.project.id}>
                  {maskProjectLabel(card.project.name, privacyMasked, false, i + 1)}（
                  {card.totalSessions} 会话）
                </option>
              ))}
            </select>
          </div>

          <div className="kf-chr-field is-grow">
            <label htmlFor="chr-scope-input">专题 / 子项目筛选（如 NextWandering）</label>
            <div className="kf-chr-scope-input-wrap">
              <Search size={14} className="kf-chr-search-ico" />
              <input
                id="chr-scope-input"
                type="text"
                className="kf-input kf-chr-scope-input"
                placeholder="留空查看整个仓库，或输入子模块 / 游戏名关键字按 Enter 筛选"
                value={scopeInput}
                onChange={(e) => setScopeInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") setAppliedScope(scopeInput.trim());
                }}
              />
              {scopeInput && (
                <button
                  type="button"
                  className="kf-btn is-ghost is-sm"
                  onClick={() => {
                    setScopeInput("");
                    setAppliedScope("");
                  }}
                >
                  清除
                </button>
              )}
              <button
                type="button"
                className="kf-btn is-sm"
                onClick={() => setAppliedScope(scopeInput.trim())}
              >
                应用筛选
              </button>
            </div>
          </div>

          <div className="kf-chr-field is-dates">
            <label>时间范围（可选）</label>
            <div className="kf-chr-date-pair">
              <input
                type="date"
                className="kf-input"
                value={fromDate}
                onChange={(e) => setFromDate(e.target.value)}
                aria-label="起始日期"
              />
              <span>—</span>
              <input
                type="date"
                className="kf-input"
                value={toDate}
                onChange={(e) => setToDate(e.target.value)}
                aria-label="截止日期"
              />
            </div>
          </div>

          <div className="kf-chr-field is-refresh">
            <label>&nbsp;</label>
            <button
              type="button"
              className="kf-btn"
              disabled={!selectedProjectId || refreshingGit}
              onClick={() => void handleRefreshGitHistory()}
              title="重新扫描该项目近期最多 600 条 Git 提交与关联"
            >
              <RefreshCw size={14} className={refreshingGit ? "ks-spin" : ""} /> 刷新历史
            </button>
          </div>
        </div>

        {/* Auto-detected Sub-project Scope Chips */}
        {chronicle && chronicle.suggestedScopes.length > 0 && (
          <div className="kf-chr-chips">
            <span className="kf-chr-chips-label">
              <Sparkles size={13} /> 自动识别子专题：
            </span>
            <button
              type="button"
              className={`kf-chr-chip ${appliedScope === "" ? "is-active" : ""}`}
              onClick={() => {
                setScopeInput("");
                setAppliedScope("");
              }}
            >
              全部项目
            </button>
            {chronicle.suggestedScopes.map((sc) => {
              const active = appliedScope.toLowerCase() === sc.keyword.toLowerCase();
              return (
                <button
                  key={sc.keyword}
                  type="button"
                  className={`kf-chr-chip ${active ? "is-active" : ""}`}
                  onClick={() => {
                    setScopeInput(sc.keyword);
                    setAppliedScope(sc.keyword);
                  }}
                >
                  <span>{sc.label}</span>
                  <span className="kf-chr-chip-stat ks-mono">
                    {sc.commits}c · {sc.sessions}ai
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </section>

      {loading && !chronicle && <div className="kf-empty">正在梳理项目演进脉络…</div>}

      {chronicle && chronicle.totalCommits === 0 && chronicle.totalSessions === 0 && (
        <div className="kf-card kf-empty">
          当前筛选条件下没有匹配到 Git 提交或 AI 会话。可以尝试清空专题关键词，或放宽时间范围。
        </div>
      )}

      {chronicle && (chronicle.totalCommits > 0 || chronicle.totalSessions > 0) && (
        <>
          {/* Story Cover Curation Card */}
          <section className="kf-card kf-chr-story-card">
            <div className="kf-chr-story-grid">
              <div className="kf-chr-story-fields">
                <div className="kf-chr-story-badge-row">
                  <span className="kf-pill is-accent ks-mono">
                    {chronicle.firstDate} → {chronicle.lastDate} · {chronicle.totalSpanDays} 天
                  </span>
                  {chronicle.scopeKeyword && (
                    <span className="kf-pill">专题：{chronicle.scopeKeyword}</span>
                  )}
                  {chronicle.draft && (
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm"
                      onClick={() => void handleResetDraft()}
                      title="放弃本地草稿并重新智能生成"
                    >
                      恢复默认
                    </button>
                  )}
                </div>

                <input
                  type="text"
                  className="kf-chr-title-input"
                  value={storyTitle}
                  onChange={(e) => {
                    setStoryTitle(e.target.value);
                    setDirty(true);
                  }}
                  placeholder="给你的构建故事起一个标题…"
                />
                <input
                  type="text"
                  className="kf-chr-sub-input"
                  value={storySubtitle}
                  onChange={(e) => {
                    setStorySubtitle(e.target.value);
                    setDirty(true);
                  }}
                  placeholder="一句话副标题（如：14 天 · 3 个 AI Agent 协同 · 从 0 到可玩 Demo）"
                />
                <textarea
                  className="kf-textarea kf-chr-summary-input"
                  rows={2}
                  value={storySummary}
                  onChange={(e) => {
                    setStorySummary(e.target.value);
                    setDirty(true);
                  }}
                  placeholder="可选引言：写一段你想分享给别人的背景或心得，会展示在长图海报开篇…"
                />
              </div>

              {/* Cover Hero Image Uploader / Dropzone */}
              <div
                className={`kf-chr-cover-drop ${coverImageId && imageCache[coverImageId] ? "has-img" : ""}`}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  const f = e.dataTransfer.files?.[0];
                  if (f && f.type.startsWith("image/")) {
                    void handleUploadImageFile(f, { kind: "cover" });
                  }
                }}
              >
                {coverImageId && imageCache[coverImageId] ? (
                  <>
                    <img src={imageCache[coverImageId]} alt="项目封面实机截图" />
                    <div className="kf-chr-cover-overlay">
                      <button
                        type="button"
                        className="kf-btn is-sm"
                        onClick={() => coverFileRef.current?.click()}
                      >
                        <Upload size={13} /> 更换封面图
                      </button>
                      <button
                        type="button"
                        className="kf-btn is-sm is-danger"
                        onClick={() => {
                          setCoverImageId(null);
                          setDirty(true);
                        }}
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </>
                ) : (
                  <button
                    type="button"
                    className="kf-chr-cover-empty"
                    onClick={() => coverFileRef.current?.click()}
                  >
                    <Upload size={22} />
                    <strong>添加封面实机主图（可选）</strong>
                    <span>点击或拖入游戏/产品截图，海报开篇将全宽展示</span>
                  </button>
                )}
              </div>
            </div>
          </section>

          {/* Vibe Coding Hero KPI Strip */}
          <section className="kf-kpi-grid">
            <div className="kf-kpi-card">
              <div className="kf-kpi-label">构建周期</div>
              <div className="kf-kpi-val ks-tnum">
                {chronicle.totalSpanDays} 天
              </div>
              <div className="kf-kpi-foot ks-mono">
                {chronicle.activeDays} 天活跃 · {chronicle.firstDate.slice(5)} ~ {chronicle.lastDate.slice(5)}
              </div>
            </div>

            <div className="kf-kpi-card">
              <div className="kf-kpi-label">代码构建规模</div>
              <div className="kf-kpi-val ks-tnum">
                +{formatLinesCompact(chronicle.totalAdditions)}
              </div>
              <div className="kf-kpi-foot ks-mono">
                净增 {chronicle.netLines >= 0 ? "+" : ""}
                {formatLinesCompact(chronicle.netLines)} · {chronicle.totalCommits} 提交
              </div>
            </div>

            <div className="kf-kpi-card">
              <div className="kf-kpi-label">多 Agent 协同</div>
              <div className="kf-kpi-val ks-tnum">{chronicle.totalSessions} 场</div>
              <div className="kf-kpi-foot">
                <span className="kf-pill is-claude">Claude {claudeCnt}</span>
                <span className="kf-pill is-codex">Codex {codexCnt}</span>
                <span className="kf-pill is-ag">AGY {agyCnt}</span>
              </div>
            </div>

            <div className="kf-kpi-card">
              <div className="kf-kpi-label">多 Agent 并行推进</div>
              <div className="kf-kpi-val ks-tnum">{chronicle.parallelDays} 天并行</div>
              <div className="kf-kpi-foot ks-mono">
                {chronicle.triAgentDays > 0
                  ? `三端同日 ${chronicle.triAgentDays} 天 · 峰值 ${chronicle.peakConcurrency} 路并发`
                  : `峰值 ${chronicle.peakConcurrency} 路并发 · ${chronicle.totalTurns} 轮对话`}
              </div>
            </div>
          </section>

          {/* Tri-Agent Proportion Strip + Token Insight */}
          <section className="kf-card kf-chr-agent-card">
            <div className="kf-chr-agent-top">
              <div>
                <h3 className="kf-card-title">
                  <Layers size={15} /> 三端 AI 协同分工与吞吐
                </h3>
                <p className="kf-card-sub">
                  共 {chronicle.totalTurns} 轮有效对话，因果关联 {chronicle.linkedCommitCount} 个代码提交
                  {chronicle.peakDay
                    ? ` · 最高爆发日 Day ${chronicle.peakDay.dayIndex}（${chronicle.peakDay.date}，${chronicle.peakDay.commits} 提交 / +${chronicle.peakDay.additions.toLocaleString()} 行）`
                    : ""}
                </p>
              </div>
              {chronicle.totalTokens > 0 &&
                (() => {
                  const tok = computeTokenStats(
                    chronicle.totalTokenInput,
                    chronicle.totalTokenCacheRead,
                    chronicle.totalTokenCacheWrite,
                    chronicle.totalTokenOutput,
                  );
                  return (
                    <div className="kf-chr-tok-badge ks-mono">
                      <span>总吞吐 {formatTokens(tok.total)} tok</span>
                      {tok.cacheHitRate !== null && (
                        <span className="kf-pill is-good">缓存命中 {formatPercent(tok.cacheHitRate)}</span>
                      )}
                    </div>
                  );
                })()}
            </div>

            <div className="kf-chr-ratio-bar" aria-label="三端 AI 协作占比条">
              {claudeCnt > 0 && (
                <div
                  className="kf-chr-ratio-seg is-claude"
                  style={{ width: `${(claudeCnt / totalAi) * 100}%` }}
                  title={`Claude Code: ${claudeCnt} 场 (${chronicle.turnsBySource["claude"] ?? 0} 轮)`}
                />
              )}
              {codexCnt > 0 && (
                <div
                  className="kf-chr-ratio-seg is-codex"
                  style={{ width: `${(codexCnt / totalAi) * 100}%` }}
                  title={`Codex: ${codexCnt} 场 (${chronicle.turnsBySource["codex"] ?? 0} 轮)`}
                />
              )}
              {agyCnt > 0 && (
                <div
                  className="kf-chr-ratio-seg is-ag"
                  style={{ width: `${(agyCnt / totalAi) * 100}%` }}
                  title={`Antigravity: ${agyCnt} 场 (${chronicle.turnsBySource["antigravity"] ?? 0} 轮)`}
                />
              )}
            </div>

            <div className="kf-chr-agent-stats ks-mono">
              <span className="kf-pill is-claude">
                Claude Code · {claudeCnt} 场 ({Math.round((claudeCnt / totalAi) * 100)}%) ·{" "}
                {chronicle.turnsBySource["claude"] ?? 0} 轮
              </span>
              <span className="kf-pill is-codex">
                Codex · {codexCnt} 场 ({Math.round((codexCnt / totalAi) * 100)}%) ·{" "}
                {chronicle.turnsBySource["codex"] ?? 0} 轮
              </span>
              <span className="kf-pill is-ag">
                Antigravity · {agyCnt} 场 ({Math.round((agyCnt / totalAi) * 100)}%) ·{" "}
                {chronicle.turnsBySource["antigravity"] ?? 0} 轮
              </span>
            </div>
          </section>

          {/* Dual Visualizations: Evolution Curve + Multi-Agent Parallel Swimlane */}
          <section className="kf-two-col kf-chr-viz-grid">
            <div className="kf-card">
              <div className="kf-card-head">
                <div>
                  <h3 className="kf-card-title">代码演进与协作密度曲线</h3>
                  <p className="kf-card-sub">柱条为每日三端 AI 会话数，曲线为累计新增代码行数</p>
                </div>
              </div>
              <EvolutionCurveChart chronicle={chronicle} />
            </div>

            <div className="kf-card">
              <div className="kf-card-head">
                <div>
                  <h3 className="kf-card-title">三端 Agent 并行泳道</h3>
                  <p className="kf-card-sub">直观展示多 Agent 如何跨日接力与同日并行推进</p>
                </div>
              </div>
              <MultiAgentSwimlane
                chronicle={chronicle}
                privacyMasked={privacyMasked}
                onOpenSession={onOpenSession}
              />
            </div>
          </section>

          {/* From 0 to 1 Milestone Curation Timeline */}
          <section className="kf-card">
            <div className="kf-card-head">
              <div>
                <h3 className="kf-card-title">从 0 到 1 · 里程碑策展时间轴</h3>
                <p className="kf-card-sub">
                  勾选你想展示在长图海报上的关键节点，可编辑阶段标签与故事批注，或直接拖入对应阶段的实机截图
                </p>
              </div>
              <div className="flow-actions">
                <div className="kf-segmented">
                  <button
                    type="button"
                    className={`kf-seg-btn ${!onlySelected ? "is-active" : ""}`}
                    onClick={() => setOnlySelected(false)}
                  >
                    全部候选 ({resolvedMilestones.length})
                  </button>
                  <button
                    type="button"
                    className={`kf-seg-btn ${onlySelected ? "is-active" : ""}`}
                    onClick={() => setOnlySelected(true)}
                  >
                    已入选海报 ({selectedResolved.length})
                  </button>
                </div>
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() => {
                    setSelectedIds(chronicle.milestones.filter((m) => m.autoSelected).map((m) => m.id));
                    setDirty(true);
                  }}
                >
                  <Sparkles size={13} /> 智能精选
                </button>
                <button
                  type="button"
                  className="kf-btn is-sm"
                  onClick={() => {
                    setSelectedIds(chronicle.milestones.map((m) => m.id));
                    setDirty(true);
                  }}
                >
                  全选
                </button>
                <button
                  type="button"
                  className="kf-btn is-ghost is-sm"
                  onClick={() => {
                    setSelectedIds([]);
                    setDirty(true);
                  }}
                >
                  清空
                </button>
              </div>
            </div>

            {visibleMilestones.length === 0 ? (
              <div className="kf-empty">
                {onlySelected
                  ? "尚未勾选任何里程碑。切换回「全部候选」或点击「智能精选」快速挑选。"
                  : "暂无提取到的里程碑节点。"}
              </div>
            ) : (
              <div className="kf-chr-timeline">
                {visibleMilestones.map((item) => {
                  const m = item.raw;
                  const checked = selectedSet.has(m.id);
                  const isEditing = editingId === m.id;
                  const primarySrc = m.sources[0] || "git";
                  const attachedUrl = item.imageId ? imageCache[item.imageId] : null;

                  return (
                    <article
                      key={m.id}
                      className={`kf-chr-node ${checked ? "is-selected" : ""}`}
                      onDragOver={(e) => e.preventDefault()}
                      onDrop={(e) => {
                        e.preventDefault();
                        const f = e.dataTransfer.files?.[0];
                        if (f && f.type.startsWith("image/")) {
                          void handleUploadImageFile(f, { kind: "milestone", id: m.id });
                        }
                      }}
                    >
                      <div className={`kf-chr-rail-dot is-${primarySrc}`} aria-hidden="true" />

                      <div className="kf-chr-node-card">
                        <div className="kf-chr-node-head">
                          <button
                            type="button"
                            className={`kf-chr-check ${checked ? "is-checked" : ""}`}
                            onClick={() => toggleMilestone(m.id)}
                            title={checked ? "从分享海报移除" : "加入分享海报"}
                          >
                            {checked ? <CheckSquare size={17} /> : <Square size={17} />}
                          </button>

                          <span className="kf-pill is-accent ks-mono">
                            Day {m.dayIndex} · {m.date.slice(5)}
                          </span>
                          <span className="kf-pill">{item.phaseTag}</span>

                          {m.sources.map((src) => {
                            const meta = SOURCE_META[src];
                            return (
                              <span key={src} className={`kf-pill ${meta?.className ?? ""}`}>
                                {meta?.short ?? src}
                              </span>
                            );
                          })}

                          <div className="kf-chr-node-metrics ks-mono">
                            {m.turnCount > 0 && <span>{m.turnCount} 轮</span>}
                            {m.commitCount > 0 && (
                              <span>
                                {m.commitCount} 提交 (+{m.additions.toLocaleString()} / −
                                {m.deletions.toLocaleString()})
                              </span>
                            )}
                          </div>

                          <div className="kf-chr-node-actions">
                            <button
                              type="button"
                              className="kf-btn is-ghost is-sm"
                              onClick={() => {
                                pendingUploadMilestoneId.current = m.id;
                                milestoneFileRef.current?.click();
                              }}
                              title="为该里程碑添加实机截图（也支持直接拖图到卡片上）"
                            >
                              <ImageIcon size={13} /> {attachedUrl ? "换图" : "配图"}
                            </button>
                            <button
                              type="button"
                              className={`kf-btn is-ghost is-sm ${isEditing ? "is-active-edit" : ""}`}
                              onClick={() => setEditingId(isEditing ? null : m.id)}
                            >
                              <PenLine size={13} /> {isEditing ? "完成" : "编辑"}
                            </button>
                            {m.sessionIds[0] && (
                              <button
                                type="button"
                                className="kf-btn is-ghost is-sm"
                                onClick={() => onOpenSession(m.sessionIds[0])}
                                title="打开原始 AI 会话详情"
                              >
                                <MessageSquareText size={13} /> 会话
                              </button>
                            )}
                          </div>
                        </div>

                        {isEditing ? (
                          <div className="kf-chr-edit-box">
                            <div className="kf-chr-edit-row">
                              <input
                                type="text"
                                className="kf-input"
                                value={item.title}
                                onChange={(e) => updateOverride(m.id, { title: e.target.value })}
                                placeholder="里程碑展示标题"
                              />
                              <input
                                type="text"
                                className="kf-input kf-chr-phase-input"
                                value={item.phaseTag}
                                onChange={(e) => updateOverride(m.id, { phaseTag: e.target.value })}
                                placeholder="阶段标签"
                              />
                            </div>
                            <div className="kf-chr-phase-presets">
                              {PHASE_PRESETS.map((tag) => (
                                <button
                                  key={tag}
                                  type="button"
                                  className={`kf-chr-chip ${item.phaseTag === tag ? "is-active" : ""}`}
                                  onClick={() => updateOverride(m.id, { phaseTag: tag })}
                                >
                                  {tag}
                                </button>
                              ))}
                            </div>
                            <textarea
                              className="kf-textarea"
                              rows={2}
                              value={item.note}
                              onChange={(e) => updateOverride(m.id, { note: e.target.value })}
                              placeholder="补充一段故事批注（比如当时卡在什么问题、为什么这样拆给多 Agent 做、做完后的惊艳效果）…"
                            />
                            <textarea
                              className="kf-textarea"
                              rows={2}
                              value={item.promptExcerpt}
                              onChange={(e) => updateOverride(m.id, { promptExcerpt: e.target.value })}
                              placeholder="展示在海报里的原始 Prompt 节选（留空则不展示 Prompt 框）"
                            />
                            <div className="kf-chr-edit-foot">
                              <button
                                type="button"
                                className="kf-btn is-sm is-primary"
                                onClick={() => setEditingId(null)}
                              >
                                <Check size={13} /> 完成编辑
                              </button>
                            </div>
                          </div>
                        ) : (
                          <>
                            <h4 className="kf-chr-node-title">
                              {maskText(item.title, privacyMasked, "阶段突破里程碑")}
                            </h4>

                            {item.note && (
                              <p className="kf-chr-node-note">
                                {maskText(item.note, privacyMasked, "已脱敏故事批注")}
                              </p>
                            )}

                            {item.promptExcerpt && (
                              <blockquote className={`kf-chr-prompt is-${primarySrc}`}>
                                <span className="kf-chr-prompt-tag">Prompt</span>
                                <span>{maskText(item.promptExcerpt, privacyMasked, "已脱敏用户指令")}</span>
                              </blockquote>
                            )}

                            {m.commitSubjects.length > 0 && (
                              <ul className="kf-chr-commit-list ks-mono">
                                {m.commitSubjects.map((subj, idx) => (
                                  <li key={idx}>
                                    <span className="kf-chr-commit-arrow">↳</span>
                                    <span>{maskText(subj, privacyMasked, "关联代码提交")}</span>
                                  </li>
                                ))}
                              </ul>
                            )}
                          </>
                        )}

                        {attachedUrl && (
                          <div className="kf-chr-node-img">
                            <img src={attachedUrl} alt={`${item.title} 实机配图`} />
                            <button
                              type="button"
                              className="kf-chr-img-rm"
                              title="移除配图"
                              onClick={() => updateOverride(m.id, { imageId: null })}
                            >
                              <X size={13} />
                            </button>
                          </div>
                        )}
                      </div>
                    </article>
                  );
                })}
              </div>
            )}
          </section>

          <ChroniclePosterModal
            open={posterOpen}
            chronicle={chronicle}
            title={storyTitle}
            subtitle={storySubtitle}
            summary={storySummary}
            coverImageUrl={coverImageId ? imageCache[coverImageId] ?? null : null}
            selectedMilestones={selectedResolved}
            milestoneImages={imageCache}
            privacyMasked={privacyMasked}
            defaultTheme={resolvedTheme}
            onClose={() => setPosterOpen(false)}
            onToast={onToast}
          />
        </>
      )}
    </div>
  );
}
