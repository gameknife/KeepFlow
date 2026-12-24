use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDirtyFile {
    pub status: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusSnapshot {
    pub project_id: String,
    pub branch: String,
    pub ahead: i32,
    pub behind: i32,
    pub staged_count: i32,
    pub modified_count: i32,
    pub untracked_count: i32,
    pub stash_count: i32,
    pub dirty_files: Vec<GitDirtyFile>,
    pub last_commit_hash: Option<String>,
    pub last_commit_subject: Option<String>,
    pub last_commit_at: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitRecord {
    pub project_id: String,
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub committed_at: String,
    pub subject: String,
    pub additions: i32,
    pub deletions: i32,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub id: String,
    pub project_id: String,
    pub text: String,
    pub done: bool,
    pub sort_order: i32,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRecord {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub group_name: String,
    pub lifecycle_status: String, // idea | active | maintenance | paused | archived
    pub github_repo: Option<String>,
    pub default_branch: Option<String>,
    pub is_private: bool,
    pub stars: i32,
    pub progress_mode: String, // auto | checklist | manual
    pub progress_value: i32,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCardView {
    pub project: ProjectRecord,
    pub primary_path: Option<String>,
    pub alias_paths: Vec<String>,
    pub git: Option<GitStatusSnapshot>,
    pub open_issues: i32,
    pub open_prs: i32,
    pub commits_7d: i32,
    pub sessions_7d: i32,
    pub total_sessions: i32,
    pub ai_sources: Vec<String>,
    pub checklist_done: i32,
    pub checklist_total: i32,
    pub computed_progress: i32,
    pub sparkline_7d: Vec<i32>,
    /// 近 30 天每天的提交 + 会话数，最后一项是今天
    pub sparkline_30d: Vec<i32>,
    /// 各 AI 来源的会话总数（不含子代理），按数量从多到少
    pub ai_source_counts: Vec<ProjectSourceCount>,
    pub last_activity_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSourceCount {
    pub source: String,
    pub count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSessionArtifact {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSessionSummary {
    pub id: String,
    pub source: String, // claude | codex | antigravity
    pub external_id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub parent_session_id: Option<String>,
    pub child_count: i32,
    pub title: String,
    /// 最后一条成形的回答（末答）。
    pub summary: String,
    /// 第一条真正的提问（首问）；标题是自定义标题或生成标题时，靠它看出最初问了什么。
    #[serde(default)]
    pub first_prompt: String,
    pub cwd: String,
    pub git_branch: Option<String>,
    pub model: Option<String>,
    pub turn_count: i32,
    /// Total input tokens across the session (includes cache_read and cache_write).
    pub token_input: i64,
    /// Input tokens served from prompt cache (cache hits).
    pub token_cache_read: i64,
    /// Input tokens written to create prompt cache (e.g., Claude cache_creation_input_tokens).
    pub token_cache_write: i64,
    /// Total output tokens across the session.
    pub token_output: i64,
    pub modified_files: Vec<String>,
    pub artifacts: Vec<AiSessionArtifact>,
    pub started_at: String,
    pub ended_at: String,
    pub raw_file_path: String,
    pub linked_commits: Vec<String>,
    pub resume_command: Option<String>,
    pub origin_machine_id: String,
    pub origin_machine_name: String,
    pub is_local: bool,
    pub has_cloud_dialogue: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiToolCount {
    pub name: String,
    pub count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSessionMessage {
    pub role: String, // user | assistant | tool_group
    pub timestamp: Option<String>,
    pub text: String,
    pub tool_calls: Vec<String>,
    pub tool_group_index: Option<i32>,
    pub tool_count: i32,
    pub tool_summary: Vec<AiToolCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiToolCallDetail {
    pub name: String,
    pub timestamp: Option<String>,
    pub summary: String,
    pub arguments: String,
    pub output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLimitStatus {
    pub is_limited: bool,
    pub had_limit_history: bool,
    /// desktop | cli | unknown
    pub client_kind: String,
    pub reason: Option<String>,
    pub raw_message: Option<String>,
    pub limit_at: Option<String>,
    pub resets_at: Option<String>,
    pub detected_cli_available: bool,
    /// auto | desktop | cli
    pub recommended_mode: String,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledResumeJob {
    pub id: String,
    pub session_id: String,
    pub source: String,
    pub external_id: String,
    pub cwd: String,
    /// auto | desktop | cli
    pub target_mode: String,
    pub scheduled_at: String,
    pub prompt: String,
    /// pending | running | succeeded | failed | cancelled
    pub status: String,
    pub last_result: Option<String>,
    pub created_at: String,
    pub executed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleResumeInput {
    pub session_id: String,
    pub target_mode: String,
    pub scheduled_at: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSessionDetail {
    pub session: AiSessionSummary,
    pub messages: Vec<AiSessionMessage>,
    pub child_sessions: Vec<AiSessionSummary>,
    pub linked_commit_details: Vec<GitCommitRecord>,
    pub limit_status: Option<SessionLimitStatus>,
    pub scheduled_resume: Option<ScheduledResumeJob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhLabel {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssueRecord {
    pub project_id: String,
    pub project_name: String,
    pub repo: String,
    pub number: i64,
    pub title: String,
    pub body: String,
    pub state: String, // open | closed
    pub author: String,
    pub labels: Vec<GhLabel>,
    pub milestone: Option<String>,
    pub comments_count: i32,
    pub html_url: String,
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCheckRun {
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub html_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPrRecord {
    pub project_id: String,
    pub project_name: String,
    pub repo: String,
    pub number: i64,
    pub title: String,
    pub body: String,
    pub state: String, // open | closed | merged
    pub draft: bool,
    pub author: String,
    pub head_branch: String,
    pub base_branch: String,
    pub head_sha: String,
    pub additions: i32,
    pub deletions: i32,
    pub changed_files: i32,
    pub mergeable_state: Option<String>,
    pub ci_status: String, // success | failure | pending | neutral | unknown
    pub checks: Vec<GhCheckRun>,
    pub html_url: String,
    pub created_at: String,
    pub updated_at: String,
    pub merged_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPrFileDiff {
    pub filename: String,
    pub status: String,
    pub additions: i32,
    pub deletions: i32,
    pub patch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhComment {
    pub id: i64,
    pub author: String,
    pub body: String,
    pub created_at: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPrDetail {
    pub pr: GhPrRecord,
    pub files: Vec<GhPrFileDiff>,
    pub comments: Vec<GhComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhMilestoneRecord {
    pub project_id: String,
    pub number: i64,
    pub title: String,
    pub state: String,
    pub open_issues: i32,
    pub closed_issues: i32,
    pub due_on: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhReleaseRecord {
    pub project_id: String,
    pub project_name: String,
    pub repo: String,
    pub tag_name: String,
    pub name: String,
    pub published_at: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhAuthStatus {
    pub configured: bool,
    pub username: Option<String>,
    pub avatar_url: Option<String>,
    pub rate_remaining: Option<i64>,
    pub rate_limit: Option<i64>,
    pub last_sync_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevNoteRecord {
    pub id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub kind: String, // note | idea | adr
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub linked_issue_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeatmapDay {
    pub date: String, // YYYY-MM-DD
    pub commits: i32,
    pub sessions: i32,
    pub closed_items: i32,
    pub total_score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    pub id: String,
    pub kind: String, // commit | session | issue | pr | note
    pub timestamp: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub badge: Option<String>,
    pub source: Option<String>,
    pub ref_id: String,
    pub linked_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttentionItem {
    pub id: String,
    pub kind: String, // dirty_repo | open_pr | ci_failed | stale_project | unpushed
    pub severity: String, // warn | info | good
    pub project_id: String,
    pub project_name: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub source: String,
    pub available: bool,
    pub path: String,
    pub session_count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardOverview {
    pub greeting: String,
    pub briefing: String,
    pub active_projects: i32,
    pub total_projects: i32,
    pub dirty_projects: i32,
    pub commits_7d: i32,
    pub commits_sparkline_7d: Vec<i32>,
    pub sessions_7d: i32,
    pub sessions_by_source_7d: std::collections::BTreeMap<String, i32>,
    pub open_prs: i32,
    pub open_issues: i32,
    pub heatmap: Vec<HeatmapDay>,
    pub attention: Vec<AttentionItem>,
    pub recent_events: Vec<TimelineEvent>,
    pub ai_sources: Vec<SourceStatus>,
    pub github_auth: GhAuthStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectWorkspaceDetail {
    pub card: ProjectCardView,
    pub checklist: Vec<ChecklistItem>,
    pub recent_commits: Vec<GitCommitRecord>,
    pub sessions: Vec<AiSessionSummary>,
    pub issues: Vec<GhIssueRecord>,
    pub prs: Vec<GhPrRecord>,
    pub milestones: Vec<GhMilestoneRecord>,
    pub notes: Vec<DevNoteRecord>,
    pub timeline: Vec<TimelineEvent>,
    pub resume_context_markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEffortRow {
    pub project_id: String,
    pub project_name: String,
    pub group_name: String,
    pub commits: i32,
    pub sessions: i32,
    pub claude_sessions: i32,
    pub codex_sessions: i32,
    pub antigravity_sessions: i32,
    pub closed_issues: i32,
    pub merged_prs: i32,
    pub tokens: i64,
    pub token_input: i64,
    pub token_cache_read: i64,
    pub token_cache_write: i64,
    pub token_output: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewReport {
    pub range_days: i32,
    pub from_date: String,
    pub to_date: String,
    pub total_commits: i32,
    pub total_sessions: i32,
    pub total_closed_issues: i32,
    pub total_merged_prs: i32,
    pub total_tokens: i64,
    pub total_token_input: i64,
    pub total_token_cache_read: i64,
    pub total_token_cache_write: i64,
    pub total_token_output: i64,
    pub sessions_by_source: std::collections::BTreeMap<String, i32>,
    pub project_efforts: Vec<ProjectEffortRow>,
    pub notes: Vec<DevNoteRecord>,
    pub markdown_summary: String,
}

pub fn default_device_name() -> String {
    #[cfg(windows)]
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(name) = std::env::var("HOSTNAME") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "本机设备".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub scan_roots: Vec<String>,
    pub claude_dir: String,
    pub codex_dir: String,
    pub antigravity_dir: String,
    pub preferred_editor: String, // code | cursor | explorer
    pub preferred_terminal: String, // wt | pwsh | cmd
    pub stale_days_threshold: i32,
    #[serde(default = "default_device_name")]
    pub device_name: String,
    #[serde(default = "default_true")]
    pub sync_ai_sessions: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub projects_discovered: i32,
    pub projects_updated: i32,
    pub commits_indexed: i32,
    pub sessions_indexed: i32,
    pub links_created: i32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertProjectInput {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub group_name: Option<String>,
    pub lifecycle_status: Option<String>,
    pub github_repo: Option<String>,
    pub local_path: Option<String>,
    pub alias_paths: Option<Vec<String>>,
    pub progress_mode: Option<String>,
    pub progress_value: Option<i32>,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateIssueInput {
    pub project_id: String,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub milestone_number: Option<i64>,
    pub source_note_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePrInput {
    pub project_id: String,
    pub title: String,
    pub body: String,
    pub head_branch: String,
    pub base_branch: String,
    pub draft: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrDraftSuggestion {
    pub head_branch: String,
    pub base_branch: String,
    pub title: String,
    pub body: String,
    pub commit_count: i32,
    pub session_count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertNoteInput {
    pub id: Option<String>,
    pub project_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
}

// ── Project Chronicle (演进叙事) ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronicleScopeSuggestion {
    pub keyword: String,
    pub label: String,
    pub commits: i32,
    pub sessions: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronicleDayPoint {
    pub day_index: i32,
    pub date: String,
    pub commits: i32,
    pub additions: i32,
    pub deletions: i32,
    pub cumulative_additions: i64,
    pub cumulative_net_lines: i64,
    pub claude_sessions: i32,
    pub codex_sessions: i32,
    pub antigravity_sessions: i32,
    pub parallel_agent_count: i32,
    pub turns: i32,
    pub tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronicleSwimlaneBlock {
    pub session_id: String,
    pub source: String,
    pub title: String,
    pub day_key: String,
    pub day_index: i32,
    pub started_at: String,
    pub ended_at: String,
    pub duration_minutes: i32,
    pub turn_count: i32,
    pub linked_commit_count: i32,
    pub linked_additions: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronicleMilestone {
    pub id: String,
    pub day_index: i32,
    pub date: String,
    pub timestamp: String,
    pub kind: String,
    pub phase_tag: String,
    pub title: String,
    pub prompt_excerpt: String,
    pub sources: Vec<String>,
    pub turn_count: i32,
    pub tokens: i64,
    pub commit_count: i32,
    pub additions: i32,
    pub deletions: i32,
    pub commit_subjects: Vec<String>,
    pub session_ids: Vec<String>,
    pub impact_score: i64,
    pub auto_selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChroniclePeakDay {
    pub date: String,
    pub day_index: i32,
    pub commits: i32,
    pub sessions: i32,
    pub additions: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChronicleMilestoneOverride {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub phase_tag: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub prompt_excerpt: Option<String>,
    #[serde(default)]
    pub image_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronicleDraft {
    pub id: String,
    pub project_id: String,
    pub scope_keyword: String,
    pub title: String,
    pub subtitle: String,
    pub summary: String,
    pub cover_image_id: Option<String>,
    pub selected_milestone_ids: Vec<String>,
    pub overrides: std::collections::HashMap<String, ChronicleMilestoneOverride>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveChronicleDraftInput {
    pub project_id: String,
    pub scope_keyword: String,
    pub title: String,
    pub subtitle: String,
    pub summary: String,
    pub cover_image_id: Option<String>,
    pub selected_milestone_ids: Vec<String>,
    pub overrides: std::collections::HashMap<String, ChronicleMilestoneOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectChronicle {
    pub project_id: String,
    pub project_name: String,
    pub github_repo: Option<String>,
    pub scope_keyword: String,
    pub suggested_scopes: Vec<ChronicleScopeSuggestion>,
    pub first_date: String,
    pub last_date: String,
    pub total_span_days: i32,
    pub active_days: i32,
    pub total_commits: i32,
    pub total_additions: i64,
    pub total_deletions: i64,
    pub net_lines: i64,
    pub total_sessions: i32,
    pub total_turns: i32,
    pub total_tokens: i64,
    pub total_token_input: i64,
    pub total_token_cache_read: i64,
    pub total_token_cache_write: i64,
    pub total_token_output: i64,
    pub sessions_by_source: std::collections::HashMap<String, i32>,
    pub turns_by_source: std::collections::HashMap<String, i32>,
    pub parallel_days: i32,
    pub tri_agent_days: i32,
    pub peak_concurrency: i32,
    pub linked_commit_count: i32,
    pub peak_day: Option<ChroniclePeakDay>,
    pub daily_series: Vec<ChronicleDayPoint>,
    pub swimlane: Vec<ChronicleSwimlaneBlock>,
    pub milestones: Vec<ChronicleMilestone>,
    pub draft: Option<ChronicleDraft>,
}
