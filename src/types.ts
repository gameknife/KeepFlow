export type FlowView = "overview" | "projects" | "sessions" | "collab" | "chronicle" | "review";
export type AiSource = "claude" | "codex" | "antigravity";

export interface GitDirtyFile {
  status: string;
  path: string;
}

export interface GitStatusSnapshot {
  projectId: string;
  branch: string;
  ahead: number;
  behind: number;
  stagedCount: number;
  modifiedCount: number;
  untrackedCount: number;
  stashCount: number;
  dirtyFiles: GitDirtyFile[];
  lastCommitHash: string | null;
  lastCommitSubject: string | null;
  lastCommitAt: string | null;
  checkedAt: string;
}

export interface GitCommitRecord {
  projectId: string;
  hash: string;
  shortHash: string;
  author: string;
  committedAt: string;
  subject: string;
  additions: number;
  deletions: number;
  files: string[];
}

export interface ChecklistItem {
  id: string;
  projectId: string;
  text: string;
  done: boolean;
  sortOrder: number;
  updatedAt: string;
}

export interface ProjectRecord {
  id: string;
  slug: string;
  name: string;
  description: string;
  groupName: string;
  lifecycleStatus: "idea" | "active" | "maintenance" | "paused" | "archived" | string;
  githubRepo: string | null;
  defaultBranch: string | null;
  isPrivate: boolean;
  stars: number;
  progressMode: "auto" | "checklist" | "manual" | string;
  progressValue: number;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectCardView {
  project: ProjectRecord;
  primaryPath: string | null;
  aliasPaths: string[];
  git: GitStatusSnapshot | null;
  openIssues: number;
  openPrs: number;
  commits7d: number;
  sessions7d: number;
  totalSessions: number;
  aiSources: string[];
  checklistDone: number;
  checklistTotal: number;
  computedProgress: number;
  sparkline7d: number[];
  /** 近 30 天每天的提交 + 会话数，最后一项是今天 */
  sparkline30d: number[];
  /** 各 AI 来源的会话总数，按数量从多到少 */
  aiSourceCounts: ProjectSourceCount[];
  lastActivityAt: string | null;
}

export interface ProjectSourceCount {
  source: string;
  count: number;
}

export interface AiSessionArtifact {
  name: string;
  path: string;
  sizeBytes: number;
}

export interface AiSessionSummary {
  id: string;
  source: AiSource | string;
  externalId: string;
  projectId: string | null;
  projectName: string | null;
  parentSessionId: string | null;
  childCount: number;
  title: string;
  /** 末答：最后一段成形的回答 */
  summary: string;
  /** 首问：第一条提问；标题是自定义或生成的标题时用它看出最初问了什么 */
  firstPrompt: string;
  cwd: string;
  gitBranch: string | null;
  model: string | null;
  turnCount: number;
  tokenInput: number;
  tokenCacheRead: number;
  tokenCacheWrite: number;
  tokenOutput: number;
  modifiedFiles: string[];
  artifacts: AiSessionArtifact[];
  startedAt: string;
  endedAt: string;
  rawFilePath: string;
  linkedCommits: string[];
  resumeCommand: string | null;
  originMachineId: string;
  originMachineName: string;
  isLocal: boolean;
  hasCloudDialogue: boolean;
}

export interface AiToolCount {
  name: string;
  count: number;
}

export interface AiSessionMessage {
  role: "user" | "assistant" | "tool_group" | "system" | string;
  timestamp: string | null;
  text: string;
  toolCalls: string[];
  toolGroupIndex: number | null;
  toolCount: number;
  toolSummary: AiToolCount[];
}

export interface AiToolCallDetail {
  name: string;
  timestamp: string | null;
  summary: string;
  arguments: string;
  output: string | null;
}

export interface SessionLimitStatus {
  isLimited: boolean;
  hadLimitHistory: boolean;
  clientKind: "desktop" | "cli" | "unknown" | string;
  reason: string | null;
  rawMessage: string | null;
  limitAt: string | null;
  resetsAt: string | null;
  detectedCliAvailable: boolean;
  recommendedMode: "auto" | "desktop" | "cli" | string;
  checkedAt: string;
}

export interface ScheduledResumeJob {
  id: string;
  sessionId: string;
  source: AiSource | string;
  externalId: string;
  cwd: string;
  targetMode: "auto" | "desktop" | "cli" | string;
  scheduledAt: string;
  prompt: string;
  status: "pending" | "running" | "succeeded" | "failed" | "cancelled" | string;
  lastResult: string | null;
  createdAt: string;
  executedAt: string | null;
}

export interface ScheduleResumeInput {
  sessionId: string;
  targetMode: "auto" | "desktop" | "cli";
  scheduledAt: string;
  prompt: string;
}

export interface AiSessionDetail {
  session: AiSessionSummary;
  messages: AiSessionMessage[];
  childSessions: AiSessionSummary[];
  linkedCommitDetails: GitCommitRecord[];
  limitStatus: SessionLimitStatus | null;
  scheduledResume: ScheduledResumeJob | null;
}

export interface GhLabel {
  name: string;
  color: string;
}

export interface GhIssueRecord {
  projectId: string;
  projectName: string;
  repo: string;
  number: number;
  title: string;
  body: string;
  state: string;
  author: string;
  labels: GhLabel[];
  milestone: string | null;
  commentsCount: number;
  htmlUrl: string;
  createdAt: string;
  updatedAt: string;
  closedAt: string | null;
}

export interface GhCheckRun {
  name: string;
  status: string;
  conclusion: string | null;
  htmlUrl: string | null;
}

export interface GhPrRecord {
  projectId: string;
  projectName: string;
  repo: string;
  number: number;
  title: string;
  body: string;
  state: string;
  draft: boolean;
  author: string;
  headBranch: string;
  baseBranch: string;
  headSha: string;
  additions: number;
  deletions: number;
  changedFiles: number;
  mergeableState: string | null;
  ciStatus: string;
  checks: GhCheckRun[];
  htmlUrl: string;
  createdAt: string;
  updatedAt: string;
  mergedAt: string | null;
}

export interface GhPrFileDiff {
  filename: string;
  status: string;
  additions: number;
  deletions: number;
  patch: string;
}

export interface GhComment {
  id: number;
  author: string;
  body: string;
  createdAt: string;
  htmlUrl: string;
}

export interface GhPrDetail {
  pr: GhPrRecord;
  files: GhPrFileDiff[];
  comments: GhComment[];
}

export interface GhMilestoneRecord {
  projectId: string;
  number: number;
  title: string;
  state: string;
  openIssues: number;
  closedIssues: number;
  dueOn: string | null;
}

export interface GhReleaseRecord {
  projectId: string;
  projectName: string;
  repo: string;
  tagName: string;
  name: string;
  publishedAt: string;
  htmlUrl: string;
}

export interface GhAuthStatus {
  configured: boolean;
  username: string | null;
  avatarUrl: string | null;
  rateRemaining: number | null;
  rateLimit: number | null;
  lastSyncAt: string | null;
}

export interface DevNoteRecord {
  id: string;
  projectId: string | null;
  projectName: string | null;
  kind: "note" | "idea" | "adr" | string;
  title: string;
  content: string;
  tags: string[];
  linkedIssueUrl: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface HeatmapDay {
  date: string;
  commits: number;
  sessions: number;
  closedItems: number;
  totalScore: number;
}

export interface TimelineEvent {
  id: string;
  kind: "commit" | "session" | "issue" | "pr" | "note" | string;
  timestamp: string;
  projectId: string | null;
  projectName: string | null;
  title: string;
  subtitle: string;
  badge: string | null;
  source: string | null;
  refId: string;
  linkedRefs: string[];
}

export interface AttentionItem {
  id: string;
  kind: string;
  severity: "warn" | "info" | "good" | string;
  projectId: string;
  projectName: string;
  title: string;
  detail: string;
}

export interface SourceStatus {
  source: string;
  available: boolean;
  path: string;
  sessionCount: number;
}

export interface DashboardOverview {
  greeting: string;
  briefing: string;
  activeProjects: number;
  totalProjects: number;
  dirtyProjects: number;
  commits7d: number;
  commitsSparkline7d: number[];
  sessions7d: number;
  sessionsBySource7d: Record<string, number>;
  openPrs: number;
  openIssues: number;
  heatmap: HeatmapDay[];
  attention: AttentionItem[];
  recentEvents: TimelineEvent[];
  aiSources: SourceStatus[];
  githubAuth: GhAuthStatus;
}

export interface ProjectWorkspaceDetail {
  card: ProjectCardView;
  checklist: ChecklistItem[];
  recentCommits: GitCommitRecord[];
  sessions: AiSessionSummary[];
  issues: GhIssueRecord[];
  prs: GhPrRecord[];
  milestones: GhMilestoneRecord[];
  notes: DevNoteRecord[];
  timeline: TimelineEvent[];
  resumeContextMarkdown: string;
}

export interface ProjectEffortRow {
  projectId: string;
  projectName: string;
  groupName: string;
  commits: number;
  sessions: number;
  claudeSessions: number;
  codexSessions: number;
  antigravitySessions: number;
  closedIssues: number;
  mergedPrs: number;
  tokens: number;
  tokenInput: number;
  tokenCacheRead: number;
  tokenCacheWrite: number;
  tokenOutput: number;
}

export interface ReviewReport {
  rangeDays: number;
  fromDate: string;
  toDate: string;
  totalCommits: number;
  totalSessions: number;
  totalClosedIssues: number;
  totalMergedPrs: number;
  totalTokens: number;
  totalTokenInput: number;
  totalTokenCacheRead: number;
  totalTokenCacheWrite: number;
  totalTokenOutput: number;
  sessionsBySource: Record<string, number>;
  projectEfforts: ProjectEffortRow[];
  notes: DevNoteRecord[];
  markdownSummary: string;
}

export interface AppSettings {
  scanRoots: string[];
  claudeDir: string;
  codexDir: string;
  antigravityDir: string;
  preferredEditor: string;
  preferredTerminal: string;
  staleDaysThreshold: number;
  deviceName: string;
  syncAiSessions: boolean;
}

export interface ScanReport {
  projectsDiscovered: number;
  projectsUpdated: number;
  commitsIndexed: number;
  sessionsIndexed: number;
  linksCreated: number;
  warnings: string[];
}

export interface UpsertProjectInput {
  id?: string | null;
  name: string;
  description?: string | null;
  groupName?: string | null;
  lifecycleStatus?: string | null;
  githubRepo?: string | null;
  localPath?: string | null;
  aliasPaths?: string[] | null;
  progressMode?: string | null;
  progressValue?: number | null;
  pinned?: boolean | null;
}

export interface CreateIssueInput {
  projectId: string;
  title: string;
  body: string;
  labels: string[];
  milestoneNumber?: number | null;
  sourceNoteId?: string | null;
}

export interface CreatePrInput {
  projectId: string;
  title: string;
  body: string;
  headBranch: string;
  baseBranch: string;
  draft: boolean;
}

export interface PrDraftSuggestion {
  headBranch: string;
  baseBranch: string;
  title: string;
  body: string;
  commitCount: number;
  sessionCount: number;
}

export interface UpsertNoteInput {
  id?: string | null;
  projectId?: string | null;
  kind: string;
  title: string;
  content: string;
  tags: string[];
}

// ── Project Chronicle (演进叙事) ──

export interface ChronicleScopeSuggestion {
  keyword: string;
  label: string;
  commits: number;
  sessions: number;
}

export interface ChronicleDayPoint {
  dayIndex: number;
  date: string;
  commits: number;
  additions: number;
  deletions: number;
  cumulativeAdditions: number;
  cumulativeNetLines: number;
  claudeSessions: number;
  codexSessions: number;
  antigravitySessions: number;
  parallelAgentCount: number;
  turns: number;
  tokens: number;
}

export interface ChronicleSwimlaneBlock {
  sessionId: string;
  source: string;
  title: string;
  dayKey: string;
  dayIndex: number;
  startedAt: string;
  endedAt: string;
  durationMinutes: number;
  turnCount: number;
  linkedCommitCount: number;
  linkedAdditions: number;
}

export interface ChronicleMilestone {
  id: string;
  dayIndex: number;
  date: string;
  timestamp: string;
  kind: string;
  phaseTag: string;
  title: string;
  promptExcerpt: string;
  sources: string[];
  turnCount: number;
  tokens: number;
  commitCount: number;
  additions: number;
  deletions: number;
  commitSubjects: string[];
  sessionIds: string[];
  impactScore: number;
  autoSelected: boolean;
}

export interface ChroniclePeakDay {
  date: string;
  dayIndex: number;
  commits: number;
  sessions: number;
  additions: number;
}

export interface ChronicleMilestoneOverride {
  title?: string | null;
  phaseTag?: string | null;
  note?: string | null;
  promptExcerpt?: string | null;
  imageId?: string | null;
}

export interface ChronicleDraft {
  id: string;
  projectId: string;
  scopeKeyword: string;
  title: string;
  subtitle: string;
  summary: string;
  coverImageId: string | null;
  selectedMilestoneIds: string[];
  overrides: Record<string, ChronicleMilestoneOverride>;
  updatedAt: string;
}

export interface SaveChronicleDraftInput {
  projectId: string;
  scopeKeyword: string;
  title: string;
  subtitle: string;
  summary: string;
  coverImageId: string | null;
  selectedMilestoneIds: string[];
  overrides: Record<string, ChronicleMilestoneOverride>;
}

export interface ProjectChronicle {
  projectId: string;
  projectName: string;
  githubRepo: string | null;
  scopeKeyword: string;
  suggestedScopes: ChronicleScopeSuggestion[];
  firstDate: string;
  lastDate: string;
  totalSpanDays: number;
  activeDays: number;
  totalCommits: number;
  totalAdditions: number;
  totalDeletions: number;
  netLines: number;
  totalSessions: number;
  totalTurns: number;
  totalTokens: number;
  totalTokenInput: number;
  totalTokenCacheRead: number;
  totalTokenCacheWrite: number;
  totalTokenOutput: number;
  sessionsBySource: Record<string, number>;
  turnsBySource: Record<string, number>;
  parallelDays: number;
  triAgentDays: number;
  peakConcurrency: number;
  linkedCommitCount: number;
  peakDay: ChroniclePeakDay | null;
  dailySeries: ChronicleDayPoint[];
  swimlane: ChronicleSwimlaneBlock[];
  milestones: ChronicleMilestone[];
  draft: ChronicleDraft | null;
}
