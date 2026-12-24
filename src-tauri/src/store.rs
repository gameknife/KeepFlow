use crate::models::*;
use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, Timelike, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

pub struct Store {
    conn: Mutex<Connection>,
    db_path: PathBuf,
    root_dir: PathBuf,
    machine_id: String,
}

const SCHEMA_SQL: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS kv_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    group_name TEXT NOT NULL DEFAULT '默认分组',
    lifecycle_status TEXT NOT NULL DEFAULT 'active',
    github_repo TEXT,
    default_branch TEXT,
    is_private INTEGER NOT NULL DEFAULT 0,
    stars INTEGER NOT NULL DEFAULT 0,
    progress_mode TEXT NOT NULL DEFAULT 'auto',
    progress_value INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS project_path_bindings (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    machine_id TEXT NOT NULL,
    local_path TEXT NOT NULL,
    normalized_path TEXT NOT NULL,
    is_primary INTEGER NOT NULL DEFAULT 1,
    is_alias INTEGER NOT NULL DEFAULT 0,
    UNIQUE(project_id, machine_id, normalized_path)
);

CREATE TABLE IF NOT EXISTS git_status_snapshot (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    branch TEXT NOT NULL DEFAULT '',
    ahead INTEGER NOT NULL DEFAULT 0,
    behind INTEGER NOT NULL DEFAULT 0,
    staged_count INTEGER NOT NULL DEFAULT 0,
    modified_count INTEGER NOT NULL DEFAULT 0,
    untracked_count INTEGER NOT NULL DEFAULT 0,
    stash_count INTEGER NOT NULL DEFAULT 0,
    dirty_files_json TEXT NOT NULL DEFAULT '[]',
    last_commit_hash TEXT,
    last_commit_subject TEXT,
    last_commit_at TEXT,
    checked_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS git_commits_cache (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    hash TEXT NOT NULL,
    short_hash TEXT NOT NULL,
    author TEXT NOT NULL,
    committed_at TEXT NOT NULL,
    day_key TEXT NOT NULL,
    subject TEXT NOT NULL,
    additions INTEGER NOT NULL DEFAULT 0,
    deletions INTEGER NOT NULL DEFAULT 0,
    files_json TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (project_id, hash)
);
CREATE INDEX IF NOT EXISTS idx_commits_day ON git_commits_cache(day_key);
CREATE INDEX IF NOT EXISTS idx_commits_time ON git_commits_cache(committed_at DESC);

CREATE TABLE IF NOT EXISTS ai_sessions (
    id TEXT PRIMARY KEY,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    parent_session_id TEXT,
    title TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    searchable_body TEXT NOT NULL DEFAULT '',
    cwd TEXT NOT NULL DEFAULT '',
    normalized_cwd TEXT NOT NULL DEFAULT '',
    git_branch TEXT,
    model TEXT,
    turn_count INTEGER NOT NULL DEFAULT 0,
    token_input INTEGER NOT NULL DEFAULT 0,
    token_cache_read INTEGER NOT NULL DEFAULT 0,
    token_cache_write INTEGER NOT NULL DEFAULT 0,
    token_output INTEGER NOT NULL DEFAULT 0,
    modified_files_json TEXT NOT NULL DEFAULT '[]',
    artifacts_json TEXT NOT NULL DEFAULT '[]',
    started_at TEXT NOT NULL,
    ended_at TEXT NOT NULL,
    day_key TEXT NOT NULL,
    raw_file_path TEXT NOT NULL,
    origin_machine_id TEXT NOT NULL DEFAULT '',
    origin_machine_name TEXT NOT NULL DEFAULT '',
    dialogue_blob_key TEXT,
    dialogue_content_hash TEXT,
    first_prompt TEXT NOT NULL DEFAULT '',
    UNIQUE(source, external_id)
);
CREATE INDEX IF NOT EXISTS idx_sessions_project ON ai_sessions(project_id, ended_at DESC);
CREATE INDEX IF NOT EXISTS idx_sessions_day ON ai_sessions(day_key);
CREATE INDEX IF NOT EXISTS idx_sessions_parent ON ai_sessions(parent_session_id);

CREATE TABLE IF NOT EXISTS ai_session_dialogues (
    session_id TEXT PRIMARY KEY REFERENCES ai_sessions(id) ON DELETE CASCADE,
    content_hash TEXT NOT NULL,
    messages_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS synced_dialogue_cursors (
    session_id TEXT PRIMARY KEY REFERENCES ai_sessions(id) ON DELETE CASCADE,
    file_mtime_ms INTEGER NOT NULL,
    file_size INTEGER NOT NULL,
    content_hash TEXT NOT NULL,
    blob_key TEXT NOT NULL,
    uploaded_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS ai_session_fts USING fts5(
    session_id UNINDEXED,
    title,
    summary,
    body,
    cwd,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS session_commit_links (
    session_id TEXT NOT NULL REFERENCES ai_sessions(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL,
    commit_hash TEXT NOT NULL,
    confidence REAL NOT NULL DEFAULT 0.5,
    reason TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (session_id, project_id, commit_hash)
);

CREATE TABLE IF NOT EXISTS scan_cursors (
    file_path TEXT PRIMARY KEY,
    source TEXT NOT NULL,
    mtime_ms INTEGER NOT NULL,
    file_size INTEGER NOT NULL,
    scanned_at TEXT NOT NULL,
    content_sig TEXT
);

CREATE TABLE IF NOT EXISTS git_scan_cursors (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    head_hash TEXT NOT NULL,
    since_days INTEGER NOT NULL,
    max_count INTEGER NOT NULL,
    scanned_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS gh_issues_cache (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL,
    author TEXT NOT NULL DEFAULT '',
    labels_json TEXT NOT NULL DEFAULT '[]',
    milestone TEXT,
    comments_count INTEGER NOT NULL DEFAULT 0,
    html_url TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    closed_at TEXT,
    closed_day_key TEXT,
    PRIMARY KEY (project_id, number)
);
CREATE INDEX IF NOT EXISTS idx_issues_state ON gh_issues_cache(state, updated_at DESC);

CREATE TABLE IF NOT EXISTS gh_prs_cache (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL,
    draft INTEGER NOT NULL DEFAULT 0,
    author TEXT NOT NULL DEFAULT '',
    head_branch TEXT NOT NULL DEFAULT '',
    base_branch TEXT NOT NULL DEFAULT '',
    head_sha TEXT NOT NULL DEFAULT '',
    additions INTEGER NOT NULL DEFAULT 0,
    deletions INTEGER NOT NULL DEFAULT 0,
    changed_files INTEGER NOT NULL DEFAULT 0,
    mergeable_state TEXT,
    ci_status TEXT NOT NULL DEFAULT 'unknown',
    checks_json TEXT NOT NULL DEFAULT '[]',
    html_url TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    merged_at TEXT,
    merged_day_key TEXT,
    PRIMARY KEY (project_id, number)
);
CREATE INDEX IF NOT EXISTS idx_prs_state ON gh_prs_cache(state, updated_at DESC);

CREATE TABLE IF NOT EXISTS gh_milestones_cache (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    state TEXT NOT NULL,
    open_issues INTEGER NOT NULL DEFAULT 0,
    closed_issues INTEGER NOT NULL DEFAULT 0,
    due_on TEXT,
    PRIMARY KEY (project_id, number)
);

CREATE TABLE IF NOT EXISTS gh_releases_cache (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    tag_name TEXT NOT NULL,
    name TEXT NOT NULL,
    published_at TEXT NOT NULL,
    html_url TEXT NOT NULL,
    PRIMARY KEY (project_id, tag_name)
);

CREATE TABLE IF NOT EXISTS http_etags (
    url TEXT PRIMARY KEY,
    etag TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS dev_notes (
    id TEXT PRIMARY KEY,
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    kind TEXT NOT NULL DEFAULT 'note',
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '[]',
    linked_issue_url TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS checklist_items (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS scheduled_session_resumes (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    cwd TEXT NOT NULL DEFAULT '',
    target_mode TEXT NOT NULL DEFAULT 'auto',
    scheduled_at TEXT NOT NULL,
    prompt TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    last_result TEXT,
    created_at TEXT NOT NULL,
    executed_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_sched_resume_session ON scheduled_session_resumes(session_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_sched_resume_status ON scheduled_session_resumes(status, scheduled_at ASC);

CREATE TABLE IF NOT EXISTS chronicle_drafts (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    scope_keyword TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    subtitle TEXT NOT NULL DEFAULT '',
    summary TEXT NOT NULL DEFAULT '',
    cover_image_id TEXT,
    selected_milestone_ids_json TEXT NOT NULL DEFAULT '[]',
    overrides_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL,
    UNIQUE(project_id, scope_keyword)
);
CREATE INDEX IF NOT EXISTS idx_chronicle_drafts_project ON chronicle_drafts(project_id, updated_at DESC);
"#;

/// `P:\x` 或 `p:/x`。同步过来的会话可能来自另一种系统，所以按路径本身判断，而不是看当前系统。
fn has_drive_letter(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Windows 路径不区分大小写，其余系统保持原样。
fn fold_path_case(path: &str, windows_path: bool) -> String {
    if cfg!(windows) || windows_path {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

/// 非 Windows 系统解析 `file:///p:/x` 会得到 `/p:/x`，去掉多余的斜杠。
fn strip_slash_before_drive(path: &str) -> &str {
    match path.strip_prefix('/') {
        Some(rest) if has_drive_letter(rest) => rest,
        _ => path,
    }
}

pub fn normalize_path_key(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix("file:///") {
        let decoded = url::Url::parse(&s)
            .ok()
            .and_then(|u| u.to_file_path().ok())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| percent_decode_basic(rest));
        s = decoded;
    } else if let Some(rest) = s.strip_prefix("file://") {
        s = percent_decode_basic(rest);
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    }
    s = strip_slash_before_drive(&s.replace('\\', "/")).to_string();
    while s.ends_with('/') && s.len() > 3 {
        s.pop();
    }
    let windows_path = has_drive_letter(&s);
    fold_path_case(&s, windows_path)
}

fn percent_decode_basic(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn path_leaf_name(raw: &str) -> String {
    let norm = normalize_path_key(raw);
    norm.rsplit('/')
        .find(|seg| !seg.is_empty())
        .unwrap_or("")
        .to_string()
}

pub fn day_key_from_iso(iso: &str) -> String {
    if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
        return dt.with_timezone(&Local).format("%Y-%m-%d").to_string();
    }
    if iso.len() >= 10 {
        let prefix = &iso[..10];
        if NaiveDate::parse_from_str(prefix, "%Y-%m-%d").is_ok() {
            return prefix.to_string();
        }
    }
    Local::now().format("%Y-%m-%d").to_string()
}

const CANONICAL_TS_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.3fZ";

/// 统一的时间戳写法：UTC、毫秒、以 Z 结尾，例如 `2026-12-03T03:49:14.560Z`。
/// 各来源原本混着 `+08:00`、`Z`、空格分隔的 Antigravity 格式，字符串比较会排错先后；
/// 统一成定长的 UTC 后，`ORDER BY`、`MAX()` 和字符串比较都与真实时间一致。
/// 解析不了的值原样返回。
pub fn canonical_utc(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    // chrono 的 RFC 3339 解析同时接受 `T` 和空格分隔
    if let Ok(dt) = DateTime::parse_from_rfc3339(t) {
        return dt.with_timezone(&Utc).format(CANONICAL_TS_FORMAT).to_string();
    }
    let replaced = t.replacen(' ', "T", 1);
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S"] {
        // 没带时区的时间按 UTC 理解
        if let Ok(n) = NaiveDateTime::parse_from_str(&replaced, fmt) {
            return n.and_utc().format(CANONICAL_TS_FORMAT).to_string();
        }
    }
    t.to_string()
}

pub fn canonical_utc_opt(raw: Option<&str>) -> Option<String> {
    raw.map(canonical_utc).filter(|s| !s.is_empty())
}

pub fn now_utc_iso() -> String {
    Utc::now().format(CANONICAL_TS_FORMAT).to_string()
}

/// 取两个时间里较晚的一个；能解析就按真实时间比较，否则退回字符串比较。
fn later_ts(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let pa = DateTime::parse_from_rfc3339(&a).ok();
            let pb = DateTime::parse_from_rfc3339(&b).ok();
            let a_wins = match (pa, pb) {
                (Some(x), Some(y)) => x >= y,
                _ => a >= b,
            };
            Some(if a_wins { a } else { b })
        }
        (a, None) => a,
        (None, b) => b,
    }
}

pub fn make_slug(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        format!("proj-{}", &Uuid::new_v4().simple().to_string()[..8])
    } else {
        out
    }
}

pub fn user_home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(p) = std::env::var("USERPROFILE") {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("HOME") {
        return PathBuf::from(p);
    }
    PathBuf::from(".")
}

fn detect_default_scan_roots(root_dir: &Path) -> Vec<String> {
    let mut roots = Vec::new();
    if let Some(parent) = root_dir.parent() {
        let mut git_siblings = 0;
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten().take(40) {
                if entry.path().join(".git").exists() {
                    git_siblings += 1;
                }
            }
        }
        if git_siblings >= 2 {
            roots.push(parent.to_string_lossy().to_string());
        }
    }
    roots
}

fn load_or_create_machine_id(root_dir: &Path) -> Result<String> {
    let p = root_dir.join(".private").join("machine_id");
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Ok(existing) = fs::read_to_string(&p) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    let id = Uuid::new_v4().to_string();
    fs::write(&p, &id)?;
    Ok(id)
}

// v4：摘要改为「末答」、新增 first_prompt，需要重扫一遍本地会话文件
const SESSION_INDEX_SCHEMA_VERSION: i32 = 4;

fn migrate_schema(conn: &Connection, machine_id: &str, default_dev_name: &str) -> Result<()> {
    let mut existing_cols = BTreeSet::new();
    {
        let mut stmt = conn.prepare("PRAGMA table_info(ai_sessions)")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in rows.flatten() {
            existing_cols.insert(col);
        }
    }
    if !existing_cols.contains("token_cache_read") {
        conn.execute(
            "ALTER TABLE ai_sessions ADD COLUMN token_cache_read INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !existing_cols.contains("token_cache_write") {
        conn.execute(
            "ALTER TABLE ai_sessions ADD COLUMN token_cache_write INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !existing_cols.contains("origin_machine_id") {
        conn.execute(
            "ALTER TABLE ai_sessions ADD COLUMN origin_machine_id TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !existing_cols.contains("origin_machine_name") {
        conn.execute(
            "ALTER TABLE ai_sessions ADD COLUMN origin_machine_name TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !existing_cols.contains("dialogue_blob_key") {
        conn.execute("ALTER TABLE ai_sessions ADD COLUMN dialogue_blob_key TEXT", [])?;
    }
    if !existing_cols.contains("dialogue_content_hash") {
        conn.execute(
            "ALTER TABLE ai_sessions ADD COLUMN dialogue_content_hash TEXT",
            [],
        )?;
    }
    if !existing_cols.contains("first_prompt") {
        conn.execute(
            "ALTER TABLE ai_sessions ADD COLUMN first_prompt TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }

    // Backfill origin_machine_id / origin_machine_name on existing local rows without forcing a rescan
    let _ = conn.execute(
        "UPDATE ai_sessions
         SET origin_machine_id = ?1,
             origin_machine_name = CASE WHEN trim(origin_machine_name) = '' THEN ?2 ELSE origin_machine_name END
         WHERE trim(origin_machine_id) = ''",
        params![machine_id, default_dev_name],
    );

    let mut cursor_cols = BTreeSet::new();
    {
        let mut stmt = conn.prepare("PRAGMA table_info(scan_cursors)")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in rows.flatten() {
            cursor_cols.insert(col);
        }
    }
    if !cursor_cols.contains("content_sig") {
        conn.execute("ALTER TABLE scan_cursors ADD COLUMN content_sig TEXT", [])?;
    }

    let current_ver: i32 = conn
        .query_row(
            "SELECT value FROM kv_settings WHERE key = 'session_index_schema_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);

    if current_ver < SESSION_INDEX_SCHEMA_VERSION {
        let _ = conn.execute("DELETE FROM scan_cursors", []);
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR REPLACE INTO kv_settings(key, value, updated_at)
             VALUES('session_index_schema_version', ?1, ?2)",
            params![SESSION_INDEX_SCHEMA_VERSION.to_string(), now],
        )?;
    }

    let ts_ver: i32 = conn
        .query_row(
            "SELECT value FROM kv_settings WHERE key = 'timestamp_format_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    if ts_ver < TIMESTAMP_FORMAT_VERSION {
        normalize_stored_timestamps(conn)?;
        conn.execute(
            "INSERT OR REPLACE INTO kv_settings(key, value, updated_at)
             VALUES('timestamp_format_version', ?1, ?2)",
            params![TIMESTAMP_FORMAT_VERSION.to_string(), now_utc_iso()],
        )?;
    }

    let fts_ver: i32 = conn
        .query_row(
            "SELECT value FROM kv_settings WHERE key = 'fts_rowid_index_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    if fts_ver < FTS_ROWID_INDEX_VERSION {
        rebuild_fts_aligned_to_session_rowids(conn)?;
        conn.execute(
            "INSERT OR REPLACE INTO kv_settings(key, value, updated_at)
             VALUES('fts_rowid_index_version', ?1, ?2)",
            params![FTS_ROWID_INDEX_VERSION.to_string(), now_utc_iso()],
        )?;
    }
    Ok(())
}

const TIMESTAMP_FORMAT_VERSION: i32 = 1;
const FTS_ROWID_INDEX_VERSION: i32 = 1;

fn rebuild_fts_aligned_to_session_rowids(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM ai_session_fts", [])?;
    tx.execute(
        "INSERT INTO ai_session_fts(rowid, session_id, title, summary, body, cwd)
         SELECT rowid, id, title, summary, searchable_body, cwd FROM ai_sessions",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

/// 一次性把库里已有的会话、提交时间统一成 canonical_utc 的写法。
fn normalize_stored_timestamps(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    {
        let rows: Vec<(String, String, String)> = {
            let mut st = tx.prepare("SELECT id, started_at, ended_at FROM ai_sessions")?;
            let mapped = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            mapped.flatten().collect()
        };
        let mut up =
            tx.prepare("UPDATE ai_sessions SET started_at = ?2, ended_at = ?3 WHERE id = ?1")?;
        for (id, started, ended) in rows {
            let (cs, ce) = (canonical_utc(&started), canonical_utc(&ended));
            if cs != started || ce != ended {
                up.execute(params![id, cs, ce])?;
            }
        }
    }
    {
        let rows: Vec<(String, String, String)> = {
            let mut st = tx.prepare("SELECT project_id, hash, committed_at FROM git_commits_cache")?;
            let mapped = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            mapped.flatten().collect()
        };
        let mut up = tx.prepare(
            "UPDATE git_commits_cache SET committed_at = ?3 WHERE project_id = ?1 AND hash = ?2",
        )?;
        for (pid, hash, at) in rows {
            let c = canonical_utc(&at);
            if c != at {
                up.execute(params![pid, hash, c])?;
            }
        }
    }
    {
        let rows: Vec<(String, Option<String>, String)> = {
            let mut st =
                tx.prepare("SELECT project_id, last_commit_at, checked_at FROM git_status_snapshot")?;
            let mapped = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            mapped.flatten().collect()
        };
        let mut up = tx.prepare(
            "UPDATE git_status_snapshot SET last_commit_at = ?2, checked_at = ?3 WHERE project_id = ?1",
        )?;
        for (pid, last, checked) in rows {
            up.execute(params![
                pid,
                canonical_utc_opt(last.as_deref()),
                canonical_utc(&checked)
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

impl Store {
    pub fn open(root_dir: PathBuf) -> Result<Self> {
        let app_dir = root_dir.join(".private").join("app");
        fs::create_dir_all(&app_dir).context("创建 .private/app 目录失败")?;
        let db_path = app_dir.join("keepflow.sqlite");
        let machine_id = load_or_create_machine_id(&root_dir)?;
        let conn = Connection::open(&db_path).context("打开 keepflow.sqlite 失败")?;
        conn.execute_batch(SCHEMA_SQL)
            .context("初始化 keepflow.sqlite 表结构失败")?;
        let dev_name = default_device_name();
        migrate_schema(&conn, &machine_id, &dev_name).context("迁移 keepflow.sqlite 表结构失败")?;
        Ok(Self {
            conn: Mutex::new(conn),
            db_path,
            root_dir,
            machine_id,
        })
    }

    #[cfg(test)]
    pub fn open_in_dir(root_dir: PathBuf) -> Result<Self> {
        Self::open(root_dir)
    }

    pub fn db_path(&self) -> PathBuf {
        self.db_path.clone()
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn checkpoint_and_read_bytes(&self) -> Result<Vec<u8>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        fs::read(&self.db_path).map_err(|e| format!("读取数据库失败: {e}"))
    }

    pub fn get_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM kv_settings WHERE key = 'app_settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(json_str) = raw {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&json_str) {
                return Ok(parsed);
            }
        }
        let home = user_home_dir();
        Ok(AppSettings {
            scan_roots: detect_default_scan_roots(&self.root_dir),
            claude_dir: home.join(".claude").to_string_lossy().to_string(),
            codex_dir: home.join(".codex").to_string_lossy().to_string(),
            antigravity_dir: home
                .join(".gemini")
                .join("antigravity")
                .to_string_lossy()
                .to_string(),
            preferred_editor: "code".to_string(),
            preferred_terminal: "wt".to_string(),
            stale_days_threshold: 14,
            device_name: default_device_name(),
            sync_ai_sessions: true,
        })
    }

    pub fn current_device_name(&self) -> String {
        self.get_settings()
            .ok()
            .map(|s| s.device_name.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_device_name)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let clean_dev = if settings.device_name.trim().is_empty() {
            default_device_name()
        } else {
            settings.device_name.trim().to_string()
        };
        let mut normalized = settings.clone();
        normalized.device_name = clean_dev.clone();
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let val = serde_json::to_string(&normalized)?;
        conn.execute(
            "INSERT OR REPLACE INTO kv_settings(key, value, updated_at) VALUES('app_settings', ?1, ?2)",
            params![val, now],
        )?;
        let _ = conn.execute(
            "UPDATE ai_sessions SET origin_machine_name = ?1 WHERE origin_machine_id = ?2",
            params![clean_dev, self.machine_id],
        );
        Ok(())
    }

    pub fn set_kv(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR REPLACE INTO kv_settings(key, value, updated_at) VALUES(?1, ?2, ?3)",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn get_kv(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let val = conn
            .query_row("SELECT value FROM kv_settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(val)
    }

    #[cfg(test)]
    pub fn upsert_project(&self, input: UpsertProjectInput) -> Result<ProjectRecord> {
        let (proj, _) = self.upsert_project_with_change(input)?;
        Ok(proj)
    }

    pub fn upsert_project_with_change(
        &self,
        input: UpsertProjectInput,
    ) -> Result<(ProjectRecord, bool)> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let mut changed = false;
        // 先按 id，再按 GitHub 仓库，最后按本机目录找已有项目。
        // 仓库没对上时也要再按目录找一次：先扫到本地目录、后来才加上远端的项目，
        // 以前会因此被建成第二个同名项目。
        let by_repo = || -> Result<Option<String>> {
            let Some(repo) = input.github_repo.as_deref().map(str::trim) else {
                return Ok(None);
            };
            if repo.is_empty() {
                return Ok(None);
            }
            Ok(conn
                .query_row(
                    "SELECT id FROM projects WHERE lower(github_repo) = lower(?1)",
                    [repo],
                    |r| r.get::<_, String>(0),
                )
                .optional()?)
        };
        let by_path = || -> Result<Option<String>> {
            let Some(lp) = input.local_path.as_deref() else {
                return Ok(None);
            };
            let norm = normalize_path_key(lp);
            if norm.is_empty() {
                return Ok(None);
            }
            Ok(conn
                .query_row(
                    "SELECT project_id FROM project_path_bindings
                     WHERE machine_id = ?1 AND normalized_path = ?2
                     ORDER BY is_primary DESC LIMIT 1",
                    params![self.machine_id, norm],
                    |r| r.get::<_, String>(0),
                )
                .optional()?)
        };
        let existing_id = match input.id.clone() {
            Some(id) => Some(id),
            None => match by_repo()? {
                Some(id) => Some(id),
                None => by_path()?,
            },
        };

        let project_id = if let Some(id) = existing_id {
            let clean_repo = input
                .github_repo
                .as_deref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let prev = read_project_by_id(&conn, &id)?;
            let needs_update = match prev {
                Some(ref p) => {
                    let next_name = input.name.trim();
                    let next_desc = input.description.as_deref().unwrap_or(&p.description);
                    let next_group = input.group_name.as_deref().unwrap_or(&p.group_name);
                    let next_life = input
                        .lifecycle_status
                        .as_deref()
                        .unwrap_or(&p.lifecycle_status);
                    let next_repo = clean_repo.as_deref().or(p.github_repo.as_deref());
                    let next_mode = input.progress_mode.as_deref().unwrap_or(&p.progress_mode);
                    let next_val = input.progress_value.unwrap_or(p.progress_value);
                    let next_pin = input.pinned.unwrap_or(p.pinned);
                    p.name != next_name
                        || p.description != next_desc
                        || p.group_name != next_group
                        || p.lifecycle_status != next_life
                        || p.github_repo.as_deref() != next_repo
                        || p.progress_mode != next_mode
                        || p.progress_value != next_val
                        || p.pinned != next_pin
                }
                None => true,
            };
            if needs_update {
                conn.execute(
                    "UPDATE projects SET
                        name = ?2,
                        description = COALESCE(?3, description),
                        group_name = COALESCE(?4, group_name),
                        lifecycle_status = COALESCE(?5, lifecycle_status),
                        github_repo = COALESCE(?6, github_repo),
                        progress_mode = COALESCE(?7, progress_mode),
                        progress_value = COALESCE(?8, progress_value),
                        pinned = COALESCE(?9, pinned),
                        updated_at = ?10
                     WHERE id = ?1",
                    params![
                        id,
                        input.name.trim(),
                        input.description.as_deref(),
                        input.group_name.as_deref(),
                        input.lifecycle_status.as_deref(),
                        clean_repo.as_deref(),
                        input.progress_mode.as_deref(),
                        input.progress_value,
                        input.pinned.map(|b| if b { 1 } else { 0 }),
                        now
                    ],
                )?;
                changed = true;
            }
            id
        } else {
            let id = Uuid::new_v4().to_string();
            let base_slug = make_slug(&input.name);
            let mut slug = base_slug.clone();
            let mut suffix = 2;
            while conn
                .query_row("SELECT 1 FROM projects WHERE slug = ?1", [&slug], |_| Ok(()))
                .optional()?
                .is_some()
            {
                slug = format!("{base_slug}-{suffix}");
                suffix += 1;
            }
            let clean_repo = input
                .github_repo
                .as_deref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            conn.execute(
                "INSERT INTO projects(
                    id, slug, name, description, group_name, lifecycle_status,
                    github_repo, progress_mode, progress_value, pinned, created_at, updated_at
                 ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                params![
                    id,
                    slug,
                    input.name.trim(),
                    input.description.as_deref().unwrap_or(""),
                    input.group_name.as_deref().unwrap_or("默认分组"),
                    input.lifecycle_status.as_deref().unwrap_or("active"),
                    clean_repo.as_deref(),
                    input.progress_mode.as_deref().unwrap_or("auto"),
                    input.progress_value.unwrap_or(0).clamp(0, 100),
                    if input.pinned.unwrap_or(false) { 1 } else { 0 },
                    now
                ],
            )?;
            changed = true;
            id
        };

        if let Some(lp) = input.local_path {
            let trimmed = lp.trim();
            if !trimmed.is_empty() {
                let norm = normalize_path_key(trimmed);
                let existing_primary: Option<(String, String, i32, i32)> = conn
                    .query_row(
                        "SELECT local_path, normalized_path, is_primary, is_alias
                         FROM project_path_bindings
                         WHERE project_id = ?1 AND machine_id = ?2 AND normalized_path = ?3",
                        params![project_id, self.machine_id, norm],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()?;
                let same_primary = matches!(
                    existing_primary,
                    Some((ref old_lp, _, 1, 0)) if old_lp == trimmed
                );
                if !same_primary {
                    conn.execute(
                        "UPDATE project_path_bindings SET is_primary = 0 WHERE project_id = ?1 AND machine_id = ?2",
                        params![project_id, self.machine_id],
                    )?;
                    conn.execute(
                        "INSERT INTO project_path_bindings(id, project_id, machine_id, local_path, normalized_path, is_primary, is_alias)
                         VALUES(?1, ?2, ?3, ?4, ?5, 1, 0)
                         ON CONFLICT(project_id, machine_id, normalized_path)
                         DO UPDATE SET local_path = excluded.local_path, is_primary = 1, is_alias = 0",
                        params![Uuid::new_v4().to_string(), project_id, self.machine_id, trimmed, norm],
                    )?;
                    changed = true;
                }
            }
        }

        if let Some(aliases) = input.alias_paths {
            let existing_aliases: BTreeSet<String> = {
                let mut stmt = conn.prepare(
                    "SELECT normalized_path FROM project_path_bindings
                     WHERE project_id = ?1 AND machine_id = ?2 AND is_alias = 1",
                )?;
                let rows = stmt.query_map(params![project_id, self.machine_id], |r| {
                    r.get::<_, String>(0)
                })?;
                rows.flatten().collect()
            };
            let next_aliases: Vec<(String, String)> = aliases
                .into_iter()
                .map(|a| a.trim().to_string())
                .filter(|a| !a.is_empty())
                .map(|a| {
                    let n = normalize_path_key(&a);
                    (a, n)
                })
                .collect();
            let next_norms: BTreeSet<String> = next_aliases.iter().map(|(_, n)| n.clone()).collect();
            if existing_aliases != next_norms {
                conn.execute(
                    "DELETE FROM project_path_bindings WHERE project_id = ?1 AND machine_id = ?2 AND is_alias = 1",
                    params![project_id, self.machine_id],
                )?;
                for (trimmed, norm) in next_aliases {
                    let _ = conn.execute(
                        "INSERT OR IGNORE INTO project_path_bindings(id, project_id, machine_id, local_path, normalized_path, is_primary, is_alias)
                         VALUES(?1, ?2, ?3, ?4, ?5, 0, 1)",
                        params![Uuid::new_v4().to_string(), project_id, self.machine_id, trimmed, norm],
                    );
                }
                changed = true;
            }
        }

        let rec = read_project_by_id(&conn, &project_id)?
            .ok_or_else(|| anyhow::anyhow!("项目写入后读取失败"))?;
        Ok((rec, changed))
    }

    pub fn delete_project(&self, project_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM projects WHERE id = ?1", [project_id])?;
        Ok(())
    }

    /// 把几个指向同一目录的项目合成一个。保留顺序：绑了 GitHub 仓库的、会话多的、建得早的。
    pub fn merge_projects(&self, project_ids: &[String]) -> Result<ProjectRecord> {
        let conn = self.conn.lock().unwrap();
        let mut candidates: Vec<(ProjectRecord, i64)> = Vec::new();
        for id in project_ids {
            if candidates.iter().any(|(p, _)| &p.id == id) {
                continue;
            }
            if let Some(p) = read_project_by_id(&conn, id)? {
                let sessions: i64 = conn.query_row(
                    "SELECT COUNT(1) FROM ai_sessions WHERE project_id = ?1",
                    [id],
                    |r| r.get(0),
                )?;
                candidates.push((p, sessions));
            }
        }
        if candidates.len() < 2 {
            anyhow::bail!("至少需要两个存在的项目才能合并");
        }
        candidates.sort_by(|(a, sa), (b, sb)| {
            let ra = a.github_repo.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
            let rb = b.github_repo.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
            rb.cmp(&ra)
                .then_with(|| sb.cmp(sa))
                .then_with(|| a.created_at.cmp(&b.created_at))
        });
        let keep_id = candidates[0].0.id.clone();
        for (p, _) in candidates.iter().skip(1) {
            merge_projects_on_conn(&conn, &keep_id, &p.id)?;
        }
        read_project_by_id(&conn, &keep_id)?
            .ok_or_else(|| anyhow::anyhow!("合并后读取项目失败"))
    }

    pub fn get_project(&self, project_id: &str) -> Result<Option<ProjectRecord>> {
        let conn = self.conn.lock().unwrap();
        read_project_by_id(&conn, project_id)
    }

    pub fn list_projects_with_paths(&self) -> Result<Vec<(ProjectRecord, Option<String>, Vec<String>)>> {
        let conn = self.conn.lock().unwrap();
        let projects = read_all_projects(&conn)?;
        let mut out = Vec::with_capacity(projects.len());
        for p in projects {
            let (primary, aliases) = read_bindings_for_project(&conn, &p.id, &self.machine_id)?;
            out.push((p, primary, aliases));
        }
        Ok(out)
    }

    pub fn update_project_github_meta(
        &self,
        project_id: &str,
        description: Option<&str>,
        default_branch: Option<&str>,
        is_private: bool,
        stars: i32,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE projects SET
                description = CASE WHEN trim(description) = '' AND ?2 IS NOT NULL THEN ?2 ELSE description END,
                default_branch = COALESCE(?3, default_branch),
                is_private = ?4,
                stars = ?5
             WHERE id = ?1",
            params![
                project_id,
                description,
                default_branch,
                if is_private { 1 } else { 0 },
                stars
            ],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub fn save_git_commits(&self, commits: &[GitCommitRecord]) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut count = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO git_commits_cache(
                    project_id, hash, short_hash, author, committed_at, day_key,
                    subject, additions, deletions, files_json
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )?;
            for c in commits {
                let day_key = day_key_from_iso(&c.committed_at);
                let files_json = serde_json::to_string(&c.files)?;
                stmt.execute(params![
                    c.project_id,
                    c.hash,
                    c.short_hash,
                    c.author,
                    canonical_utc(&c.committed_at),
                    day_key,
                    c.subject,
                    c.additions,
                    c.deletions,
                    files_json,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    #[cfg(test)]
    pub fn get_scan_cursor(&self, file_path: &str) -> Result<Option<(i64, i64)>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT mtime_ms, file_size FROM scan_cursors WHERE file_path = ?1",
            [file_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn load_scan_cursors(&self) -> Result<HashMap<String, (i64, i64, Option<String>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT file_path, mtime_ms, file_size, content_sig FROM scan_cursors",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ),
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    pub fn clear_scan_cursors(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM scan_cursors", [])?;
        Ok(())
    }

    pub fn load_git_scan_caches(
        &self,
        project_id: &str,
    ) -> Result<(Option<GitStatusSnapshot>, Option<(String, i32, usize)>)> {
        let conn = self.conn.lock().unwrap();
        let snap = read_git_status(&conn, project_id)?;
        let cursor = conn
            .query_row(
                "SELECT head_hash, since_days, max_count FROM git_scan_cursors WHERE project_id = ?1",
                [project_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i32>(1)?,
                        r.get::<_, i64>(2)?.max(0) as usize,
                    ))
                },
            )
            .optional()?;
        Ok((snap, cursor))
    }

    pub fn load_all_git_scan_caches(
        &self,
    ) -> Result<(
        HashMap<String, GitStatusSnapshot>,
        HashMap<String, (String, i32, usize)>,
    )> {
        let conn = self.conn.lock().unwrap();
        let mut snaps = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, branch, ahead, behind, staged_count, modified_count,
                        untracked_count, stash_count, dirty_files_json,
                        last_commit_hash, last_commit_subject, last_commit_at, checked_at
                 FROM git_status_snapshot",
            )?;
            let rows = stmt.query_map([], |r| {
                let dirty_json: String = r.get(8)?;
                let dirty_files = serde_json::from_str(&dirty_json).unwrap_or_default();
                Ok(GitStatusSnapshot {
                    project_id: r.get(0)?,
                    branch: r.get(1)?,
                    ahead: r.get(2)?,
                    behind: r.get(3)?,
                    staged_count: r.get(4)?,
                    modified_count: r.get(5)?,
                    untracked_count: r.get(6)?,
                    stash_count: r.get(7)?,
                    dirty_files,
                    last_commit_hash: r.get(9)?,
                    last_commit_subject: r.get(10)?,
                    last_commit_at: r.get(11)?,
                    checked_at: r.get(12)?,
                })
            })?;
            for s in rows.flatten() {
                snaps.insert(s.project_id.clone(), s);
            }
        }
        let mut cursors = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, head_hash, since_days, max_count FROM git_scan_cursors",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (
                        r.get::<_, String>(1)?,
                        r.get::<_, i32>(2)?,
                        r.get::<_, i64>(3)?.max(0) as usize,
                    ),
                ))
            })?;
            for row in rows.flatten() {
                cursors.insert(row.0, row.1);
            }
        }
        Ok((snaps, cursors))
    }

    pub fn save_git_scan_batch(
        &self,
        items: &[(GitStatusSnapshot, Vec<GitCommitRecord>, Option<(String, i32, usize)>)],
    ) -> Result<usize> {
        if items.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        let mut total_commits = 0usize;
        {
            let mut status_stmt = tx.prepare(
                "INSERT OR REPLACE INTO git_status_snapshot(
                    project_id, branch, ahead, behind, staged_count, modified_count,
                    untracked_count, stash_count, dirty_files_json,
                    last_commit_hash, last_commit_subject, last_commit_at, checked_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            )?;
            let mut commit_stmt = tx.prepare(
                "INSERT OR REPLACE INTO git_commits_cache(
                    project_id, hash, short_hash, author, committed_at, day_key,
                    subject, additions, deletions, files_json
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )?;
            let mut cursor_stmt = tx.prepare(
                "INSERT OR REPLACE INTO git_scan_cursors(
                    project_id, head_hash, since_days, max_count, scanned_at
                 ) VALUES(?1,?2,?3,?4,?5)",
            )?;
            for (snap, commits, cursor) in items {
                let dirty_json = serde_json::to_string(&snap.dirty_files)?;
                status_stmt.execute(params![
                    snap.project_id,
                    snap.branch,
                    snap.ahead,
                    snap.behind,
                    snap.staged_count,
                    snap.modified_count,
                    snap.untracked_count,
                    snap.stash_count,
                    dirty_json,
                    snap.last_commit_hash,
                    snap.last_commit_subject,
                    canonical_utc_opt(snap.last_commit_at.as_deref()),
                    canonical_utc(&snap.checked_at),
                ])?;
                for c in commits {
                    let day_key = day_key_from_iso(&c.committed_at);
                    let files_json = serde_json::to_string(&c.files)?;
                    commit_stmt.execute(params![
                        c.project_id,
                        c.hash,
                        c.short_hash,
                        c.author,
                        canonical_utc(&c.committed_at),
                        day_key,
                        c.subject,
                        c.additions,
                        c.deletions,
                        files_json,
                    ])?;
                    total_commits += 1;
                }
                if let Some((head_hash, since_days, max_count)) = cursor {
                    cursor_stmt.execute(params![
                        snap.project_id,
                        head_hash,
                        since_days,
                        *max_count as i64,
                        now,
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(total_commits)
    }

    /// Resolve a session cwd/workspace path to a known project_id using:
    /// 1) exact or subpath match on primary/alias bindings
    /// 2) unique repo folder-name match (handles drive migrations like D:\github\KeepWise -> P:\github\KeepWise)
    pub fn build_path_matcher(&self) -> Result<PathMatcher> {
        let conn = self.conn.lock().unwrap();
        let mut bindings = Vec::new();
        let mut stmt = conn.prepare(
            "SELECT b.project_id, b.normalized_path, p.name, p.github_repo
             FROM project_path_bindings b
             JOIN projects p ON p.id = b.project_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        })?;
        for row in rows {
            bindings.push(row?);
        }
        let projects = read_all_projects(&conn)?;
        Ok(PathMatcher::new(bindings, projects))
    }

    #[cfg(test)]
    pub fn upsert_ai_session(
        &self,
        session: &AiSessionSummary,
        searchable_body: &str,
    ) -> Result<()> {
        let default_dev = self.current_device_name();
        let conn = self.conn.lock().unwrap();
        upsert_ai_session_on_conn(
            &conn,
            &self.machine_id,
            &default_dev,
            session,
            searchable_body,
        )
    }

    pub fn upsert_ai_sessions_batch(
        &self,
        sessions_with_body: &[(AiSessionSummary, String)],
        cursors: &[(String, String, i64, i64, Option<String>)],
    ) -> Result<(usize, BTreeSet<String>)> {
        if sessions_with_body.is_empty() && cursors.is_empty() {
            return Ok((0, BTreeSet::new()));
        }
        let default_dev = self.current_device_name();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        let mut indexed = 0usize;
        let mut touched_projects = BTreeSet::new();
        for (session, searchable_body) in sessions_with_body {
            if upsert_ai_session_on_conn(
                &tx,
                &self.machine_id,
                &default_dev,
                session,
                searchable_body,
            )
            .is_ok()
            {
                indexed += 1;
                if let Some(ref pid) = session.project_id {
                    touched_projects.insert(pid.clone());
                }
            }
        }
        if !cursors.is_empty() {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO scan_cursors(file_path, source, mtime_ms, file_size, scanned_at, content_sig)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for (file_path, source, mtime_ms, file_size, content_sig) in cursors {
                stmt.execute(params![
                    file_path,
                    source,
                    mtime_ms,
                    file_size,
                    now,
                    content_sig.as_deref(),
                ])?;
            }
        }
        tx.commit()?;
        Ok((indexed, touched_projects))
    }

    pub fn rebind_sessions_with_projects(
        &self,
        unmatched_only: bool,
    ) -> Result<(usize, BTreeSet<String>)> {
        let matcher = self.build_path_matcher()?;
        let mut conn = self.conn.lock().unwrap();
        let sql = if unmatched_only {
            "SELECT id, cwd, project_id, modified_files_json FROM ai_sessions WHERE project_id IS NULL"
        } else {
            "SELECT id, cwd, project_id, modified_files_json FROM ai_sessions"
        };
        let rows: Vec<(String, String, Option<String>, String)> = {
            let mut stmt = conn.prepare(sql)?;
            let mapped = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<std::result::Result<_, _>>()?;
            mapped
        };

        let mut updates: Vec<(Option<String>, String, String, bool)> = Vec::new();
        let mut touched_projects = BTreeSet::new();
        for (sid, cwd, current_pid, files_json) in rows {
            let resolved = matcher.resolve(&cwd, None);
            if unmatched_only && resolved.is_none() {
                continue;
            }
            let effective_pid = resolved.as_deref().or(current_pid.as_deref());
            let roots = matcher.project_roots_for(effective_pid, &cwd);
            let orig_files: Vec<String> = serde_json::from_str(&files_json).unwrap_or_default();
            let filtered = filter_files_in_project(orig_files.clone(), &roots);
            let files_changed = filtered != orig_files;
            let pid_changed = resolved.is_some() && current_pid.as_deref() != resolved.as_deref();

            if pid_changed || files_changed {
                let new_pid = if pid_changed {
                    resolved.clone()
                } else {
                    current_pid.clone()
                };
                if let Some(ref pid) = new_pid {
                    touched_projects.insert(pid.clone());
                }
                if pid_changed {
                    if let Some(ref old_pid) = current_pid {
                        touched_projects.insert(old_pid.clone());
                    }
                }
                let new_files_json = serde_json::to_string(&filtered)?;
                updates.push((new_pid, new_files_json, sid, pid_changed));
            }
        }

        if updates.is_empty() {
            return Ok((0, touched_projects));
        }

        let tx = conn.transaction()?;
        let mut updated = 0usize;
        {
            let mut stmt = tx.prepare(
                "UPDATE ai_sessions SET project_id = ?1, modified_files_json = ?2 WHERE id = ?3",
            )?;
            for (new_pid, new_files_json, sid, pid_changed) in updates {
                stmt.execute(params![new_pid, new_files_json, sid])?;
                if pid_changed {
                    updated += 1;
                }
            }
        }
        tx.commit()?;
        Ok((updated, touched_projects))
    }

    pub fn rebuild_session_commit_links(&self) -> Result<usize> {
        self.rebuild_session_commit_links_for_projects(None)
    }

    pub fn rebuild_session_commit_links_for_projects(
        &self,
        project_ids: Option<&BTreeSet<String>>,
    ) -> Result<usize> {
        if let Some(pids) = project_ids {
            if pids.is_empty() {
                return Ok(0);
            }
        }
        let mut conn = self.conn.lock().unwrap();
        let mut sessions = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, started_at, ended_at, modified_files_json
                 FROM ai_sessions
                 WHERE project_id IS NOT NULL AND parent_session_id IS NULL",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?;
            for r in rows {
                let row = r?;
                if let Some(pids) = project_ids {
                    if !pids.contains(&row.1) {
                        continue;
                    }
                }
                sessions.push(row);
            }
        }

        let mut commits_by_project: HashMap<String, Vec<(i64, String, BTreeSet<String>)>> =
            HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, hash, committed_at, files_json FROM git_commits_cache",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?;
            for row in rows {
                let (pid, hash, committed_at, files_json) = row?;
                if let Some(pids) = project_ids {
                    if !pids.contains(&pid) {
                        continue;
                    }
                }
                if let Ok(dt) = DateTime::parse_from_rfc3339(&committed_at) {
                    let files: Vec<String> =
                        serde_json::from_str(&files_json).unwrap_or_default();
                    let set: BTreeSet<String> =
                        files.into_iter().map(|f| path_leaf_name(&f)).collect();
                    commits_by_project
                        .entry(pid)
                        .or_default()
                        .push((dt.timestamp(), hash, set));
                }
            }
        }

        for list in commits_by_project.values_mut() {
            list.sort_by_key(|(ts, _, _)| *ts);
        }

        let tx = conn.transaction()?;
        if let Some(pids) = project_ids {
            let mut del_stmt = tx.prepare("DELETE FROM session_commit_links WHERE project_id = ?1")?;
            for pid in pids {
                del_stmt.execute([pid])?;
            }
        } else {
            tx.execute("DELETE FROM session_commit_links", [])?;
        }

        let mut created = 0usize;
        {
            let mut ins_stmt = tx.prepare(
                "INSERT OR REPLACE INTO session_commit_links(session_id, project_id, commit_hash, confidence, reason)
                 VALUES(?1, ?2, ?3, ?4, ?5)",
            )?;
            for (sid, pid, started_at, ended_at, files_json) in sessions {
                let Some(project_commits) = commits_by_project.get(&pid) else {
                    continue;
                };
                let start_ts = DateTime::parse_from_rfc3339(&started_at)
                    .map(|d| d.timestamp())
                    .unwrap_or(0);
                let end_ts = DateTime::parse_from_rfc3339(&ended_at)
                    .map(|d| d.timestamp())
                    .unwrap_or(start_ts);
                if start_ts == 0 {
                    continue;
                }
                let win_start = start_ts - 600;
                let win_end = end_ts + 2700;
                let first_idx = project_commits.partition_point(|(cts, _, _)| *cts < win_start);
                if first_idx >= project_commits.len() || project_commits[first_idx].0 > win_end {
                    continue;
                }
                let s_files: BTreeSet<String> = serde_json::from_str::<Vec<String>>(&files_json)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|f| path_leaf_name(&f))
                    .filter(|f| !f.is_empty())
                    .collect();

                for (cts, hash, c_files) in &project_commits[first_idx..] {
                    if *cts > win_end {
                        break;
                    }
                    let overlap = s_files.intersection(c_files).count();
                    let (conf, reason) = if overlap > 0 {
                        (0.92, format!("时间窗口 + 共同修改 {overlap} 个文件"))
                    } else {
                        (0.65, "同项目会话时间窗口匹配".to_string())
                    };
                    ins_stmt.execute(params![sid, pid, hash, conf, reason])?;
                    created += 1;
                }
            }
        }
        tx.commit()?;
        Ok(created)
    }

    pub fn get_etag(&self, url: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT etag FROM http_etags WHERE url = ?1", [url], |r| {
            r.get(0)
        })
        .optional()
        .map_err(Into::into)
    }

    pub fn set_etag(&self, url: &str, etag: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR REPLACE INTO http_etags(url, etag, updated_at) VALUES(?1, ?2, ?3)",
            params![url, etag, now],
        )?;
        Ok(())
    }

    pub fn replace_project_issues(&self, project_id: &str, issues: &[GhIssueRecord]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM gh_issues_cache WHERE project_id = ?1",
            [project_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO gh_issues_cache(
                    project_id, number, title, body, state, author, labels_json,
                    milestone, comments_count, html_url, created_at, updated_at,
                    closed_at, closed_day_key
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            )?;
            for i in issues {
                let labels_json = serde_json::to_string(&i.labels)?;
                let closed_day = i.closed_at.as_deref().map(day_key_from_iso);
                stmt.execute(params![
                    project_id,
                    i.number,
                    i.title,
                    i.body,
                    i.state,
                    i.author,
                    labels_json,
                    i.milestone,
                    i.comments_count,
                    i.html_url,
                    i.created_at,
                    i.updated_at,
                    i.closed_at,
                    closed_day,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_single_issue(&self, issue: &GhIssueRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let labels_json = serde_json::to_string(&issue.labels)?;
        let closed_day = issue.closed_at.as_deref().map(day_key_from_iso);
        conn.execute(
            "INSERT OR REPLACE INTO gh_issues_cache(
                project_id, number, title, body, state, author, labels_json,
                milestone, comments_count, html_url, created_at, updated_at,
                closed_at, closed_day_key
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                issue.project_id,
                issue.number,
                issue.title,
                issue.body,
                issue.state,
                issue.author,
                labels_json,
                issue.milestone,
                issue.comments_count,
                issue.html_url,
                issue.created_at,
                issue.updated_at,
                issue.closed_at,
                closed_day,
            ],
        )?;
        Ok(())
    }

    pub fn replace_project_prs(&self, project_id: &str, prs: &[GhPrRecord]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM gh_prs_cache WHERE project_id = ?1", [project_id])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO gh_prs_cache(
                    project_id, number, title, body, state, draft, author,
                    head_branch, base_branch, head_sha, additions, deletions,
                    changed_files, mergeable_state, ci_status, checks_json,
                    html_url, created_at, updated_at, merged_at, merged_day_key
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
            )?;
            for pr in prs {
                let checks_json = serde_json::to_string(&pr.checks)?;
                let merged_day = pr.merged_at.as_deref().map(day_key_from_iso);
                stmt.execute(params![
                    project_id,
                    pr.number,
                    pr.title,
                    pr.body,
                    pr.state,
                    if pr.draft { 1 } else { 0 },
                    pr.author,
                    pr.head_branch,
                    pr.base_branch,
                    pr.head_sha,
                    pr.additions,
                    pr.deletions,
                    pr.changed_files,
                    pr.mergeable_state,
                    pr.ci_status,
                    checks_json,
                    pr.html_url,
                    pr.created_at,
                    pr.updated_at,
                    pr.merged_at,
                    merged_day,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn replace_project_milestones(
        &self,
        project_id: &str,
        milestones: &[GhMilestoneRecord],
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM gh_milestones_cache WHERE project_id = ?1",
            [project_id],
        )?;
        for m in milestones {
            tx.execute(
                "INSERT INTO gh_milestones_cache(project_id, number, title, state, open_issues, closed_issues, due_on)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![project_id, m.number, m.title, m.state, m.open_issues, m.closed_issues, m.due_on],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn replace_project_releases(
        &self,
        project_id: &str,
        releases: &[GhReleaseRecord],
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM gh_releases_cache WHERE project_id = ?1",
            [project_id],
        )?;
        for r in releases {
            tx.execute(
                "INSERT INTO gh_releases_cache(project_id, tag_name, name, published_at, html_url)
                 VALUES(?1,?2,?3,?4,?5)",
                params![project_id, r.tag_name, r.name, r.published_at, r.html_url],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_checklist_item(
        &self,
        project_id: &str,
        item_id: Option<String>,
        text: String,
        done: bool,
    ) -> Result<ChecklistItem> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let id = item_id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let sort_order: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM checklist_items WHERE project_id = ?1",
                [project_id],
                |r| r.get(0),
            )
            .unwrap_or(1);
        conn.execute(
            "INSERT INTO checklist_items(id, project_id, text, done, sort_order, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                text = excluded.text,
                done = excluded.done,
                updated_at = excluded.updated_at",
            params![id, project_id, text.trim(), if done { 1 } else { 0 }, sort_order, now],
        )?;
        Ok(ChecklistItem {
            id,
            project_id: project_id.to_string(),
            text: text.trim().to_string(),
            done,
            sort_order,
            updated_at: now,
        })
    }

    pub fn delete_checklist_item(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM checklist_items WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn upsert_dev_note(&self, input: UpsertNoteInput) -> Result<DevNoteRecord> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let id = input.id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let tags_json = serde_json::to_string(&input.tags)?;
        conn.execute(
            "INSERT INTO dev_notes(id, project_id, kind, title, content, tags_json, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT(id) DO UPDATE SET
                project_id = excluded.project_id,
                kind = excluded.kind,
                title = excluded.title,
                content = excluded.content,
                tags_json = excluded.tags_json,
                updated_at = excluded.updated_at",
            params![
                id,
                input.project_id,
                input.kind,
                input.title.trim(),
                input.content.trim(),
                tags_json,
                now,
            ],
        )?;
        read_note_by_id(&conn, &id)?.ok_or_else(|| anyhow::anyhow!("保存手记后读取失败"))
    }

    pub fn link_note_to_issue(&self, note_id: &str, issue_url: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE dev_notes SET linked_issue_url = ?2, updated_at = ?3 WHERE id = ?1",
            params![note_id, issue_url, now],
        )?;
        Ok(())
    }

    pub fn delete_dev_note(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM dev_notes WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn list_dev_notes(&self, project_id: Option<&str>, limit: i32) -> Result<Vec<DevNoteRecord>> {
        let conn = self.conn.lock().unwrap();
        read_dev_notes(&conn, project_id, limit)
    }

    pub fn list_project_cards(&self) -> Result<Vec<ProjectCardView>> {
        let conn = self.conn.lock().unwrap();
        build_all_project_cards(&conn, &self.machine_id)
    }

    pub fn search_sessions(
        &self,
        query: Option<&str>,
        source: Option<&str>,
        project_id: Option<&str>,
        limit: i32,
    ) -> Result<Vec<AiSessionSummary>> {
        let conn = self.conn.lock().unwrap();
        let lim = limit.clamp(1, 300);
        let trimmed_q = query.unwrap_or("").trim();

        let mut ids_filter: Option<Vec<String>> = None;
        if !trimmed_q.is_empty() {
            let fts_query = build_fts_query(trimmed_q);
            let mut matched = Vec::new();
            if !fts_query.is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT session_id FROM ai_session_fts WHERE ai_session_fts MATCH ?1 LIMIT 200",
                )?;
                if let Ok(rows) = stmt.query_map([&fts_query], |r| r.get::<_, String>(0)) {
                    for id in rows.flatten() {
                        matched.push(id);
                    }
                };
            }
            if matched.is_empty() {
                // Fallback LIKE match for partial CJK / symbols
                let like = format!("%{trimmed_q}%");
                let mut stmt = conn.prepare(
                    "SELECT id FROM ai_sessions
                     WHERE title LIKE ?1 OR summary LIKE ?1 OR searchable_body LIKE ?1 OR cwd LIKE ?1
                     ORDER BY ended_at DESC LIMIT 200",
                )?;
                let rows = stmt.query_map([&like], |r| r.get::<_, String>(0))?;
                for id in rows.flatten() {
                    matched.push(id);
                }
            }
            if matched.is_empty() {
                return Ok(Vec::new());
            }
            ids_filter = Some(matched);
        }

        let mut sql = String::from(
            "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                    s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                    s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                    s.modified_files_json, s.artifacts_json,
                    s.started_at, s.ended_at, s.raw_file_path,
                    s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
             FROM ai_sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             WHERE s.parent_session_id IS NULL",
        );

        let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(src) = source.filter(|s| !s.is_empty() && *s != "all") {
            sql.push_str(" AND s.source = ?");
            params_vec.push(rusqlite::types::Value::Text(src.to_string()));
        }
        if let Some(pid) = project_id.filter(|s| !s.is_empty() && *s != "all") {
            if pid == "__unmatched__" {
                sql.push_str(" AND s.project_id IS NULL");
            } else {
                sql.push_str(" AND s.project_id = ?");
                params_vec.push(rusqlite::types::Value::Text(pid.to_string()));
            }
        }
        if let Some(ref ids) = ids_filter {
            let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            sql.push_str(&format!(" AND s.id IN ({placeholders})"));
            for id in ids {
                params_vec.push(rusqlite::types::Value::Text(id.clone()));
            }
        }
        sql.push_str(" ORDER BY s.ended_at DESC LIMIT ?");
        params_vec.push(rusqlite::types::Value::Integer(lim as i64));

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), map_session_row)?;
        let mut sessions: Vec<AiSessionSummary> = rows.collect::<std::result::Result<_, _>>()?;
        enrich_session_counts_and_links(&conn, &mut sessions)?;
        Ok(sessions)
    }

    pub fn get_session_summary(&self, session_id: &str) -> Result<Option<AiSessionSummary>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                        s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                        s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                        s.modified_files_json, s.artifacts_json,
                        s.started_at, s.ended_at, s.raw_file_path,
                        s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
                 FROM ai_sessions s
                 LEFT JOIN projects p ON p.id = s.project_id
                 WHERE s.id = ?1",
                [session_id],
                map_session_row,
            )
            .optional()?;
        let Some(mut session) = row else {
            return Ok(None);
        };
        let mut vec = vec![session];
        enrich_session_counts_and_links(&conn, &mut vec)?;
        session = vec.remove(0);
        Ok(Some(session))
    }

    pub fn get_session_cloud_ref(
        &self,
        session_id: &str,
    ) -> Result<Option<(Option<String>, Option<String>)>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT dialogue_blob_key, dialogue_content_hash FROM ai_sessions WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn get_cached_session_dialogue(
        &self,
        session_id: &str,
        expected_hash: Option<&str>,
    ) -> Result<Option<Vec<AiSessionMessage>>> {
        let conn = self.conn.lock().unwrap();
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT content_hash, messages_json FROM ai_session_dialogues WHERE session_id = ?1",
                [session_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((cached_hash, json_str)) = row else {
            return Ok(None);
        };
        if let Some(exp) = expected_hash.filter(|s| !s.trim().is_empty()) {
            if cached_hash != exp {
                return Ok(None);
            }
        }
        let msgs = serde_json::from_str::<Vec<AiSessionMessage>>(&json_str).ok();
        Ok(msgs)
    }

    pub fn save_cached_session_dialogue(
        &self,
        session_id: &str,
        content_hash: &str,
        messages: &[AiSessionMessage],
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let json_str = serde_json::to_string(messages)?;
        conn.execute(
            "INSERT OR REPLACE INTO ai_session_dialogues(session_id, content_hash, messages_json, updated_at)
             VALUES(?1, ?2, ?3, ?4)",
            params![session_id, content_hash, json_str, now],
        )?;
        Ok(())
    }

    pub fn list_local_sessions_for_dialogue_sync(
        &self,
    ) -> Result<Vec<(AiSessionSummary, Option<(i64, i64, String, String)>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                    s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                    s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                    s.modified_files_json, s.artifacts_json,
                    s.started_at, s.ended_at, s.raw_file_path,
                    s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt,
                    c.file_mtime_ms, c.file_size, c.content_hash, c.blob_key
             FROM ai_sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             LEFT JOIN synced_dialogue_cursors c ON c.session_id = s.id
             WHERE s.parent_session_id IS NULL AND trim(s.raw_file_path) != ''
             ORDER BY s.ended_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let summary = map_session_row(r)?;
            let cursor = match (
                r.get::<_, Option<i64>>(25)?,
                r.get::<_, Option<i64>>(26)?,
                r.get::<_, Option<String>>(27)?,
                r.get::<_, Option<String>>(28)?,
            ) {
                (Some(m), Some(sz), Some(h), Some(k)) => Some((m, sz, h, k)),
                _ => None,
            };
            Ok((summary, cursor))
        })?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(Into::into)
    }

    pub fn record_uploaded_dialogue(
        &self,
        session_id: &str,
        mtime_ms: i64,
        file_size: i64,
        content_hash: &str,
        blob_key: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE ai_sessions SET dialogue_blob_key = ?1, dialogue_content_hash = ?2 WHERE id = ?3",
            params![blob_key, content_hash, session_id],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO synced_dialogue_cursors(session_id, file_mtime_ms, file_size, content_hash, blob_key, uploaded_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![session_id, mtime_ms, file_size, content_hash, blob_key, now],
        )?;
        Ok(())
    }

    pub fn get_child_sessions(&self, parent_external_or_id: &str) -> Result<Vec<AiSessionSummary>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                    s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                    s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                    s.modified_files_json, s.artifacts_json,
                    s.started_at, s.ended_at, s.raw_file_path,
                    s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
             FROM ai_sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             WHERE s.parent_session_id = ?1
             ORDER BY s.started_at ASC",
        )?;
        let rows = stmt.query_map([parent_external_or_id], map_session_row)?;
        let mut out: Vec<AiSessionSummary> = rows.collect::<std::result::Result<_, _>>()?;
        enrich_session_counts_and_links(&conn, &mut out)?;
        Ok(out)
    }

    pub fn get_linked_commit_details(&self, session_id: &str) -> Result<Vec<GitCommitRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT c.project_id, c.hash, c.short_hash, c.author, c.committed_at,
                    c.subject, c.additions, c.deletions, c.files_json
             FROM session_commit_links l
             JOIN git_commits_cache c ON c.project_id = l.project_id AND c.hash = l.commit_hash
             WHERE l.session_id = ?1
             ORDER BY c.committed_at DESC",
        )?;
        let rows = stmt.query_map([session_id], map_commit_row)?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(Into::into)
    }

    pub fn list_issues(
        &self,
        project_id: Option<&str>,
        state: Option<&str>,
    ) -> Result<Vec<GhIssueRecord>> {
        let conn = self.conn.lock().unwrap();
        read_issues(&conn, project_id, state)
    }

    pub fn list_prs(&self, project_id: Option<&str>, state: Option<&str>) -> Result<Vec<GhPrRecord>> {
        let conn = self.conn.lock().unwrap();
        read_prs(&conn, project_id, state)
    }

    pub fn list_releases(&self) -> Result<Vec<GhReleaseRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT r.project_id, p.name, COALESCE(p.github_repo, ''), r.tag_name, r.name, r.published_at, r.html_url
             FROM gh_releases_cache r
             JOIN projects p ON p.id = r.project_id
             ORDER BY r.published_at DESC LIMIT 60",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(GhReleaseRecord {
                project_id: r.get(0)?,
                project_name: r.get(1)?,
                repo: r.get(2)?,
                tag_name: r.get(3)?,
                name: r.get(4)?,
                published_at: r.get(5)?,
                html_url: r.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(Into::into)
    }

    pub fn get_project_workspace(&self, project_id: &str) -> Result<ProjectWorkspaceDetail> {
        let conn = self.conn.lock().unwrap();
        let cards = build_all_project_cards(&conn, &self.machine_id)?;
        let card = cards
            .into_iter()
            .find(|c| c.project.id == project_id)
            .ok_or_else(|| anyhow::anyhow!("未找到项目: {project_id}"))?;

        let checklist = read_checklist(&conn, project_id)?;
        let recent_commits = read_project_commits(&conn, project_id, 60)?;
        let issues = read_issues(&conn, Some(project_id), None)?;
        let prs = read_prs(&conn, Some(project_id), None)?;
        let milestones = read_milestones(&conn, project_id)?;
        let notes = read_dev_notes(&conn, Some(project_id), 60)?;

        let mut stmt = conn.prepare(
            "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                    s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                    s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                    s.modified_files_json, s.artifacts_json,
                    s.started_at, s.ended_at, s.raw_file_path,
                    s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
             FROM ai_sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             WHERE s.project_id = ?1 AND s.parent_session_id IS NULL
             ORDER BY s.ended_at DESC LIMIT 80",
        )?;
        let mut sessions: Vec<AiSessionSummary> = stmt
            .query_map([project_id], map_session_row)?
            .collect::<std::result::Result<_, _>>()?;
        enrich_session_counts_and_links(&conn, &mut sessions)?;

        let timeline = build_unified_timeline(
            &recent_commits,
            &sessions,
            &issues,
            &prs,
            &notes,
            Some(&card.project.name),
            120,
        );

        let resume_context_markdown = build_resume_context_md(
            &card,
            &recent_commits,
            &sessions,
            &issues,
            &prs,
            &checklist,
        );

        Ok(ProjectWorkspaceDetail {
            card,
            checklist,
            recent_commits,
            sessions,
            issues,
            prs,
            milestones,
            notes,
            timeline,
            resume_context_markdown,
        })
    }

    pub fn get_dashboard_overview(&self, github_auth: GhAuthStatus) -> Result<DashboardOverview> {
        let settings = self.get_settings()?;
        let conn = self.conn.lock().unwrap();
        let cards = build_all_project_cards(&conn, &self.machine_id)?;

        let total_projects = cards.len() as i32;
        let active_projects = cards
            .iter()
            .filter(|c| c.project.lifecycle_status == "active")
            .count() as i32;
        let dirty_projects = cards
            .iter()
            .filter(|c| {
                c.git
                    .as_ref()
                    .map(|g| g.staged_count + g.modified_count + g.untracked_count > 0)
                    .unwrap_or(false)
            })
            .count() as i32;

        let today = Local::now().date_naive();
        let d7 = (today - Duration::days(6)).format("%Y-%m-%d").to_string();
        let d365 = (today - Duration::days(364)).format("%Y-%m-%d").to_string();

        // Commits per day
        let mut commits_by_day: HashMap<String, i32> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT day_key, COUNT(1) FROM git_commits_cache WHERE day_key >= ?1 GROUP BY day_key",
            )?;
            let rows = stmt.query_map([&d365], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?;
            for r in rows.flatten() {
                commits_by_day.insert(r.0, r.1);
            }
        }

        // Sessions per day
        let mut sessions_by_day: HashMap<String, i32> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT day_key, COUNT(1) FROM ai_sessions
                 WHERE parent_session_id IS NULL AND day_key >= ?1
                 GROUP BY day_key",
            )?;
            let rows = stmt.query_map([&d365], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?;
            for r in rows.flatten() {
                sessions_by_day.insert(r.0, r.1);
            }
        }

        // Closed issues + merged PRs per day
        let mut closed_by_day: HashMap<String, i32> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT closed_day_key, COUNT(1) FROM gh_issues_cache
                 WHERE closed_day_key IS NOT NULL AND closed_day_key >= ?1
                 GROUP BY closed_day_key",
            )?;
            for r in stmt
                .query_map([&d365], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                *closed_by_day.entry(r.0).or_insert(0) += r.1;
            }
        }
        {
            let mut stmt = conn.prepare(
                "SELECT merged_day_key, COUNT(1) FROM gh_prs_cache
                 WHERE merged_day_key IS NOT NULL AND merged_day_key >= ?1
                 GROUP BY merged_day_key",
            )?;
            for r in stmt
                .query_map([&d365], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                *closed_by_day.entry(r.0).or_insert(0) += r.1;
            }
        }

        let mut heatmap = Vec::with_capacity(365);
        for offset in (0..365).rev() {
            let day = (today - Duration::days(offset)).format("%Y-%m-%d").to_string();
            let c = *commits_by_day.get(&day).unwrap_or(&0);
            let s = *sessions_by_day.get(&day).unwrap_or(&0);
            let cl = *closed_by_day.get(&day).unwrap_or(&0);
            heatmap.push(HeatmapDay {
                date: day,
                commits: c,
                sessions: s,
                closed_items: cl,
                total_score: c + s * 2 + cl * 2,
            });
        }

        let mut commits_sparkline_7d = Vec::with_capacity(7);
        let mut commits_7d = 0;
        for offset in (0..7).rev() {
            let day = (today - Duration::days(offset)).format("%Y-%m-%d").to_string();
            let c = *commits_by_day.get(&day).unwrap_or(&0);
            commits_7d += c;
            commits_sparkline_7d.push(c);
        }

        let mut sessions_by_source_7d = BTreeMap::new();
        for src in ["claude", "codex", "antigravity"] {
            sessions_by_source_7d.insert(src.to_string(), 0);
        }
        let mut sessions_7d = 0;
        {
            let mut stmt = conn.prepare(
                "SELECT source, COUNT(1) FROM ai_sessions
                 WHERE parent_session_id IS NULL AND day_key >= ?1
                 GROUP BY source",
            )?;
            for r in stmt
                .query_map([&d7], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                sessions_7d += r.1;
                sessions_by_source_7d.insert(r.0, r.1);
            }
        }

        let open_issues: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM gh_issues_cache WHERE state = 'open'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let open_prs: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM gh_prs_cache WHERE state = 'open'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        // Gentle attention items
        let mut attention = Vec::new();
        let all_open_prs = read_prs(&conn, None, Some("open"))?;
        for pr in all_open_prs.iter().take(6) {
            if pr.ci_status == "failure" {
                attention.push(AttentionItem {
                    id: format!("ci-{}-{}", pr.project_id, pr.number),
                    kind: "ci_failed".to_string(),
                    severity: "warn".to_string(),
                    project_id: pr.project_id.clone(),
                    project_name: pr.project_name.clone(),
                    title: format!("PR #{} CI 未通过", pr.number),
                    detail: pr.title.clone(),
                });
            } else {
                attention.push(AttentionItem {
                    id: format!("pr-{}-{}", pr.project_id, pr.number),
                    kind: "open_pr".to_string(),
                    severity: if pr.ci_status == "success" {
                        "good".to_string()
                    } else {
                        "info".to_string()
                    },
                    project_id: pr.project_id.clone(),
                    project_name: pr.project_name.clone(),
                    title: format!(
                        "PR #{} {}",
                        pr.number,
                        if pr.ci_status == "success" {
                            "待合并"
                        } else {
                            "待审阅"
                        }
                    ),
                    detail: pr.title.clone(),
                });
            }
        }

        let now_utc = Utc::now();
        for card in &cards {
            if let Some(ref g) = card.git {
                let dirty = g.staged_count + g.modified_count + g.untracked_count;
                if dirty > 0 {
                    attention.push(AttentionItem {
                        id: format!("dirty-{}", card.project.id),
                        kind: "dirty_repo".to_string(),
                        severity: "warn".to_string(),
                        project_id: card.project.id.clone(),
                        project_name: card.project.name.clone(),
                        title: format!("{} 处未提交改动", dirty),
                        detail: format!("分支 {}", g.branch),
                    });
                } else if g.ahead > 0 {
                    attention.push(AttentionItem {
                        id: format!("ahead-{}", card.project.id),
                        kind: "unpushed".to_string(),
                        severity: "info".to_string(),
                        project_id: card.project.id.clone(),
                        project_name: card.project.name.clone(),
                        title: format!("{} 个提交未推送", g.ahead),
                        detail: format!("分支 {}", g.branch),
                    });
                }
            }
            if card.project.lifecycle_status == "active" {
                if let Some(ref last) = card.last_activity_at {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(last) {
                        let idle_days = (now_utc - dt.with_timezone(&Utc)).num_days();
                        if idle_days >= settings.stale_days_threshold as i64 {
                            attention.push(AttentionItem {
                                id: format!("stale-{}", card.project.id),
                                kind: "stale_project".to_string(),
                                severity: "info".to_string(),
                                project_id: card.project.id.clone(),
                                project_name: card.project.name.clone(),
                                title: format!("{} 天未推进", idle_days),
                                detail: "可查看上次停在哪，或转为维护/搁置".to_string(),
                            });
                        }
                    }
                }
            }
        }
        // 今日页按项目合并展示，这里不再截断到 10 条，避免同一项目的提醒被截掉一半
        attention.truncate(60);

        // Recent global events
        let mut recent_commits = Vec::new();
        let mut project_names: HashMap<String, String> = cards
            .iter()
            .map(|c| (c.project.id.clone(), c.project.name.clone()))
            .collect();
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, hash, short_hash, author, committed_at, subject, additions, deletions, files_json
                 FROM git_commits_cache ORDER BY committed_at DESC LIMIT 25",
            )?;
            for c in stmt.query_map([], map_commit_row)?.flatten() {
                recent_commits.push(c);
            }
        }
        let mut recent_sessions = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                        s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                        s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                        s.modified_files_json, s.artifacts_json,
                        s.started_at, s.ended_at, s.raw_file_path,
                        s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
                 FROM ai_sessions s
                 LEFT JOIN projects p ON p.id = s.project_id
                 WHERE s.parent_session_id IS NULL
                 ORDER BY s.ended_at DESC LIMIT 25",
            )?;
            for s in stmt.query_map([], map_session_row)?.flatten() {
                recent_sessions.push(s);
            }
        }
        let recent_notes = read_dev_notes(&conn, None, 10)?;
        let recent_events = build_global_timeline(
            &recent_commits,
            &recent_sessions,
            &recent_notes,
            &mut project_names,
            24,
        );

        let ai_sources = compute_source_statuses(&conn, &settings)?;

        let active_7d_projects = cards
            .iter()
            .filter(|c| c.commits_7d > 0 || c.sessions_7d > 0)
            .count();

        let hour = Local::now().hour();
        let greeting_prefix = match hour {
            5..=10 => "早安",
            11..=13 => "午安",
            14..=17 => "下午好",
            18..=22 => "晚上好",
            _ => "夜深了",
        };
        let greeting = if total_projects == 0 {
            format!("{greeting_prefix}，欢迎来到知脉研发书房。")
        } else if commits_7d == 0 && sessions_7d == 0 {
            format!("{greeting_prefix}，已归集 {total_projects} 个项目，随时可以继续推进。")
        } else {
            format!(
                "{greeting_prefix}，近 7 日推进了 {active_7d_projects} 个项目，完成 {commits_7d} 次提交与 {sessions_7d} 场 AI 协作。"
            )
        };

        let mut brief_parts = Vec::new();
        if dirty_projects > 0 {
            brief_parts.push(format!("{dirty_projects} 仓有未提交改动"));
        }
        if open_prs > 0 {
            brief_parts.push(format!("{open_prs} 个 PR 待处理"));
        }
        if open_issues > 0 {
            brief_parts.push(format!("{open_issues} 条开放 Issue"));
        }
        let briefing = if brief_parts.is_empty() {
            "全部仓库工作区整洁，没有积压的 PR 或待处理告警。".to_string()
        } else {
            brief_parts.join(" · ")
        };

        Ok(DashboardOverview {
            greeting,
            briefing,
            active_projects,
            total_projects,
            dirty_projects,
            commits_7d,
            commits_sparkline_7d,
            sessions_7d,
            sessions_by_source_7d,
            open_prs,
            open_issues,
            heatmap,
            attention,
            recent_events,
            ai_sources,
            github_auth,
        })
    }

    pub fn list_day_events(&self, day_key: &str) -> Result<Vec<TimelineEvent>> {
        let conn = self.conn.lock().unwrap();
        let projects = read_all_projects(&conn)?;
        let mut names: HashMap<String, String> =
            projects.into_iter().map(|p| (p.id, p.name)).collect();

        let mut commits = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, hash, short_hash, author, committed_at, subject, additions, deletions, files_json
                 FROM git_commits_cache WHERE day_key = ?1 ORDER BY committed_at DESC",
            )?;
            for c in stmt.query_map([day_key], map_commit_row)?.flatten() {
                commits.push(c);
            }
        }
        let mut sessions = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                        s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                        s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                        s.modified_files_json, s.artifacts_json,
                        s.started_at, s.ended_at, s.raw_file_path,
                        s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
                 FROM ai_sessions s
                 LEFT JOIN projects p ON p.id = s.project_id
                 WHERE s.parent_session_id IS NULL AND s.day_key = ?1
                 ORDER BY s.ended_at DESC",
            )?;
            for s in stmt.query_map([day_key], map_session_row)?.flatten() {
                sessions.push(s);
            }
        }
        let notes = Vec::new();
        Ok(build_global_timeline(&commits, &sessions, &notes, &mut names, 80))
    }

    pub fn build_review_report(&self, range_days: i32) -> Result<ReviewReport> {
        let days = range_days.clamp(1, 365);
        let today = Local::now().date_naive();
        let from_date = (today - Duration::days((days - 1) as i64))
            .format("%Y-%m-%d")
            .to_string();
        let to_date = today.format("%Y-%m-%d").to_string();

        let conn = self.conn.lock().unwrap();
        let projects = read_all_projects(&conn)?;

        let mut rows_map: HashMap<String, ProjectEffortRow> = projects
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    ProjectEffortRow {
                        project_id: p.id.clone(),
                        project_name: p.name.clone(),
                        group_name: p.group_name.clone(),
                        commits: 0,
                        sessions: 0,
                        claude_sessions: 0,
                        codex_sessions: 0,
                        antigravity_sessions: 0,
                        closed_issues: 0,
                        merged_prs: 0,
                        tokens: 0,
                        token_input: 0,
                        token_cache_read: 0,
                        token_cache_write: 0,
                        token_output: 0,
                    },
                )
            })
            .collect();

        let mut total_commits = 0;
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, COUNT(1) FROM git_commits_cache WHERE day_key >= ?1 GROUP BY project_id",
            )?;
            for (pid, cnt) in stmt
                .query_map([&from_date], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                total_commits += cnt;
                if let Some(row) = rows_map.get_mut(&pid) {
                    row.commits = cnt;
                }
            }
        }

        let mut total_sessions = 0;
        let mut total_tokens = 0i64;
        let mut total_token_input = 0i64;
        let mut total_token_cache_read = 0i64;
        let mut total_token_cache_write = 0i64;
        let mut total_token_output = 0i64;
        let mut sessions_by_source = BTreeMap::new();
        for s in ["claude", "codex", "antigravity"] {
            sessions_by_source.insert(s.to_string(), 0);
        }
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, source, COUNT(1),
                        COALESCE(SUM(token_input), 0),
                        COALESCE(SUM(token_cache_read), 0),
                        COALESCE(SUM(token_cache_write), 0),
                        COALESCE(SUM(token_output), 0)
                 FROM ai_sessions
                 WHERE parent_session_id IS NULL AND day_key >= ?1
                 GROUP BY project_id, source",
            )?;
            for (pid_opt, src, cnt, tin, tcr, tcw, tout) in stmt
                .query_map([&from_date], |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i32>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, i64>(6)?,
                    ))
                })?
                .flatten()
            {
                let toks = tin + tout;
                total_sessions += cnt;
                total_tokens += toks;
                total_token_input += tin;
                total_token_cache_read += tcr;
                total_token_cache_write += tcw;
                total_token_output += tout;
                *sessions_by_source.entry(src.clone()).or_insert(0) += cnt;
                if let Some(pid) = pid_opt {
                    if let Some(row) = rows_map.get_mut(&pid) {
                        row.sessions += cnt;
                        row.tokens += toks;
                        row.token_input += tin;
                        row.token_cache_read += tcr;
                        row.token_cache_write += tcw;
                        row.token_output += tout;
                        match src.as_str() {
                            "claude" => row.claude_sessions += cnt,
                            "codex" => row.codex_sessions += cnt,
                            "antigravity" => row.antigravity_sessions += cnt,
                            _ => {}
                        }
                    }
                }
            }
        }

        let mut total_closed_issues = 0;
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, COUNT(1) FROM gh_issues_cache
                 WHERE closed_day_key IS NOT NULL AND closed_day_key >= ?1
                 GROUP BY project_id",
            )?;
            for (pid, cnt) in stmt
                .query_map([&from_date], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                total_closed_issues += cnt;
                if let Some(row) = rows_map.get_mut(&pid) {
                    row.closed_issues = cnt;
                }
            }
        }

        let mut total_merged_prs = 0;
        {
            let mut stmt = conn.prepare(
                "SELECT project_id, COUNT(1) FROM gh_prs_cache
                 WHERE merged_day_key IS NOT NULL AND merged_day_key >= ?1
                 GROUP BY project_id",
            )?;
            for (pid, cnt) in stmt
                .query_map([&from_date], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                total_merged_prs += cnt;
                if let Some(row) = rows_map.get_mut(&pid) {
                    row.merged_prs = cnt;
                }
            }
        }

        let mut project_efforts: Vec<ProjectEffortRow> = rows_map
            .into_values()
            .filter(|r| r.commits > 0 || r.sessions > 0 || r.closed_issues > 0 || r.merged_prs > 0)
            .collect();
        project_efforts.sort_by(|a, b| {
            (b.commits + b.sessions * 2).cmp(&(a.commits + a.sessions * 2))
        });

        let notes = read_dev_notes(&conn, None, 40)?;
        let mut md = format!(
            "# 知脉 · 研发盘点（{from_date} ~ {to_date}）\n\n\
             - **Git 提交**：{total_commits} 次\n\
             - **AI 协作会话**：{total_sessions} 场（Claude {} / Codex {} / Antigravity {}）\n\
             - **关闭 Issue / 合并 PR**：{total_closed_issues} / {total_merged_prs}\n\n\
             ## 项目投入分布\n\n",
            sessions_by_source.get("claude").unwrap_or(&0),
            sessions_by_source.get("codex").unwrap_or(&0),
            sessions_by_source.get("antigravity").unwrap_or(&0),
        );
        for row in &project_efforts {
            md.push_str(&format!(
                "- **{}**（{}）：{} 次提交 · {} 场 AI 会话 · {} 已关 Issue · {} 已合并 PR\n",
                row.project_name,
                row.group_name,
                row.commits,
                row.sessions,
                row.closed_issues,
                row.merged_prs
            ));
        }
        if !notes.is_empty() {
            md.push_str("\n## 近期研发手记\n\n");
            for n in notes.iter().take(8) {
                let prefix = n
                    .project_name
                    .as_deref()
                    .map(|p| format!("[{p}] "))
                    .unwrap_or_default();
                md.push_str(&format!("- **{}**：{}\n", format!("{prefix}{}", n.title), n.content.lines().next().unwrap_or("")));
            }
        }

        Ok(ReviewReport {
            range_days: days,
            from_date,
            to_date,
            total_commits,
            total_sessions,
            total_closed_issues,
            total_merged_prs,
            total_tokens,
            total_token_input,
            total_token_cache_read,
            total_token_cache_write,
            total_token_output,
            sessions_by_source,
            project_efforts,
            notes,
            markdown_summary: md,
        })
    }
}

