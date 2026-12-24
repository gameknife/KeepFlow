//! 知脉 KeepFlow independent COS end-to-end encrypted sync channel (`keepflow-sync/{ws}`).
//! Syncs logical project catalog, checklists, dev notes, and AI session metadata + clean
//! human/AI dialogue blobs (compressed + XChaCha20-Poly1305 encrypted per session);
//! strictly isolates `.private/github/` tokens, machine-local path bindings, raw tool outputs,
//! and bulky original AI log files.

use crate::models::{AiSessionMessage, AppSettings};
use crate::sessions;
use crate::store::{
    canonical_utc, day_key_from_iso, merge_projects_on_conn, read_merged_project_map,
    resolve_merged_project, write_merged_project_map, Store,
};
use chrono::Utc;
use flate2::read::GzDecoder;
use flate2::{Compression, GzBuilder};
use keep_sync_cos::{
    ChannelProfile, SyncAutoPolicyResult, SyncConnectionTestResult, SyncEngine, SyncMaterial,
    SyncPayloadAdapter, SyncReconcileResult, SyncRemotePollResult, SyncResolveConflictRequest,
    SyncResolveConflictResult, SyncSetAutoPolicyRequest, SyncSetupCreateRequest,
    SyncSetupCreateResult, SyncSetupLinkRequest, SyncSetupLinkResult, SyncShareCodeGenerateRequest,
    SyncShareCodeParseRequest, SyncShareCodeParseResult, SyncShareCodeResult, SyncStatus,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tauri::{async_runtime, AppHandle, Manager};

const SNAPSHOT_SCHEMA_VERSION: u32 = 2;
const DIALOGUE_BLOB_VERSION: u32 = 1;
const MAX_SYNC_SEARCHABLE_CHARS: usize = 4_000;

pub struct KeepFlowSyncState {
    pub sync_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KeepFlowSyncSnapshot {
    pub version: u32,
    pub projects: Vec<SyncProjectRow>,
    pub checklist_items: Vec<SyncChecklistRow>,
    pub dev_notes: Vec<SyncNoteRow>,
    #[serde(default)]
    pub ai_sessions: Vec<SyncAiSessionRow>,
    /// 已合并掉的项目：被并掉的 id → 保留的 id
    #[serde(default)]
    pub merged_projects: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncProjectRow {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub group_name: String,
    pub lifecycle_status: String,
    pub github_repo: Option<String>,
    pub default_branch: Option<String>,
    pub is_private: i32,
    pub stars: i32,
    pub progress_mode: String,
    pub progress_value: i32,
    pub pinned: i32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncChecklistRow {
    pub id: String,
    pub project_id: String,
    pub text: String,
    pub done: i32,
    pub sort_order: i32,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncNoteRow {
    pub id: String,
    pub project_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub tags_json: String,
    pub linked_issue_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncAiSessionRow {
    pub id: String,
    pub source: String,
    pub external_id: String,
    pub project_id: Option<String>,
    #[serde(default)]
    pub project_github_repo: Option<String>,
    #[serde(default)]
    pub project_slug: Option<String>,
    pub title: String,
    pub summary: String,
    pub searchable_body: String,
    pub git_branch: Option<String>,
    pub model: Option<String>,
    pub turn_count: i32,
    pub token_input: i64,
    #[serde(default)]
    pub token_cache_read: i64,
    #[serde(default)]
    pub token_cache_write: i64,
    pub token_output: i64,
    pub modified_files_json: String,
    pub started_at: String,
    pub ended_at: String,
    #[serde(default)]
    pub origin_machine_id: String,
    #[serde(default)]
    pub origin_machine_name: String,
    #[serde(default)]
    pub dialogue_blob_key: Option<String>,
    #[serde(default)]
    pub dialogue_content_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncedSessionDialogue {
    pub version: u32,
    pub session_id: String,
    pub source: String,
    pub external_id: String,
    pub messages: Vec<AiSessionMessage>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    s.chars().take(max_chars).collect()
}

/// Deterministic gzip (mtime=0) so identical snapshots always produce identical hashes.
pub fn compress_deterministic_gzip(plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::default());
    encoder
        .write_all(plain)
        .map_err(|e| format!("压缩同步载荷失败: {e}"))?;
    encoder
        .finish()
        .map_err(|e| format!("完成压缩同步载荷失败: {e}"))
}

/// Auto-detect gzipped payloads vs legacy raw JSON v1 snapshots.
pub fn decompress_if_gzip(raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut decoder = GzDecoder::new(raw);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("解压同步载荷失败: {e}"))?;
        Ok(out)
    } else {
        Ok(raw.to_vec())
    }
}

pub fn dialogue_blob_key_for(source: &str, external_id: &str) -> String {
    let safe_src: String = source
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let src_tag = if safe_src.is_empty() { "ai" } else { &safe_src };
    let digest = sha256_hex(format!("{source}:{external_id}").as_bytes());
    format!("blobs/sessions/{src_tag}-{}.kfsess", &digest[..32])
}

/// Encode clean human/AI dialogue (no raw tool args/outputs) into deterministic gzipped bytes + hash.
pub fn encode_dialogue_blob(
    session_id: &str,
    source: &str,
    external_id: &str,
    messages: &[AiSessionMessage],
) -> Result<(Vec<u8>, String), String> {
    let payload = SyncedSessionDialogue {
        version: DIALOGUE_BLOB_VERSION,
        session_id: session_id.to_string(),
        source: source.to_string(),
        external_id: external_id.to_string(),
        messages: messages.to_vec(),
    };
    let json_bytes =
        serde_json::to_vec(&payload).map_err(|e| format!("序列化对话正文失败: {e}"))?;
    let content_hash = sha256_hex(&json_bytes);
    let gz_bytes = compress_deterministic_gzip(&json_bytes)?;
    Ok((gz_bytes, content_hash))
}

pub fn decode_dialogue_blob(raw_bytes: &[u8]) -> Result<SyncedSessionDialogue, String> {
    let plain = decompress_if_gzip(raw_bytes)?;
    serde_json::from_slice::<SyncedSessionDialogue>(&plain)
        .map_err(|e| format!("解析远端对话正文失败: {e}"))
}

fn file_mtime_and_size(path: &Path) -> Option<(i64, i64)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some((mtime, meta.len() as i64))
}

fn should_sync_ai_sessions(conn: &Connection) -> bool {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM kv_settings WHERE key = 'app_settings'",
            [],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if let Some(json_str) = raw {
        if let Ok(settings) = serde_json::from_str::<AppSettings>(&json_str) {
            return settings.sync_ai_sessions;
        }
    }
    true
}

pub fn export_sync_payload_from_db(db_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let tmp = tempfile::NamedTempFile::new().map_err(|e| format!("创建临时库失败: {e}"))?;
    fs::write(tmp.path(), db_bytes).map_err(|e| format!("写入临时库失败: {e}"))?;
    let conn = Connection::open(tmp.path()).map_err(|e| format!("打开临时库失败: {e}"))?;

    let mut projects = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, slug, name, description, group_name, lifecycle_status,
                        github_repo, default_branch, is_private, stars, progress_mode,
                        progress_value, pinned, created_at, updated_at
                 FROM projects ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SyncProjectRow {
                    id: r.get(0)?,
                    slug: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                    group_name: r.get(4)?,
                    lifecycle_status: r.get(5)?,
                    github_repo: r.get(6)?,
                    default_branch: r.get(7)?,
                    is_private: r.get(8)?,
                    stars: r.get(9)?,
                    progress_mode: r.get(10)?,
                    progress_value: r.get(11)?,
                    pinned: r.get(12)?,
                    created_at: r.get(13)?,
                    updated_at: r.get(14)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            projects.push(r.map_err(|e| e.to_string())?);
        }
    }

    let mut checklist_items = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, text, done, sort_order, updated_at
                 FROM checklist_items ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SyncChecklistRow {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    text: r.get(2)?,
                    done: r.get(3)?,
                    sort_order: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            checklist_items.push(r.map_err(|e| e.to_string())?);
        }
    }

    let mut dev_notes = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, kind, title, content, tags_json, linked_issue_url, created_at, updated_at
                 FROM dev_notes ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SyncNoteRow {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    kind: r.get(2)?,
                    title: r.get(3)?,
                    content: r.get(4)?,
                    tags_json: r.get(5)?,
                    linked_issue_url: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            dev_notes.push(r.map_err(|e| e.to_string())?);
        }
    }

    let mut ai_sessions = Vec::new();
    if should_sync_ai_sessions(&conn) {
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.source, s.external_id, s.project_id, p.github_repo, p.slug,
                        s.title, s.summary, s.searchable_body, s.git_branch, s.model,
                        s.turn_count, s.token_input, s.token_cache_read, s.token_cache_write,
                        s.token_output, s.modified_files_json, s.started_at, s.ended_at,
                        s.origin_machine_id, s.origin_machine_name,
                        s.dialogue_blob_key, s.dialogue_content_hash
                 FROM ai_sessions s
                 LEFT JOIN projects p ON p.id = s.project_id
                 WHERE s.parent_session_id IS NULL
                 ORDER BY s.id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let body: String = r.get(8)?;
                Ok(SyncAiSessionRow {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    external_id: r.get(2)?,
                    project_id: r.get(3)?,
                    project_github_repo: r.get(4)?,
                    project_slug: r.get(5)?,
                    title: r.get(6)?,
                    summary: r.get(7)?,
                    searchable_body: truncate_chars(&body, MAX_SYNC_SEARCHABLE_CHARS),
                    git_branch: r.get(9)?,
                    model: r.get(10)?,
                    turn_count: r.get(11)?,
                    token_input: r.get(12)?,
                    token_cache_read: r.get(13)?,
                    token_cache_write: r.get(14)?,
                    token_output: r.get(15)?,
                    modified_files_json: r.get(16)?,
                    started_at: r.get(17)?,
                    ended_at: r.get(18)?,
                    origin_machine_id: r.get(19)?,
                    origin_machine_name: r.get(20)?,
                    dialogue_blob_key: r.get(21)?,
                    dialogue_content_hash: r.get(22)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            ai_sessions.push(r.map_err(|e| e.to_string())?);
        }
    }

    let merged_projects = read_merged_project_map(&conn);
    let snapshot = KeepFlowSyncSnapshot {
        version: SNAPSHOT_SCHEMA_VERSION,
        projects,
        checklist_items,
        dev_notes,
        ai_sessions,
        merged_projects,
    };
    let json = serde_json::to_vec(&snapshot).map_err(|e| format!("序列化同步快照失败: {e}"))?;
    compress_deterministic_gzip(&json)
}

pub fn merge_sync_snapshots(remote_bytes: &[u8], local_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let remote_plain = decompress_if_gzip(remote_bytes)?;
    let local_plain = decompress_if_gzip(local_bytes)?;
    let remote: KeepFlowSyncSnapshot =
        serde_json::from_slice(&remote_plain).map_err(|e| format!("解析远端快照失败: {e}"))?;
    let local: KeepFlowSyncSnapshot =
        serde_json::from_slice(&local_plain).map_err(|e| format!("解析本地快照失败: {e}"))?;

    let mut merged_projects = remote.merged_projects.clone();
    merged_projects.extend(local.merged_projects.clone());
    let remap_pid = |pid: &str| resolve_merged_project(&merged_projects, pid);

    let mut projects_map: BTreeMap<String, SyncProjectRow> = BTreeMap::new();
    for p in remote.projects.into_iter().chain(local.projects) {
        if merged_projects.contains_key(&p.id) {
            continue;
        }
        let key = p
            .github_repo
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| format!("gh:{}", s.to_lowercase()))
            .unwrap_or_else(|| format!("id:{}", p.id));
        match projects_map.get(&key) {
            Some(prev) if prev.updated_at > p.updated_at => {}
            _ => {
                projects_map.insert(key, p);
            }
        }
    }

    let mut checks_map: BTreeMap<String, SyncChecklistRow> = BTreeMap::new();
    for mut c in remote.checklist_items.into_iter().chain(local.checklist_items) {
        c.project_id = remap_pid(&c.project_id);
        match checks_map.get(&c.id) {
            Some(prev) if prev.updated_at > c.updated_at => {}
            _ => {
                checks_map.insert(c.id.clone(), c);
            }
        }
    }

    let mut notes_map: BTreeMap<String, SyncNoteRow> = BTreeMap::new();
    for mut n in remote.dev_notes.into_iter().chain(local.dev_notes) {
        n.project_id = n.project_id.as_deref().map(|pid| remap_pid(pid));
        match notes_map.get(&n.id) {
            Some(prev) if prev.updated_at > n.updated_at => {}
            _ => {
                notes_map.insert(n.id.clone(), n);
            }
        }
    }

    let mut sessions_map: BTreeMap<String, SyncAiSessionRow> = BTreeMap::new();
    for mut s in remote.ai_sessions.into_iter().chain(local.ai_sessions) {
        // 旧版本客户端上传的时间格式不统一，先归一再比较先后
        s.started_at = canonical_utc(&s.started_at);
        s.ended_at = canonical_utc(&s.ended_at);
        s.project_id = s.project_id.as_deref().map(|pid| remap_pid(pid));
        let key = format!("{}:{}", s.source, s.external_id);
        match sessions_map.get(&key) {
            Some(prev) => {
                let take_new = s.ended_at > prev.ended_at
                    || (s.ended_at == prev.ended_at
                        && (s.turn_count > prev.turn_count
                            || (prev.dialogue_blob_key.is_none()
                                && s.dialogue_blob_key.is_some())));
                if take_new {
                    let mut merged = s;
                    if merged.dialogue_blob_key.is_none() {
                        merged.dialogue_blob_key = prev.dialogue_blob_key.clone();
                        merged.dialogue_content_hash = prev.dialogue_content_hash.clone();
                    }
                    if merged.project_github_repo.is_none() {
                        merged.project_github_repo = prev.project_github_repo.clone();
                    }
                    if merged.project_slug.is_none() {
                        merged.project_slug = prev.project_slug.clone();
                    }
                    if merged.origin_machine_name.trim().is_empty() {
                        merged.origin_machine_name = prev.origin_machine_name.clone();
                    }
                    if merged.origin_machine_id.trim().is_empty() {
                        merged.origin_machine_id = prev.origin_machine_id.clone();
                    }
                    sessions_map.insert(key, merged);
                } else {
                    let mut kept = prev.clone();
                    if kept.dialogue_blob_key.is_none() && s.dialogue_blob_key.is_some() {
                        kept.dialogue_blob_key = s.dialogue_blob_key;
                        kept.dialogue_content_hash = s.dialogue_content_hash;
                    }
                    if kept.project_github_repo.is_none() {
                        kept.project_github_repo = s.project_github_repo;
                    }
                    if kept.project_slug.is_none() {
                        kept.project_slug = s.project_slug;
                    }
                    if kept.origin_machine_name.trim().is_empty() {
                        kept.origin_machine_name = s.origin_machine_name;
                    }
                    if kept.origin_machine_id.trim().is_empty() {
                        kept.origin_machine_id = s.origin_machine_id;
                    }
                    sessions_map.insert(key, kept);
                }
            }
            None => {
                sessions_map.insert(key, s);
            }
        }
    }

    let merged = KeepFlowSyncSnapshot {
        version: SNAPSHOT_SCHEMA_VERSION,
        projects: projects_map.into_values().collect(),
        checklist_items: checks_map.into_values().collect(),
        dev_notes: notes_map.into_values().collect(),
        ai_sessions: sessions_map.into_values().collect(),
        merged_projects,
    };
    let json = serde_json::to_vec(&merged).map_err(|e| format!("序列化合并快照失败: {e}"))?;
    compress_deterministic_gzip(&json)
}

