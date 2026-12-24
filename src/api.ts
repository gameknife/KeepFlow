import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  CosSyncApi,
  OverlayWindowActions,
  UpdateApi,
  UpdateInfo,
  UpdateProgress,
} from "@keep-suite/ui";
import type {
  AiSessionDetail,
  AiSessionSummary,
  AiToolCallDetail,
  AppSettings,
  ChecklistItem,
  ChronicleDraft,
  CreateIssueInput,
  CreatePrInput,
  DashboardOverview,
  DevNoteRecord,
  GhAuthStatus,
  GhComment,
  GhIssueRecord,
  GhPrDetail,
  GhPrRecord,
  GhReleaseRecord,
  PrDraftSuggestion,
  ProjectCardView,
  ProjectChronicle,
  ProjectRecord,
  ProjectWorkspaceDetail,
  ReviewReport,
  SaveChronicleDraftInput,
  ScanReport,
  ScheduledResumeJob,
  ScheduleResumeInput,
  SessionLimitStatus,
  TimelineEvent,
  UpsertNoteInput,
  UpsertProjectInput,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const flowApi = {
  getDashboard: (): Promise<DashboardOverview> => invoke("get_dashboard"),
  listDayEvents: (dayKey: string): Promise<TimelineEvent[]> =>
    invoke("list_day_events", { dayKey }),
  listProjects: (): Promise<ProjectCardView[]> => invoke("list_projects"),
  getProjectWorkspace: (projectId: string): Promise<ProjectWorkspaceDetail> =>
    invoke("get_project_workspace", { projectId }),
  upsertProject: (input: UpsertProjectInput): Promise<ProjectRecord> =>
    invoke("upsert_project", { input }),
  deleteProject: (projectId: string): Promise<void> =>
    invoke("delete_project", { projectId }),
  /** 把指向同一目录的几个项目合成一个，返回保留下来的项目 */
  mergeProjects: (projectIds: string[]): Promise<ProjectRecord> =>
    invoke("merge_projects", { projectIds }),
  scanWorkspaceAndSessions: (forceSessions = false): Promise<ScanReport> =>
    invoke("scan_workspace_and_sessions", { forceSessions }),
  scanSingleRoot: (rootPath: string): Promise<ScanReport> =>
    invoke("scan_single_root", { rootPath }),
  refreshProjectGit: (projectId: string): Promise<ProjectWorkspaceDetail> =>
    invoke("refresh_project_git", { projectId }),
  gitPullProject: (projectId: string): Promise<string> =>
    invoke("git_pull_project", { projectId }),
  openProjectEditor: (path: string): Promise<void> =>
    invoke("open_project_editor", { path }),
  openProjectFolder: (path: string): Promise<void> =>
    invoke("open_project_folder", { path }),
  openProjectTerminal: (path: string, initialCommand?: string | null): Promise<void> =>
    invoke("open_project_terminal", { path, initialCommand: initialCommand ?? null }),
  searchSessions: (params: {
    query?: string;
    source?: string;
    projectId?: string;
    limit?: number;
  }): Promise<AiSessionSummary[]> => invoke("search_sessions", params),
  getSessionDetail: (sessionId: string): Promise<AiSessionDetail> =>
    invoke("get_session_detail", { sessionId }),
  getSessionToolGroup: (sessionId: string, groupIndex: number): Promise<AiToolCallDetail[]> =>
    invoke("get_session_tool_group", { sessionId, groupIndex }),
  readSessionArtifact: (artifactPath: string): Promise<string> =>
    invoke("read_session_artifact", { artifactPath }),
  checkSessionLimit: (sessionId: string): Promise<SessionLimitStatus> =>
    invoke("check_session_limit", { sessionId }),
  scheduleSessionResume: (input: ScheduleResumeInput): Promise<ScheduledResumeJob> =>
    invoke("schedule_session_resume", { input }),
  cancelSessionResume: (jobId: string): Promise<void> =>
    invoke("cancel_session_resume", { jobId }),
  triggerSessionResumeNow: (
    sessionId: string,
    targetMode: "auto" | "desktop" | "cli",
    prompt: string,
  ): Promise<ScheduledResumeJob> =>
    invoke("trigger_session_resume_now", { sessionId, targetMode, prompt }),
  listScheduledResumes: (): Promise<ScheduledResumeJob[]> =>
    invoke("list_scheduled_resumes"),
  onSessionResumeUpdated: (cb: (job: ScheduledResumeJob) => void) =>
    listen<ScheduledResumeJob>("session-resume-updated", (e) => cb(e.payload)),

  // GitHub
  githubAuthStatus: (): Promise<GhAuthStatus> => invoke("github_auth_status"),
  githubSaveToken: (token: string): Promise<GhAuthStatus> =>
    invoke("github_save_token", { token }),
  githubClearToken: (): Promise<void> => invoke("github_clear_token"),
  githubSyncAll: (): Promise<[number, string[]]> => invoke("github_sync_all"),
  githubSyncProject: (projectId: string): Promise<ProjectWorkspaceDetail> =>
    invoke("github_sync_project", { projectId }),
  listGithubIssues: (projectId?: string, state?: string): Promise<GhIssueRecord[]> =>
    invoke("list_github_issues", { projectId: projectId ?? null, state: state ?? null }),
  listGithubPrs: (projectId?: string, state?: string): Promise<GhPrRecord[]> =>
    invoke("list_github_prs", { projectId: projectId ?? null, state: state ?? null }),
  listGithubReleases: (): Promise<GhReleaseRecord[]> => invoke("list_github_releases"),
  githubCreateIssue: (input: CreateIssueInput): Promise<GhIssueRecord> =>
    invoke("github_create_issue", { input }),
  githubUpdateIssueState: (
    projectId: string,
    number: number,
    state: "open" | "closed",
  ): Promise<GhIssueRecord> => invoke("github_update_issue_state", { projectId, number, state }),
  githubListIssueComments: (projectId: string, number: number): Promise<GhComment[]> =>
    invoke("github_list_issue_comments", { projectId, number }),
  githubPostComment: (
    projectId: string,
    number: number,
    body: string,
  ): Promise<GhComment> => invoke("github_post_comment", { projectId, number, body }),
  githubGetPrDetail: (projectId: string, number: number): Promise<GhPrDetail> =>
    invoke("github_get_pr_detail", { projectId, number }),
  githubMergePr: (
    projectId: string,
    number: number,
    mergeMethod: "squash" | "merge" | "rebase",
  ): Promise<string> => invoke("github_merge_pr", { projectId, number, mergeMethod }),
  githubSuggestPrDraft: (projectId: string): Promise<PrDraftSuggestion> =>
    invoke("github_suggest_pr_draft", { projectId }),
  githubCreatePr: (input: CreatePrInput): Promise<GhPrRecord> =>
    invoke("github_create_pr", { input }),

  // Checklist, Notes, Review & Settings
  upsertChecklistItem: (
    projectId: string,
    itemId: string | null,
    text: string,
    done: boolean,
  ): Promise<ChecklistItem> =>
    invoke("upsert_checklist_item", { projectId, itemId, text, done }),
  deleteChecklistItem: (id: string): Promise<void> =>
    invoke("delete_checklist_item", { id }),
  listDevNotes: (projectId?: string, limit = 80): Promise<DevNoteRecord[]> =>
    invoke("list_dev_notes", { projectId: projectId ?? null, limit }),
  upsertDevNote: (input: UpsertNoteInput): Promise<DevNoteRecord> =>
    invoke("upsert_dev_note", { input }),
  deleteDevNote: (id: string): Promise<void> => invoke("delete_dev_note", { id }),
  getReviewReport: (rangeDays: number): Promise<ReviewReport> =>
    invoke("get_review_report", { rangeDays }),
  getProjectChronicle: (params: {
    projectId: string;
    scopeKeyword?: string | null;
    fromDate?: string | null;
    toDate?: string | null;
  }): Promise<ProjectChronicle> =>
    invoke("get_project_chronicle", {
      projectId: params.projectId,
      scopeKeyword: params.scopeKeyword ?? null,
      fromDate: params.fromDate ?? null,
      toDate: params.toDate ?? null,
    }),
  saveChronicleDraft: (input: SaveChronicleDraftInput): Promise<ChronicleDraft> =>
    invoke("save_chronicle_draft", { input }),
  deleteChronicleDraft: (projectId: string, scopeKeyword: string): Promise<void> =>
    invoke("delete_chronicle_draft", { projectId, scopeKeyword }),
  saveChronicleImage: (dataUrl: string): Promise<string> =>
    invoke("save_chronicle_image", { dataUrl }),
  loadChronicleImage: (imageId: string): Promise<string> =>
    invoke("load_chronicle_image", { imageId }),
  openShareFolder: (): Promise<void> => invoke("open_share_folder"),
  savePosterPng: (filename: string, base64Png: string): Promise<string> =>
    invoke("save_poster_png", { filename, base64Png }),
  getSettings: (): Promise<AppSettings> => invoke("get_settings"),
  saveSettings: (settings: AppSettings): Promise<void> =>
    invoke("save_settings", { settings }),
  openExternal: (url: string): Promise<void> => invoke("open_external", { url }),
};

export const flowWindowActions: OverlayWindowActions = {
  startDragging: () => invoke("win_start_drag"),
  minimize: () => invoke("win_minimize"),
  toggleMaximize: () => invoke<boolean>("win_toggle_maximize"),
  close: () => invoke("win_close"),
};

export const flowCosSyncApi: CosSyncApi = {
  status: () => invoke("sync_status"),
  setupCreate: (req) => invoke("sync_setup_create", { req }),
  setupLink: (req) => invoke("sync_setup_link", { req }),
  generateShareCode: (syncPassword) =>
    invoke("sync_share_code_generate", { req: { sync_password: syncPassword } }),
  testConnection: () => invoke("sync_test_connection"),
  reconcile: () => invoke("sync_reconcile"),
  pollRemoteUpdate: () => invoke("sync_poll_remote_update"),
  resolveConflict: (action) => invoke("sync_resolve_conflict", { req: { action } }),
  setAutoPolicy: (req) => invoke("sync_set_auto_policy", { req }),
};

export const flowUpdateApi: UpdateApi = {
  check: () => invoke<UpdateInfo | null>("keep_update_check"),
  install: () => invoke<void>("keep_update_install"),
  openNotes: () => invoke<void>("keep_update_open_notes"),
  onProgress: (cb) => listen<UpdateProgress>("keep-update-progress", (e) => cb(e.payload)),
};

// ── Display & Privacy Helpers ──

export const SOURCE_META: Record<
  string,
  { label: string; short: string; className: string }
> = {
  claude: { label: "Claude Code", short: "Claude", className: "is-claude" },
  codex: { label: "Codex", short: "Codex", className: "is-codex" },
  antigravity: { label: "Antigravity", short: "AGY", className: "is-ag" },
  git: { label: "Git", short: "Git", className: "is-git" },
  github: { label: "GitHub", short: "GH", className: "is-gh" },
  note: { label: "手记", short: "手记", className: "is-note" },
};

export const LIFECYCLE_LABEL: Record<string, string> = {
  idea: "构想",
  active: "活跃",
  maintenance: "维护",
  paused: "搁置",
  archived: "归档",
};

export function formatRelativeTime(iso: string | null | undefined): string {
  if (!iso) return "暂无记录";
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return iso.slice(0, 16);
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 60) return "刚刚";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)} 分钟前`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)} 小时前`;
  const days = Math.floor(diffSec / 86400);
  if (days < 30) return `${days} 天前`;
  return iso.slice(0, 10);
}