pub struct PathMatcher {
    /// (normalized_path, project_id) sorted longest first
    exact_paths: Vec<(String, String)>,
    /// repo leaf name (lowercase) -> project_id (only when unambiguous)
    unique_leaves: HashMap<String, String>,
    /// github repo slug (lowercase) -> project_id
    github_repos: HashMap<String, String>,
}

impl PathMatcher {
    fn new(
        bindings: Vec<(String, String, String, Option<String>)>,
        projects: Vec<ProjectRecord>,
    ) -> Self {
        let mut exact_paths: Vec<(String, String)> = bindings
            .iter()
            .filter(|(_, norm, _, _)| !norm.is_empty())
            .map(|(pid, norm, _, _)| (norm.clone(), pid.clone()))
            .collect();
        exact_paths.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

        let mut leaf_counts: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (pid, norm, name, gh) in &bindings {
            let leaf = path_leaf_name(norm).to_lowercase();
            if !leaf.is_empty() {
                leaf_counts.entry(leaf).or_default().insert(pid.clone());
            }
            let name_l = name.trim().to_lowercase();
            if !name_l.is_empty() {
                leaf_counts.entry(name_l).or_default().insert(pid.clone());
            }
            if let Some(repo) = gh {
                if let Some(rname) = repo.rsplit('/').next() {
                    leaf_counts
                        .entry(rname.to_lowercase())
                        .or_default()
                        .insert(pid.clone());
                }
            }
        }
        let mut github_repos = HashMap::new();
        for p in &projects {
            if let Some(ref gh) = p.github_repo {
                let g = gh.trim().to_lowercase();
                if !g.is_empty() {
                    github_repos.insert(g.clone(), p.id.clone());
                    if let Some(rname) = g.rsplit('/').next() {
                        leaf_counts
                            .entry(rname.to_string())
                            .or_default()
                            .insert(p.id.clone());
                    }
                }
            }
            leaf_counts
                .entry(p.name.trim().to_lowercase())
                .or_default()
                .insert(p.id.clone());
        }

        let unique_leaves = leaf_counts
            .into_iter()
            .filter_map(|(leaf, set)| {
                if set.len() == 1 {
                    set.into_iter().next().map(|pid| (leaf, pid))
                } else {
                    None
                }
            })
            .collect();

        Self {
            exact_paths,
            unique_leaves,
            github_repos,
        }
    }