pub fn apply_sync_payload_to_store(store: &Store, payload_bytes: &[u8]) -> Result<(), String> {
    let plain = decompress_if_gzip(payload_bytes)?;
    let snap: KeepFlowSyncSnapshot =
        serde_json::from_slice(&plain).map_err(|e| format!("解析同步快照失败: {e}"))?;
    let db_path = store.db_path();
    let conn = Connection::open(&db_path).map_err(|e| format!("打开数据库失败: {e}"))?;

    // Build lookup maps for existing local projects so cross-machine repos merge cleanly without slug collisions
    let mut id_by_repo: HashMap<String, String> = HashMap::new();
    let mut id_by_slug: HashMap<String, String> = HashMap::new();
    let mut known_ids: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, slug, github_repo FROM projects")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            let (id, slug, gh) = row;
            known_ids.insert(id.clone(), id.clone());
            id_by_slug.insert(slug.to_lowercase(), id.clone());
            if let Some(repo) = gh.as_deref().filter(|s| !s.trim().is_empty()) {
                id_by_repo.insert(repo.trim().to_lowercase(), id.clone());
            }
        }
    }

    let mut project_id_map: HashMap<String, String> = HashMap::new();

    // 合并记录：本机的与快照带来的取并集
    let mut merged_projects = read_merged_project_map(&conn);
    merged_projects.extend(snap.merged_projects.clone());
    if !merged_projects.is_empty() {
        write_merged_project_map(&conn, &merged_projects)
            .map_err(|e| format!("保存项目合并记录失败: {e}"))?;
    }

    for p in &snap.projects {
        // 已经并掉的项目不再插回来，后面统一映射到保留的项目
        if merged_projects.contains_key(&p.id) {
            continue;
        }
        let existing_local_id = known_ids
            .get(&p.id)
            .cloned()
            .or_else(|| {
                p.github_repo
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .and_then(|gh| id_by_repo.get(&gh.trim().to_lowercase()).cloned())
            })
            .or_else(|| id_by_slug.get(&p.slug.to_lowercase()).cloned());

        let target_id = if let Some(local_id) = existing_local_id {
            conn.execute(
                "UPDATE projects SET
                    name = CASE WHEN ?2 >= updated_at THEN ?3 ELSE name END,
                    description = CASE WHEN ?2 >= updated_at THEN ?4 ELSE description END,
                    group_name = CASE WHEN ?2 >= updated_at THEN ?5 ELSE group_name END,
                    lifecycle_status = CASE WHEN ?2 >= updated_at THEN ?6 ELSE lifecycle_status END,
                    github_repo = COALESCE(?7, github_repo),
                    default_branch = COALESCE(?8, default_branch),
                    progress_mode = CASE WHEN ?2 >= updated_at THEN ?9 ELSE progress_mode END,
                    progress_value = CASE WHEN ?2 >= updated_at THEN ?10 ELSE progress_value END,
                    pinned = CASE WHEN ?2 >= updated_at THEN ?11 ELSE pinned END,
                    updated_at = MAX(updated_at, ?2)
                 WHERE id = ?1",
                params![
                    local_id,
                    p.updated_at,
                    p.name,
                    p.description,
                    p.group_name,
                    p.lifecycle_status,
                    p.github_repo,
                    p.default_branch,
                    p.progress_mode,
                    p.progress_value,
                    p.pinned,
                ],
            )
            .map_err(|e| format!("更新项目失败: {e}"))?;
            local_id
        } else {
            conn.execute(
                "INSERT INTO projects(
                    id, slug, name, description, group_name, lifecycle_status,
                    github_repo, default_branch, is_private, stars, progress_mode,
                    progress_value, pinned, created_at, updated_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                params![
                    p.id,
                    p.slug,
                    p.name,
                    p.description,
                    p.group_name,
                    p.lifecycle_status,
                    p.github_repo,
                    p.default_branch,
                    p.is_private,
                    p.stars,
                    p.progress_mode,
                    p.progress_value,
                    p.pinned,
                    p.created_at,
                    p.updated_at,
                ],
            )
            .map_err(|e| format!("插入项目失败: {e}"))?;
            p.id.clone()
        };

        project_id_map.insert(p.id.clone(), target_id.clone());
        known_ids.insert(target_id.clone(), target_id.clone());
        id_by_slug.insert(p.slug.to_lowercase(), target_id.clone());
        if let Some(repo) = p.github_repo.as_deref().filter(|s| !s.trim().is_empty()) {
            id_by_repo.insert(repo.trim().to_lowercase(), target_id);
        }
    }

    // 其他机器上做过的合并，在本机补做一遍
    let mut dropped_to_keep: HashMap<String, String> = HashMap::new();
    for drop_id in merged_projects.keys() {
        let keep_remote = resolve_merged_project(&merged_projects, drop_id);
        let Some(keep_local) = project_id_map
            .get(&keep_remote)
            .cloned()
            .or_else(|| known_ids.get(&keep_remote).cloned())
        else {
            continue;
        };
        if keep_local == *drop_id {
            continue;
        }
        if known_ids.contains_key(drop_id) {
            merge_projects_on_conn(&conn, &keep_local, drop_id)
                .map_err(|e| format!("合并项目失败: {e}"))?;
            known_ids.remove(drop_id);
        }
        project_id_map.insert(drop_id.clone(), keep_local.clone());
        dropped_to_keep.insert(drop_id.clone(), keep_local);
    }
    if !dropped_to_keep.is_empty() {
        for v in id_by_slug.values_mut().chain(id_by_repo.values_mut()) {
            if let Some(k) = dropped_to_keep.get(v) {
                *v = k.clone();
            }
        }
    }

    for c in &snap.checklist_items {
        let mapped_pid = project_id_map
            .get(&c.project_id)
            .cloned()
            .unwrap_or_else(|| c.project_id.clone());
        let _ = conn.execute(
            "INSERT INTO checklist_items(id, project_id, text, done, sort_order, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET
                text = CASE WHEN excluded.updated_at >= checklist_items.updated_at THEN excluded.text ELSE checklist_items.text END,
                done = CASE WHEN excluded.updated_at >= checklist_items.updated_at THEN excluded.done ELSE checklist_items.done END,
                updated_at = MAX(checklist_items.updated_at, excluded.updated_at)",
            params![c.id, mapped_pid, c.text, c.done, c.sort_order, c.updated_at],
        );
    }

    for n in &snap.dev_notes {
        let mapped_pid = n
            .project_id
            .as_ref()
            .and_then(|pid| project_id_map.get(pid).cloned().or_else(|| known_ids.get(pid).cloned()));
        let _ = conn.execute(
            "INSERT INTO dev_notes(id, project_id, kind, title, content, tags_json, linked_issue_url, created_at, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET
                title = CASE WHEN excluded.updated_at >= dev_notes.updated_at THEN excluded.title ELSE dev_notes.title END,
                content = CASE WHEN excluded.updated_at >= dev_notes.updated_at THEN excluded.content ELSE dev_notes.content END,
                tags_json = CASE WHEN excluded.updated_at >= dev_notes.updated_at THEN excluded.tags_json ELSE dev_notes.tags_json END,
                linked_issue_url = COALESCE(excluded.linked_issue_url, dev_notes.linked_issue_url),
                updated_at = MAX(dev_notes.updated_at, excluded.updated_at)",
            params![
                n.id,
                mapped_pid,
                n.kind,
                n.title,
                n.content,
                n.tags_json,
                n.linked_issue_url,
                n.created_at,
                n.updated_at
            ],
        );
    }

    // Apply synced AI sessions (metadata + FTS index + cloud dialogue refs)
    if should_sync_ai_sessions(&conn) {
        for raw in &snap.ai_sessions {
            // 时间统一成 UTC 再与本地记录比较（旧客户端上传的格式不一）
            let mut normalized = raw.clone();
            normalized.started_at = canonical_utc(&raw.started_at);
            normalized.ended_at = canonical_utc(&raw.ended_at);
            let s = &normalized;
            let resolved_pid = s
                .project_github_repo
                .as_deref()
                .filter(|g| !g.trim().is_empty())
                .and_then(|g| id_by_repo.get(&g.trim().to_lowercase()).cloned())
                .or_else(|| {
                    s.project_slug
                        .as_deref()
                        .filter(|sl| !sl.trim().is_empty())
                        .and_then(|sl| id_by_slug.get(&sl.trim().to_lowercase()).cloned())
                })
                .or_else(|| {
                    s.project_id.as_ref().and_then(|pid| {
                        project_id_map
                            .get(pid)
                            .cloned()
                            .or_else(|| known_ids.get(pid).cloned())
                    })
                });

            let existing: Option<(String, String, String)> = conn
                .query_row(
                    "SELECT id, raw_file_path, ended_at FROM ai_sessions WHERE source = ?1 AND external_id = ?2",
                    params![s.source, s.external_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;

            let day_key = day_key_from_iso(&s.ended_at);

            if let Some((existing_id, existing_raw, existing_ended)) = existing {
                let has_local_file =
                    !existing_raw.trim().is_empty() && Path::new(&existing_raw).is_file();
                if has_local_file && existing_ended >= s.ended_at {
                    // Preserve local richer metadata & raw file path; only backfill cloud dialogue ref if needed
                    let _ = conn.execute(
                        "UPDATE ai_sessions SET
                            project_id = COALESCE(project_id, ?1),
                            dialogue_blob_key = COALESCE(dialogue_blob_key, ?2),
                            dialogue_content_hash = COALESCE(dialogue_content_hash, ?3)
                         WHERE id = ?4",
                        params![
                            resolved_pid,
                            s.dialogue_blob_key,
                            s.dialogue_content_hash,
                            existing_id
                        ],
                    );
                    continue;
                }
                let _ = conn.execute(
                    "UPDATE ai_sessions SET
                        project_id = COALESCE(?1, project_id),
                        title = CASE WHEN ?2 >= ended_at THEN ?3 ELSE title END,
                        summary = CASE WHEN ?2 >= ended_at THEN ?4 ELSE summary END,
                        searchable_body = CASE WHEN ?2 >= ended_at AND length(?5) > 0 THEN ?5 ELSE searchable_body END,
                        git_branch = COALESCE(?6, git_branch),
                        model = COALESCE(?7, model),
                        turn_count = CASE WHEN ?2 >= ended_at THEN ?8 ELSE turn_count END,
                        token_input = CASE WHEN ?2 >= ended_at THEN ?9 ELSE token_input END,
                        token_cache_read = CASE WHEN ?2 >= ended_at THEN ?10 ELSE token_cache_read END,
                        token_cache_write = CASE WHEN ?2 >= ended_at THEN ?11 ELSE token_cache_write END,
                        token_output = CASE WHEN ?2 >= ended_at THEN ?12 ELSE token_output END,
                        modified_files_json = CASE WHEN ?2 >= ended_at THEN ?13 ELSE modified_files_json END,
                        started_at = CASE WHEN ?14 < started_at THEN ?14 ELSE started_at END,
                        ended_at = MAX(ended_at, ?2),
                        day_key = CASE WHEN ?2 >= ended_at THEN ?15 ELSE day_key END,
                        origin_machine_id = CASE WHEN trim(origin_machine_id) = '' THEN ?16 ELSE origin_machine_id END,
                        origin_machine_name = CASE WHEN trim(?17) != '' THEN ?17 ELSE origin_machine_name END,
                        dialogue_blob_key = COALESCE(?18, dialogue_blob_key),
                        dialogue_content_hash = COALESCE(?19, dialogue_content_hash)
                     WHERE id = ?20",
                    params![
                        resolved_pid,
                        s.ended_at,
                        s.title,
                        s.summary,
                        s.searchable_body,
                        s.git_branch,
                        s.model,
                        s.turn_count,
                        s.token_input,
                        s.token_cache_read,
                        s.token_cache_write,
                        s.token_output,
                        s.modified_files_json,
                        s.started_at,
                        day_key,
                        s.origin_machine_id,
                        s.origin_machine_name,
                        s.dialogue_blob_key,
                        s.dialogue_content_hash,
                        existing_id,
                    ],
                );
                let _ = conn.execute(
                    "DELETE FROM ai_session_fts WHERE rowid = (SELECT rowid FROM ai_sessions WHERE id = ?1)",
                    [&existing_id],
                );
                let _ = conn.execute(
                    "INSERT INTO ai_session_fts(rowid, session_id, title, summary, body, cwd)
                     SELECT rowid, ?1, ?2, ?3, ?4, '' FROM ai_sessions WHERE id = ?1",
                    params![existing_id, s.title, s.summary, s.searchable_body],
                );
            } else {
                let _ = conn.execute(
                    "INSERT INTO ai_sessions(
                        id, source, external_id, project_id, parent_session_id,
                        title, summary, searchable_body, cwd, normalized_cwd,
                        git_branch, model, turn_count, token_input, token_cache_read,
                        token_cache_write, token_output,
                        modified_files_json, artifacts_json, started_at, ended_at, day_key, raw_file_path,
                        origin_machine_id, origin_machine_name, dialogue_blob_key, dialogue_content_hash
                     ) VALUES(?1,?2,?3,?4,NULL,?5,?6,?7,'','',?8,?9,?10,?11,?12,?13,?14,?15,'[]',?16,?17,?18,'',?19,?20,?21,?22)",
                    params![
                        s.id,
                        s.source,
                        s.external_id,
                        resolved_pid,
                        s.title,
                        s.summary,
                        s.searchable_body,
                        s.git_branch,
                        s.model,
                        s.turn_count,
                        s.token_input,
                        s.token_cache_read,
                        s.token_cache_write,
                        s.token_output,
                        s.modified_files_json,
                        s.started_at,
                        s.ended_at,
                        day_key,
                        s.origin_machine_id,
                        s.origin_machine_name,
                        s.dialogue_blob_key,
                        s.dialogue_content_hash,
                    ],
                );
                let _ = conn.execute(
                    "DELETE FROM ai_session_fts WHERE rowid = (SELECT rowid FROM ai_sessions WHERE id = ?1)",
                    [&s.id],
                );
                let _ = conn.execute(
                    "INSERT INTO ai_session_fts(rowid, session_id, title, summary, body, cwd)
                     SELECT rowid, ?1, ?2, ?3, ?4, '' FROM ai_sessions WHERE id = ?1",
                    params![s.id, s.title, s.summary, s.searchable_body],
                );
            }
        }
    }

    Ok(())
}

