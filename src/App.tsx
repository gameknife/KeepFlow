import { useCallback, useEffect, useRef, useState } from "react";
import {
  BookOpen,
  ChevronLeft,
  ChevronRight,
  FolderGit2,
  GitPullRequest,
  MessageSquareText,
  Route,
  Sunrise,
} from "lucide-react";
import {
  applySuiteAppearance,
  loadSuiteAppearance,
  saveSuiteAppearance,
  watchSystemTheme,
  type ResolvedTheme,
  type SuiteAppearance,
} from "@keep-suite/tokens";
import {
  BrandLockup,
  OverlayTitlebar,
  UpdatePrompt,
  UtilityCluster,
  useAppUpdate,
  useCosSync,
} from "@keep-suite/ui";
import {
  flowApi,
  flowCosSyncApi,
  flowUpdateApi,
  flowWindowActions,
  isTauriRuntime,
} from "./api";
import { ChronicleView } from "./components/ChronicleView";
import { CollabView } from "./components/CollabView";
import {
  CreateIssueDrawer,
  CreatePrDrawer,
  IssueDetailDrawer,
  NoteEditorDrawer,
  PrDetailDrawer,
  ProjectEditorDrawer,
  SessionDetailDrawer,
} from "./components/Drawers";
import { OverviewView } from "./components/OverviewView";
import { ProjectsView } from "./components/ProjectsView";
import { ReviewView } from "./components/ReviewView";
import { SessionsView } from "./components/SessionsView";
import { SettingsSheet, type SettingsTab } from "./components/SettingsSheet";
import type {
  DashboardOverview,
  DevNoteRecord,
  FlowView,
  GhIssueRecord,
  GhPrRecord,
  ProjectCardView,
  ProjectWorkspaceDetail,
} from "./types";

const APPEARANCE_KEY = "keepflow.appearance.v1";