    pub fn resolve(&self, cwd: &str, repo_hint: Option<&str>) -> Option<String> {
        if let Some(hint) = repo_hint {
            let clean = hint.trim().to_lowercase();
            if let Some(pid) = self.github_repos.get(&clean) {
                return Some(pid.clone());
            }
        }
        let norm = normalize_path_key(cwd);
        if norm.is_empty() {
            return None;
        }
        for (bound, pid) in &self.exact_paths {
            if norm == *bound {
                return Some(pid.clone());
            }
            if norm.starts_with(bound) && norm.as_bytes().get(bound.len()) == Some(&b'/') {
                return Some(pid.clone());
            }
        }
        let leaf = path_leaf_name(&norm).to_lowercase();
        if let Some(pid) = self.unique_leaves.get(&leaf) {
            return Some(pid.clone());
        }
        // Check ancestor segment (e.g. D:/github/KeepWise/apps/keepwise-tauri -> KeepWise)
        for seg in norm.split('/').rev().skip(1).take(3) {
            if let Some(pid) = self.unique_leaves.get(&seg.to_lowercase()) {
                return Some(pid.clone());
            }
        }
        None
    }

    /// Return normalized project folder roots valid for filtering `modified_files` of a session.
    pub fn project_roots_for(&self, project_id: Option<&str>, cwd: &str) -> Vec<String> {
        let mut roots = Vec::new();
        if let Some(pid) = project_id {
            for (bound, bound_pid) in &self.exact_paths {
                if bound_pid == pid {
                    roots.push(bound.clone());
                }
            }
            // Include historical cross-drive cwd (e.g. D:\github\KeepWise) when it resolves to the same project
            if !cwd.trim().is_empty() && self.resolve(cwd, None).as_deref() == Some(pid) {
                let norm_cwd = normalize_path_key(cwd);
                if !norm_cwd.is_empty() && !roots.contains(&norm_cwd) {
                    roots.push(norm_cwd);
                }
            }
        } else if !cwd.trim().is_empty() {
            let norm_cwd = normalize_path_key(cwd);
            if !norm_cwd.is_empty() {
                roots.push(norm_cwd);
            }
        }
        roots
    }
}