/// Incrementally extract & upload clean human/AI dialogue blobs for local sessions that changed.
fn upload_changed_local_dialogues(app: &AppHandle, store: &Store) -> (usize, usize) {
    let settings = match store.get_settings() {
        Ok(s) => s,
        Err(_) => return (0, 0),
    };
    if !settings.sync_ai_sessions {
        return (0, 0);
    }
    let eng = engine(app.clone());
    if !eng.is_configured() {
        return (0, 0);
    }

    let candidates = match store.list_local_sessions_for_dialogue_sync() {
        Ok(list) => list,
        Err(_) => return (0, 0),
    };

    struct PendingUpload {
        session_id: String,
        mtime_ms: i64,
        file_size: i64,
        content_hash: String,
        blob_key: String,
    }

    let mut batch_payloads: Vec<(String, Vec<u8>)> = Vec::new();
    let mut pending_meta: HashMap<String, PendingUpload> = HashMap::new();

    for (session, cursor_opt) in candidates {
        let raw_path = Path::new(&session.raw_file_path);
        let Some((mtime_ms, file_size)) = file_mtime_and_size(raw_path) else {
            continue;
        };
        if let Some((old_mtime, old_size, _, _)) = cursor_opt.as_ref() {
            if *old_mtime == mtime_ms && *old_size == file_size {
                continue;
            }
        }

        let Ok(messages) = sessions::load_session_messages(&session) else {
            continue;
        };
        // Only upload sessions that contain at least one human/AI message or tool group
        if messages.is_empty() {
            continue;
        }
        let Ok((gz_bytes, content_hash)) =
            encode_dialogue_blob(&session.id, &session.source, &session.external_id, &messages)
        else {
            continue;
        };
        let blob_key = dialogue_blob_key_for(&session.source, &session.external_id);

        if let Some((_, _, old_hash, old_key)) = cursor_opt.as_ref() {
            if old_hash == &content_hash && old_key == &blob_key {
                // Clean dialogue did not change; just refresh file mtime/size cursor
                let _ = store.record_uploaded_dialogue(
                    &session.id,
                    mtime_ms,
                    file_size,
                    &content_hash,
                    &blob_key,
                );
                continue;
            }
        }

        batch_payloads.push((blob_key.clone(), gz_bytes));
        pending_meta.insert(
            blob_key.clone(),
            PendingUpload {
                session_id: session.id,
                mtime_ms,
                file_size,
                content_hash,
                blob_key,
            },
        );
    }

    if batch_payloads.is_empty() {
        return (0, 0);
    }

    match eng.put_encrypted_blobs_batch(&batch_payloads, 6) {
        Ok((ok_keys, errs)) => {
            let mut uploaded = 0usize;
            for key in ok_keys {
                if let Some(meta) = pending_meta.get(&key) {
                    if store
                        .record_uploaded_dialogue(
                            &meta.session_id,
                            meta.mtime_ms,
                            meta.file_size,
                            &meta.content_hash,
                            &meta.blob_key,
                        )
                        .is_ok()
                    {
                        uploaded += 1;
                    }
                }
            }
            (uploaded, errs.len())
        }
        Err(_) => (0, batch_payloads.len()),
    }
}

