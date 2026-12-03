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
  ProjectRecord,
  ProjectWorkspaceDetail,
  ReviewReport,
  ScanReport,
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