fn is_non_project_root(norm_root: &str) -> bool {
    if norm_root.len() <= 3 {
        return true;
    }
    static HOME_NORM: OnceLock<String> = OnceLock::new();
    let home_norm = HOME_NORM.get_or_init(|| normalize_path_key(&user_home_dir().to_string_lossy()));
    if !home_norm.is_empty() && norm_root == home_norm.as_str() {
        return true;
    }
    let lower = norm_root.to_lowercase();
    lower.contains("/.claude")
        || lower.contains("/.codex")
        || lower.contains("/.gemini")
        || lower.contains("/appdata/local/temp")
        || lower.contains("/appdata/local/claude")
        || lower == "/tmp"
        || lower.starts_with("/tmp/")
}

fn is_absolute_file_path(raw: &str) -> bool {
    raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.starts_with("file://")
        || has_drive_letter(raw)
}

/// Keep only modified files that live inside one of `project_roots`, normalizing them to
/// clean project-relative paths and discarding external/temp/brain/template-literal paths.
pub fn filter_files_in_project<I>(files: I, project_roots: &[String]) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let mut norm_roots: Vec<String> = project_roots
        .iter()
        .map(|r| normalize_path_key(r))
        .filter(|r| !r.is_empty() && !is_non_project_root(r))
        .collect();
    norm_roots.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    norm_roots.dedup();

    if norm_roots.is_empty() {
        return Vec::new();
    }

    let mut dedup: BTreeMap<String, String> = BTreeMap::new();
    for raw in files {
        let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
        if trimmed.is_empty()
            || trimmed.starts_with("http://")
            || trimmed.starts_with("https://")
            || trimmed.contains("${")
            || trimmed.contains('\n')
            || trimmed.contains('\r')
            || trimmed
                .chars()
                .any(|c| matches!(c, '*' | '?' | '<' | '>' | '|' | '`'))
        {
            continue;
        }

        if is_absolute_file_path(trimmed) {
            let mut clean = trimmed.to_string();
            if clean.starts_with("file://") {
                clean = url::Url::parse(&clean)
                    .ok()
                    .and_then(|u| u.to_file_path().ok())
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or(clean);
            }
            if let Some(rest) = clean.strip_prefix(r"\\?\") {
                clean = rest.to_string();
            }
            let slash = strip_slash_before_drive(&clean.replace('\\', "/")).to_string();
            let windows_path = has_drive_letter(&slash);
            let norm = fold_path_case(&slash, windows_path);

            let mut matched_rel: Option<String> = None;
            for root in &norm_roots {
                if norm.starts_with(root) && norm.as_bytes().get(root.len()) == Some(&b'/') {
                    let rel_slice = if slash.len() == norm.len() && slash.is_char_boundary(root.len() + 1) {
                        &slash[root.len() + 1..]
                    } else {
                        &norm[root.len() + 1..]
                    };
                    let rel = rel_slice.trim_start_matches('/');
                    if !rel.is_empty() && !rel.split('/').any(|seg| seg == "..") {
                        matched_rel = Some(rel.to_string());
                        break;
                    }
                }
            }
            if let Some(rel) = matched_rel {
                dedup.entry(fold_path_case(&rel, windows_path)).or_insert(rel);
            }
        } else {
            let mut rel = trimmed.replace('\\', "/");
            while let Some(rest) = rel.strip_prefix("./") {
                rel = rest.to_string();
            }
            if rel.is_empty()
                || rel.starts_with('/')
                || rel.contains(':')
                || rel.contains('$')
                || rel.split('/').any(|seg| seg == "..")
            {
                continue;
            }
            dedup.entry(fold_path_case(&rel, false)).or_insert(rel);
        }
    }

    dedup.into_values().take(40).collect()
}