/// On-demand download & decrypt of a remote session's clean dialogue blob from COS.
pub fn fetch_remote_session_dialogue(
    app: &AppHandle,
    store: &Store,
    session_id: &str,
) -> Result<Vec<AiSessionMessage>, String> {
    let Some((blob_key_opt, content_hash_opt)) = store
        .get_session_cloud_ref(session_id)
        .map_err(|e| e.to_string())?
    else {
        return Ok(Vec::new());
    };

    // 1. Check local SQLite cache first (instant offline reopen)
    if let Ok(Some(cached)) =
        store.get_cached_session_dialogue(session_id, content_hash_opt.as_deref())
    {
        return Ok(cached);
    }

    // 2. Download encrypted blob on demand from COS
    let Some(blob_key) = blob_key_opt.filter(|k| !k.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let eng = engine(app.clone());
    if !eng.is_configured() {
        return Ok(Vec::new());
    }
    let Some(raw_gz) = eng.get_encrypted_blob(&blob_key)? else {
        return Ok(Vec::new());
    };
    let dialogue = decode_dialogue_blob(&raw_gz)?;
    let hash_to_store = content_hash_opt.unwrap_or_else(|| sha256_hex(&raw_gz));
    let _ = store.save_cached_session_dialogue(session_id, &hash_to_store, &dialogue.messages);
    Ok(dialogue.messages)
}

struct KeepFlowSyncAdapter {
    app: AppHandle,
}

impl KeepFlowSyncAdapter {
    fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl SyncPayloadAdapter for KeepFlowSyncAdapter {
    fn sync_dir(&self, create: bool) -> Result<PathBuf, String> {
        let dir = self.app.state::<KeepFlowSyncState>().sync_dir.clone();
        if create {
            fs::create_dir_all(&dir).map_err(|e| format!("创建同步目录失败: {e}"))?;
        }
        Ok(dir)
    }

    fn read_local(&self) -> Result<SyncMaterial, String> {
        let db_bytes = self.app.state::<Arc<Store>>().checkpoint_and_read_bytes()?;
        let payload_bytes = export_sync_payload_from_db(&db_bytes)?;
        Ok(SyncMaterial {
            primary_bytes: payload_bytes,
            attachments: Vec::new(),
        })
    }

    fn write_local(&self, material: &SyncMaterial) -> Result<(), String> {
        apply_sync_payload_to_store(&self.app.state::<Arc<Store>>(), &material.primary_bytes)
    }

    fn merge_materials(
        &self,
        remote: &SyncMaterial,
        local: &SyncMaterial,
    ) -> Result<SyncMaterial, String> {
        let merged = merge_sync_snapshots(&remote.primary_bytes, &local.primary_bytes)?;
        Ok(SyncMaterial {
            primary_bytes: merged,
            attachments: Vec::new(),
        })
    }

    fn backup_local_for_conflict(&self, prefix: &str) -> Result<PathBuf, String> {
        let db_path = self.app.state::<Arc<Store>>().db_path();
        let backup_name = format!("{prefix}-{}.sqlite", Utc::now().format("%Y%m%d-%H%M%S"));
        let backup_path = db_path.with_file_name(backup_name);
        fs::copy(&db_path, &backup_path).map_err(|e| format!("备份冲突库失败: {e}"))?;
        Ok(backup_path)
    }
}

fn engine(app: AppHandle) -> SyncEngine<KeepFlowSyncAdapter> {
    SyncEngine::new(ChannelProfile::keepflow(), KeepFlowSyncAdapter::new(app))
}

#[tauri::command]
pub fn sync_setup_create(
    app: AppHandle,
    req: SyncSetupCreateRequest,
) -> Result<SyncSetupCreateResult, String> {
    engine(app).setup_create(req)
}

#[tauri::command]
pub fn sync_share_code_generate(
    app: AppHandle,
    req: SyncShareCodeGenerateRequest,
) -> Result<SyncShareCodeResult, String> {
    engine(app).share_code_generate(req)
}

#[tauri::command]
pub fn sync_share_code_parse(
    req: SyncShareCodeParseRequest,
) -> Result<SyncShareCodeParseResult, String> {
    SyncEngine::<KeepFlowSyncAdapter>::share_code_parse(ChannelProfile::keepflow(), req)
}

#[tauri::command]
pub fn sync_setup_link(
    app: AppHandle,
    req: SyncSetupLinkRequest,
) -> Result<SyncSetupLinkResult, String> {
    engine(app).setup_link(req)
}

#[tauri::command]
pub fn sync_test_connection(app: AppHandle) -> Result<SyncConnectionTestResult, String> {
    engine(app).test_connection()
}

#[tauri::command]
pub fn sync_status(app: AppHandle) -> Result<SyncStatus, String> {
    engine(app).status()
}

#[tauri::command]
pub async fn sync_poll_remote_update(app: AppHandle) -> Result<SyncRemotePollResult, String> {
    async_runtime::spawn_blocking(move || engine(app).poll_remote_update())
        .await
        .map_err(|e| format!("同步轮询失败: {e}"))?
}

#[tauri::command]
pub async fn sync_reconcile(app: AppHandle) -> Result<SyncReconcileResult, String> {
    async_runtime::spawn_blocking(move || {
        let store = Arc::clone(&app.state::<Arc<Store>>());
        let (uploaded, failed) = upload_changed_local_dialogues(&app, &store);
        let mut res = engine(app).reconcile()?;
        if uploaded > 0 {
            res.message = format!("{}（已同步 {} 场 AI 对话正文）", res.message, uploaded);
        } else if failed > 0 && res.ok {
            res.message = format!("{}（{} 场 AI 对话上传失败，下次同步将重试）", res.message, failed);
        }
        Ok(res)
    })
    .await
    .map_err(|e| format!("同步任务失败: {e}"))?
}

#[tauri::command]
pub fn sync_resolve_conflict(
    app: AppHandle,
    req: SyncResolveConflictRequest,
) -> Result<SyncResolveConflictResult, String> {
    engine(app).resolve_conflict(req)
}

#[tauri::command]
pub fn sync_set_auto_policy(
    app: AppHandle,
    req: SyncSetAutoPolicyRequest,
) -> Result<SyncAutoPolicyResult, String> {
    engine(app).set_auto_policy(req)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::UpsertProjectInput;

    #[test]
    fn merges_multi_machine_keepflow_snapshots_by_latest_timestamp() {
        let remote = KeepFlowSyncSnapshot {
            version: 2,
            projects: vec![SyncProjectRow {
                id: "p1".into(),
                slug: "keepflow".into(),
                name: "KeepFlow".into(),
                description: "远端较新描述".into(),
                group_name: "知系套件".into(),
                lifecycle_status: "active".into(),
                github_repo: Some("gameknife/KeepFlow".into()),
                default_branch: Some("main".into()),
                is_private: 0,
                stars: 10,
                progress_mode: "auto".into(),
                progress_value: 60,
                pinned: 1,
                created_at: "2026-12-01T00:00:00Z".into(),
                updated_at: "2026-12-03T06:00:00Z".into(),
            }],
            checklist_items: vec![],
            dev_notes: vec![SyncNoteRow {
                id: "n1".into(),
                project_id: Some("p1".into()),
                kind: "note".into(),
                title: "远端手记".into(),
                content: "记录 A".into(),
                tags_json: "[]".into(),
                linked_issue_url: None,
                created_at: "2026-12-03T01:00:00Z".into(),
                updated_at: "2026-12-03T01:00:00Z".into(),
            }],
            ai_sessions: vec![SyncAiSessionRow {
                id: "claude:sess-a".into(),
                source: "claude".into(),
                external_id: "sess-a".into(),
                project_id: Some("p1".into()),
                project_github_repo: Some("gameknife/KeepFlow".into()),
                project_slug: Some("keepflow".into()),
                title: "公司电脑上的设计讨论".into(),
                summary: "完成了 COS 同步设计".into(),
                searchable_body: "COS 同步 设计".into(),
                git_branch: Some("main".into()),
                model: Some("claude-sonnet-4".into()),
                turn_count: 6,
                token_input: 50_000,
                token_cache_read: 45_000,
                token_cache_write: 2_000,
                token_output: 1_800,
                modified_files_json: r#"["src-tauri/src/sync.rs"]"#.into(),
                started_at: "2026-12-03T01:00:00Z".into(),
                ended_at: "2026-12-03T01:30:00Z".into(),
                origin_machine_id: "machine-office".into(),
                origin_machine_name: "公司电脑".into(),
                dialogue_blob_key: Some("blobs/sessions/claude-abc.kfsess".into()),
                dialogue_content_hash: Some("hash-a".into()),
            }],
            merged_projects: Default::default(),
        };

        let local = KeepFlowSyncSnapshot {
            version: 2,
            projects: vec![SyncProjectRow {
                id: "p1-local".into(),
                slug: "keepflow".into(),
                name: "KeepFlow".into(),
                description: "旧本地描述".into(),
                group_name: "知系套件".into(),
                lifecycle_status: "active".into(),
                github_repo: Some("gameknife/KeepFlow".into()),
                default_branch: Some("main".into()),
                is_private: 0,
                stars: 8,
                progress_mode: "auto".into(),
                progress_value: 40,
                pinned: 1,
                created_at: "2026-12-01T00:00:00Z".into(),
                updated_at: "2026-12-02T06:00:00Z".into(),
            }],
            checklist_items: vec![],
            dev_notes: vec![SyncNoteRow {
                id: "n2".into(),
                project_id: Some("p1-local".into()),
                kind: "idea".into(),
                title: "本地新灵感".into(),
                content: "记录 B".into(),
                tags_json: "[]".into(),
                linked_issue_url: None,
                created_at: "2026-12-03T05:00:00Z".into(),
                updated_at: "2026-12-03T05:00:00Z".into(),
            }],
            ai_sessions: vec![SyncAiSessionRow {
                id: "antigravity:sess-b".into(),
                source: "antigravity".into(),
                external_id: "sess-b".into(),
                project_id: Some("p1-local".into()),
                project_github_repo: Some("gameknife/KeepFlow".into()),
                project_slug: Some("keepflow".into()),
                title: "家里电脑上的前端改造".into(),
                summary: "加入了 Markdown 渲染".into(),
                searchable_body: "Markdown 渲染".into(),
                git_branch: None,
                model: Some("gemini-4-neon-xhigh".into()),
                turn_count: 4,
                token_input: 30_000,
                token_cache_read: 27_000,
                token_cache_write: 0,
                token_output: 1_200,
                modified_files_json: r#"["src/components/Drawers.tsx"]"#.into(),
                started_at: "2026-12-03T02:00:00Z".into(),
                ended_at: "2026-12-03T02:30:00Z".into(),
                origin_machine_id: "machine-home".into(),
                origin_machine_name: "家里台式".into(),
                dialogue_blob_key: Some("blobs/sessions/antigravity-def.kfsess".into()),
                dialogue_content_hash: Some("hash-b".into()),
            }],
            merged_projects: Default::default(),
        };

        let merged_bytes = merge_sync_snapshots(
            &compress_deterministic_gzip(&serde_json::to_vec(&remote).unwrap()).unwrap(),
            &serde_json::to_vec(&local).unwrap(), // Also verifies raw JSON + gzipped interop!
        )
        .unwrap();
        let merged: KeepFlowSyncSnapshot =
            serde_json::from_slice(&decompress_if_gzip(&merged_bytes).unwrap()).unwrap();
        assert_eq!(merged.projects.len(), 1);
        assert_eq!(merged.projects[0].description, "远端较新描述");
        assert_eq!(merged.dev_notes.len(), 2);
        assert_eq!(merged.ai_sessions.len(), 2);

        // Apply merged snapshot to a second machine that already has KeepFlow under a DIFFERENT local project UUID
        let tmp = tempfile::tempdir().unwrap();
        let store_b = Store::open_in_dir(tmp.path().to_path_buf()).unwrap();
        let local_proj = store_b
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "KeepFlow".into(),
                description: None,
                group_name: None,
                lifecycle_status: None,
                github_repo: Some("gameknife/KeepFlow".into()),
                local_path: Some(r"D:\code\KeepFlow".into()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();

        apply_sync_payload_to_store(&store_b, &merged_bytes).unwrap();
        let sessions = store_b
            .search_sessions(None, None, Some(&local_proj.id), 20)
            .unwrap();
        assert_eq!(sessions.len(), 2);
        let office_s = sessions.iter().find(|s| s.external_id == "sess-a").unwrap();
        assert_eq!(office_s.origin_machine_name, "公司电脑");
        assert!(!office_s.is_local);
        assert!(office_s.has_cloud_dialogue);
        assert_eq!(office_s.modified_files, vec!["src-tauri/src/sync.rs"]);

        // Full-text search must immediately find remote sessions!
        let fts_hit = store_b
            .search_sessions(Some("Markdown"), None, None, 10)
            .unwrap();
        assert_eq!(fts_hit.len(), 1);
        assert_eq!(fts_hit[0].origin_machine_name, "家里台式");
    }

    #[test]
    fn dialogue_blob_roundtrip_gzip_and_aead_encryption() {
        let msgs = vec![
            AiSessionMessage {
                role: "user".into(),
                timestamp: Some("2026-12-03T01:00:00Z".into()),
                text: "请实现 COS 会话同步".into(),
                tool_calls: vec![],
                tool_group_index: None,
                tool_count: 0,
                tool_summary: vec![],
            },
            AiSessionMessage {
                role: "assistant".into(),
                timestamp: Some("2026-12-03T01:01:00Z".into()),
                text: "已完成端到端加密同步。".into(),
                tool_calls: vec![],
                tool_group_index: None,
                tool_count: 0,
                tool_summary: vec![],
            },
        ];
        let (gz, hash1) = encode_dialogue_blob("claude:s1", "claude", "s1", &msgs).unwrap();
        let (gz2, hash2) = encode_dialogue_blob("claude:s1", "claude", "s1", &msgs).unwrap();
        assert_eq!(gz, gz2); // Deterministic gzip
        assert_eq!(hash1, hash2);

        let key = [42u8; 32];
        let enc = keep_sync_cos::encrypt_blob_bytes(&key, &gz).unwrap();
        let dec = keep_sync_cos::decrypt_blob_bytes(&key, &enc).unwrap();
        let parsed = decode_dialogue_blob(&dec).unwrap();
        assert_eq!(parsed.messages.len(), 2);
        assert_eq!(parsed.messages[0].text, "请实现 COS 会话同步");
    }
}