export function App() {
  const [appearance, setAppearance] = useState<SuiteAppearance>(() =>
    loadSuiteAppearance(APPEARANCE_KEY, "warm", "light"),
  );
  const [resolvedTheme, setResolvedTheme] = useState<ResolvedTheme>("light");
  const [collapsed, setCollapsed] = useState(false);
  const [privacyMasked, setPrivacyMasked] = useState(false);
  const [view, setView] = useState<FlowView>("overview");
  const [chronicleProjectId, setChronicleProjectId] = useState<string | null>(null);

  const [dashboard, setDashboard] = useState<DashboardOverview | null>(null);
  const [projects, setProjects] = useState<ProjectCardView[]>([]);
  const [selectedWorkspace, setSelectedWorkspace] = useState<ProjectWorkspaceDetail | null>(null);
  const mainRef = useRef<HTMLElement | null>(null);
  const workspaceProjectId = selectedWorkspace?.card.project.id ?? null;

  // 换页面、进出项目详情时回到顶部，避免停在上一页的滚动位置
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 });
  }, [view, workspaceProjectId]);
  const [loadingWorkspace, setLoadingWorkspace] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [refreshToken, setRefreshToken] = useState(0);

  // Drawers & Modals
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [sessionSearchSignal, setSessionSearchSignal] = useState(0);
  const [activePr, setActivePr] = useState<GhPrRecord | null>(null);
  const [activeIssue, setActiveIssue] = useState<GhIssueRecord | null>(null);
  const [createIssueState, setCreateIssueState] = useState<{
    open: boolean;
    projectId?: string;
    title?: string;
    body?: string;
    sourceNoteId?: string;
  }>({ open: false });
  const [createPrState, setCreatePrState] = useState<{
    open: boolean;
    projectId?: string;
  }>({ open: false });
  const [projectEditorState, setProjectEditorState] = useState<{
    open: boolean;
    card?: ProjectCardView;
  }>({ open: false });
  const [noteEditorState, setNoteEditorState] = useState<{
    open: boolean;
    projectId?: string;
    note?: DevNoteRecord;
  }>({ open: false });
  const [settingsState, setSettingsState] = useState<{
    open: boolean;
    tab: SettingsTab;
  }>({ open: false, tab: "workspace" });

  const [toast, setToast] = useState<{ msg: string; isError?: boolean } | null>(null);

  const showToast = useCallback((msg: string, isError = false) => {
    setToast({ msg, isError });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 3600);
    return () => window.clearTimeout(t);
  }, [toast]);

  // Appearance application
  useEffect(() => {
    setResolvedTheme(applySuiteAppearance(appearance));
    saveSuiteAppearance(APPEARANCE_KEY, appearance);
    if (appearance.themeMode !== "system") return;
    return watchSystemTheme(() => {
      setResolvedTheme(applySuiteAppearance(appearance));
    });
  }, [appearance]);

  const loadCoreData = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [dash, projs] = await Promise.all([
        flowApi.getDashboard(),
        flowApi.listProjects(),
      ]);
      setDashboard(dash);
      setProjects(projs);
      setRefreshToken((n) => n + 1);
    } catch (e) {
      showToast(`读取本地数据失败: ${String(e)}`, true);
    }
  }, [showToast]);

  const openProjectWorkspace = useCallback(
    async (projectId: string) => {
      setView("projects");
      setLoadingWorkspace(true);
      try {
        const ws = await flowApi.getProjectWorkspace(projectId);
        setSelectedWorkspace(ws);
      } catch (e) {
        showToast(`打开项目详情失败: ${String(e)}`, true);
      } finally {
        setLoadingWorkspace(false);
      }
    },
    [showToast],
  );

  const handleScanAll = useCallback(
    async (forceSessions = false) => {
      if (!isTauriRuntime()) return;
      setScanning(true);
      try {
        const rep = await flowApi.scanWorkspaceAndSessions(forceSessions);
        await loadCoreData();
        if (selectedWorkspace) {
          const ws = await flowApi.getProjectWorkspace(selectedWorkspace.card.project.id);
          setSelectedWorkspace(ws);
        }
        showToast(
          `盘点完成：新增 ${rep.projectsDiscovered} / 更新 ${rep.projectsUpdated} 项目，索引 ${rep.sessionsIndexed} 场会话，建立 ${rep.linksCreated} 条关联`,
        );
      } catch (e) {
        showToast(`扫描失败: ${String(e)}`, true);
      } finally {
        setScanning(false);
      }
    },
    [loadCoreData, selectedWorkspace, showToast],
  );

  const handleSyncGithubAll = useCallback(async () => {
    try {
      const [synced, warns] = await flowApi.githubSyncAll();
      await loadCoreData();
      if (selectedWorkspace) {
        const ws = await flowApi.getProjectWorkspace(selectedWorkspace.card.project.id);
        setSelectedWorkspace(ws);
      }
      if (warns.length > 0) {
        showToast(`已同步 ${synced} 仓，另有 ${warns.length} 条提示：${warns[0]}`, true);
      } else {
        showToast(`GitHub 已同步 ${synced} 个绑定仓库`);
      }
    } catch (e) {
      showToast(String(e), true);
    }
  }, [loadCoreData, selectedWorkspace, showToast]);

  const cosSync = useCosSync({
    api: flowCosSyncApi,
    onDataRefreshed: () => {
      void loadCoreData();
    },
    onOpenSettings: () => setSettingsState({ open: true, tab: "sync" }),
  });

  const appUpdate = useAppUpdate(flowUpdateApi, {
    enabled: isTauriRuntime(),
  });

  // Initial boot: load DB immediately, then silently trigger incremental scan if empty or fresh
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let alive = true;
    (async () => {
      await loadCoreData();
      if (!alive) return;
      try {
        await flowApi.scanWorkspaceAndSessions(false);
        if (alive) await loadCoreData();
      } catch {
        // non-fatal startup scan
      }
    })();
    return () => {
      alive = false;
    };
  }, [loadCoreData]);

  // Global keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setView("sessions");
        setSessionSearchSignal((n) => n + 1);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const availableAiCount = dashboard?.aiSources.filter((s) => s.available).length ?? 0;
  const totalOpenCollab = (dashboard?.openPrs ?? 0) + (dashboard?.openIssues ?? 0);

  return (
    <>
      {isTauriRuntime() && <OverlayTitlebar actions={flowWindowActions} />}
      {isTauriRuntime() && (
        <UpdatePrompt api={flowUpdateApi} appName="知脉" controller={appUpdate} />
      )}

      <div className={`flow-shell ${collapsed ? "is-collapsed" : ""}`}>
        <aside className="flow-sidebar">
          <div className="flow-sidebar-head">
            <BrandLockup appId="keepflow" theme={resolvedTheme} collapsed={collapsed} />
            {!collapsed && (
              <button
                type="button"
                className="flow-collapse-btn"
                title="收起侧栏"
                onClick={() => setCollapsed(true)}
              >
                <ChevronLeft size={15} />
              </button>
            )}
          </div>

          {collapsed && (
            <div style={{ display: "flex", justifyContent: "center", paddingBottom: 4 }}>
              <button
                type="button"
                className="flow-collapse-btn"
                title="展开侧栏"
                onClick={() => setCollapsed(false)}
              >
                <ChevronRight size={15} />
              </button>
            </div>
          )}

          <nav className="flow-nav" aria-label="主导航">
            {(
              [
                ["overview", "今日", Sunrise, 0],
                ["projects", "项目", FolderGit2, dashboard?.dirtyProjects ?? 0],
                ["sessions", "会话", MessageSquareText, 0],
                ["collab", "协作", GitPullRequest, totalOpenCollab],
                ["chronicle", "演进", Route, 0],
                ["review", "复盘", BookOpen, 0],
              ] as const
            ).map(([id, label, Icon, badge]) => (
              <button
                key={id}
                type="button"
                className={`flow-nav-item ${view === id ? "is-active" : ""}`}
                title={label}
                onClick={() => {
                  setView(id);
                  if (id === "projects") setSelectedWorkspace(null);
                }}
              >
                <Icon size={17} strokeWidth={1.8} />
                {!collapsed && <span>{label}</span>}
                {!collapsed && badge > 0 && <span className="flow-nav-badge ks-tnum">{badge}</span>}
              </button>
            ))}
          </nav>

          <div className="flow-sidebar-foot">
            {!collapsed && (
              <div
                className="flow-status-pill"
                onClick={() => setSettingsState({ open: true, tab: "workspace" })}
                title="点击管理 GitHub 与三端 AI 源路径"
              >
                <div className="flow-status-line">
                  <span
                    className={`flow-dot ${dashboard?.githubAuth.configured ? "is-ok" : ""}`}
                  />
                  <span>
                    {dashboard?.githubAuth.configured
                      ? `GitHub · @${privacyMasked ? "•••" : dashboard.githubAuth.username ?? "已连"}`
                      : "GitHub 未连接"}
                  </span>
                </div>
                <div className="flow-status-line" style={{ color: "var(--ks-muted)" }}>
                  <span className="flow-dot is-claude" />
                  <span className="flow-dot is-codex" />
                  <span className="flow-dot is-ag" />
                  <span>{availableAiCount} / 3 个 AI 源已就绪</span>
                </div>
              </div>
            )}

            <UtilityCluster
              syncState={cosSync.indicatorState}
              syncTitle={cosSync.indicatorTitle}
              onSyncClick={cosSync.handleQuickIndicatorClick}
              theme={resolvedTheme}
              onToggleTheme={() =>
                setAppearance((prev) => ({
                  ...prev,
                  themeMode: resolvedTheme === "dark" ? "light" : "dark",
                }))
              }
              privacyMasked={privacyMasked}
              onTogglePrivacy={() => setPrivacyMasked((v) => !v)}
              onOpenSettings={() => setSettingsState({ open: true, tab: "workspace" })}
            />
          </div>
        </aside>

        <main className="flow-main" ref={mainRef}>

          {view === "overview" && (
            <OverviewView
              data={dashboard}
              projects={projects}
              refreshToken={refreshToken}
              scanning={scanning}
              privacyMasked={privacyMasked}
              onScanAll={() => void handleScanAll(false)}
              onOpenNewNote={() => setNoteEditorState({ open: true })}
              onOpenProject={(pid) => void openProjectWorkspace(pid)}
              onOpenSession={(sid) => setActiveSessionId(sid)}
              onGoSessions={() => setView("sessions")}
              onGoCollab={() => setView("collab")}
              onOpenGithubSettings={() => setSettingsState({ open: true, tab: "github" })}
              onToast={showToast}
            />
          )}

          {view === "projects" && (
            <ProjectsView
              projects={projects}
              ownerLogin={dashboard?.githubAuth.username ?? null}
              selectedWorkspace={selectedWorkspace}
              loadingWorkspace={loadingWorkspace}
              privacyMasked={privacyMasked}
              onSelectProject={(pid) => void openProjectWorkspace(pid)}
              onBackToList={() => setSelectedWorkspace(null)}
              onScanRoot={async (rootPath) => {
                const rep = await flowApi.scanSingleRoot(rootPath);
                await loadCoreData();
                showToast(
                  `已扫描目录：发现 ${rep.projectsDiscovered} 新项目，更新 ${rep.projectsUpdated} 项目`,
                );
              }}
              onOpenProjectEditor={(card) => setProjectEditorState({ open: true, card })}
              onRefreshProject={async (pid) => {
                const ws = await flowApi.refreshProjectGit(pid);
                setSelectedWorkspace(ws);
                await loadCoreData();
              }}
              onSyncProjectGithub={async (pid) => {
                try {
                  const ws = await flowApi.githubSyncProject(pid);
                  setSelectedWorkspace(ws);
                  await loadCoreData();
                  showToast("已同步该项目 GitHub Issues / PR / Releases");
                } catch (e) {
                  showToast(String(e), true);
                }
              }}
              onOpenSession={(sid) => setActiveSessionId(sid)}
              onOpenCreateIssue={(pid) => setCreateIssueState({ open: true, projectId: pid })}
              onOpenCreatePr={(pid) => setCreatePrState({ open: true, projectId: pid })}
              onOpenIssueDetail={(issue) => setActiveIssue(issue)}
              onOpenPrDetail={(pr) => setActivePr(pr)}
              onOpenNoteEditor={(pid, note) => setNoteEditorState({ open: true, projectId: pid, note })}
              onOpenChronicle={(pid) => {
                setChronicleProjectId(pid);
                setView("chronicle");
              }}
              onMergeProjects={async (ids) => {
                try {
                  const kept = await flowApi.mergeProjects(ids);
                  await loadCoreData();
                  showToast(`已合并为一个项目：${kept.name}`);
                } catch (e) {
                  showToast(String(e), true);
                }
              }}
              onToast={showToast}
            />
          )}

          {view === "sessions" && (
            <SessionsView
              projects={projects}
              aiSources={dashboard?.aiSources ?? []}
              privacyMasked={privacyMasked}
              refreshToken={refreshToken}
              searchFocusSignal={sessionSearchSignal}
              onOpenProject={(pid) => void openProjectWorkspace(pid)}
              onCreateIssueFromSession={(pid, title, body) =>
                setCreateIssueState({ open: true, projectId: pid, title, body })
              }
              onRescanSessions={() => handleScanAll(true)}
              onToast={showToast}
            />
          )}

          {view === "collab" && (
            <CollabView
              projects={projects}
              githubAuth={dashboard?.githubAuth ?? null}
              privacyMasked={privacyMasked}
              refreshToken={refreshToken}
              onSyncGithubAll={handleSyncGithubAll}
              onOpenSettingsGithub={() => setSettingsState({ open: true, tab: "github" })}
              onOpenCreateIssue={(pid) => setCreateIssueState({ open: true, projectId: pid })}
              onOpenCreatePr={(pid) => setCreatePrState({ open: true, projectId: pid })}
              onOpenIssueDetail={(issue) => setActiveIssue(issue)}
              onOpenPrDetail={(pr) => setActivePr(pr)}
            />
          )}

          {view === "chronicle" && (
            <ChronicleView
              projects={projects}
              initialProjectId={chronicleProjectId}
              privacyMasked={privacyMasked}
              resolvedTheme={resolvedTheme}
              refreshToken={refreshToken}
              onOpenSession={(sid) => setActiveSessionId(sid)}
              onRefreshProjectGit={async (pid) => {
                await flowApi.refreshProjectGit(pid);
                await loadCoreData();
              }}
              onToast={showToast}
            />
          )}

          {view === "review" && (
            <ReviewView
              projects={projects}
              heatmap={dashboard?.heatmap ?? []}
              privacyMasked={privacyMasked}
              refreshToken={refreshToken}
              onOpenProject={(pid) => void openProjectWorkspace(pid)}
              onOpenSession={(sid) => setActiveSessionId(sid)}
              onOpenNoteEditor={(pid, note) =>
                setNoteEditorState({ open: true, projectId: pid, note })
              }
              onConvertNoteToIssue={(note) =>
                setCreateIssueState({
                  open: true,
                  projectId: note.projectId ?? undefined,
                  title: note.title,
                  body: note.content,
                  sourceNoteId: note.id,
                })
              }
              onRefreshAll={() => void loadCoreData()}
              onToast={showToast}
            />
          )}
        </main>
      </div>

      {/* Interactive FocusSheets */}
      <SessionDetailDrawer
        sessionId={activeSessionId}
        privacyMasked={privacyMasked}
        onClose={() => setActiveSessionId(null)}
        onOpenProject={(pid) => {
          setActiveSessionId(null);
          void openProjectWorkspace(pid);
        }}
        onCreateIssueFromSession={(pid, title, body) => {
          setActiveSessionId(null);
          setCreateIssueState({ open: true, projectId: pid, title, body });
        }}
        onToast={showToast}
      />

      <PrDetailDrawer
        pr={activePr}
        privacyMasked={privacyMasked}
        onClose={() => setActivePr(null)}
        onChanged={() => {
          void loadCoreData();
          if (selectedWorkspace) {
            void openProjectWorkspace(selectedWorkspace.card.project.id);
          }
        }}
        onToast={showToast}
      />

      <IssueDetailDrawer
        issue={activeIssue}
        privacyMasked={privacyMasked}
        onClose={() => setActiveIssue(null)}
        onChanged={() => {
          void loadCoreData();
          if (selectedWorkspace) {
            void openProjectWorkspace(selectedWorkspace.card.project.id);
          }
        }}
        onToast={showToast}
      />

      <CreateIssueDrawer
        open={createIssueState.open}
        projects={projects}
        defaultProjectId={createIssueState.projectId}
        initialTitle={createIssueState.title}
        initialBody={createIssueState.body}
        sourceNoteId={createIssueState.sourceNoteId}
        onClose={() => setCreateIssueState({ open: false })}
        onCreated={() => {
          void loadCoreData();
          if (selectedWorkspace) {
            void openProjectWorkspace(selectedWorkspace.card.project.id);
          }
        }}
        onToast={showToast}
      />

      <CreatePrDrawer
        open={createPrState.open}
        projects={projects}
        defaultProjectId={createPrState.projectId}
        onClose={() => setCreatePrState({ open: false })}
        onCreated={() => {
          void loadCoreData();
          if (selectedWorkspace) {
            void openProjectWorkspace(selectedWorkspace.card.project.id);
          }
        }}
        onToast={showToast}
      />

      <ProjectEditorDrawer
        open={projectEditorState.open}
        card={projectEditorState.card}
        onClose={() => setProjectEditorState({ open: false })}
        onSaved={() => {
          void loadCoreData();
          if (selectedWorkspace) {
            void openProjectWorkspace(selectedWorkspace.card.project.id);
          }
        }}
        onDeleted={() => {
          setSelectedWorkspace(null);
          void loadCoreData();
        }}
        onToast={showToast}
      />

      <NoteEditorDrawer
        open={noteEditorState.open}
        projects={projects}
        defaultProjectId={noteEditorState.projectId}
        note={noteEditorState.note}
        onClose={() => setNoteEditorState({ open: false })}
        onSaved={() => {
          void loadCoreData();
          if (selectedWorkspace) {
            void openProjectWorkspace(selectedWorkspace.card.project.id);
          }
        }}
        onToast={showToast}
      />

      <SettingsSheet
        open={settingsState.open}
        initialTab={settingsState.tab}
        appearance={appearance}
        onChangeAppearance={setAppearance}
        sync={cosSync}
        update={appUpdate}
        githubAuth={dashboard?.githubAuth ?? null}
        onClose={() => setSettingsState((s) => ({ ...s, open: false }))}
        onSettingsSaved={() => void handleScanAll(false)}
        onGithubAuthChanged={() => void loadCoreData()}
        onToast={showToast}
      />

      {toast && (
        <div className={`kf-toast ${toast.isError ? "is-error" : ""}`} role="status">
          {toast.msg}
        </div>
      )}
    </>
  );
}