fn build_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .map(|tok| tok.replace('"', ""))
        .filter(|tok| !tok.is_empty())
        .map(|tok| format!("\"{tok}\"*"))
        .collect();
    tokens.join(" AND ")
}

fn read_project_by_id(conn: &Connection, id: &str) -> Result<Option<ProjectRecord>> {
    conn.query_row(
        "SELECT id, slug, name, description, group_name, lifecycle_status,
                github_repo, default_branch, is_private, stars, progress_mode,
                progress_value, pinned, created_at, updated_at
         FROM projects WHERE id = ?1",
        [id],
        map_project_row,
    )
    .optional()
    .map_err(Into::into)
}

const MERGED_PROJECTS_KEY: &str = "merged_project_ids";

/// 已合并掉的项目：被并掉的 id → 保留的 id。随同步快照传到其他机器，
/// 避免云端旧快照把并掉的项目再插回来。
pub fn read_merged_project_map(conn: &Connection) -> BTreeMap<String, String> {
    conn.query_row(
        "SELECT value FROM kv_settings WHERE key = ?1",
        [MERGED_PROJECTS_KEY],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|raw| serde_json::from_str(&raw).ok())
    .unwrap_or_default()
}

pub fn write_merged_project_map(conn: &Connection, map: &BTreeMap<String, String>) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO kv_settings(key, value, updated_at) VALUES(?1, ?2, ?3)",
        params![MERGED_PROJECTS_KEY, serde_json::to_string(map)?, now_utc_iso()],
    )?;
    Ok(())
}

/// 沿着合并链找到最终保留的项目 id（A 并入 B、B 又并入 C 时返回 C）。
pub fn resolve_merged_project(map: &BTreeMap<String, String>, id: &str) -> String {
    let mut cur = id.to_string();
    for _ in 0..16 {
        match map.get(&cur) {
            Some(next) if next != &cur => cur = next.clone(),
            _ => break,
        }
    }
    cur
}

/// 把 drop_id 项目的全部数据并入 keep_id，然后删掉 drop_id。
/// 只用 `conn` 上的普通语句，同步时用的独立连接（没开外键级联）也能用。
pub fn merge_projects_on_conn(conn: &Connection, keep_id: &str, drop_id: &str) -> Result<()> {
    if keep_id == drop_id {
        return Ok(());
    }
    let Some(keep) = read_project_by_id(conn, keep_id)? else {
        anyhow::bail!("要保留的项目不存在");
    };
    let Some(drop) = read_project_by_id(conn, drop_id)? else {
        return Ok(());
    };

    let tx = conn.unchecked_transaction()?;

    // 目录绑定：并过来的先记成别名，同一路径已存在的跳过
    tx.execute(
        "UPDATE OR IGNORE project_path_bindings SET project_id = ?1, is_primary = 0, is_alias = 1
         WHERE project_id = ?2",
        params![keep_id, drop_id],
    )?;
    tx.execute(
        "DELETE FROM project_path_bindings WHERE project_id = ?1",
        [drop_id],
    )?;
    // 保留项目在某台机器上还没有主目录时，把并过来的目录升为主目录
    let orphan_machines: Vec<String> = {
        let mut st = tx.prepare(
            "SELECT DISTINCT machine_id FROM project_path_bindings b
             WHERE b.project_id = ?1 AND NOT EXISTS (
                SELECT 1 FROM project_path_bindings p
                WHERE p.project_id = ?1 AND p.machine_id = b.machine_id AND p.is_primary = 1
             )",
        )?;
        let rows = st.query_map([keep_id], |r| r.get::<_, String>(0))?;
        rows.flatten().collect()
    };
    for mid in orphan_machines {
        tx.execute(
            "UPDATE project_path_bindings SET is_primary = 1, is_alias = 0
             WHERE id = (SELECT id FROM project_path_bindings
                         WHERE project_id = ?1 AND machine_id = ?2 LIMIT 1)",
            params![keep_id, mid],
        )?;
    }

    // 以 (project_id, …) 为主键的缓存：保留方已有的同键记录优先，其余搬过去
    for table in [
        "git_status_snapshot",
        "git_commits_cache",
        "session_commit_links",
        "gh_issues_cache",
        "gh_prs_cache",
        "gh_milestones_cache",
        "gh_releases_cache",
    ] {
        tx.execute(
            &format!("UPDATE OR IGNORE {table} SET project_id = ?1 WHERE project_id = ?2"),
            params![keep_id, drop_id],
        )?;
        tx.execute(&format!("DELETE FROM {table} WHERE project_id = ?1"), [drop_id])?;
    }
    for table in ["ai_sessions", "dev_notes", "checklist_items"] {
        tx.execute(
            &format!("UPDATE {table} SET project_id = ?1 WHERE project_id = ?2"),
            params![keep_id, drop_id],
        )?;
    }

    tx.execute(
        "UPDATE projects SET
            github_repo = COALESCE(github_repo, ?2),
            default_branch = COALESCE(default_branch, ?3),
            description = CASE WHEN trim(description) = '' THEN ?4 ELSE description END,
            group_name = CASE WHEN group_name = '默认分组' THEN ?5 ELSE group_name END,
            pinned = MAX(pinned, ?6),
            created_at = MIN(created_at, ?7),
            updated_at = ?8
         WHERE id = ?1",
        params![
            keep_id,
            drop.github_repo,
            drop.default_branch,
            drop.description,
            drop.group_name,
            if drop.pinned { 1 } else { 0 },
            drop.created_at,
            now_utc_iso(),
        ],
    )?;
    tx.execute("DELETE FROM projects WHERE id = ?1", [drop_id])?;

    // keepflow-2 并掉 keepflow 后，把干净的 slug 接过来
    if let Some(rest) = keep.slug.strip_prefix(&format!("{}-", drop.slug)) {
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            tx.execute(
                "UPDATE projects SET slug = ?2 WHERE id = ?1",
                params![keep_id, drop.slug],
            )?;
        }
    }

    let mut map = read_merged_project_map(&tx);
    for v in map.values_mut() {
        if v == drop_id {
            *v = keep_id.to_string();
        }
    }
    map.insert(drop_id.to_string(), keep_id.to_string());
    map.remove(keep_id);
    write_merged_project_map(&tx, &map)?;

    tx.commit()?;
    Ok(())
}

