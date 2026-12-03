import { useMemo, useState, type ReactNode } from "react";
import { ArrowDownUp, Check, ChevronDown, ChevronUp, Combine, Pin, Plus, ScanSearch, Search } from "lucide-react";
import { formatWhen, maskPath, maskProjectLabel, parseTimestamp, SOURCE_META } from "../api";
import type { GitStatusSnapshot, ProjectCardView } from "../types";

const QUIET_PREVIEW = 8;

const SOURCE_NAME: Record<string, string> = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
};

const LIFECYCLE_TAG: Record<string, string> = {
  idea: "构想",
  paused: "搁置",
  archived: "归档",
};

type SortKey = "recent" | "name" | "commits";

const DUP_IGNORE_KEY = "kf.duplicateProjects.ignored";

function pathKey(raw: string | null): string {
  return (raw ?? "").trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

function loadIgnoredDuplicates(): Set<string> {
  try {
    const raw = localStorage.getItem(DUP_IGNORE_KEY);
    return new Set(raw ? (JSON.parse(raw) as string[]) : []);
  } catch {
    return new Set();
  }
}

interface DuplicateGroup {
  key: string;
  path: string;
  cards: ProjectCardView[];
}

function dirtyCount(git: GitStatusSnapshot | null): number {
  return git ? git.stagedCount + git.modifiedCount + git.untrackedCount : 0;
}

function repoOwner(repo: string | null): string | null {
  if (!repo || !repo.includes("/")) return null;
  return repo.split("/")[0].toLowerCase();
}

/**
 * 只在有事时说话：未提交、领先/落后、Stash；什么都没有就是「工作区干净」。
 * compact 用于表格行，干净时只写一个灰色的「干净」。
 */
function GitState({ git, compact }: { git: GitStatusSnapshot | null; compact?: boolean }) {
  if (!git) return <span className="kf-lib-muted">未检测到 Git</span>;
  const dirty = dirtyCount(git);
  const sync: string[] = [];
  if (git.ahead > 0) sync.push(`领先 ${git.ahead}`);
  if (git.behind > 0) sync.push(`落后 ${git.behind}`);
  if (dirty > 0) {
    return (
      <span className="kf-lib-state">
        <span className="flow-dot is-warn" aria-hidden="true" />
        {[`${dirty} 处未提交`, ...sync].join(" · ")}
        {git.stashCount > 0 && <span className="kf-lib-muted">Stash {git.stashCount}</span>}
      </span>
    );
  }
  if (sync.length > 0 || git.stashCount > 0) {
    return (
      <span className="kf-lib-state kf-lib-muted">
        {[...sync, ...(git.stashCount > 0 ? [`Stash ${git.stashCount}`] : [])].join(" · ")}
      </span>
    );
  }
  return compact ? (
    <span className="kf-lib-muted">干净</span>
  ) : (
    <span className="kf-lib-state kf-lib-muted">
      <Check size={14} className="kf-lib-ok" aria-hidden="true" />
      工作区干净
    </span>
  );
}

function ActivityBars({ values, max }: { values: number[]; max: number }) {
  const total = values.reduce((a, b) => a + b, 0);
  const start = new Date(Date.now() - (values.length - 1) * 86_400_000);
  return (
    <span className="kf-lib-activity">
      <span className="kf-lib-bars" role="img" aria-label={`近 30 天共 ${total} 次提交与会话`}>
        {values.map((v, i) => (
          <span
            key={i}
            className={v === 0 ? "is-zero" : ""}
            style={v === 0 ? undefined : { height: Math.round(6 + 26 * Math.sqrt(v / max)) }}
            title={v > 0 ? `${v}` : undefined}
          />
        ))}
      </span>
      <span className="kf-lib-axis" aria-hidden="true">
        <span>
          {start.getMonth() + 1} 月 {start.getDate()} 日
        </span>
        <span>今天</span>
      </span>
    </span>
  );
}

interface Props {
  projects: ProjectCardView[];
  /** 已连接 GitHub 时的登录名；用来区分自己的仓库和第三方参考仓库 */
  ownerLogin: string | null;
  privacyMasked: boolean;
  onSelectProject: (projectId: string) => void;
  onScanRoot: (rootPath: string) => Promise<void>;
  onOpenProjectEditor: (card?: ProjectCardView) => void;
  /** 把指向同一目录的几个项目合成一个 */
  onMergeProjects: (projectIds: string[]) => Promise<void>;
}

export function ProjectLibrary({
  projects,
  ownerLogin,
  privacyMasked,
  onSelectProject,
  onScanRoot,
  onOpenProjectEditor,
  onMergeProjects,
}: Props) {
  const [group, setGroup] = useState("all");
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState<SortKey>("recent");
  const [quietExpanded, setQuietExpanded] = useState(false);
  const [showScanBar, setShowScanBar] = useState(false);
  const [scanInput, setScanInput] = useState("");
  const [scanningRoot, setScanningRoot] = useState(false);
  const [ignoredDuplicates, setIgnoredDuplicates] = useState(loadIgnoredDuplicates);
  const [mergingKey, setMergingKey] = useState<string | null>(null);

  // 同一台机器上主目录相同的项目，多半是先扫到目录、后来才绑仓库时重复建出来的
  const duplicates = useMemo<DuplicateGroup[]>(() => {
    const byPath = new Map<string, ProjectCardView[]>();
    for (const card of projects) {
      const k = pathKey(card.primaryPath);
      if (!k) continue;
      byPath.set(k, [...(byPath.get(k) ?? []), card]);
    }
    return Array.from(byPath.values())
      .filter((cards) => cards.length > 1)
      .map((cards) => ({
        key: cards
          .map((c) => c.project.id)
          .sort()
          .join("+"),
        path: cards[0].primaryPath ?? "",
        cards,
      }))
      .filter((g) => !ignoredDuplicates.has(g.key));
  }, [projects, ignoredDuplicates]);

  const ignoreDuplicate = (key: string) => {
    const next = new Set(ignoredDuplicates);
    next.add(key);
    setIgnoredDuplicates(next);
    try {
      localStorage.setItem(DUP_IGNORE_KEY, JSON.stringify(Array.from(next)));
    } catch {
      /* 存不下就只在本次忽略 */
    }
  };

  const mergeDuplicate = async (dup: DuplicateGroup) => {
    setMergingKey(dup.key);
    try {
      await onMergeProjects(dup.cards.map((c) => c.project.id));
    } finally {
      setMergingKey(null);
    }
  };

  // 隐私模式下项目名要按原始顺序编号，和其他页面保持一致
  const indexOf = useMemo(() => {
    const m = new Map<string, number>();
    projects.forEach((p, i) => m.set(p.project.id, i + 1));
    return m;
  }, [projects]);

  // 自己的 GitHub 账号：已连接就用登录名，否则取出现最多的仓库所有者
  const owner = useMemo(() => {
    if (ownerLogin) return ownerLogin.toLowerCase();
    const counts = new Map<string, number>();
    for (const p of projects) {
      const o = repoOwner(p.project.githubRepo);
      if (o) counts.set(o, (counts.get(o) ?? 0) + 1);
    }
    let best: string | null = null;
    let bestN = 1;
    for (const [o, n] of counts) {
      if (n > bestN) {
        best = o;
        bestN = n;
      }
    }
    return best;
  }, [projects, ownerLogin]);

  const isReference = (card: ProjectCardView) => {
    const o = repoOwner(card.project.githubRepo);
    return Boolean(owner && o && o !== owner);
  };

  const groups = useMemo(() => {
    const m = new Map<string, number>();
    for (const p of projects) {
      const g = p.project.groupName || "未分组";
      m.set(g, (m.get(g) ?? 0) + 1);
    }
    return Array.from(m.entries());
  }, [projects]);

  const visible = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const list = projects.filter((p) => {
      if (group !== "all" && (p.project.groupName || "未分组") !== group) return false;
      if (!q) return true;
      return [p.project.name, p.project.githubRepo ?? "", p.primaryPath ?? "", p.project.description]
        .join(" ")
        .toLowerCase()
        .includes(q);
    });
    const byRecent = (a: ProjectCardView, b: ProjectCardView) =>
      parseTimestamp(b.lastActivityAt) - parseTimestamp(a.lastActivityAt);
    list.sort((a, b) => {
      if (a.project.pinned !== b.project.pinned) return a.project.pinned ? -1 : 1;
      if (sort === "name") return a.project.name.localeCompare(b.project.name, "zh-CN");
      if (sort === "commits") return b.commits7d - a.commits7d || byRecent(a, b);
      return byRecent(a, b);
    });
    return list;
  }, [projects, group, filter, sort]);

  const active = visible.filter((p) => p.commits7d > 0 || p.sessions7d > 0);
  const quiet = visible.filter((p) => !(p.commits7d > 0 || p.sessions7d > 0));
  const quietShown = quietExpanded ? quiet : quiet.slice(0, QUIET_PREVIEW);
  const quietHidden = quiet.slice(QUIET_PREVIEW);

  const barMax = Math.max(1, ...active.flatMap((p) => p.sparkline30d ?? []));

  const stats = useMemo(
    () => ({
      active: projects.filter((p) => p.commits7d > 0 || p.sessions7d > 0).length,
      dirty: projects.filter((p) => dirtyCount(p.git) > 0).length,
    }),
    [projects],
  );

  const nameOf = (card: ProjectCardView) =>
    maskProjectLabel(
      card.project.name,
      privacyMasked,
      card.project.isPrivate,
      indexOf.get(card.project.id) ?? 1,
    );

  const repoOf = (card: ProjectCardView) => {
    if (card.project.githubRepo) return privacyMasked ? "owner/repo" : card.project.githubRepo;
    return card.primaryPath ? `本地 · ${maskPath(card.primaryPath, privacyMasked)}` : "本地 · 未绑定 GitHub";
  };

  const tagsOf = (card: ProjectCardView): ReactNode[] => {
    const tags: ReactNode[] = [];
    if (isReference(card)) {
      tags.push(
        <span key="ref" className="kf-tag" title="第三方仓库，只作参考">
          参考
        </span>,
      );
    }
    const lc = LIFECYCLE_TAG[card.project.lifecycleStatus];
    if (lc) {
      tags.push(
        <span key="lc" className="kf-tag">
          {lc}
        </span>,
      );
    }
    return tags;
  };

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

  return (
    <div className="flow-container">
      <header className="flow-hero">
        <div>
          <h1 className="flow-serif-title">项目</h1>
          <p className="flow-subtitle">
            {projects.length} 个项目 · {stats.active} 个本周有进展 · {stats.dirty} 个有未提交改动
          </p>
        </div>
        <div className="flow-actions">
          <button
            type="button"
            className="kf-btn"
            aria-expanded={showScanBar}
            onClick={() => setShowScanBar((v) => !v)}
          >
            <ScanSearch size={14} /> 扫描目录
          </button>
          <button type="button" className="kf-btn is-primary" onClick={() => onOpenProjectEditor(undefined)}>
            <Plus size={14} /> 添加项目
          </button>
        </div>
      </header>

      {showScanBar && (
        <div className="kf-lib-scan">
          <input
            className="kf-input ks-mono"
            placeholder="本地代码根目录，例如 P:\github"
            aria-label="要扫描的本地目录"
            value={scanInput}
            autoFocus
            onChange={(e) => setScanInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleScanSubmit();
              if (e.key === "Escape") setShowScanBar(false);
            }}
          />
          <button
            type="button"
            className="kf-btn is-primary"
            disabled={scanningRoot || !scanInput.trim()}
            onClick={() => void handleScanSubmit()}
          >
            {scanningRoot ? "扫描中…" : "扫描并导入"}
          </button>
          <button type="button" className="kf-btn is-ghost" onClick={() => setShowScanBar(false)}>
            取消
          </button>
        </div>
      )}

      {duplicates.map((dup) => {
        const names = Array.from(new Set(dup.cards.map(nameOf)));
        const label = names.length === 1 ? `「${names[0]}」` : names.map((n) => `「${n}」`).join("、");
        return (
          <div key={dup.key} className="kf-lib-notice" role="status">
            <Combine size={16} className="kf-lib-notice-icon" aria-hidden="true" />
            <div className="kf-lib-notice-text">
              <strong>发现重复项目</strong>
              <span>
                {label}有 {dup.cards.length} 个项目指向同一目录{" "}
                <span className="ks-mono">{maskPath(dup.path, privacyMasked)}</span>。
                合并后会话、提交、待办和手记都归到一个项目里，保留绑定了 GitHub 的那一个。
              </span>
            </div>
            <div className="kf-lib-notice-actions">
              <button
                type="button"
                className="kf-btn is-primary"
                disabled={mergingKey !== null}
                onClick={() => void mergeDuplicate(dup)}
              >
                {mergingKey === dup.key ? "合并中…" : "合并为一个"}
              </button>
              <button
                type="button"
                className="kf-btn is-ghost"
                disabled={mergingKey !== null}
                onClick={() => ignoreDuplicate(dup.key)}
              >
                忽略
              </button>
            </div>
          </div>
        );
      })}

      {projects.length === 0 ? (
        <div className="kf-empty">还没有项目。点「扫描目录」导入本地仓库，或手动添加一个。</div>
      ) : (
        <>
          <div className="kf-lib-toolbar">
            <div className="kf-lib-tabs" role="tablist" aria-label="按分组查看">
              {groups.length > 1 &&
                [["all", projects.length] as [string, number], ...groups].map(([g, n]) => (
                  <button
                    key={g}
                    type="button"
                    role="tab"
                    aria-selected={group === g}
                    className={`kf-lib-tab ${group === g ? "is-active" : ""}`}
                    onClick={() => setGroup(g)}
                  >
                    {g === "all" ? "全部" : g} <span className="ks-tnum">{n}</span>
                  </button>
                ))}
            </div>
            <div className="kf-lib-tools">
              <label className="kf-lib-filter">
                <Search size={14} aria-hidden="true" />
                <span className="kf-sr-only">筛选项目</span>
                <input
                  type="text"
                  placeholder="筛选项目…"
                  value={filter}
                  onChange={(e) => setFilter(e.target.value)}
                />
              </label>
              <label className="kf-lib-sort">
                <ArrowDownUp size={14} aria-hidden="true" />
                <span className="kf-sr-only">排序</span>
                <select value={sort} onChange={(e) => setSort(e.target.value as SortKey)}>
                  <option value="recent">最近活跃</option>
                  <option value="commits">本周提交</option>
                  <option value="name">名称</option>
                </select>
              </label>
            </div>
          </div>

          {visible.length === 0 ? (
            <div className="kf-empty">没有匹配「{filter.trim()}」的项目。</div>
          ) : (
            <>
              <section aria-label="本周有进展">
                <div className="kf-sec-head">
                  <h2>
                    本周有进展 <span className="kf-sec-count ks-tnum">{active.length}</span>
                  </h2>
                </div>
                {active.length === 0 ? (
                  <p className="kf-quiet-note">这周还没有项目有新的提交或 AI 会话。</p>
                ) : (
                  <div className="kf-lib-grid">
                    {active.map((card) => {
                      const { project, git } = card;
                      const tags = tagsOf(card);
                      return (
                        <button
                          key={project.id}
                          type="button"
                          className="kf-lib-card"
                          onClick={() => onSelectProject(project.id)}
                        >
                          <span className="kf-lib-card-head">
                            <span className="kf-lib-card-id">
                              <span className="kf-lib-card-name">
                                {project.pinned && <Pin size={13} className="kf-lib-pin" aria-label="已置顶" />}
                                <span className="kf-lib-ellipsis">{nameOf(card)}</span>
                                {tags}
                              </span>
                              <span className="kf-lib-card-repo ks-mono">{repoOf(card)}</span>
                            </span>
                            <span className="kf-lib-when">{formatWhen(card.lastActivityAt)}</span>
                          </span>

                          <ActivityBars values={card.sparkline30d ?? []} max={barMax} />

                          <span className="kf-lib-card-state">
                            {git && <span className="kf-lib-branch ks-mono">{git.branch}</span>}
                            <GitState git={git} />
                            {card.openPrs > 0 && <span>{card.openPrs} 个 PR</span>}
                            {card.openIssues > 0 && <span>{card.openIssues} 个 Issue</span>}
                          </span>

                          <span className="kf-lib-card-foot">
                            <span className="kf-lib-sources">
                              {card.aiSourceCounts.length === 0
                                ? "暂无 AI 会话"
                                : card.aiSourceCounts.map((sc) => (
                                    <span key={sc.source}>
                                      <span
                                        className={`flow-dot ${SOURCE_META[sc.source]?.className ?? ""}`}
                                        aria-hidden="true"
                                      />
                                      {SOURCE_NAME[sc.source] ?? sc.source} {sc.count}
                                    </span>
                                  ))}
                            </span>
                            <span className="kf-lib-week">
                              {card.commits7d > 0
                                ? `本周 ${card.commits7d} 次提交`
                                : `本周 ${card.sessions7d} 场会话`}
                            </span>
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </section>

              {quiet.length > 0 && (
                <section aria-label="安静中">
                  <div className="kf-sec-head">
                    <h2>
                      安静中 <span className="kf-sec-count ks-tnum">{quiet.length}</span>
                    </h2>
                  </div>
                  <table className="kf-lib-table">
                    <thead>
                      <tr>
                        <th scope="col">项目</th>
                        <th scope="col" className="kf-lib-col-repo">
                          仓库
                        </th>
                        <th scope="col">分支</th>
                        <th scope="col">状态</th>
                        <th scope="col" className="is-right">
                          最后活动
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {quietShown.map((card) => (
                        <tr key={card.project.id} onClick={() => onSelectProject(card.project.id)}>
                          <td>
                            <span className="kf-lib-row-name">
                              {card.project.pinned && (
                                <Pin size={13} className="kf-lib-pin" aria-label="已置顶" />
                              )}
                              <button
                                type="button"
                                className="kf-lib-name-btn"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onSelectProject(card.project.id);
                                }}
                              >
                                {nameOf(card)}
                              </button>
                              {tagsOf(card)}
                            </span>
                          </td>
                          <td className="kf-lib-col-repo ks-mono">{repoOf(card)}</td>
                          <td className="ks-mono">{card.git?.branch ?? "—"}</td>
                          <td>
                            <GitState git={card.git} compact />
                          </td>
                          <td className="is-right kf-lib-muted">{formatWhen(card.lastActivityAt)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  {quietHidden.length > 0 && (
                    <button
                      type="button"
                      className="kf-btn is-ghost is-sm kf-list-more"
                      aria-expanded={quietExpanded}
                      onClick={() => setQuietExpanded((v) => !v)}
                    >
                      {quietExpanded ? (
                        <>
                          <ChevronUp size={14} /> 收起
                        </>
                      ) : (
                        <>
                          <ChevronDown size={14} />
                          展开其余 {quietHidden.length} 个 ·{" "}
                          {quietHidden
                            .slice(0, 4)
                            .map((c) => nameOf(c))
                            .join("、")}
                          {quietHidden.length > 4 ? " 等" : ""}
                        </>
                      )}
                    </button>
                  )}
                </section>
              )}
            </>
          )}
        </>
      )}
    </div>
  );
}