export function formatShortDateTime(iso: string | null | undefined): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 16);
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  const mi = String(d.getMinutes()).padStart(2, "0");
  return `${mm}-${dd} ${hh}:${mi}`;
}

export function formatTokens(n: number): string {
  if (!n || n <= 0) return "0";
  if (n >= 1_000_000_000) return `${(n / 1_000_000_000).toFixed(2)}B`;
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

export interface TokenBreakdown {
  total: number;
  input: number;
  uncachedInput: number;
  cacheRead: number;
  cacheWrite: number;
  output: number;
  uncachedTotal: number;
  cacheHitRate: number | null;
}

export function computeTokenStats(
  tokenInput: number,
  tokenCacheRead: number,
  tokenCacheWrite: number,
  tokenOutput: number,
): TokenBreakdown {
  const input = Math.max(0, tokenInput || 0);
  const cacheRead = Math.min(input, Math.max(0, tokenCacheRead || 0));
  const cacheWrite = Math.max(0, tokenCacheWrite || 0);
  const output = Math.max(0, tokenOutput || 0);
  const uncachedInput = Math.max(0, input - cacheRead);
  const total = input + output;
  const uncachedTotal = uncachedInput + output;
  const cacheHitRate = input > 0 ? (cacheRead / input) * 100 : null;
  return {
    total,
    input,
    uncachedInput,
    cacheRead,
    cacheWrite,
    output,
    uncachedTotal,
    cacheHitRate,
  };
}

export function formatPercent(rate: number | null): string {
  if (rate === null || Number.isNaN(rate)) return "—";
  if (rate === 0) return "0%";
  if (rate >= 99.95) return "100%";
  return `${rate.toFixed(1)}%`;
}

export function formatTokenTooltip(stats: TokenBreakdown): string {
  const cw = stats.cacheWrite > 0 ? `（含缓存写入 ${formatTokens(stats.cacheWrite)}）` : "";
  return [
    `总消耗: ${formatTokens(stats.total)}`,
    `输入合计: ${formatTokens(stats.input)}（缓存命中 ${formatTokens(stats.cacheRead)} / 未命中 ${formatTokens(stats.uncachedInput)}${cw}）`,
    `输出: ${formatTokens(stats.output)}`,
    `非缓存净消耗: ${formatTokens(stats.uncachedTotal)}`,
    `缓存命中率: ${formatPercent(stats.cacheHitRate)}`,
  ].join("\n");
}

/**
 * 把会话标题里的 Markdown 痕迹去掉，只留人能读的一句话：
 * 链接只保留文字（文字本身就是网址的整段去掉），去掉加粗、行内代码、标题与引用符号。
 * 不动单个下划线，避免误伤 snake_case 之类的标识符。
 */
export function plainTitle(raw: string): string {
  const text = raw
    .replace(/!?\[([^\]]*)\]\(([^)]*)\)/g, (_m, label: string) =>
      /^\s*https?:\/\//i.test(label) ? "" : label,
    )
    .replace(/\*\*|__|`/g, "")
    .replace(/^\s*(#{1,6}|>)\s+/gm, "")
    .replace(/\s+/g, " ")
    .trim();
  return text || raw.trim();
}

/** 解析时间戳为毫秒；兼容 ISO 与 Antigravity 的 "YYYY-MM-DD HH:MM:SS.fffffff+00:00"，失败返回 0。 */
export function parseTimestamp(iso: string | null | undefined): number {
  if (!iso) return 0;
  const ts = Date.parse(iso);
  return Number.isNaN(ts) ? 0 : ts;
}

const WEEKDAY_CN = ["日", "一", "二", "三", "四", "五", "六"];

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function startOfLocalDay(ts: number): number {
  const d = new Date(ts);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** 本地日期键，用来按天分组。 */
export function localDayKey(ts: number): string {
  const d = new Date(ts);
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

/** 时分，例如「14:05」。 */
export function formatClock(ts: number): string {
  const d = new Date(ts);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

/** 时间轴的日期标题：「今天 · 12 月 3 日」「11 月 27 日 · 星期五」。 */
export function formatDayHeading(ts: number): string {
  const d = new Date(ts);
  const diff = Math.round((startOfLocalDay(Date.now()) - startOfLocalDay(ts)) / 86_400_000);
  const md = `${d.getMonth() + 1} 月 ${d.getDate()} 日`;
  const year = d.getFullYear() === new Date().getFullYear() ? "" : `${d.getFullYear()} 年 `;
  if (diff === 0) return `今天 · ${md}`;
  if (diff === 1) return `昨天 · ${md}`;
  return `${year}${md} · 星期${WEEKDAY_CN[d.getDay()]}`;
}

/** 「最后活动」式的时间：几小时内用相对时间，今天/昨天带时刻，再早只写日期。 */
export function formatWhen(iso: string | null | undefined): string {
  const ts = parseTimestamp(iso);
  if (!ts) return "暂无记录";
  const now = Date.now();
  const diffMin = Math.floor((now - ts) / 60_000);
  if (diffMin < 1) return "刚刚";
  if (diffMin < 60) return `${diffMin} 分钟前`;
  if (diffMin < 6 * 60) return `${Math.floor(diffMin / 60)} 小时前`;
  const d = new Date(ts);
  const days = Math.round((startOfLocalDay(now) - startOfLocalDay(ts)) / 86_400_000);
  if (days === 0) return `今天 ${formatClock(ts)}`;
  if (days === 1) return `昨天 ${formatClock(ts)}`;
  const md = `${d.getMonth() + 1} 月 ${d.getDate()} 日`;
  return d.getFullYear() === new Date(now).getFullYear() ? md : `${d.getFullYear()} 年 ${md}`;
}

export function maskText(text: string, masked: boolean, placeholder = "已脱敏内容"): string {
  if (!masked) return text;
  return placeholder;
}

export function maskProjectLabel(
  name: string,
  masked: boolean,
  isPrivate = false,
  index = 1,
): string {
  if (!masked) return name;
  return isPrivate ? `私有项目 #${index}` : `项目 #${index}`;
}

export function maskPath(path: string | null | undefined, masked: boolean): string {
  if (!path) return "";
  if (!masked) return path;
  return "•••/workspace/project";
}