fn read_all_projects(conn: &Connection) -> Result<Vec<ProjectRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, slug, name, description, group_name, lifecycle_status,
                github_repo, default_branch, is_private, stars, progress_mode,
                progress_value, pinned, created_at, updated_at
         FROM projects
         ORDER BY pinned DESC, updated_at DESC",
    )?;
    let rows = stmt.query_map([], map_project_row)?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn map_project_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectRecord> {
    Ok(ProjectRecord {
        id: r.get(0)?,
        slug: r.get(1)?,
        name: r.get(2)?,
        description: r.get(3)?,
        group_name: r.get(4)?,
        lifecycle_status: r.get(5)?,
        github_repo: r.get(6)?,
        default_branch: r.get(7)?,
        is_private: r.get::<_, i32>(8)? != 0,
        stars: r.get(9)?,
        progress_mode: r.get(10)?,
        progress_value: r.get(11)?,
        pinned: r.get::<_, i32>(12)? != 0,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
    })
}

fn read_bindings_for_project(
    conn: &Connection,
    project_id: &str,
    machine_id: &str,
) -> Result<(Option<String>, Vec<String>)> {
    let mut stmt = conn.prepare(
        "SELECT local_path, is_primary, is_alias FROM project_path_bindings
         WHERE project_id = ?1 AND machine_id = ?2
         ORDER BY is_primary DESC, local_path ASC",
    )?;
    let mut primary = None;
    let mut aliases = Vec::new();
    let rows = stmt.query_map(params![project_id, machine_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?, r.get::<_, i32>(2)?))
    })?;
    for row in rows {
        let (path, is_primary, is_alias) = row?;
        if is_primary != 0 && primary.is_none() {
            primary = Some(path);
        } else if is_alias != 0 || primary.is_some() {
            aliases.push(path);
        } else {
            primary = Some(path);
        }
    }
    Ok((primary, aliases))
}

fn upsert_ai_session_on_conn(
    conn: &Connection,
    machine_id: &str,
    default_dev: &str,
    session: &AiSessionSummary,
    searchable_body: &str,
) -> Result<()> {
    let origin_mid = if session.origin_machine_id.trim().is_empty() {
        machine_id
    } else {
        session.origin_machine_id.trim()
    };
    let origin_mname = if session.origin_machine_name.trim().is_empty() {
        default_dev
    } else {
        session.origin_machine_name.trim()
    };

    let started_at = canonical_utc(&session.started_at);
    let ended_at = canonical_utc(&session.ended_at);
    let norm_cwd = normalize_path_key(&session.cwd);
    let day_key = day_key_from_iso(&ended_at);
    let files_json = serde_json::to_string(&session.modified_files)?;
    let artifacts_json = serde_json::to_string(&session.artifacts)?;

    conn.execute(
        "INSERT INTO ai_sessions(
            id, source, external_id, project_id, parent_session_id,
            title, summary, searchable_body, cwd, normalized_cwd,
            git_branch, model, turn_count, token_input, token_cache_read,
            token_cache_write, token_output,
            modified_files_json, artifacts_json, started_at, ended_at, day_key, raw_file_path,
            origin_machine_id, origin_machine_name, first_prompt
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26)
         ON CONFLICT(source, external_id) DO UPDATE SET
            project_id = COALESCE(excluded.project_id, ai_sessions.project_id),
            parent_session_id = excluded.parent_session_id,
            title = excluded.title,
            summary = excluded.summary,
            first_prompt = excluded.first_prompt,
            searchable_body = excluded.searchable_body,
            cwd = excluded.cwd,
            normalized_cwd = excluded.normalized_cwd,
            git_branch = COALESCE(excluded.git_branch, ai_sessions.git_branch),
            model = COALESCE(excluded.model, ai_sessions.model),
            turn_count = excluded.turn_count,
            token_input = excluded.token_input,
            token_cache_read = excluded.token_cache_read,
            token_cache_write = excluded.token_cache_write,
            token_output = excluded.token_output,
            modified_files_json = excluded.modified_files_json,
            artifacts_json = excluded.artifacts_json,
            started_at = excluded.started_at,
            ended_at = excluded.ended_at,
            day_key = excluded.day_key,
            raw_file_path = excluded.raw_file_path,
            origin_machine_id = CASE WHEN trim(ai_sessions.origin_machine_id) = '' THEN excluded.origin_machine_id ELSE ai_sessions.origin_machine_id END,
            origin_machine_name = CASE WHEN trim(ai_sessions.origin_machine_name) = '' OR ai_sessions.origin_machine_id = excluded.origin_machine_id THEN excluded.origin_machine_name ELSE ai_sessions.origin_machine_name END",
        params![
            session.id,
            session.source,
            session.external_id,
            session.project_id,
            session.parent_session_id,
            session.title,
            session.summary,
            searchable_body,
            session.cwd,
            norm_cwd,
            session.git_branch,
            session.model,
            session.turn_count,
            session.token_input,
            session.token_cache_read,
            session.token_cache_write,
            session.token_output,
            files_json,
            artifacts_json,
            started_at,
            ended_at,
            day_key,
            session.raw_file_path,
            origin_mid,
            origin_mname,
            session.first_prompt,
        ],
    )?;

    let (actual_rowid, actual_id): (i64, String) = conn.query_row(
        "SELECT rowid, id FROM ai_sessions WHERE source = ?1 AND external_id = ?2",
        params![session.source, session.external_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    conn.execute(
        "DELETE FROM ai_session_fts WHERE rowid = ?1",
        [actual_rowid],
    )?;
    conn.execute(
        "INSERT INTO ai_session_fts(rowid, session_id, title, summary, body, cwd) VALUES(?1,?2,?3,?4,?5,?6)",
        params![actual_rowid, actual_id, session.title, session.summary, searchable_body, session.cwd],
    )?;
    Ok(())
}

fn read_git_status(conn: &Connection, project_id: &str) -> Result<Option<GitStatusSnapshot>> {
    conn.query_row(
        "SELECT project_id, branch, ahead, behind, staged_count, modified_count,
                untracked_count, stash_count, dirty_files_json,
                last_commit_hash, last_commit_subject, last_commit_at, checked_at
         FROM git_status_snapshot WHERE project_id = ?1",
        [project_id],
        |r| {
            let dirty_json: String = r.get(8)?;
            let dirty_files = serde_json::from_str(&dirty_json).unwrap_or_default();
            Ok(GitStatusSnapshot {
                project_id: r.get(0)?,
                branch: r.get(1)?,
                ahead: r.get(2)?,
                behind: r.get(3)?,
                staged_count: r.get(4)?,
                modified_count: r.get(5)?,
                untracked_count: r.get(6)?,
                stash_count: r.get(7)?,
                dirty_files,
                last_commit_hash: r.get(9)?,
                last_commit_subject: r.get(10)?,
                last_commit_at: r.get(11)?,
                checked_at: r.get(12)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn read_project_commits(
    conn: &Connection,
    project_id: &str,
    limit: i32,
) -> Result<Vec<GitCommitRecord>> {
    let mut stmt = conn.prepare(
        "SELECT project_id, hash, short_hash, author, committed_at, subject, additions, deletions, files_json
         FROM git_commits_cache WHERE project_id = ?1 ORDER BY committed_at DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![project_id, limit], map_commit_row)?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn map_commit_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<GitCommitRecord> {
    let files_json: String = r.get(8)?;
    Ok(GitCommitRecord {
        project_id: r.get(0)?,
        hash: r.get(1)?,
        short_hash: r.get(2)?,
        author: r.get(3)?,
        committed_at: r.get(4)?,
        subject: r.get(5)?,
        additions: r.get(6)?,
        deletions: r.get(7)?,
        files: serde_json::from_str(&files_json).unwrap_or_default(),
    })
}

fn map_session_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AiSessionSummary> {
    let source: String = r.get(1)?;
    let external_id: String = r.get(2)?;
    let files_json: String = r.get(16)?;
    let artifacts_json: String = r.get(17)?;
    let raw_file_path: String = r.get(20)?;
    let origin_machine_id: String = r.get(21)?;
    let origin_machine_name: String = r.get(22)?;
    let dialogue_blob_key: Option<String> = r.get(23)?;
    let first_prompt: String = r.get::<_, Option<String>>(24)?.unwrap_or_default();
    let is_local = !raw_file_path.trim().is_empty() && Path::new(&raw_file_path).is_file();
    let has_cloud_dialogue = dialogue_blob_key
        .as_deref()
        .map(|k| !k.trim().is_empty())
        .unwrap_or(false);
    let resume_command = if is_local {
        match source.as_str() {
            "claude" => Some(format!("claude --resume {external_id}")),
            "codex" => Some(format!("codex resume {external_id}")),
            _ => None,
        }
    } else {
        None
    };
    Ok(AiSessionSummary {
        id: r.get(0)?,
        source,
        external_id,
        project_id: r.get(3)?,
        project_name: r.get(4)?,
        parent_session_id: r.get(5)?,
        child_count: 0,
        title: r.get(6)?,
        summary: r.get(7)?,
        first_prompt,
        cwd: r.get(8)?,
        git_branch: r.get(9)?,
        model: r.get(10)?,
        turn_count: r.get(11)?,
        token_input: r.get(12)?,
        token_cache_read: r.get(13)?,
        token_cache_write: r.get(14)?,
        token_output: r.get(15)?,
        modified_files: serde_json::from_str(&files_json).unwrap_or_default(),
        artifacts: serde_json::from_str(&artifacts_json).unwrap_or_default(),
        started_at: r.get(18)?,
        ended_at: r.get(19)?,
        raw_file_path,
        linked_commits: Vec::new(),
        resume_command,
        origin_machine_id,
        origin_machine_name,
        is_local,
        has_cloud_dialogue,
    })
}

fn enrich_session_counts_and_links(
    conn: &Connection,
    sessions: &mut [AiSessionSummary],
) -> Result<()> {
    if sessions.is_empty() {
        return Ok(());
    }
    // Load project path bindings once so displayed modified_files are guaranteed to stay inside project roots
    let mut bindings_by_project: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT project_id, normalized_path FROM project_path_bindings",
        )?;
        for (pid, norm) in stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .flatten()
        {
            bindings_by_project.entry(pid).or_default().push(norm);
        }
    }

    for s in sessions.iter_mut() {
        if !s.modified_files.is_empty() {
            let mut roots = Vec::new();
            if let Some(ref pid) = s.project_id {
                if let Some(bound) = bindings_by_project.get(pid) {
                    roots.extend(bound.iter().cloned());
                }
                if !s.cwd.trim().is_empty() {
                    let norm_cwd = normalize_path_key(&s.cwd);
                    if !norm_cwd.is_empty() && !roots.contains(&norm_cwd) {
                        roots.push(norm_cwd);
                    }
                }
            } else if !s.cwd.trim().is_empty() {
                roots.push(normalize_path_key(&s.cwd));
            }
            if !roots.is_empty() {
                s.modified_files =
                    filter_files_in_project(std::mem::take(&mut s.modified_files), &roots);
            }
        }

        s.child_count = conn
            .query_row(
                "SELECT COUNT(1) FROM ai_sessions WHERE parent_session_id = ?1",
                [&s.external_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut stmt = conn.prepare(
            "SELECT substr(commit_hash, 1, 7) FROM session_commit_links WHERE session_id = ?1 ORDER BY confidence DESC",
        )?;
        s.linked_commits = stmt
            .query_map([&s.id], |r| r.get::<_, String>(0))?
            .flatten()
            .collect();
    }
    Ok(())
}

fn read_checklist(conn: &Connection, project_id: &str) -> Result<Vec<ChecklistItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, project_id, text, done, sort_order, updated_at
         FROM checklist_items WHERE project_id = ?1 ORDER BY done ASC, sort_order ASC",
    )?;
    let rows = stmt.query_map([project_id], |r| {
        Ok(ChecklistItem {
            id: r.get(0)?,
            project_id: r.get(1)?,
            text: r.get(2)?,
            done: r.get::<_, i32>(3)? != 0,
            sort_order: r.get(4)?,
            updated_at: r.get(5)?,
        })
    })?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn read_milestones(conn: &Connection, project_id: &str) -> Result<Vec<GhMilestoneRecord>> {
    let mut stmt = conn.prepare(
        "SELECT project_id, number, title, state, open_issues, closed_issues, due_on
         FROM gh_milestones_cache WHERE project_id = ?1 ORDER BY number DESC",
    )?;
    let rows = stmt.query_map([project_id], |r| {
        Ok(GhMilestoneRecord {
            project_id: r.get(0)?,
            number: r.get(1)?,
            title: r.get(2)?,
            state: r.get(3)?,
            open_issues: r.get(4)?,
            closed_issues: r.get(5)?,
            due_on: r.get(6)?,
        })
    })?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn read_issues(
    conn: &Connection,
    project_id: Option<&str>,
    state: Option<&str>,
) -> Result<Vec<GhIssueRecord>> {
    let mut sql = String::from(
        "SELECT i.project_id, p.name, COALESCE(p.github_repo, ''), i.number, i.title, i.body,
                i.state, i.author, i.labels_json, i.milestone, i.comments_count, i.html_url,
                i.created_at, i.updated_at, i.closed_at
         FROM gh_issues_cache i
         JOIN projects p ON p.id = i.project_id
         WHERE 1=1",
    );
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(pid) = project_id.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND i.project_id = ?");
        args.push(rusqlite::types::Value::Text(pid.to_string()));
    }
    if let Some(st) = state.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND i.state = ?");
        args.push(rusqlite::types::Value::Text(st.to_string()));
    }
    sql.push_str(" ORDER BY i.updated_at DESC LIMIT 200");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
        let labels_json: String = r.get(8)?;
        Ok(GhIssueRecord {
            project_id: r.get(0)?,
            project_name: r.get(1)?,
            repo: r.get(2)?,
            number: r.get(3)?,
            title: r.get(4)?,
            body: r.get(5)?,
            state: r.get(6)?,
            author: r.get(7)?,
            labels: serde_json::from_str(&labels_json).unwrap_or_default(),
            milestone: r.get(9)?,
            comments_count: r.get(10)?,
            html_url: r.get(11)?,
            created_at: r.get(12)?,
            updated_at: r.get(13)?,
            closed_at: r.get(14)?,
        })
    })?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn read_prs(
    conn: &Connection,
    project_id: Option<&str>,
    state: Option<&str>,
) -> Result<Vec<GhPrRecord>> {
    let mut sql = String::from(
        "SELECT r.project_id, p.name, COALESCE(p.github_repo, ''), r.number, r.title, r.body,
                r.state, r.draft, r.author, r.head_branch, r.base_branch, r.head_sha,
                r.additions, r.deletions, r.changed_files, r.mergeable_state, r.ci_status,
                r.checks_json, r.html_url, r.created_at, r.updated_at, r.merged_at
         FROM gh_prs_cache r
         JOIN projects p ON p.id = r.project_id
         WHERE 1=1",
    );
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(pid) = project_id.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND r.project_id = ?");
        args.push(rusqlite::types::Value::Text(pid.to_string()));
    }
    if let Some(st) = state.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND r.state = ?");
        args.push(rusqlite::types::Value::Text(st.to_string()));
    }
    sql.push_str(" ORDER BY r.updated_at DESC LIMIT 200");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
        let checks_json: String = r.get(17)?;
        Ok(GhPrRecord {
            project_id: r.get(0)?,
            project_name: r.get(1)?,
            repo: r.get(2)?,
            number: r.get(3)?,
            title: r.get(4)?,
            body: r.get(5)?,
            state: r.get(6)?,
            draft: r.get::<_, i32>(7)? != 0,
            author: r.get(8)?,
            head_branch: r.get(9)?,
            base_branch: r.get(10)?,
            head_sha: r.get(11)?,
            additions: r.get(12)?,
            deletions: r.get(13)?,
            changed_files: r.get(14)?,
            mergeable_state: r.get(15)?,
            ci_status: r.get(16)?,
            checks: serde_json::from_str(&checks_json).unwrap_or_default(),
            html_url: r.get(18)?,
            created_at: r.get(19)?,
            updated_at: r.get(20)?,
            merged_at: r.get(21)?,
        })
    })?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn read_note_by_id(conn: &Connection, id: &str) -> Result<Option<DevNoteRecord>> {
    conn.query_row(
        "SELECT n.id, n.project_id, p.name, n.kind, n.title, n.content, n.tags_json,
                n.linked_issue_url, n.created_at, n.updated_at
         FROM dev_notes n
         LEFT JOIN projects p ON p.id = n.project_id
         WHERE n.id = ?1",
        [id],
        map_note_row,
    )
    .optional()
    .map_err(Into::into)
}

fn read_dev_notes(
    conn: &Connection,
    project_id: Option<&str>,
    limit: i32,
) -> Result<Vec<DevNoteRecord>> {
    let mut sql = String::from(
        "SELECT n.id, n.project_id, p.name, n.kind, n.title, n.content, n.tags_json,
                n.linked_issue_url, n.created_at, n.updated_at
         FROM dev_notes n
         LEFT JOIN projects p ON p.id = n.project_id",
    );
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(pid) = project_id.filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" WHERE n.project_id = ?");
        args.push(rusqlite::types::Value::Text(pid.to_string()));
    }
    sql.push_str(" ORDER BY n.updated_at DESC LIMIT ?");
    args.push(rusqlite::types::Value::Integer(limit.clamp(1, 200) as i64));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args), map_note_row)?;
    rows.collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
}

fn map_note_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DevNoteRecord> {
    let tags_json: String = r.get(6)?;
    Ok(DevNoteRecord {
        id: r.get(0)?,
        project_id: r.get(1)?,
        project_name: r.get(2)?,
        kind: r.get(3)?,
        title: r.get(4)?,
        content: r.get(5)?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        linked_issue_url: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn build_all_project_cards(conn: &Connection, machine_id: &str) -> Result<Vec<ProjectCardView>> {
    let projects = read_all_projects(conn)?;
    let today = Local::now().date_naive();
    let d7 = (today - Duration::days(6)).format("%Y-%m-%d").to_string();
    let d30 = (today - Duration::days(29)).format("%Y-%m-%d").to_string();
    let mut out = Vec::with_capacity(projects.len());

    for project in projects {
        let pid = project.id.clone();
        let (primary_path, alias_paths) = read_bindings_for_project(conn, &pid, machine_id)?;
        let git = read_git_status(conn, &pid)?;
        let open_issues: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM gh_issues_cache WHERE project_id = ?1 AND state = 'open'",
                [&pid],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let open_prs: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM gh_prs_cache WHERE project_id = ?1 AND state = 'open'",
                [&pid],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let commits_7d: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM git_commits_cache WHERE project_id = ?1 AND day_key >= ?2",
                params![&pid, &d7],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let sessions_7d: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM ai_sessions WHERE project_id = ?1 AND parent_session_id IS NULL AND day_key >= ?2",
                params![&pid, &d7],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total_sessions: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM ai_sessions WHERE project_id = ?1 AND parent_session_id IS NULL",
                [&pid],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let mut src_stmt = conn.prepare(
            "SELECT source, COUNT(1) FROM ai_sessions WHERE project_id = ?1 AND parent_session_id IS NULL GROUP BY source ORDER BY COUNT(1) DESC, source ASC",
        )?;
        let ai_source_counts: Vec<ProjectSourceCount> = src_stmt
            .query_map([&pid], |r| {
                Ok(ProjectSourceCount {
                    source: r.get::<_, String>(0)?,
                    count: r.get::<_, i32>(1)?,
                })
            })?
            .flatten()
            .collect();
        let mut ai_sources: Vec<String> = ai_source_counts.iter().map(|c| c.source.clone()).collect();
        ai_sources.sort();

        let (checklist_done, checklist_total): (i32, i32) = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN done != 0 THEN 1 ELSE 0 END), 0), COUNT(1) FROM checklist_items WHERE project_id = ?1",
                [&pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, 0));

        let (ms_closed, ms_open): (i32, i32) = conn
            .query_row(
                "SELECT COALESCE(SUM(closed_issues), 0), COALESCE(SUM(open_issues), 0) FROM gh_milestones_cache WHERE project_id = ?1 AND state = 'open'",
                [&pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, 0));

        let computed_progress = match project.progress_mode.as_str() {
            "manual" => project.progress_value.clamp(0, 100),
            "checklist" if checklist_total > 0 => (checklist_done * 100) / checklist_total,
            _ => {
                if ms_closed + ms_open > 0 {
                    (ms_closed * 100) / (ms_closed + ms_open)
                } else if checklist_total > 0 {
                    (checklist_done * 100) / checklist_total
                } else {
                    project.progress_value.clamp(0, 100)
                }
            }
        };

        // 30-day activity (commits + top-level sessions per day); the 7-day sparkline is its tail
        let mut day_counts: HashMap<String, i32> = HashMap::new();
        {
            let mut s = conn.prepare(
                "SELECT day_key, COUNT(1) FROM git_commits_cache WHERE project_id = ?1 AND day_key >= ?2 GROUP BY day_key",
            )?;
            for (d, c) in s
                .query_map(params![&pid, &d30], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                *day_counts.entry(d).or_insert(0) += c;
            }
        }
        {
            let mut s = conn.prepare(
                "SELECT day_key, COUNT(1) FROM ai_sessions WHERE project_id = ?1 AND parent_session_id IS NULL AND day_key >= ?2 GROUP BY day_key",
            )?;
            for (d, c) in s
                .query_map(params![&pid, &d30], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?
                .flatten()
            {
                *day_counts.entry(d).or_insert(0) += c;
            }
        }
        let mut sparkline_30d = Vec::with_capacity(30);
        for offset in (0..30).rev() {
            let d = (today - Duration::days(offset)).format("%Y-%m-%d").to_string();
            sparkline_30d.push(*day_counts.get(&d).unwrap_or(&0));
        }
        let sparkline_7d = sparkline_30d[23..].to_vec();

        let last_session_at: Option<String> = conn
            .query_row(
                "SELECT MAX(ended_at) FROM ai_sessions WHERE project_id = ?1 AND parent_session_id IS NULL",
                [&pid],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let last_commit_at = git.as_ref().and_then(|g| g.last_commit_at.clone());
        let last_activity_at = later_ts(last_commit_at, last_session_at);

        out.push(ProjectCardView {
            project,
            primary_path,
            alias_paths,
            git,
            open_issues,
            open_prs,
            commits_7d,
            sessions_7d,
            total_sessions,
            ai_sources,
            checklist_done,
            checklist_total,
            computed_progress,
            sparkline_7d,
            sparkline_30d,
            ai_source_counts,
            last_activity_at,
        });
    }

    out.sort_by(|a, b| {
        b.project
            .pinned
            .cmp(&a.project.pinned)
            .then_with(|| b.last_activity_at.cmp(&a.last_activity_at))
            .then_with(|| a.project.name.cmp(&b.project.name))
    });
    Ok(out)
}

fn build_unified_timeline(
    commits: &[GitCommitRecord],
    sessions: &[AiSessionSummary],
    issues: &[GhIssueRecord],
    prs: &[GhPrRecord],
    notes: &[DevNoteRecord],
    project_name: Option<&str>,
    limit: usize,
) -> Vec<TimelineEvent> {
    let mut events = Vec::new();
    for c in commits.iter().take(45) {
        events.push(TimelineEvent {
            id: format!("commit-{}", c.hash),
            kind: "commit".to_string(),
            timestamp: c.committed_at.clone(),
            project_id: Some(c.project_id.clone()),
            project_name: project_name.map(|s| s.to_string()),
            title: c.subject.clone(),
            subtitle: format!("{} · +{} / -{}", c.short_hash, c.additions, c.deletions),
            badge: Some(c.short_hash.clone()),
            source: Some("git".to_string()),
            ref_id: c.hash.clone(),
            linked_refs: Vec::new(),
        });
    }
    for s in sessions.iter().take(45) {
        let mut sub_parts = vec![format!("{} 轮对话", s.turn_count)];
        if !s.modified_files.is_empty() {
            sub_parts.push(format!("改动 {} 文件", s.modified_files.len()));
        }
        if !s.linked_commits.is_empty() {
            sub_parts.push(format!("{} 提交", s.linked_commits.len()));
        }
        events.push(TimelineEvent {
            id: format!("session-{}", s.id),
            kind: "session".to_string(),
            timestamp: s.ended_at.clone(),
            project_id: s.project_id.clone(),
            project_name: s.project_name.clone().or_else(|| project_name.map(|n| n.to_string())),
            title: s.title.clone(),
            subtitle: sub_parts.join(" · "),
            badge: s.model.clone(),
            source: Some(s.source.clone()),
            ref_id: s.id.clone(),
            linked_refs: s.linked_commits.clone(),
        });
    }
    for pr in prs.iter().take(20) {
        events.push(TimelineEvent {
            id: format!("pr-{}-{}", pr.project_id, pr.number),
            kind: "pr".to_string(),
            timestamp: pr.merged_at.clone().unwrap_or_else(|| pr.updated_at.clone()),
            project_id: Some(pr.project_id.clone()),
            project_name: Some(pr.project_name.clone()),
            title: format!("PR #{} {}", pr.number, pr.title),
            subtitle: format!("{} → {} · {}", pr.head_branch, pr.base_branch, pr.state),
            badge: Some(pr.ci_status.clone()),
            source: Some("github".to_string()),
            ref_id: pr.number.to_string(),
            linked_refs: Vec::new(),
        });
    }
    for issue in issues.iter().take(20) {
        events.push(TimelineEvent {
            id: format!("issue-{}-{}", issue.project_id, issue.number),
            kind: "issue".to_string(),
            timestamp: issue.closed_at.clone().unwrap_or_else(|| issue.updated_at.clone()),
            project_id: Some(issue.project_id.clone()),
            project_name: Some(issue.project_name.clone()),
            title: format!("Issue #{} {}", issue.number, issue.title),
            subtitle: format!("状态 {}", issue.state),
            badge: issue.milestone.clone(),
            source: Some("github".to_string()),
            ref_id: issue.number.to_string(),
            linked_refs: Vec::new(),
        });
    }
    for note in notes.iter().take(15) {
        events.push(TimelineEvent {
            id: format!("note-{}", note.id),
            kind: "note".to_string(),
            timestamp: note.updated_at.clone(),
            project_id: note.project_id.clone(),
            project_name: note.project_name.clone(),
            title: note.title.clone(),
            subtitle: note.content.lines().next().unwrap_or("").to_string(),
            badge: Some(note.kind.clone()),
            source: Some("note".to_string()),
            ref_id: note.id.clone(),
            linked_refs: Vec::new(),
        });
    }
    events.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    events.truncate(limit);
    events
}

fn build_global_timeline(
    commits: &[GitCommitRecord],
    sessions: &[AiSessionSummary],
    notes: &[DevNoteRecord],
    names: &mut HashMap<String, String>,
    limit: usize,
) -> Vec<TimelineEvent> {
    let mut events = Vec::new();
    for c in commits {
        let pname = names.get(&c.project_id).cloned();
        events.push(TimelineEvent {
            id: format!("commit-{}", c.hash),
            kind: "commit".to_string(),
            timestamp: c.committed_at.clone(),
            project_id: Some(c.project_id.clone()),
            project_name: pname,
            title: c.subject.clone(),
            subtitle: format!("{} · +{} / -{}", c.short_hash, c.additions, c.deletions),
            badge: Some(c.short_hash.clone()),
            source: Some("git".to_string()),
            ref_id: c.hash.clone(),
            linked_refs: Vec::new(),
        });
    }
    for s in sessions {
        let pname = s
            .project_name
            .clone()
            .or_else(|| s.project_id.as_ref().and_then(|id| names.get(id).cloned()));
        events.push(TimelineEvent {
            id: format!("session-{}", s.id),
            kind: "session".to_string(),
            timestamp: s.ended_at.clone(),
            project_id: s.project_id.clone(),
            project_name: pname,
            title: s.title.clone(),
            subtitle: format!("{} 轮对话", s.turn_count),
            badge: s.model.clone(),
            source: Some(s.source.clone()),
            ref_id: s.id.clone(),
            linked_refs: s.linked_commits.clone(),
        });
    }
    for n in notes {
        events.push(TimelineEvent {
            id: format!("note-{}", n.id),
            kind: "note".to_string(),
            timestamp: n.updated_at.clone(),
            project_id: n.project_id.clone(),
            project_name: n.project_name.clone(),
            title: n.title.clone(),
            subtitle: n.content.lines().next().unwrap_or("").to_string(),
            badge: Some(n.kind.clone()),
            source: Some("note".to_string()),
            ref_id: n.id.clone(),
            linked_refs: Vec::new(),
        });
    }
    events.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    events.truncate(limit);
    events
}

fn build_resume_context_md(
    card: &ProjectCardView,
    commits: &[GitCommitRecord],
    sessions: &[AiSessionSummary],
    issues: &[GhIssueRecord],
    prs: &[GhPrRecord],
    checklist: &[ChecklistItem],
) -> String {
    let mut out = format!("# 项目上下文简报：{}\n", card.project.name);
    if let Some(ref repo) = card.project.github_repo {
        out.push_str(&format!("- GitHub: `{repo}`\n"));
    }
    if let Some(ref lp) = card.primary_path {
        out.push_str(&format!("- 本地路径: `{lp}`\n"));
    }
    if let Some(ref g) = card.git {
        out.push_str(&format!(
            "- 当前分支: `{}` (领先 {} / 落后 {}，未提交 {} 项)\n",
            g.branch,
            g.ahead,
            g.behind,
            g.staged_count + g.modified_count + g.untracked_count
        ));
    }
    if !commits.is_empty() {
        out.push_str("\n## 最近提交\n");
        for c in commits.iter().take(5) {
            out.push_str(&format!("- `{}` {} ({})\n", c.short_hash, c.subject, &c.committed_at[..10.min(c.committed_at.len())]));
        }
    }
    if !sessions.is_empty() {
        out.push_str("\n## 最近 AI 协作会话\n");
        for s in sessions.iter().take(3) {
            out.push_str(&format!("- [{}] {} ({} 轮)\n", s.source, s.title, s.turn_count));
            if !s.summary.is_empty() {
                out.push_str(&format!("  - 摘要：{}\n", s.summary));
            }
        }
    }
    let open_todos: Vec<&ChecklistItem> = checklist.iter().filter(|c| !c.done).collect();
    if !open_todos.is_empty() {
        out.push_str("\n## 待办事项\n");
        for t in open_todos.iter().take(6) {
            out.push_str(&format!("- [ ] {}\n", t.text));
        }
    }
    let open_prs: Vec<&GhPrRecord> = prs.iter().filter(|p| p.state == "open").collect();
    if !open_prs.is_empty() {
        out.push_str("\n## 开放 PR\n");
        for pr in open_prs.iter().take(5) {
            out.push_str(&format!("- PR #{} {} (`{}` → `{}`)\n", pr.number, pr.title, pr.head_branch, pr.base_branch));
        }
    }
    let open_issues: Vec<&GhIssueRecord> = issues.iter().filter(|i| i.state == "open").collect();
    if !open_issues.is_empty() {
        out.push_str("\n## 开放 Issues\n");
        for i in open_issues.iter().take(5) {
            out.push_str(&format!("- #{} {}\n", i.number, i.title));
        }
    }
    out
}

fn compute_source_statuses(conn: &Connection, settings: &AppSettings) -> Result<Vec<SourceStatus>> {
    let items = [
        ("claude", &settings.claude_dir),
        ("codex", &settings.codex_dir),
        ("antigravity", &settings.antigravity_dir),
    ];
    let mut out = Vec::new();
    for (source, path) in items {
        let count: i32 = conn
            .query_row(
                "SELECT COUNT(1) FROM ai_sessions WHERE source = ?1 AND parent_session_id IS NULL",
                [source],
                |r| r.get(0),
            )
            .unwrap_or(0);
        out.push(SourceStatus {
            source: source.to_string(),
            available: !path.trim().is_empty() && Path::new(path).exists(),
            path: path.clone(),
            session_count: count,
        });
    }
    Ok(out)
}

impl Store {
    pub fn upsert_scheduled_resume(&self, job: &ScheduledResumeJob) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        // Cancel any previous pending jobs for the same session so only one active timer exists per session.
        conn.execute(
            "UPDATE scheduled_session_resumes SET status = 'cancelled'
             WHERE session_id = ?1 AND status = 'pending' AND id != ?2",
            params![job.session_id, job.id],
        )?;
        conn.execute(
            "INSERT INTO scheduled_session_resumes (
                id, session_id, source, external_id, cwd, target_mode,
                scheduled_at, prompt, status, last_result, created_at, executed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                target_mode = excluded.target_mode,
                scheduled_at = excluded.scheduled_at,
                prompt = excluded.prompt,
                status = excluded.status,
                last_result = excluded.last_result,
                executed_at = excluded.executed_at",
            params![
                job.id,
                job.session_id,
                job.source,
                job.external_id,
                job.cwd,
                job.target_mode,
                job.scheduled_at,
                job.prompt,
                job.status,
                job.last_result,
                job.created_at,
                job.executed_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_latest_scheduled_resume_for_session(
        &self,
        session_id: &str,
    ) -> Result<Option<ScheduledResumeJob>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT id, session_id, source, external_id, cwd, target_mode,
                        scheduled_at, prompt, status, last_result, created_at, executed_at
                 FROM scheduled_session_resumes
                 WHERE session_id = ?1 AND status != 'cancelled'
                 ORDER BY CASE status WHEN 'running' THEN 0 WHEN 'pending' THEN 1 ELSE 2 END,
                          created_at DESC
                 LIMIT 1",
                [session_id],
                row_to_scheduled_resume,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_scheduled_resumes(&self) -> Result<Vec<ScheduledResumeJob>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, source, external_id, cwd, target_mode,
                    scheduled_at, prompt, status, last_result, created_at, executed_at
             FROM scheduled_session_resumes
             WHERE status != 'cancelled'
             ORDER BY CASE status WHEN 'running' THEN 0 WHEN 'pending' THEN 1 ELSE 2 END,
                      scheduled_at ASC
             LIMIT 100",
        )?;
        let rows = stmt
            .query_map([], row_to_scheduled_resume)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_due_scheduled_resumes(&self, now_iso: &str) -> Result<Vec<ScheduledResumeJob>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, source, external_id, cwd, target_mode,
                    scheduled_at, prompt, status, last_result, created_at, executed_at
             FROM scheduled_session_resumes
             WHERE status = 'pending' AND scheduled_at <= ?1
             ORDER BY scheduled_at ASC",
        )?;
        let rows = stmt
            .query_map([now_iso], row_to_scheduled_resume)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn update_scheduled_resume_status(
        &self,
        id: &str,
        status: &str,
        last_result: Option<&str>,
        executed_at: Option<&str>,
    ) -> Result<Option<ScheduledResumeJob>> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE scheduled_session_resumes
             SET status = ?2, last_result = ?3, executed_at = COALESCE(?4, executed_at)
             WHERE id = ?1",
            params![id, status, last_result, executed_at],
        )?;
        let row = conn
            .query_row(
                "SELECT id, session_id, source, external_id, cwd, target_mode,
                        scheduled_at, prompt, status, last_result, created_at, executed_at
                 FROM scheduled_session_resumes
                 WHERE id = ?1",
                [id],
                row_to_scheduled_resume,
            )
            .optional()?;
        Ok(row)
    }

    pub fn cancel_scheduled_resume(&self, id: &str) -> Result<Option<ScheduledResumeJob>> {
        self.update_scheduled_resume_status(id, "cancelled", Some("已手动取消"), None)
    }

    pub fn get_project_chronicle(
        &self,
        project_id: &str,
        scope_keyword: Option<&str>,
        from_date: Option<&str>,
        to_date: Option<&str>,
    ) -> Result<ProjectChronicle> {
        let conn = self.conn.lock().unwrap();
        let project = conn
            .query_row(
                "SELECT id, slug, name, description, group_name, lifecycle_status,
                        github_repo, default_branch, is_private, stars,
                        progress_mode, progress_value, pinned, created_at, updated_at
                 FROM projects WHERE id = ?1",
                [project_id],
                |r| {
                    Ok(ProjectRecord {
                        id: r.get(0)?,
                        slug: r.get(1)?,
                        name: r.get(2)?,
                        description: r.get(3)?,
                        group_name: r.get(4)?,
                        lifecycle_status: r.get(5)?,
                        github_repo: r.get(6)?,
                        default_branch: r.get(7)?,
                        is_private: r.get::<_, i32>(8)? != 0,
                        stars: r.get(9)?,
                        progress_mode: r.get(10)?,
                        progress_value: r.get(11)?,
                        pinned: r.get::<_, i32>(12)? != 0,
                        created_at: r.get(13)?,
                        updated_at: r.get(14)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("未找到项目: {project_id}"))?;

        let commits = read_project_commits(&conn, project_id, 5000)?;

        let mut stmt = conn.prepare(
            "SELECT s.id, s.source, s.external_id, s.project_id, p.name, s.parent_session_id,
                    s.title, s.summary, s.cwd, s.git_branch, s.model, s.turn_count,
                    s.token_input, s.token_cache_read, s.token_cache_write, s.token_output,
                    s.modified_files_json, s.artifacts_json,
                    s.started_at, s.ended_at, s.raw_file_path,
                    s.origin_machine_id, s.origin_machine_name, s.dialogue_blob_key, s.first_prompt
             FROM ai_sessions s
             LEFT JOIN projects p ON p.id = s.project_id
             WHERE s.project_id = ?1 AND s.parent_session_id IS NULL
             ORDER BY s.started_at ASC",
        )?;
        let sessions: Vec<AiSessionSummary> = stmt
            .query_map([project_id], map_session_row)?
            .collect::<std::result::Result<_, _>>()?;

        let mut link_stmt = conn.prepare(
            "SELECT session_id, commit_hash
             FROM session_commit_links
             WHERE project_id = ?1",
        )?;
        let links: Vec<(String, String)> = link_stmt
            .query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;

        let scope_str = scope_keyword.unwrap_or("").trim();
        let draft = read_chronicle_draft(&conn, project_id, scope_str)?;

        Ok(crate::chronicle::build_project_chronicle(
            &project,
            &commits,
            &sessions,
            &links,
            scope_str,
            from_date,
            to_date,
            draft,
        ))
    }

    pub fn save_chronicle_draft(&self, input: SaveChronicleDraftInput) -> Result<ChronicleDraft> {
        let conn = self.conn.lock().unwrap();
        let scope = input.scope_keyword.trim().to_string();
        let now = now_utc_iso();
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM chronicle_drafts WHERE project_id = ?1 AND scope_keyword = ?2",
                params![&input.project_id, &scope],
                |r| r.get(0),
            )
            .optional()?;
        let id = existing_id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let selected_json = serde_json::to_string(&input.selected_milestone_ids)?;
        let overrides_json = serde_json::to_string(&input.overrides)?;

        conn.execute(
            "INSERT INTO chronicle_drafts (
                id, project_id, scope_keyword, title, subtitle, summary,
                cover_image_id, selected_milestone_ids_json, overrides_json, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(project_id, scope_keyword) DO UPDATE SET
                title = excluded.title,
                subtitle = excluded.subtitle,
                summary = excluded.summary,
                cover_image_id = excluded.cover_image_id,
                selected_milestone_ids_json = excluded.selected_milestone_ids_json,
                overrides_json = excluded.overrides_json,
                updated_at = excluded.updated_at",
            params![
                &id,
                &input.project_id,
                &scope,
                &input.title,
                &input.subtitle,
                &input.summary,
                &input.cover_image_id,
                &selected_json,
                &overrides_json,
                &now,
            ],
        )?;

        Ok(ChronicleDraft {
            id,
            project_id: input.project_id,
            scope_keyword: scope,
            title: input.title,
            subtitle: input.subtitle,
            summary: input.summary,
            cover_image_id: input.cover_image_id,
            selected_milestone_ids: input.selected_milestone_ids,
            overrides: input.overrides,
            updated_at: now,
        })
    }

    pub fn delete_chronicle_draft(&self, project_id: &str, scope_keyword: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM chronicle_drafts WHERE project_id = ?1 AND scope_keyword = ?2",
            params![project_id, scope_keyword.trim()],
        )?;
        Ok(())
    }
}

fn read_chronicle_draft(
    conn: &Connection,
    project_id: &str,
    scope_keyword: &str,
) -> Result<Option<ChronicleDraft>> {
    let row = conn
        .query_row(
            "SELECT id, project_id, scope_keyword, title, subtitle, summary,
                    cover_image_id, selected_milestone_ids_json, overrides_json, updated_at
             FROM chronicle_drafts
             WHERE project_id = ?1 AND scope_keyword = ?2",
            params![project_id, scope_keyword.trim()],
            |r| {
                let selected_raw: String = r.get(7)?;
                let overrides_raw: String = r.get(8)?;
                Ok(ChronicleDraft {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    scope_keyword: r.get(2)?,
                    title: r.get(3)?,
                    subtitle: r.get(4)?,
                    summary: r.get(5)?,
                    cover_image_id: r.get(6)?,
                    selected_milestone_ids: serde_json::from_str(&selected_raw).unwrap_or_default(),
                    overrides: serde_json::from_str(&overrides_raw).unwrap_or_default(),
                    updated_at: r.get(9)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

fn row_to_scheduled_resume(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScheduledResumeJob> {
    Ok(ScheduledResumeJob {
        id: r.get(0)?,
        session_id: r.get(1)?,
        source: r.get(2)?,
        external_id: r.get(3)?,
        cwd: r.get(4)?,
        target_mode: r.get(5)?,
        scheduled_at: r.get(6)?,
        prompt: r.get(7)?,
        status: r.get(8)?,
        last_result: r.get(9)?,
        created_at: r.get(10)?,
        executed_at: r.get(11)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_utc_unifies_mixed_timestamp_formats() {
        assert_eq!(canonical_utc("2026-12-03T11:48:20+08:00"), "2026-12-03T03:48:20.000Z");
        assert_eq!(
            canonical_utc("2026-12-03 03:49:14.5607712+00:00"),
            "2026-12-03T03:49:14.560Z"
        );
        assert_eq!(canonical_utc("2026-12-03T07:27:46.930Z"), "2026-12-03T07:27:46.930Z");
        assert_eq!(canonical_utc("2026-12-03T02:32:22"), "2026-12-03T02:32:22.000Z");
        assert_eq!(canonical_utc("not a time"), "not a time");
        // 统一之后字符串先后与真实时间一致
        assert!(canonical_utc("2026-12-03T11:48:20+08:00") < canonical_utc("2026-12-03T07:27:46.930Z"));
        assert_eq!(
            later_ts(
                Some("2026-12-03T11:48:20+08:00".into()),
                Some("2026-12-03T07:27:46.930Z".into())
            )
            .as_deref(),
            Some("2026-12-03T07:27:46.930Z")
        );
    }

    #[test]
    fn merges_duplicate_projects_into_the_one_with_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(dir.path().to_path_buf()).unwrap();
        let local_only = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "KeepFlow".into(),
                description: Some("知脉".into()),
                group_name: Some("知系套件".into()),
                lifecycle_status: None,
                github_repo: None,
                local_path: Some(r"P:\github\KeepFlow".into()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        // 模拟旧版本留下的数据：同一目录又建了一个带仓库的项目
        {
            let conn = store.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO projects(id, slug, name, github_repo, created_at, updated_at)
                 VALUES('p2', 'keepflow-2', 'KeepFlow', 'gameknife/KeepFlow', '2026-12-03T03:54:36Z', '2026-12-03T03:54:36Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_path_bindings(id, project_id, machine_id, local_path, normalized_path, is_primary, is_alias)
                 VALUES('b2', 'p2', ?1, 'P:/github/KeepFlow', 'p:/github/keepflow', 1, 0)",
                [&store.machine_id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO checklist_items(id, project_id, text, updated_at) VALUES('c1', ?1, '待办', '2026-12-03T00:00:00Z')",
                [&local_only.id],
            )
            .unwrap();
        }
        let kept = store
            .merge_projects(&[local_only.id.clone(), "p2".to_string()])
            .unwrap();
        assert_eq!(kept.id, "p2");
        assert_eq!(kept.slug, "keepflow");
        assert_eq!(kept.group_name, "知系套件");
        assert_eq!(kept.description, "知脉");
        let conn = store.conn.lock().unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(1) FROM projects", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        let moved: String = conn
            .query_row("SELECT project_id FROM checklist_items WHERE id = 'c1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(moved, "p2");
        let bindings: i64 = conn
            .query_row("SELECT COUNT(1) FROM project_path_bindings", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bindings, 1);
        let map = read_merged_project_map(&conn);
        assert_eq!(map.get(&local_only.id).map(String::as_str), Some("p2"));
        drop(conn);

        // 根因：目录已绑定、仓库是新加的，扫描时应更新原项目而不是再建一个
        let scanned = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "Tool".into(),
                description: None,
                group_name: None,
                lifecycle_status: None,
                github_repo: None,
                local_path: Some(r"P:\github\Tool".into()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        let rescanned = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "Tool".into(),
                description: None,
                group_name: None,
                lifecycle_status: None,
                github_repo: Some("gameknife/Tool".into()),
                local_path: Some(r"P:\github\Tool".into()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        assert_eq!(scanned.id, rescanned.id);
        assert_eq!(rescanned.github_repo.as_deref(), Some("gameknife/Tool"));
    }

    #[test]
    fn path_normalization_handles_file_uris_and_windows_paths() {
        let a = normalize_path_key(r"P:\github\KeepPace\");
        let b = normalize_path_key("file:///p%3A/github/KeepPace");
        assert_eq!(a, b);
    }

    #[test]
    fn fts5_search_and_cross_drive_path_matching() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(tmp.path().to_path_buf()).unwrap();
        let proj = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "KeepWise".to_string(),
                description: Some("个人资产管理".to_string()),
                group_name: Some("知系套件".to_string()),
                lifecycle_status: Some("active".to_string()),
                github_repo: Some("gameknife/KeepWise".to_string()),
                local_path: Some(r"P:\github\KeepWise".to_string()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: Some(true),
            })
            .unwrap();

        let matcher = store.build_path_matcher().unwrap();
        // Should match cross-drive historical path D:\github\KeepWise by unique leaf name!
        assert_eq!(
            matcher.resolve(r"D:\github\KeepWise\apps\keepwise-tauri", None),
            Some(proj.id.clone())
        );

        let now = Utc::now().to_rfc3339();
        store
            .upsert_ai_session(
                &AiSessionSummary {
                    id: "claude:s1".to_string(),
                    source: "claude".to_string(),
                    external_id: "s1".to_string(),
                    project_id: Some(proj.id.clone()),
                    project_name: None,
                    parent_session_id: None,
                    child_count: 0,
                    title: "修复 COS 脏锁自愈逻辑".to_string(),
                    summary: "在 Rust 层增加内存锁与重启自愈".to_string(),
                    first_prompt: String::new(),
                    cwd: r"P:\github\KeepWise".to_string(),
                    git_branch: Some("main".to_string()),
                    model: Some("claude-opus".to_string()),
                    turn_count: 12,
                    token_input: 5000,
                    token_cache_read: 4000,
                    token_cache_write: 500,
                    token_output: 1200,
                    modified_files: vec!["sync.rs".to_string()],
                    artifacts: vec![],
                    started_at: now.clone(),
                    ended_at: now.clone(),
                    raw_file_path: "dummy.jsonl".to_string(),
                    linked_commits: vec![],
                    resume_command: None,
                    origin_machine_id: String::new(),
                    origin_machine_name: String::new(),
                    is_local: true,
                    has_cloud_dialogue: false,
                },
                "排查 COS 同步锁异常并加入自愈机制",
            )
            .unwrap();

        let found = store
            .search_sessions(Some("自愈"), None, None, 20)
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].external_id, "s1");
    }

    #[test]
    fn migrates_v1_ai_sessions_schema_and_invalidates_scan_cursors() {
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = tmp.path().join(".private").join("app");
        fs::create_dir_all(&app_dir).unwrap();
        let db_path = app_dir.join("keepflow.sqlite");

        // Simulate legacy MVP v1 database without token_cache_read / token_cache_write
        let legacy = Connection::open(&db_path).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE ai_sessions (
                    id TEXT PRIMARY KEY, source TEXT NOT NULL, external_id TEXT NOT NULL,
                    project_id TEXT, parent_session_id TEXT, title TEXT NOT NULL,
                    summary TEXT NOT NULL DEFAULT '', searchable_body TEXT NOT NULL DEFAULT '',
                    cwd TEXT NOT NULL DEFAULT '', normalized_cwd TEXT NOT NULL DEFAULT '',
                    git_branch TEXT, model TEXT, turn_count INTEGER NOT NULL DEFAULT 0,
                    token_input INTEGER NOT NULL DEFAULT 0, token_output INTEGER NOT NULL DEFAULT 0,
                    modified_files_json TEXT NOT NULL DEFAULT '[]',
                    artifacts_json TEXT NOT NULL DEFAULT '[]',
                    started_at TEXT NOT NULL, ended_at TEXT NOT NULL,
                    day_key TEXT NOT NULL, raw_file_path TEXT NOT NULL,
                    UNIQUE(source, external_id)
                );
                CREATE TABLE scan_cursors (
                    file_path TEXT PRIMARY KEY, source TEXT NOT NULL,
                    mtime_ms INTEGER NOT NULL, file_size INTEGER NOT NULL, scanned_at TEXT NOT NULL
                );
                INSERT INTO scan_cursors VALUES('antigravity:old','antigravity',123,456,'2026-12-03T00:00:00Z');",
            )
            .unwrap();
        drop(legacy);

        let store = Store::open_in_dir(tmp.path().to_path_buf()).unwrap();
        // Old cursor must have been cleared by v2 schema migration
        assert_eq!(store.get_scan_cursor("antigravity:old").unwrap(), None);
        // Searching sessions must succeed with the new columns present
        assert!(store.search_sessions(None, None, None, 10).unwrap().is_empty());
    }

    #[test]
    fn filters_out_non_project_modified_files_and_normalizes_project_paths() {
        let roots = vec![r"P:\github\KeepFlow".to_string()];
        let raw = vec![
            r"P:\github\KeepFlow\src\App.tsx".to_string(),
            r"p:/github/keepflow/src/App.tsx".to_string(), // duplicate different case
            r"p:\github\KeepFlow\src-tauri\src\store.rs".to_string(),
            r"C:\Users\kaimi\.gemini\antigravity\brain\abc\plan.md".to_string(),
            r"C:\Users\kaimi\.claude\projects\P--github-KeepFlow\memory\MEMORY.md".to_string(),
            r"C:\Users\kaimi\AppData\Local\Temp\claude\scratchpad\tmp.py".to_string(),
            r"P:\github\keep-suite-kit\packages\ui\src\BrandLockup.tsx".to_string(),
            r"P:\github\KeepFlow-backup\src\App.tsx".to_string(), // sibling prefix trap!
            r"${base}public/index.html".to_string(),
            r"../outside/secret.txt".to_string(),
            r"README.md".to_string(),
        ];
        let kept = filter_files_in_project(raw, &roots);
        assert_eq!(
            kept,
            vec![
                "README.md".to_string(),
                "src-tauri/src/store.rs".to_string(),
                "src/App.tsx".to_string(),
            ]
        );
    }

    #[test]
    fn builds_project_chronicle_with_scope_concurrency_and_draft_persistence() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(tmp.path().to_path_buf()).unwrap();
        let proj = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "gkNextEngine".into(),
                description: Some("Engine".into()),
                group_name: Some("个人项目".into()),
                lifecycle_status: Some("active".into()),
                github_repo: Some("gameknife/gkNextEngine".into()),
                local_path: Some(r"P:\github\gkNextEngine".into()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();

        let commits = vec![
            GitCommitRecord {
                project_id: proj.id.clone(),
                hash: "aaa111".into(),
                short_hash: "aaa111".into(),
                author: "gk".into(),
                committed_at: "2026-12-04T08:00:00.000Z".into(),
                subject: "nextwandering: lock pure-C++ MVP design".into(),
                additions: 3200,
                deletions: 120,
                files: vec!["src/NextWandering/main.cpp".into()],
            },
            GitCommitRecord {
                project_id: proj.id.clone(),
                hash: "bbb222".into(),
                short_hash: "bbb222".into(),
                author: "gk".into(),
                committed_at: "2026-12-05T09:15:00.000Z".into(),
                subject: "nextwandering: add snowfall and 8x8 driving".into(),
                additions: 5400,
                deletions: 410,
                files: vec!["src/NextWandering/snow.cpp".into()],
            },
            GitCommitRecord {
                project_id: proj.id.clone(),
                hash: "ccc333".into(),
                short_hash: "ccc333".into(),
                author: "gk".into(),
                committed_at: "2026-12-06T10:00:00.000Z".into(),
                subject: "nextwandering: polish softmodern GI".into(),
                additions: 1800,
                deletions: 200,
                files: vec!["src/NextWandering/render.cpp".into()],
            },
            GitCommitRecord {
                project_id: proj.id.clone(),
                hash: "ddd444".into(),
                short_hash: "ddd444".into(),
                author: "gk".into(),
                committed_at: "2026-12-05T11:00:00.000Z".into(),
                subject: "vulkan: unrelated core fix".into(),
                additions: 90,
                deletions: 10,
                files: vec!["src/Vulkan/device.cpp".into()],
            },
        ];
        store.save_git_commits(&commits).unwrap();

        let make_sess = |id: &str, src: &str, title: &str, start: &str, end: &str, turns: i32| {
            AiSessionSummary {
                id: format!("{src}:{id}"),
                source: src.into(),
                external_id: id.into(),
                project_id: Some(proj.id.clone()),
                project_name: None,
                parent_session_id: None,
                child_count: 0,
                title: title.into(),
                summary: "done".into(),
                first_prompt: title.into(),
                cwd: r"P:\github\gkNextEngine".into(),
                git_branch: Some("dev".into()),
                model: None,
                turn_count: turns,
                token_input: 10000,
                token_cache_read: 7000,
                token_cache_write: 500,
                token_output: 2000,
                modified_files: vec!["src/NextWandering/main.cpp".into()],
                artifacts: vec![],
                started_at: start.into(),
                ended_at: end.into(),
                raw_file_path: "dummy.jsonl".into(),
                linked_commits: vec![],
                resume_command: None,
                origin_machine_id: String::new(),
                origin_machine_name: String::new(),
                is_local: true,
                has_cloud_dialogue: false,
            }
        };

        // Overlapping Claude + Codex + Antigravity sessions on Dec 5 (tri-agent parallel day!)
        store
            .upsert_ai_session(
                &make_sess(
                    "s1",
                    "claude",
                    "NextWandering MVP 方案",
                    "2026-12-04T07:00:00.000Z",
                    "2026-12-04T08:10:00.000Z",
                    5,
                ),
                "mvp",
            )
            .unwrap();
        store
            .upsert_ai_session(
                &make_sess(
                    "s2",
                    "codex",
                    "NextWandering 下雪与驾驶手感",
                    "2026-12-05T08:30:00.000Z",
                    "2026-12-05T09:30:00.000Z",
                    6,
                ),
                "snow",
            )
            .unwrap();
        store
            .upsert_ai_session(
                &make_sess(
                    "s3",
                    "antigravity",
                    "NextWandering 镜头排查",
                    "0001-01-01T00:00:00.000Z", // broken AGY start_at should fallback to ended_at
                    "2026-12-05T09:10:00.000Z",
                    3,
                ),
                "camera",
            )
            .unwrap();
        store
            .upsert_ai_session(
                &make_sess(
                    "s4",
                    "claude",
                    "NextWandering 渲染对标",
                    "2026-12-05T09:00:00.000Z",
                    "2026-12-05T09:20:00.000Z",
                    4,
                ),
                "render",
            )
            .unwrap();

        let _ = store.rebuild_session_commit_links().unwrap();

        let ch = store
            .get_project_chronicle(&proj.id, Some("NextWandering"), None, None)
            .unwrap();
        assert_eq!(ch.total_commits, 3);
        assert_eq!(ch.total_sessions, 4);
        assert_eq!(ch.total_span_days, 3);
        assert_eq!(ch.parallel_days, 1);
        assert_eq!(ch.tri_agent_days, 1);
        assert_eq!(ch.peak_concurrency, 3);
        assert!(ch
            .suggested_scopes
            .iter()
            .any(|s| s.keyword.eq_ignore_ascii_case("NextWandering")));
        assert!(!ch.milestones.is_empty());
        assert!(ch.milestones.iter().any(|m| m.auto_selected));

        let saved = store
            .save_chronicle_draft(SaveChronicleDraftInput {
                project_id: proj.id.clone(),
                scope_keyword: "NextWandering".into(),
                title: "从 0 到 1：NextWandering".into(),
                subtitle: "三端 Agent 协同实录".into(),
                summary: "这是一次惊艳的 vibe coding 旅程".into(),
                cover_image_id: Some("cover.jpg".into()),
                selected_milestone_ids: vec![ch.milestones[0].id.clone()],
                overrides: HashMap::new(),
            })
            .unwrap();
        assert_eq!(saved.title, "从 0 到 1：NextWandering");

        let ch2 = store
            .get_project_chronicle(&proj.id, Some("NextWandering"), None, None)
            .unwrap();
        assert_eq!(
            ch2.draft.as_ref().map(|d| d.title.as_str()),
            Some("从 0 到 1：NextWandering")
        );
    }
}
