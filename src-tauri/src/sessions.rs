use crate::git_scanner::parse_github_repo_slug;
use crate::models::{
    AiSessionArtifact, AiSessionMessage, AiSessionSummary, AiToolCallDetail, AiToolCount,
    AppSettings,
};
use crate::store::{filter_files_in_project, PathMatcher, Store};
use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SEARCHABLE_CHARS: usize = 16_000;
const MAX_REPLAY_MESSAGES: usize = 500;
const MAX_TOOL_DETAILS_PER_GROUP: usize = 120;
const SESSION_DB_BATCH_SIZE: usize = 25;
const SIG_SAMPLE_BYTES: usize = 4096;
const FAST_SKIP_MIN_LINE_BYTES: usize = 2048;

type CursorMap = HashMap<String, (i64, i64, Option<String>)>;

pub struct SessionIndexReport {
    pub sessions_indexed: i32,
    pub touched_projects: BTreeSet<String>,
    pub warnings: Vec<String>,
}

fn system_time_ms(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn file_mtime_and_size(path: &Path) -> Option<(i64, i64)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok().map(system_time_ms).unwrap_or(0);
    Some((mtime, meta.len() as i64))
}

fn fast_file_signature(path: &Path, size: i64) -> Option<String> {
    if size < 0 {
        return None;
    }
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(size.to_le_bytes());
    let mut buf = [0u8; SIG_SAMPLE_BYTES];
    let head_len = (size as usize).min(SIG_SAMPLE_BYTES);
    let mut read_head = 0usize;
    while read_head < head_len {
        let n = f.read(&mut buf[read_head..head_len]).ok()?;
        if n == 0 {
            break;
        }
        read_head += n;
    }
    hasher.update(&buf[..read_head]);

    if (size as usize) > SIG_SAMPLE_BYTES {
        let tail_start = (size as u64).saturating_sub(SIG_SAMPLE_BYTES as u64);
        let tail_start = tail_start.max(read_head as u64);
        if f.seek(SeekFrom::Start(tail_start)).is_ok() {
            let mut tail_read = 0usize;
            while tail_read < SIG_SAMPLE_BYTES {
                let n = f.read(&mut buf[tail_read..]).ok()?;
                if n == 0 {
                    break;
                }
                tail_read += n;
            }
            hasher.update(&buf[..tail_read]);
        }
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Some(hex)
}

fn floor_char_boundary_utf8(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut i = max_bytes;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn ceil_char_boundary_utf8(s: &str, start_bytes: usize) -> usize {
    if start_bytes >= s.len() {
        return s.len();
    }
    let mut i = start_bytes;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

fn peek_json_str_field<'a>(slice: &'a str, key: &str) -> Option<&'a str> {
    let bytes = slice.as_bytes();
    let key_bytes = key.as_bytes();
    let mut i = 0usize;
    while i + key_bytes.len() + 3 <= bytes.len() {
        if bytes[i] == b'"'
            && bytes[i + 1..].starts_with(key_bytes)
            && bytes[i + 1 + key_bytes.len()] == b'"'
        {
            let mut j = i + 2 + key_bytes.len();
            while j < bytes.len() && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && matches!(bytes[j], b' ' | b'\t' | b'\r' | b'\n') {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    let val_start = j + 1;
                    let mut k = val_start;
                    while k < bytes.len() {
                        if bytes[k] == b'\\' {
                            k += 2;
                            continue;
                        }
                        if bytes[k] == b'"' {
                            return slice.get(val_start..k);
                        }
                        k += 1;
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn update_ts_bounds(ts: &str, started_at: &mut Option<String>, ended_at: &mut Option<String>) {
    if ts.is_empty() {
        return;
    }
    if started_at.is_none() || started_at.as_deref().map(|s| ts < s).unwrap_or(false) {
        *started_at = Some(ts.to_string());
    }
    if ended_at.is_none() || ended_at.as_deref().map(|e| ts > e).unwrap_or(false) {
        *ended_at = Some(ts.to_string());
    }
}

fn extract_claude_ts_near_edges(trimmed: &str) -> Option<&str> {
    let tail_start = ceil_char_boundary_utf8(trimmed, trimmed.len().saturating_sub(512));
    if let Some(ts) = peek_json_str_field(&trimmed[tail_start..], "timestamp") {
        return Some(ts);
    }
    let head_end = floor_char_boundary_utf8(trimmed, 512);
    peek_json_str_field(&trimmed[..head_end], "timestamp")
}

fn claude_should_skip_large_line(
    trimmed: &str,
    metadata_ready: bool,
    started_at: &mut Option<String>,
    ended_at: &mut Option<String>,
) -> bool {
    if !metadata_ready || trimmed.len() <= FAST_SKIP_MIN_LINE_BYTES {
        return false;
    }
    for prefix in [
        r#"{"type":"api-request-blob""#,
        r#"{"type":"api-request-shape""#,
        r#"{"type":"api-request""#,
        r#"{"type":"data-flow-records""#,
        r#"{"type":"file-history-snapshot""#,
        r#"{"type":"progress""#,
        r#"{"type": "api-request-blob""#,
        r#"{"type": "api-request-shape""#,
        r#"{"type": "api-request""#,
        r#"{"type": "data-flow-records""#,
        r#"{"type": "file-history-snapshot""#,
        r#"{"type": "progress""#,
    ] {
        if trimmed.starts_with(prefix) {
            if let Some(ts) = extract_claude_ts_near_edges(trimmed) {
                update_ts_bounds(ts, started_at, ended_at);
            }
            return true;
        }
    }
    let head_end = floor_char_boundary_utf8(trimmed, 512);
    let head = &trimmed[..head_end];
    if let Some(rec_type) = peek_json_str_field(head, "type") {
        let msg_pos = head.find("\"message\"");
        let type_pos = head.find("\"type\"");
        let is_top_level_type = match (type_pos, msg_pos) {
            (Some(tp), Some(mp)) => tp < mp,
            (Some(_), None) => true,
            _ => false,
        };
        if is_top_level_type && rec_type == "attachment" {
            if let Some(ts) = extract_claude_ts_near_edges(trimmed) {
                update_ts_bounds(ts, started_at, ended_at);
            }
            return true;
        }
        if is_top_level_type
            && rec_type == "user"
            && (head.contains(r#""content":["#) || head.contains(r#""content": ["#))
            && (head.contains(r#""type":"tool_result""#)
                || head.contains(r#""type": "tool_result""#))
            && !trimmed.contains(r#""type":"text""#)
            && !trimmed.contains(r#""type": "text""#)
        {
            if let Some(ts) = extract_claude_ts_near_edges(trimmed) {
                update_ts_bounds(ts, started_at, ended_at);
            }
            return true;
        }
    }
    false
}

fn codex_should_skip_large_line(
    trimmed: &str,
    started_at: &mut Option<String>,
    ended_at: &mut Option<String>,
) -> bool {
    if started_at.is_none() || trimmed.len() <= FAST_SKIP_MIN_LINE_BYTES {
        return false;
    }
    let head_end = floor_char_boundary_utf8(trimmed, 320);
    let head = &trimmed[..head_end];
    let payload_pos = head.find("\"payload\"");
    let before_payload = match payload_pos {
        Some(mp) => &head[..mp],
        None => head,
    };
    let Some(rec_type) = peek_json_str_field(before_payload, "type") else {
        return false;
    };
    let should_skip = match rec_type {
        "compacted" | "world_state" => true,
        "response_item" => {
            if let Some(mp) = payload_pos {
                matches!(
                    peek_json_str_field(&head[mp..], "type"),
                    Some(
                        "custom_tool_call_output"
                            | "function_call_output"
                            | "reasoning"
                            | "additional_tools"
                    )
                )
            } else {
                false
            }
        }
        "event_msg" => {
            if let Some(mp) = payload_pos {
                matches!(
                    peek_json_str_field(&head[mp..], "type"),
                    Some("item_completed")
                )
            } else {
                false
            }
        }
        _ => false,
    };
    if should_skip {
        if let Some(ts) = peek_json_str_field(before_payload, "timestamp") {
            update_ts_bounds(ts, started_at, ended_at);
        }
        return true;
    }
    false
}

fn flush_session_batch(
    store: &Store,
    sessions_batch: &mut Vec<(AiSessionSummary, String)>,
    cursors_batch: &mut Vec<(String, String, i64, i64, Option<String>)>,
    cursors_cache: &mut CursorMap,
    touched_projects: &mut BTreeSet<String>,
) -> usize {
    if sessions_batch.is_empty() && cursors_batch.is_empty() {
        return 0;
    }
    let mut indexed = 0usize;
    match store.upsert_ai_sessions_batch(sessions_batch, cursors_batch) {
        Ok((n, projs)) => {
            indexed = n;
            touched_projects.extend(projs);
            for (fp, _, mt, sz, sig) in cursors_batch.drain(..) {
                cursors_cache.insert(fp, (mt, sz, sig));
            }
        }
        Err(_) => {
            cursors_batch.clear();
        }
    }
    sessions_batch.clear();
    indexed
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn clean_single_line(s: &str, max_chars: usize) -> String {
    let collapsed = s
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    truncate_chars(&collapsed, max_chars)
}

const TITLE_MAX_CHARS: usize = 120;
const FIRST_PROMPT_MAX_CHARS: usize = 400;
const SUMMARY_MAX_CHARS: usize = 280;

/// 标题、首问、末答用的单行文本：先把 Markdown 链接换成可读部分、去掉网址协议，再压成一行截断。
/// 不先处理的话，`[长网址](同一个长网址)` 这种链接一条就能把标题字数占满。
fn compact_line(s: &str, max_chars: usize) -> String {
    let text = compact_markdown_links(s)
        .replace("https://", "")
        .replace("http://", "");
    // 压成一行后，列表符号、标题井号只会变成夹在句子中间的「 - 」「### 」
    let text = text
        .lines()
        .map(strip_line_marker)
        .collect::<Vec<_>>()
        .join("\n");
    clean_single_line(&text, max_chars)
}

fn strip_line_marker(line: &str) -> &str {
    let mut l = line.trim_start();
    let hashes = l.chars().take_while(|c| *c == '#').count();
    if hashes > 0 && l[hashes..].starts_with(' ') {
        l = l[hashes..].trim_start();
    }
    for marker in ["- ", "* ", "+ ", "> "] {
        if let Some(rest) = l.strip_prefix(marker) {
            return rest.trim_start();
        }
    }
    l
}

fn compact_markdown_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else {
            break;
        };
        let label = &after[..close];
        let target = &after[close + 2..];
        let Some(end) = target.find(')') else {
            break;
        };
        if label.contains('[') || label.contains('\n') {
            // 不是一条简单链接：原样保留这个 `[`，从它后面接着找
            out.push_str(&rest[..open + 1]);
            rest = after;
            continue;
        }
        let mut before = &rest[..open];
        if let Some(stripped) = before.strip_suffix('!') {
            before = stripped; // 图片 ![alt](src)
        }
        out.push_str(before);
        let label = label.trim();
        let url = target[..end].trim();
        let is_url = |t: &str| t.starts_with("http://") || t.starts_with("https://");
        if label.is_empty() || is_url(label) {
            out.push_str(if label.is_empty() { url } else { label });
        } else {
            out.push_str(label);
        }
        rest = &target[end + 1..];
    }
    out.push_str(rest);
    out
}

/// 找「末答」：一轮对话里最后一段之后不再跟工具调用的回答。
/// 正在进行的会话，最后一段往往是「我先看看……」之类的过程话，这时退回上一轮的结论。
#[derive(Default)]
struct AnswerTracker {
    pending: Option<String>,
    pending_followed_by_tool: bool,
    last_final: Option<String>,
    explicit_final: Option<String>,
    last_any: Option<String>,
}

impl AnswerTracker {
    fn text(&mut self, raw: &str) {
        let line = compact_line(raw, SUMMARY_MAX_CHARS);
        if line.is_empty() {
            return;
        }
        self.last_any = Some(line.clone());
        self.pending = Some(line);
        self.pending_followed_by_tool = false;
    }

    /// 来源自己标明了这是最终回答（Codex 的 phase = final_answer）。
    fn explicit_final(&mut self, raw: &str) {
        let line = compact_line(raw, SUMMARY_MAX_CHARS);
        if !line.is_empty() {
            self.explicit_final = Some(line);
        }
    }

    fn tool(&mut self) {
        if self.pending.is_some() {
            self.pending_followed_by_tool = true;
        }
    }

    fn turn_end(&mut self) {
        if let Some(t) = self.pending.take() {
            if !self.pending_followed_by_tool {
                self.last_final = Some(t);
            }
        }
        self.pending_followed_by_tool = false;
    }

    fn finish(mut self) -> Option<String> {
        self.turn_end();
        self.explicit_final.or(self.last_final).or(self.last_any)
    }
}

fn push_searchable(buf: &mut String, text: &str) {
    if buf.len() >= MAX_SEARCHABLE_CHARS {
        return;
    }
    let clean = text.trim();
    if clean.is_empty() {
        return;
    }
    if !buf.is_empty() {
        buf.push('\n');
    }
    let remain = MAX_SEARCHABLE_CHARS.saturating_sub(buf.len());
    for ch in clean.chars() {
        if buf.len() + ch.len_utf8() > MAX_SEARCHABLE_CHARS || remain == 0 {
            break;
        }
        buf.push(ch);
    }
}

pub fn index_all_ai_sessions_detailed(
    store: &Store,
    settings: &AppSettings,
    force: bool,
    projects_changed: bool,
) -> Result<SessionIndexReport> {
    if force {
        let _ = store.clear_scan_cursors();
    }
    let mut cursors = if force {
        HashMap::new()
    } else {
        store.load_scan_cursors().unwrap_or_default()
    };
    let matcher = store.build_path_matcher()?;
    let mut total = 0i32;
    let mut touched_projects = BTreeSet::new();
    let mut warnings = Vec::new();

    if !settings.claude_dir.trim().is_empty() {
        match index_claude_dir_with_cache(
            store,
            &matcher,
            Path::new(&settings.claude_dir),
            &mut cursors,
            &mut touched_projects,
        ) {
            Ok(n) => total += n as i32,
            Err(e) => warnings.push(format!("Claude Code 索引提示: {e}")),
        }
    }
    if !settings.codex_dir.trim().is_empty() {
        match index_codex_dir_with_cache(
            store,
            &matcher,
            Path::new(&settings.codex_dir),
            &mut cursors,
            &mut touched_projects,
        ) {
            Ok(n) => total += n as i32,
            Err(e) => warnings.push(format!("Codex 索引提示: {e}")),
        }
    }
    if !settings.antigravity_dir.trim().is_empty() {
        match index_antigravity_dir_with_cache(
            store,
            &matcher,
            Path::new(&settings.antigravity_dir),
            &mut cursors,
            &mut touched_projects,
        ) {
            Ok(n) => total += n as i32,
            Err(e) => warnings.push(format!("Antigravity 索引提示: {e}")),
        }
    }

    if let Ok((_, rebound_projs)) = store.rebind_sessions_with_projects(!projects_changed) {
        touched_projects.extend(rebound_projs);
    }
    Ok(SessionIndexReport {
        sessions_indexed: total,
        touched_projects,
        warnings,
    })
}

// ============================================================================
// 1. Claude Code Adapter (~/.claude/projects/<encoded-path>/<sessionId>.jsonl)
// ============================================================================

#[cfg(test)]
pub fn index_claude_dir(store: &Store, matcher: &PathMatcher, claude_dir: &Path) -> Result<usize> {
    let mut cursors = store.load_scan_cursors().unwrap_or_default();
    let mut touched = BTreeSet::new();
    index_claude_dir_with_cache(store, matcher, claude_dir, &mut cursors, &mut touched)
}

fn index_claude_dir_with_cache(
    store: &Store,
    matcher: &PathMatcher,
    claude_dir: &Path,
    cursors: &mut CursorMap,
    touched_projects: &mut BTreeSet<String>,
) -> Result<usize> {
    let projects_dir = claude_dir.join("projects");
    if !projects_dir.is_dir() {
        return Ok(0);
    }
    let mut files = Vec::new();
    collect_files_with_ext_meta(&projects_dir, "jsonl", 3, &mut files);
    let mut indexed = 0usize;
    let mut sessions_batch = Vec::with_capacity(SESSION_DB_BATCH_SIZE);
    let mut cursors_batch = Vec::with_capacity(SESSION_DB_BATCH_SIZE);

    for (path, mtime, size) in files {
        if size == 0 {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        let mut computed_sig: Option<String> = None;
        if let Some((old_mtime, old_size, old_sig)) = cursors.get(&path_str) {
            if *old_mtime == mtime && *old_size == size {
                continue;
            }
            if *old_size == size {
                if let Some(prev_sig) = old_sig.as_deref() {
                    let sig = fast_file_signature(&path, size);
                    if sig.as_deref() == Some(prev_sig) {
                        cursors_batch.push((path_str, "claude".to_string(), mtime, size, sig));
                        if cursors_batch.len() >= SESSION_DB_BATCH_SIZE {
                            indexed += flush_session_batch(
                                store,
                                &mut sessions_batch,
                                &mut cursors_batch,
                                cursors,
                                touched_projects,
                            );
                        }
                        continue;
                    }
                    computed_sig = sig;
                }
            }
        }
        let sig = computed_sig.or_else(|| fast_file_signature(&path, size));
        if let Ok(Some((summary, searchable))) = parse_claude_session_file(&path, matcher) {
            sessions_batch.push((summary, searchable));
        }
        cursors_batch.push((path_str, "claude".to_string(), mtime, size, sig));
        if sessions_batch.len() >= SESSION_DB_BATCH_SIZE
            || cursors_batch.len() >= SESSION_DB_BATCH_SIZE
        {
            indexed += flush_session_batch(
                store,
                &mut sessions_batch,
                &mut cursors_batch,
                cursors,
                touched_projects,
            );
        }
    }
    indexed += flush_session_batch(
        store,
        &mut sessions_batch,
        &mut cursors_batch,
        cursors,
        touched_projects,
    );
    Ok(indexed)
}

fn is_claude_user_boilerplate(obj: &Value, text: &str) -> bool {
    if obj.get("isMeta").and_then(Value::as_bool).unwrap_or(false) {
        return true;
    }
    let t = text.trim();
    t.starts_with("<local-command-caveat>")
        || t.starts_with("<local-command-stdout>")
        || t.starts_with("<command-name>")
        || t.starts_with("<artifact-view-context")
        || t.starts_with("<artifact-content-authored-by-others")
        || t.starts_with("<system-reminder>")
}

fn parse_claude_session_file(
    path: &Path,
    matcher: &PathMatcher,
) -> Result<Option<(AiSessionSummary, String)>> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);

    let fallback_id = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut session_id = fallback_id.clone();
    let mut cwd = String::new();
    let mut git_branch: Option<String> = None;
    let mut model: Option<String> = None;
    let mut custom_title: Option<String> = None;
    let mut first_user_text: Option<String> = None;
    let mut first_prompt: Option<String> = None;
    let mut last_prompt_text: Option<String> = None;
    let mut answers = AnswerTracker::default();
    let mut started_at: Option<String> = None;
    let mut ended_at: Option<String> = None;
    let mut turn_count = 0i32;

    // Deduplicate assistant usage by message.id because Claude Code emits one JSONL row per
    // content block (thinking / text / tool_use) repeating the same usage snapshot.
    // Tuple: (raw_uncached_input, cache_write, cache_read, output)
    let mut usage_by_msg_id: HashMap<String, (i64, i64, i64, i64)> = HashMap::new();
    let mut noid_raw_input = 0i64;
    let mut noid_cache_write = 0i64;
    let mut noid_cache_read = 0i64;
    let mut noid_output = 0i64;

    let mut is_sidechain_only = true;
    let mut has_any_message = false;
    let mut modified_files = BTreeSet::new();
    let mut searchable = String::new();

    let mut line_buf = String::with_capacity(16 * 1024);
    loop {
        line_buf.clear();
        let Ok(bytes_read) = reader.read_line(&mut line_buf) else {
            break;
        };
        if bytes_read == 0 {
            break;
        }
        let trimmed = line_buf.trim();
        if trimmed.is_empty() {
            continue;
        }
        let metadata_ready = started_at.is_some() && !cwd.is_empty() && session_id != fallback_id;
        if claude_should_skip_large_line(trimmed, metadata_ready, &mut started_at, &mut ended_at) {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(sid) = obj.get("sessionId").and_then(Value::as_str) {
            if !sid.is_empty() {
                session_id = sid.to_string();
            }
        }
        if let Some(ts) = obj.get("timestamp").and_then(Value::as_str) {
            update_ts_bounds(ts, &mut started_at, &mut ended_at);
        }
        if cwd.is_empty() {
            if let Some(c) = obj.get("cwd").and_then(Value::as_str) {
                if !c.trim().is_empty() {
                    cwd = c.trim().to_string();
                }
            }
        }
        if let Some(b) = obj.get("gitBranch").and_then(Value::as_str) {
            if !b.trim().is_empty() {
                git_branch = Some(b.trim().to_string());
            }
        }

        let rec_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        match rec_type {
            "custom-title" => {
                if let Some(t) = obj.get("customTitle").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        custom_title = Some(clean_single_line(t, 120));
                    }
                }
            }
            "last-prompt" => {
                if let Some(p) = obj.get("lastPrompt").and_then(Value::as_str) {
                    if !p.trim().is_empty() {
                        last_prompt_text = Some(compact_line(p, SUMMARY_MAX_CHARS));
                    }
                }
            }
            "user" => {
                let sidechain = obj
                    .get("isSidechain")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !sidechain {
                    is_sidechain_only = false;
                }
                let text = extract_claude_message_text(obj.get("message"));
                if !text.is_empty() && !is_claude_user_boilerplate(&obj, &text) {
                    has_any_message = true;
                    turn_count += 1;
                    if !sidechain {
                        answers.turn_end();
                        if first_user_text.is_none() && !text.starts_with('<') {
                            first_user_text = Some(compact_line(&text, TITLE_MAX_CHARS));
                            first_prompt = Some(compact_line(&text, FIRST_PROMPT_MAX_CHARS));
                        }
                    }
                    push_searchable(&mut searchable, &text);
                }
            }
            "assistant" => {
                let sidechain = obj
                    .get("isSidechain")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !sidechain {
                    is_sidechain_only = false;
                }
                if let Some(msg) = obj.get("message") {
                    if let Some(m) = msg.get("model").and_then(Value::as_str) {
                        // Limit and API-error notices are written as "<synthetic>".
                        if !m.is_empty() && !m.starts_with('<') {
                            model = Some(m.to_string());
                        }
                    }
                    if let Some(usage) = msg.get("usage") {
                        let raw_in = usage
                            .get("input_tokens")
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                            .max(0);
                        let cw = usage
                            .get("cache_creation_input_tokens")
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                            .max(0);
                        let cr = usage
                            .get("cache_read_input_tokens")
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                            .max(0);
                        let out = usage
                            .get("output_tokens")
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                            .max(0);
                        if let Some(mid) = msg
                            .get("id")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            let entry = usage_by_msg_id
                                .entry(mid.to_string())
                                .or_insert((0, 0, 0, 0));
                            entry.0 = entry.0.max(raw_in);
                            entry.1 = entry.1.max(cw);
                            entry.2 = entry.2.max(cr);
                            entry.3 = entry.3.max(out);
                        } else {
                            noid_raw_input += raw_in;
                            noid_cache_write += cw;
                            noid_cache_read += cr;
                            noid_output += out;
                        }
                    }
                    let (text, files) = extract_claude_assistant_content(msg);
                    for f in files {
                        modified_files.insert(f);
                    }
                    if !text.is_empty() {
                        has_any_message = true;
                        if !sidechain {
                            answers.text(&text);
                        }
                        push_searchable(&mut searchable, &text);
                    }
                    if !sidechain && claude_message_has_tool_use(msg) {
                        answers.tool();
                    }
                }
            }
            _ => {}
        }
    }

    if !has_any_message || session_id.is_empty() || is_sidechain_only {
        return Ok(None);
    }

    let mut sum_raw_in = noid_raw_input;
    let mut token_cache_write = noid_cache_write;
    let mut token_cache_read = noid_cache_read;
    let mut token_output = noid_output;
    for (ri, cw, cr, out) in usage_by_msg_id.into_values() {
        sum_raw_in += ri;
        token_cache_write += cw;
        token_cache_read += cr;
        token_output += out;
    }
    let token_input = sum_raw_in + token_cache_write + token_cache_read;

    if cwd.is_empty() {
        // Infer approximate folder name from parent directory (e.g. D--github-KeepWise)
        if let Some(parent_name) = path.parent().and_then(|p| p.file_name()) {
            cwd = decode_claude_project_folder(&parent_name.to_string_lossy());
        }
    }

    let title = custom_title
        .or(first_user_text)
        .or(last_prompt_text.clone())
        .unwrap_or_else(|| format!("Claude 会话 {}", &session_id[..8.min(session_id.len())]));
    let summary = answers.finish().or(last_prompt_text).unwrap_or_default();
    let first_prompt = first_prompt.unwrap_or_default();

    let now = Utc::now().to_rfc3339();
    let started = started_at.unwrap_or_else(|| now.clone());
    let ended = ended_at.unwrap_or_else(|| started.clone());
    let project_id = matcher.resolve(&cwd, None);
    let project_roots = matcher.project_roots_for(project_id.as_deref(), &cwd);
    let filtered_files = filter_files_in_project(modified_files, &project_roots);

    let rec = AiSessionSummary {
        id: format!("claude:{session_id}"),
        source: "claude".to_string(),
        external_id: session_id.clone(),
        project_id,
        project_name: None,
        parent_session_id: None,
        child_count: 0,
        title,
        summary,
        first_prompt,
        cwd,
        git_branch,
        model,
        turn_count,
        token_input,
        token_cache_read,
        token_cache_write,
        token_output,
        modified_files: filtered_files,
        artifacts: Vec::new(),
        started_at: started,
        ended_at: ended,
        raw_file_path: path.to_string_lossy().to_string(),
        linked_commits: Vec::new(),
        resume_command: Some(format!("claude --resume {session_id}")),
        origin_machine_id: String::new(),
        origin_machine_name: String::new(),
        is_local: true,
        has_cloud_dialogue: false,
    };
    Ok(Some((rec, searchable)))
}

fn decode_claude_project_folder(encoded: &str) -> String {
    // Claude encodes "D:\github\KeepWise" as "D--github-KeepWise"
    if let Some((drive, rest)) = encoded.split_once("--") {
        if drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic()) {
            return format!("{}:/{}", drive, rest.replace('-', "/"));
        }
    }
    encoded.to_string()
}

fn extract_claude_message_text(msg_opt: Option<&Value>) -> String {
    let Some(msg) = msg_opt else {
        return String::new();
    };
    let content = msg.get("content").unwrap_or(msg);
    if let Some(s) = content.as_str() {
        return s.trim().to_string();
    }
    if let Some(arr) = content.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if item.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(t) = item.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        parts.push(t.trim().to_string());
                    }
                }
            }
        }
        return parts.join("\n");
    }
    String::new()
}

fn claude_message_has_tool_use(msg: &Value) -> bool {
    msg.get("content")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .any(|item| item.get("type").and_then(Value::as_str) == Some("tool_use"))
        })
        .unwrap_or(false)
}

fn extract_claude_assistant_content(msg: &Value) -> (String, Vec<String>) {
    let mut texts = Vec::new();
    let mut files = Vec::new();
    if let Some(content) = msg.get("content") {
        if let Some(s) = content.as_str() {
            if !s.trim().is_empty() {
                texts.push(s.trim().to_string());
            }
        } else if let Some(arr) = content.as_array() {
            for item in arr {
                match item.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(t) = item.get("text").and_then(Value::as_str) {
                            if !t.trim().is_empty() {
                                texts.push(t.trim().to_string());
                            }
                        }
                    }
                    Some("tool_use") => {
                        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                        if matches!(
                            name,
                            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "edit_file" | "write_file"
                        ) {
                            if let Some(fp) = item
                                .get("input")
                                .and_then(|i| {
                                    i.get("file_path")
                                        .or_else(|| i.get("path"))
                                        .or_else(|| i.get("notebook_path"))
                                })
                                .and_then(Value::as_str)
                            {
                                files.push(fp.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    (texts.join("\n"), files)
}

// ============================================================================
// 2. Codex Adapter (~/.codex/sessions/**/*.{jsonl,jsonl.zst} + archived_sessions)
// ============================================================================

fn is_codex_session_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jsonl") || lower.ends_with(".jsonl.zst")
}

fn is_zstd_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zst"))
        .unwrap_or(false)
}

fn collect_codex_session_files_meta(dir: &Path, max_depth: usize, out: &mut Vec<(PathBuf, i64, i64)>) {
    walk_codex_files_meta(dir, 0, max_depth, out);
}

fn walk_codex_files_meta(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<(PathBuf, i64, i64)>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let p = entry.path();
        if ft.is_file() {
            if is_codex_session_file(&p) {
                if let Ok(meta) = entry.metadata() {
                    let mtime = meta.modified().ok().map(system_time_ms).unwrap_or(0);
                    out.push((p, mtime, meta.len() as i64));
                }
            }
        } else if ft.is_dir() && depth < max_depth {
            walk_codex_files_meta(&p, depth + 1, max_depth, out);
        }
    }
}

fn open_codex_reader(path: &Path) -> Result<Box<dyn BufRead>> {
    let file = File::open(path)?;
    if is_zstd_path(path) {
        let decoder = zstd::stream::read::Decoder::new(BufReader::with_capacity(64 * 1024, file))?;
        Ok(Box::new(BufReader::with_capacity(64 * 1024, decoder)))
    } else {
        Ok(Box::new(BufReader::with_capacity(64 * 1024, file)))
    }
}

fn codex_fallback_session_id(path: &Path) -> String {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return String::new();
    };
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".jsonl.zst") {
        name[..name.len() - ".jsonl.zst".len()].to_string()
    } else if lower.ends_with(".jsonl") {
        name[..name.len() - ".jsonl".len()].to_string()
    } else {
        path.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
pub fn index_codex_dir(store: &Store, matcher: &PathMatcher, codex_dir: &Path) -> Result<usize> {
    let mut cursors = store.load_scan_cursors().unwrap_or_default();
    let mut touched = BTreeSet::new();
    index_codex_dir_with_cache(store, matcher, codex_dir, &mut cursors, &mut touched)
}

fn index_codex_dir_with_cache(
    store: &Store,
    matcher: &PathMatcher,
    codex_dir: &Path,
    cursors: &mut CursorMap,
    touched_projects: &mut BTreeSet<String>,
) -> Result<usize> {
    let mut files = Vec::new();
    for sub in ["archived_sessions", "sessions"] {
        let dir = codex_dir.join(sub);
        if dir.is_dir() {
            collect_codex_session_files_meta(&dir, 6, &mut files);
        }
    }
    // Process compressed archives first so an active uncompressed .jsonl wins on identical session_id.
    files.sort_by_key(|(p, _, _)| (!is_zstd_path(p), p.clone()));
    let mut indexed = 0usize;
    let mut sessions_batch = Vec::with_capacity(SESSION_DB_BATCH_SIZE);
    let mut cursors_batch = Vec::with_capacity(SESSION_DB_BATCH_SIZE);

    for (path, mtime, size) in files {
        if size == 0 {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        let mut computed_sig: Option<String> = None;
        if let Some((old_mtime, old_size, old_sig)) = cursors.get(&path_str) {
            if *old_mtime == mtime && *old_size == size {
                continue;
            }
            if *old_size == size {
                if let Some(prev_sig) = old_sig.as_deref() {
                    let sig = fast_file_signature(&path, size);
                    if sig.as_deref() == Some(prev_sig) {
                        cursors_batch.push((path_str, "codex".to_string(), mtime, size, sig));
                        if cursors_batch.len() >= SESSION_DB_BATCH_SIZE {
                            indexed += flush_session_batch(
                                store,
                                &mut sessions_batch,
                                &mut cursors_batch,
                                cursors,
                                touched_projects,
                            );
                        }
                        continue;
                    }
                    computed_sig = sig;
                }
            }
        }
        let sig = computed_sig.or_else(|| fast_file_signature(&path, size));
        if let Ok(Some((summary, searchable))) = parse_codex_session_file(&path, matcher) {
            sessions_batch.push((summary, searchable));
        }
        cursors_batch.push((path_str, "codex".to_string(), mtime, size, sig));
        if sessions_batch.len() >= SESSION_DB_BATCH_SIZE
            || cursors_batch.len() >= SESSION_DB_BATCH_SIZE
        {
            indexed += flush_session_batch(
                store,
                &mut sessions_batch,
                &mut cursors_batch,
                cursors,
                touched_projects,
            );
        }
    }
    indexed += flush_session_batch(
        store,
        &mut sessions_batch,
        &mut cursors_batch,
        cursors,
        touched_projects,
    );
    Ok(indexed)
}

/// Extract (total_input, cache_read, cache_write, output) from a Codex usage object.
/// In OpenAI/Codex format, `input_tokens` already includes `cached_input_tokens`.
fn extract_codex_usage(u: &Value) -> (i64, i64, i64, i64) {
    let inp = u
        .get("input_tokens")
        .or_else(|| u.get("total_input_tokens"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    let cr_raw = u
        .get("cached_input_tokens")
        .or_else(|| u.get("cache_read_input_tokens"))
        .or_else(|| {
            u.get("input_tokens_details")
                .and_then(|d| d.get("cached_tokens"))
        })
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    let cr = cr_raw.min(inp);
    let cw = u
        .get("cache_write_input_tokens")
        .or_else(|| u.get("cache_creation_input_tokens"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    let outp = u
        .get("output_tokens")
        .or_else(|| u.get("total_output_tokens"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    (inp, cr, cw, outp)
}

fn parse_codex_session_file(
    path: &Path,
    matcher: &PathMatcher,
) -> Result<Option<(AiSessionSummary, String)>> {
    let mut reader = open_codex_reader(path)?;

    let fallback_id = codex_fallback_session_id(path);
    let mut session_id = fallback_id.clone();
    let mut cwd = String::new();
    let mut git_branch: Option<String> = None;
    let mut repo_hint: Option<String> = None;
    let mut model: Option<String> = None;
    let mut first_user_text: Option<String> = None;
    let mut first_prompt: Option<String> = None;
    let mut answers = AnswerTracker::default();
    let mut turn_summary: Option<String> = None;
    let mut started_at: Option<String> = None;
    let mut ended_at: Option<String> = None;
    let mut turn_count = 0i32;

    // Cumulative thread-level usage (preferred when present) vs incremental per-call usage
    let mut cum_input = 0i64;
    let mut cum_cache_read = 0i64;
    let mut cum_cache_write = 0i64;
    let mut cum_output = 0i64;
    let mut inc_input = 0i64;
    let mut inc_cache_read = 0i64;
    let mut inc_cache_write = 0i64;
    let mut inc_output = 0i64;

    let mut modified_files = BTreeSet::new();
    let mut searchable = String::new();

    let mut line_buf = String::with_capacity(16 * 1024);
    loop {
        line_buf.clear();
        let Ok(bytes_read) = reader.read_line(&mut line_buf) else {
            break;
        };
        if bytes_read == 0 {
            break;
        }
        let trimmed = line_buf.trim();
        if trimmed.is_empty() {
            continue;
        }
        if codex_should_skip_large_line(trimmed, &mut started_at, &mut ended_at) {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(ts) = obj.get("timestamp").and_then(Value::as_str) {
            update_ts_bounds(ts, &mut started_at, &mut ended_at);
        }
        let rec_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = obj.get("payload");

        match rec_type {
            "session_meta" => {
                if let Some(p) = payload {
                    if let Some(sid) = p
                        .get("session_id")
                        .or_else(|| p.get("id"))
                        .and_then(Value::as_str)
                    {
                        if !sid.is_empty() {
                            session_id = sid.to_string();
                        }
                    }
                    if let Some(c) = p.get("cwd").and_then(Value::as_str) {
                        if !c.trim().is_empty() {
                            cwd = c.trim().to_string();
                        }
                    }
                    if let Some(git) = p.get("git") {
                        if let Some(b) = git.get("branch").and_then(Value::as_str) {
                            if !b.trim().is_empty() {
                                git_branch = Some(b.trim().to_string());
                            }
                        }
                        if let Some(url) = git.get("repository_url").and_then(Value::as_str) {
                            repo_hint = parse_github_repo_slug(url);
                        }
                    }
                }
            }
            "turn_context" => {
                if let Some(p) = payload {
                    if let Some(m) = p.get("model").and_then(Value::as_str) {
                        if !m.trim().is_empty() {
                            model = Some(m.trim().to_string());
                        }
                    }
                    if cwd.is_empty() {
                        if let Some(c) = p.get("cwd").and_then(Value::as_str) {
                            if !c.trim().is_empty() {
                                cwd = c.trim().to_string();
                            }
                        }
                    }
                    if let Some(s) = p.get("summary").and_then(Value::as_str) {
                        if !s.trim().is_empty() {
                            turn_summary = Some(clean_single_line(s, 180));
                        }
                    }
                }
            }
            "token_usage_record" => {
                if let Some(p) = payload {
                    if let Some(u) = p.get("thread_token_usage") {
                        let (inp, cr, cw, outp) = extract_codex_usage(u);
                        if inp >= cum_input {
                            cum_input = inp;
                            cum_cache_read = cum_cache_read.max(cr);
                            cum_cache_write = cum_cache_write.max(cw);
                            cum_output = cum_output.max(outp);
                        }
                    } else if let Some(u) = p.get("usage").or_else(|| p.get("turn_token_usage")) {
                        let (inp, cr, cw, outp) = extract_codex_usage(u);
                        inc_input += inp;
                        inc_cache_read += cr;
                        inc_cache_write += cw;
                        inc_output += outp;
                    }
                }
            }
            "response_item" => {
                if let Some(p) = payload {
                    let role = p.get("role").and_then(Value::as_str).unwrap_or("");
                    let item_type = p.get("type").and_then(Value::as_str).unwrap_or("");
                    if role == "user" {
                        let text = extract_codex_text(p);
                        if !text.is_empty() && !is_codex_boilerplate(&text) {
                            turn_count += 1;
                            answers.turn_end();
                            if first_user_text.is_none() {
                                first_user_text = Some(compact_line(&text, TITLE_MAX_CHARS));
                                first_prompt = Some(compact_line(&text, FIRST_PROMPT_MAX_CHARS));
                            }
                            push_searchable(&mut searchable, &text);
                        }
                    } else if role == "assistant" {
                        let text = extract_codex_text(p);
                        if !text.is_empty() {
                            answers.text(&text);
                            if p.get("phase").and_then(Value::as_str) == Some("final_answer") {
                                answers.explicit_final(&text);
                            }
                            push_searchable(&mut searchable, &text);
                        }
                    } else if item_type == "function_call" || item_type == "custom_tool_call" {
                        answers.tool();
                        if let Some(args_str) = p
                            .get("arguments")
                            .or_else(|| p.get("input"))
                            .and_then(Value::as_str)
                        {
                            extract_patch_paths(args_str, &mut modified_files);
                        }
                    }
                }
            }
            "event_msg" => {
                if let Some(p) = payload {
                    let ev = p.get("type").and_then(Value::as_str).unwrap_or("");
                    if ev == "token_count" {
                        if let Some(total_u) = p
                            .get("info")
                            .and_then(|i| i.get("total_token_usage"))
                        {
                            let (inp, cr, cw, outp) = extract_codex_usage(total_u);
                            if inp >= cum_input {
                                cum_input = inp;
                                cum_cache_read = cum_cache_read.max(cr);
                                cum_cache_write = cum_cache_write.max(cw);
                                cum_output = cum_output.max(outp);
                            }
                        }
                    } else if ev == "user_message" {
                        if let Some(msg) = p.get("message").and_then(Value::as_str) {
                            if !msg.trim().is_empty() {
                                turn_count += 1;
                                answers.turn_end();
                                if first_user_text.is_none() {
                                    first_user_text = Some(compact_line(msg, TITLE_MAX_CHARS));
                                    first_prompt = Some(compact_line(msg, FIRST_PROMPT_MAX_CHARS));
                                }
                                push_searchable(&mut searchable, msg);
                            }
                        }
                    } else if ev == "agent_message" {
                        if let Some(msg) = p.get("message").and_then(Value::as_str) {
                            if !msg.trim().is_empty() {
                                answers.text(msg);
                                if p.get("phase").and_then(Value::as_str) == Some("final_answer") {
                                    answers.explicit_final(msg);
                                }
                                push_searchable(&mut searchable, msg);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if session_id.is_empty() && turn_count == 0 {
        return Ok(None);
    }

    let (token_input, token_cache_read, token_cache_write, token_output) =
        if cum_input > 0 || cum_output > 0 {
            (
                cum_input,
                cum_cache_read.min(cum_input),
                cum_cache_write,
                cum_output,
            )
        } else {
            (
                inc_input,
                inc_cache_read.min(inc_input),
                inc_cache_write,
                inc_output,
            )
        };

    let title = first_user_text
        .or_else(|| turn_summary.clone())
        .unwrap_or_else(|| format!("Codex 会话 {}", &session_id[..8.min(session_id.len())]));
    let summary = answers.finish().or(turn_summary).unwrap_or_default();
    let first_prompt = first_prompt.unwrap_or_default();
    let now = Utc::now().to_rfc3339();
    let started = started_at.unwrap_or_else(|| now.clone());
    let ended = ended_at.unwrap_or_else(|| started.clone());
    let project_id = matcher.resolve(&cwd, repo_hint.as_deref());
    let project_roots = matcher.project_roots_for(project_id.as_deref(), &cwd);
    let filtered_files = filter_files_in_project(modified_files, &project_roots);

    let rec = AiSessionSummary {
        id: format!("codex:{session_id}"),
        source: "codex".to_string(),
        external_id: session_id.clone(),
        project_id,
        project_name: None,
        parent_session_id: None,
        child_count: 0,
        title,
        summary,
        first_prompt,
        cwd,
        git_branch,
        model,
        turn_count,
        token_input,
        token_cache_read,
        token_cache_write,
        token_output,
        modified_files: filtered_files,
        artifacts: Vec::new(),
        started_at: started,
        ended_at: ended,
        raw_file_path: path.to_string_lossy().to_string(),
        linked_commits: Vec::new(),
        resume_command: Some(format!("codex resume {session_id}")),
        origin_machine_id: String::new(),
        origin_machine_name: String::new(),
        is_local: true,
        has_cloud_dialogue: false,
    };
    Ok(Some((rec, searchable)))
}

fn is_codex_boilerplate(text: &str) -> bool {
    let t = text.trim();
    t.starts_with("# AGENTS.md")
        || t.starts_with("<environment_context>")
        || t.starts_with("<INSTRUCTIONS>")
        || t.starts_with("<app-context>")
        || t.starts_with("<recommended_plugins>")
}

fn extract_codex_text(payload: &Value) -> String {
    if let Some(content) = payload.get("content") {
        if let Some(s) = content.as_str() {
            return s.trim().to_string();
        }
        if let Some(arr) = content.as_array() {
            let mut parts = Vec::new();
            for item in arr {
                if let Some(t) = item.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        parts.push(t.trim().to_string());
                    }
                }
            }
            return parts.join("\n");
        }
    }
    if let Some(t) = payload.get("text").and_then(Value::as_str) {
        return t.trim().to_string();
    }
    String::new()
}

fn extract_patch_paths(text: &str, out: &mut BTreeSet<String>) {
    for line in text.lines() {
        for prefix in [
            "*** Update File: ",
            "*** Add File: ",
            "*** Delete File: ",
        ] {
            if let Some(rest) = line.trim().strip_prefix(prefix) {
                let p = rest.trim();
                if !p.is_empty() {
                    out.insert(p.to_string());
                }
            }
        }
    }
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        for key in ["path", "file_path", "target_file"] {
            if let Some(p) = v.get(key).and_then(Value::as_str) {
                if !p.trim().is_empty() {
                    out.insert(p.trim().to_string());
                }
            }
        }
    }
}

// ============================================================================
// 3. Antigravity Adapter (~/.gemini/antigravity/conversation_summaries.db + brain/ + conversations/)
// ============================================================================

#[cfg(test)]
pub fn index_antigravity_dir(
    store: &Store,
    matcher: &PathMatcher,
    ag_dir: &Path,
) -> Result<usize> {
    let mut cursors = store.load_scan_cursors().unwrap_or_default();
    let mut touched = BTreeSet::new();
    index_antigravity_dir_with_cache(store, matcher, ag_dir, &mut cursors, &mut touched)
}

fn index_antigravity_dir_with_cache(
    store: &Store,
    matcher: &PathMatcher,
    ag_dir: &Path,
    cursors: &mut CursorMap,
    touched_projects: &mut BTreeSet<String>,
) -> Result<usize> {
    let db_src = ag_dir.join("conversation_summaries.db");
    if !db_src.is_file() {
        return Ok(0);
    }

    // Copy DB + WAL/SHM to a short-lived temp dir so we never lock or contend with live Antigravity
    let tmp_dir = tempfile::tempdir()?;
    let db_copy = tmp_dir.path().join("conversation_summaries.db");
    fs::copy(&db_src, &db_copy)?;
    for suffix in ["-wal", "-shm"] {
        let extra = PathBuf::from(format!("{}{}", db_src.to_string_lossy(), suffix));
        if extra.is_file() {
            let dst = PathBuf::from(format!("{}{}", db_copy.to_string_lossy(), suffix));
            let _ = fs::copy(extra, dst);
        }
    }

    let conn = Connection::open(&db_copy)?;
    let mut stmt = conn.prepare(
        "SELECT conversation_id, title, preview, step_count, last_modified_time,
                workspace_uris, parent_conversation_id, nesting_depth
         FROM conversation_summaries
         ORDER BY last_modified_time DESC",
    )?;

    let rows: Vec<(String, String, String, i32, String, String, String, i32)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    drop(stmt);
    drop(conn);

    let brain_dir = ag_dir.join("brain");
    let convs_dir = ag_dir.join("conversations");
    let mut indexed = 0usize;
    let mut sessions_batch = Vec::with_capacity(SESSION_DB_BATCH_SIZE);
    let mut cursors_batch = Vec::with_capacity(SESSION_DB_BATCH_SIZE);

    for (conv_id, title, preview, step_count, last_mod, ws_uris, parent_id, nesting_depth) in rows {
        let conv_dir = brain_dir.join(&conv_id);
        let transcript_path = conv_dir
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");

        // Incremental skip based on transcript mtime + size (or DB last_modified_time + step_count)
        let cursor_key = format!("antigravity:{conv_id}");
        let has_transcript = transcript_path.is_file();
        let (mtime_key, size_key) = if has_transcript {
            file_mtime_and_size(&transcript_path).unwrap_or((0, step_count as i64))
        } else {
            (
                DateTime::parse_from_rfc3339(&last_mod)
                    .map(|d| d.timestamp_millis())
                    .unwrap_or(0),
                step_count as i64,
            )
        };
        let mut computed_sig: Option<String> = None;
        if let Some((old_m, old_s, old_sig)) = cursors.get(&cursor_key) {
            if *old_m == mtime_key && *old_s == size_key {
                continue;
            }
            if has_transcript && *old_s == size_key {
                if let Some(prev_sig) = old_sig.as_deref() {
                    let sig = fast_file_signature(&transcript_path, size_key);
                    if sig.as_deref() == Some(prev_sig) {
                        cursors_batch.push((
                            cursor_key,
                            "antigravity".to_string(),
                            mtime_key,
                            size_key,
                            sig,
                        ));
                        if cursors_batch.len() >= SESSION_DB_BATCH_SIZE {
                            indexed += flush_session_batch(
                                store,
                                &mut sessions_batch,
                                &mut cursors_batch,
                                cursors,
                                touched_projects,
                            );
                        }
                        continue;
                    }
                    computed_sig = sig;
                }
            }
        }
        let sig = if has_transcript {
            computed_sig.or_else(|| fast_file_signature(&transcript_path, size_key))
        } else {
            None
        };

        let workspaces = parse_workspace_uris(&ws_uris);
        let cwd = workspaces.first().cloned().unwrap_or_default();
        let mut project_id = None;
        for w in &workspaces {
            if let Some(pid) = matcher.resolve(w, None) {
                project_id = Some(pid);
                break;
            }
        }

        let artifacts = discover_antigravity_artifacts(&conv_dir);
        let mut scan = if has_transcript {
            scan_antigravity_transcript(&transcript_path).unwrap_or_else(|_| {
                AntigravityTranscriptScan {
                    turns: step_count.max(1),
                    ..Default::default()
                }
            })
        } else {
            AntigravityTranscriptScan {
                turns: step_count.max(0),
                ..Default::default()
            }
        };

        // Historical Antigravity transcripts (pre-2026-10) did not write token fields into
        // transcript.jsonl, but conversations/<id>.db `gen_metadata` holds exact protobuf usage.
        if scan.token_input == 0 && scan.token_output == 0 {
            let conv_db_src = convs_dir.join(format!("{conv_id}.db"));
            if conv_db_src.is_file() {
                if let Some((tin, tcr, tcw, tout, db_model)) =
                    read_antigravity_conv_db_usage(&conv_db_src, tmp_dir.path(), &conv_id)
                {
                    scan.token_input = tin;
                    scan.token_cache_read = tcr;
                    scan.token_cache_write = tcw;
                    scan.token_output = tout;
                    if scan.model.is_none() {
                        scan.model = db_model;
                    }
                }
            }
        }

        push_searchable(&mut scan.searchable, &title);
        push_searchable(&mut scan.searchable, &preview);

        let ended = normalize_antigravity_time(&last_mod);
        let started = scan.started_at.clone().unwrap_or_else(|| ended.clone());
        let clean_title = if title.trim().is_empty() {
            if !preview.trim().is_empty() {
                compact_line(&preview, TITLE_MAX_CHARS)
            } else {
                format!("Antigravity 对话 {}", &conv_id[..8.min(conv_id.len())])
            }
        } else {
            compact_line(&title, TITLE_MAX_CHARS)
        };
        let first_prompt = scan.first_prompt.take().unwrap_or_default();
        // 末答优先；对话记录里没有回答时才退回 Antigravity 自带的预览（它常常和标题一样）
        let summary = scan
            .final_answer
            .take()
            .unwrap_or_else(|| compact_line(&preview, SUMMARY_MAX_CHARS));

        let parent_session_id = if nesting_depth > 0 && !parent_id.trim().is_empty() {
            Some(parent_id.trim().to_string())
        } else {
            None
        };

        let project_roots = matcher.project_roots_for(project_id.as_deref(), &cwd);
        let filtered_files = filter_files_in_project(scan.modified_files, &project_roots);

        let rec = AiSessionSummary {
            id: format!("antigravity:{conv_id}"),
            source: "antigravity".to_string(),
            external_id: conv_id.clone(),
            project_id,
            project_name: None,
            parent_session_id,
            child_count: 0,
            title: clean_title,
            summary,
            first_prompt,
            cwd,
            git_branch: None,
            model: scan.model.or_else(|| Some("Antigravity".to_string())),
            turn_count: scan.turns,
            token_input: scan.token_input,
            token_cache_read: scan.token_cache_read,
            token_cache_write: scan.token_cache_write,
            token_output: scan.token_output,
            modified_files: filtered_files,
            artifacts,
            started_at: started,
            ended_at: ended,
            raw_file_path: transcript_path.to_string_lossy().to_string(),
            linked_commits: Vec::new(),
            resume_command: None,
            origin_machine_id: String::new(),
            origin_machine_name: String::new(),
            is_local: true,
            has_cloud_dialogue: false,
        };

        sessions_batch.push((rec, scan.searchable));
        cursors_batch.push((
            cursor_key,
            "antigravity".to_string(),
            mtime_key,
            size_key,
            sig,
        ));
        if sessions_batch.len() >= SESSION_DB_BATCH_SIZE {
            indexed += flush_session_batch(
                store,
                &mut sessions_batch,
                &mut cursors_batch,
                cursors,
                touched_projects,
            );
        }
    }
    indexed += flush_session_batch(
        store,
        &mut sessions_batch,
        &mut cursors_batch,
        cursors,
        touched_projects,
    );

    Ok(indexed)
}

#[derive(Default)]
struct AntigravityTranscriptScan {
    started_at: Option<String>,
    turns: i32,
    model: Option<String>,
    token_input: i64,
    token_cache_read: i64,
    token_cache_write: i64,
    token_output: i64,
    modified_files: Vec<String>,
    searchable: String,
    first_prompt: Option<String>,
    final_answer: Option<String>,
}

fn parse_workspace_uris(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed) {
        return arr
            .into_iter()
            .filter_map(|v| v.as_str().map(uri_to_display_path))
            .filter(|s| !s.is_empty())
            .collect();
    }
    trimmed
        .split([',', '\n', ';'])
        .map(uri_to_display_path)
        .filter(|s| !s.is_empty())
        .collect()
}

fn uri_to_display_path(raw: &str) -> String {
    let t = raw.trim().trim_matches('"');
    if t.starts_with("file://") {
        if let Ok(u) = url::Url::parse(t) {
            if let Ok(p) = u.to_file_path() {
                return p.to_string_lossy().to_string();
            }
        }
    }
    t.to_string()
}

fn normalize_antigravity_time(raw: &str) -> String {
    let trimmed = raw.trim();
    if DateTime::parse_from_rfc3339(trimmed).is_ok() {
        return trimmed.to_string();
    }
    let replaced = trimmed.replacen(' ', "T", 1);
    if DateTime::parse_from_rfc3339(&replaced).is_ok() {
        return replaced;
    }
    if replaced.len() >= 19 {
        let candidate = format!("{}Z", &replaced[..19]);
        if DateTime::parse_from_rfc3339(&candidate).is_ok() {
            return candidate;
        }
    }
    Utc::now().to_rfc3339()
}

fn strip_xml_section(input: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut s = input.to_string();
    while let Some(start) = s.find(&open) {
        if let Some(rel_end) = s[start + open.len()..].find(&close) {
            let end = start + open.len() + rel_end + close.len();
            s.replace_range(start..end, "");
        } else {
            s.truncate(start);
            break;
        }
    }
    s
}

/// Clean Antigravity USER_INPUT wrapper tags (<USER_REQUEST>, <ADDITIONAL_METADATA>, etc.)
fn clean_antigravity_user_input(raw: &str) -> String {
    let s = strip_xml_section(raw, "ADDITIONAL_METADATA");
    let s = strip_xml_section(&s, "USER_SETTINGS_CHANGE");
    let s = s
        .replace("<USER_REQUEST>", "")
        .replace("</USER_REQUEST>", "");
    s.trim().to_string()
}

fn unquote_ag_arg_value(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        // Antigravity transcript often stores JSON-encoded string values like "\"src/App.tsx\""
        if let Ok(inner) = serde_json::from_str::<String>(s) {
            return inner;
        }
        return s.to_string();
    }
    val.to_string()
}

fn discover_antigravity_artifacts(conv_dir: &Path) -> Vec<AiSessionArtifact> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(conv_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || !name.ends_with(".md") || name.contains(".resolved") {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(AiSessionArtifact {
            name,
            path: path.to_string_lossy().to_string(),
            size_bytes: size,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn scan_antigravity_transcript(path: &Path) -> Result<AntigravityTranscriptScan> {
    let file = File::open(path)?;
    let reader = BufReader::with_capacity(64 * 1024, file);
    let mut started_at: Option<String> = None;
    let mut user_turns = 0i32;
    let mut model: Option<String> = None;
    let mut raw_input_sum = 0i64;
    let mut cache_read_sum = 0i64;
    let mut output_sum = 0i64;
    let mut modified_files = BTreeSet::new();
    let mut searchable = String::new();
    let mut first_prompt: Option<String> = None;
    let mut answers = AnswerTracker::default();

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if started_at.is_none() {
            if let Some(ts) = obj.get("created_at").and_then(Value::as_str) {
                started_at = Some(normalize_antigravity_time(ts));
            }
        }
        if let Some(m) = obj.get("model").and_then(Value::as_str) {
            if !m.trim().is_empty() {
                model = Some(m.trim().to_string());
            }
        }
        // In Antigravity transcripts, `input_tokens` is uncached (fresh) input and
        // `cache_read_tokens` is cached input; total input = input_tokens + cache_read_tokens.
        raw_input_sum += obj
            .get("input_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        cache_read_sum += obj
            .get("cache_read_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        output_sum += obj
            .get("output_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);

        let typ = obj.get("type").and_then(Value::as_str).unwrap_or("");
        if typ == "USER_INPUT" {
            user_turns += 1;
            answers.turn_end();
            if let Some(content) = obj.get("content").and_then(Value::as_str) {
                let cleaned = clean_antigravity_user_input(content);
                if !cleaned.is_empty() {
                    if first_prompt.is_none() {
                        first_prompt = Some(compact_line(&cleaned, FIRST_PROMPT_MAX_CHARS));
                    }
                    push_searchable(&mut searchable, &cleaned);
                }
            }
        } else if typ == "PLANNER_RESPONSE" {
            if let Some(content) = obj.get("content").and_then(Value::as_str) {
                if !content.trim().is_empty() {
                    answers.text(content);
                }
                push_searchable(&mut searchable, content);
            }
            let has_tools = obj
                .get("tool_calls")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if has_tools {
                answers.tool();
            }
        }

        if let Some(calls) = obj.get("tool_calls").and_then(Value::as_array) {
            for call in calls {
                let name = call.get("name").and_then(Value::as_str).unwrap_or("");
                if matches!(
                    name,
                    "edit_file"
                        | "write_file"
                        | "replace_file_content"
                        | "multi_replace_file_content"
                        | "write_to_file"
                ) {
                    if let Some(args) = call.get("arguments").or_else(|| call.get("args")) {
                        for key in ["Path", "path", "TargetFile", "file_path"] {
                            if let Some(val) = args.get(key) {
                                let fp = unquote_ag_arg_value(val);
                                if !fp.trim().is_empty() {
                                    modified_files.insert(fp.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(AntigravityTranscriptScan {
        started_at,
        turns: user_turns.max(1),
        model,
        token_input: raw_input_sum + cache_read_sum,
        token_cache_read: cache_read_sum,
        token_cache_write: 0,
        token_output: output_sum,
        modified_files: modified_files.into_iter().collect(),
        searchable,
        first_prompt,
        final_answer: answers.finish(),
    })
}

/// Read exact token usage & model from an Antigravity `conversations/<id>.db` `gen_metadata` table
/// (used for historical conversations whose transcript.jsonl did not record token fields).
fn read_antigravity_conv_db_usage(
    db_src: &Path,
    tmp_dir: &Path,
    conv_id: &str,
) -> Option<(i64, i64, i64, i64, Option<String>)> {
    let wal_src = PathBuf::from(format!("{}-wal", db_src.to_string_lossy()));
    let mut temp_paths: Vec<PathBuf> = Vec::new();
    let open_path = if wal_src.is_file() {
        let dst = tmp_dir.join(format!("conv_{conv_id}.db"));
        if fs::copy(db_src, &dst).is_err() {
            return None;
        }
        temp_paths.push(dst.clone());
        for suffix in ["-wal", "-shm"] {
            let extra = PathBuf::from(format!("{}{}", db_src.to_string_lossy(), suffix));
            if extra.is_file() {
                let extra_dst = PathBuf::from(format!("{}{}", dst.to_string_lossy(), suffix));
                if fs::copy(&extra, &extra_dst).is_ok() {
                    temp_paths.push(extra_dst);
                }
            }
        }
        dst
    } else {
        db_src.to_path_buf()
    };

    let conn = Connection::open_with_flags(
        &open_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;

    let mut raw_in = 0i64;
    let mut cache_read = 0i64;
    let mut cache_write = 0i64;
    let mut output = 0i64;
    let mut model: Option<String> = None;

    if let Ok(mut stmt) = conn.prepare("SELECT data FROM gen_metadata") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, Vec<u8>>(0)) {
            for blob in rows.flatten() {
                let (i, cr, cw, o, m) = parse_antigravity_gen_metadata_proto(&blob);
                raw_in += i;
                cache_read += cr;
                cache_write += cw;
                output += o;
                if m.is_some() {
                    model = m;
                }
            }
        }
    }
    drop(conn);
    for p in temp_paths {
        let _ = fs::remove_file(p);
    }

    let total_input = raw_in + cache_write + cache_read;
    if total_input == 0 && output == 0 {
        return None;
    }
    Some((total_input, cache_read, cache_write, output, model))
}

fn read_proto_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() && shift < 64 {
        let b = buf[*pos];
        *pos += 1;
        val |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

enum ProtoField<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Skip,
}

fn next_proto_field<'a>(buf: &'a [u8], pos: &mut usize) -> Option<(u32, ProtoField<'a>)> {
    if *pos >= buf.len() {
        return None;
    }
    let tag = read_proto_varint(buf, pos)?;
    let field_num = (tag >> 3) as u32;
    let wire_type = (tag & 7) as u32;
    match wire_type {
        0 => Some((field_num, ProtoField::Varint(read_proto_varint(buf, pos)?))),
        1 => {
            if *pos + 8 > buf.len() {
                return None;
            }
            *pos += 8;
            Some((field_num, ProtoField::Skip))
        }
        2 => {
            let len = read_proto_varint(buf, pos)? as usize;
            if *pos + len > buf.len() {
                return None;
            }
            let slice = &buf[*pos..*pos + len];
            *pos += len;
            Some((field_num, ProtoField::Bytes(slice)))
        }
        5 => {
            if *pos + 4 > buf.len() {
                return None;
            }
            *pos += 4;
            Some((field_num, ProtoField::Skip))
        }
        _ => None,
    }
}

/// Wire layout verified against live Antigravity `gen_metadata.data` blobs:
/// root field 1 (submessage) ->
///   field 4 (usage submessage) -> f2: input_tokens (uncached), f3: output_tokens,
///                                 f4: cache_write_tokens, f5: cache_read_tokens
///   field 19 (string) -> model name
fn parse_antigravity_gen_metadata_proto(blob: &[u8]) -> (i64, i64, i64, i64, Option<String>) {
    let mut raw_in = 0i64;
    let mut cache_read = 0i64;
    let mut cache_write = 0i64;
    let mut output = 0i64;
    let mut model = None;

    let mut pos = 0;
    while let Some((fn1, val1)) = next_proto_field(blob, &mut pos) {
        if fn1 == 1 {
            if let ProtoField::Bytes(sub1) = val1 {
                let mut pos2 = 0;
                while let Some((fn2, val2)) = next_proto_field(sub1, &mut pos2) {
                    if fn2 == 4 {
                        if let ProtoField::Bytes(usage_buf) = val2 {
                            let mut pos3 = 0;
                            while let Some((fn3, val3)) = next_proto_field(usage_buf, &mut pos3) {
                                if let ProtoField::Varint(v) = val3 {
                                    let iv = (v.min(i64::MAX as u64)) as i64;
                                    match fn3 {
                                        2 => raw_in = iv,
                                        3 => output = iv,
                                        4 => cache_write = iv,
                                        5 => cache_read = iv,
                                        _ => {}
                                    }
                                }
                            }
                        }
                    } else if fn2 == 19 {
                        if let ProtoField::Bytes(m_bytes) = val2 {
                            if let Ok(m_str) = std::str::from_utf8(m_bytes) {
                                if !m_str.trim().is_empty() {
                                    model = Some(m_str.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    (raw_in, cache_read, cache_write, output, model)
}

// ============================================================================
// 4. Clean Dialogue Replay & On-Demand Tool Group Inspection
// ============================================================================

struct PendingToolCall {
    id: Option<String>,
    detail: AiToolCallDetail,
}

struct ReplayBuilder {
    target_group: Option<usize>,
    messages: Vec<AiSessionMessage>,
    group_counter: usize,
    in_group: bool,
    group_first_ts: Option<String>,
    group_tool_count: i32,
    group_counts: Vec<(String, i32)>,
    group_details: Vec<PendingToolCall>,
    found_target: Option<Vec<AiToolCallDetail>>,
}

impl ReplayBuilder {
    fn new(target_group: Option<usize>) -> Self {
        Self {
            target_group,
            messages: Vec::new(),
            group_counter: 0,
            in_group: false,
            group_first_ts: None,
            group_tool_count: 0,
            group_counts: Vec::new(),
            group_details: Vec::new(),
            found_target: None,
        }
    }

    fn is_done(&self) -> bool {
        if self.target_group.is_some() {
            self.found_target.is_some()
        } else {
            self.messages.len() >= MAX_REPLAY_MESSAGES
        }
    }

    fn capturing_details(&self) -> bool {
        self.target_group == Some(self.group_counter)
    }

    fn push_tool_call(
        &mut self,
        id: Option<String>,
        name: String,
        timestamp: Option<String>,
        make_detail: impl FnOnce() -> (String, String),
    ) {
        if self.is_done() {
            return;
        }
        if !self.in_group {
            self.in_group = true;
            self.group_first_ts = timestamp.clone();
            self.group_tool_count = 0;
            self.group_counts.clear();
            self.group_details.clear();
        }
        self.group_tool_count += 1;
        if let Some((_, c)) = self.group_counts.iter_mut().find(|(n, _)| n == &name) {
            *c += 1;
        } else {
            self.group_counts.push((name.clone(), 1));
        }

        if self.capturing_details() && self.group_details.len() < MAX_TOOL_DETAILS_PER_GROUP {
            let (summary, arguments) = make_detail();
            self.group_details.push(PendingToolCall {
                id,
                detail: AiToolCallDetail {
                    name,
                    timestamp,
                    summary,
                    arguments,
                    output: None,
                },
            });
        }
    }

    fn attach_tool_output_by_id(&mut self, call_id: &str, make_output: impl FnOnce() -> String) {
        if !self.in_group || !self.capturing_details() {
            return;
        }
        if let Some(pending) = self
            .group_details
            .iter_mut()
            .find(|p| p.id.as_deref() == Some(call_id))
        {
            let out = make_output();
            if !out.is_empty() {
                pending.detail.output = Some(out);
            }
        }
    }

    fn attach_tool_output_sequential(&mut self, make_output: impl FnOnce() -> String) {
        if !self.in_group || !self.capturing_details() {
            return;
        }
        if let Some(pending) = self
            .group_details
            .iter_mut()
            .find(|p| p.detail.output.is_none())
        {
            let out = make_output();
            if !out.is_empty() {
                pending.detail.output = Some(out);
            }
        }
    }

    fn flush_group(&mut self) {
        if !self.in_group {
            return;
        }
        let idx = self.group_counter;
        if self.target_group == Some(idx) {
            self.found_target = Some(
                self.group_details
                    .drain(..)
                    .map(|p| p.detail)
                    .collect(),
            );
        } else if self.target_group.is_none() && self.group_tool_count > 0 {
            let mut summary: Vec<AiToolCount> = self
                .group_counts
                .iter()
                .map(|(n, c)| AiToolCount {
                    name: n.clone(),
                    count: *c,
                })
                .collect();
            summary.sort_by(|a, b| b.count.cmp(&a.count));
            self.messages.push(AiSessionMessage {
                role: "tool_group".to_string(),
                timestamp: self.group_first_ts.take(),
                text: String::new(),
                tool_calls: Vec::new(),
                tool_group_index: Some(idx as i32),
                tool_count: self.group_tool_count,
                tool_summary: summary,
            });
        }
        self.group_counter += 1;
        self.in_group = false;
        self.group_first_ts = None;
        self.group_tool_count = 0;
        self.group_counts.clear();
        self.group_details.clear();
    }

    fn push_dialogue(&mut self, role: &str, timestamp: Option<String>, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() || self.is_done() {
            return;
        }
        self.flush_group();
        if self.target_group.is_some() {
            return;
        }
        let max_len = if role == "user" { 4500 } else { 6000 };
        // Merge consecutive assistant text blocks when no tool calls occurred in between
        if role == "assistant" {
            if let Some(last) = self.messages.last_mut() {
                if last.role == "assistant" && last.text.chars().count() < max_len {
                    if !last.text.is_empty() {
                        last.text.push_str("\n\n");
                    }
                    last.text.push_str(trimmed);
                    last.text = truncate_chars(&last.text, max_len);
                    return;
                }
            }
        }
        self.messages.push(AiSessionMessage {
            role: role.to_string(),
            timestamp,
            text: truncate_chars(trimmed, max_len),
            tool_calls: Vec::new(),
            tool_group_index: None,
            tool_count: 0,
            tool_summary: Vec::new(),
        });
    }

    fn finish_messages(mut self) -> Vec<AiSessionMessage> {
        self.flush_group();
        self.messages
    }

    fn finish_tool_group(mut self) -> Vec<AiToolCallDetail> {
        self.flush_group();
        self.found_target.unwrap_or_default()
    }
}

fn summarize_tool_input(name: &str, args: Option<&Value>, raw_input: Option<&str>) -> (String, String) {
    if let Some(v) = args {
        if let Some(map) = v.as_object() {
            // Try common meaningful keys first
            for key in [
                "toolSummary",
                "CommandLine",
                "command",
                "cmd",
                "Path",
                "file_path",
                "path",
                "TargetFile",
                "notebook_path",
                "focus",
                "Query",
                "query",
                "pattern",
                "SearchDirectory",
                "url",
                "Url",
                "description",
                "Description",
            ] {
                if let Some(val) = map.get(key) {
                    let s = unquote_ag_arg_value(val);
                    let clean = clean_single_line(&s, 140);
                    if !clean.is_empty() {
                        let formatted = format_args_value(v);
                        return (clean, formatted);
                    }
                }
            }
            // Fallback: first short string value
            for (_, val) in map {
                let s = unquote_ag_arg_value(val);
                let clean = clean_single_line(&s, 120);
                if !clean.is_empty() {
                    return (clean, format_args_value(v));
                }
            }
            return (name.to_string(), format_args_value(v));
        }
        if let Some(s) = v.as_str() {
            if let Ok(parsed) = serde_json::from_str::<Value>(s) {
                if parsed.is_object() {
                    return summarize_tool_input(name, Some(&parsed), None);
                }
            }
            return (clean_single_line(s, 140), truncate_chars(s, 2000));
        }
        let formatted = format_args_value(v);
        return (clean_single_line(&formatted, 120), formatted);
    }
    if let Some(raw) = raw_input {
        if let Ok(parsed) = serde_json::from_str::<Value>(raw) {
            if parsed.is_object() {
                return summarize_tool_input(name, Some(&parsed), None);
            }
        }
        return (clean_single_line(raw, 140), truncate_chars(raw, 2000));
    }
    (String::new(), String::new())
}

fn format_args_value(v: &Value) -> String {
    if let Some(map) = v.as_object() {
        let mut lines = Vec::new();
        for (k, val) in map {
            let s = unquote_ag_arg_value(val);
            lines.push(format!("{k}: {}", truncate_chars(&s, 500)));
        }
        return truncate_chars(&lines.join("\n"), 2000);
    }
    let pretty = serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string());
    truncate_chars(&pretty, 2000)
}

fn extract_tool_result_text(val: Option<&Value>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    if let Some(s) = v.as_str() {
        return truncate_chars(s, 1600);
    }
    if let Some(arr) = v.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(t) = item.get("text").and_then(Value::as_str) {
                if !t.trim().is_empty() {
                    parts.push(t.trim().to_string());
                }
            } else if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    parts.push(s.trim().to_string());
                }
            }
        }
        return truncate_chars(&parts.join("\n"), 1600);
    }
    truncate_chars(&v.to_string(), 1600)
}

fn resolve_replay_path(session: &AiSessionSummary) -> Option<PathBuf> {
    let path = PathBuf::from(&session.raw_file_path);
    if path.is_file() {
        return Some(path);
    }
    if session.source == "codex" && !session.raw_file_path.trim().is_empty() && !is_zstd_path(&path)
    {
        let zst_path = PathBuf::from(format!("{}.zst", session.raw_file_path));
        if zst_path.is_file() {
            return Some(zst_path);
        }
    }
    None
}

pub fn load_session_messages(session: &AiSessionSummary) -> Result<Vec<AiSessionMessage>> {
    let Some(path) = resolve_replay_path(session) else {
        return Ok(Vec::new());
    };
    let mut builder = ReplayBuilder::new(None);
    run_replay_stream(&session.source, &path, &mut builder)?;
    Ok(builder.finish_messages())
}

pub fn load_session_tool_group(
    session: &AiSessionSummary,
    group_index: usize,
) -> Result<Vec<AiToolCallDetail>> {
    let Some(path) = resolve_replay_path(session) else {
        return Ok(Vec::new());
    };
    let mut builder = ReplayBuilder::new(Some(group_index));
    run_replay_stream(&session.source, &path, &mut builder)?;
    Ok(builder.finish_tool_group())
}

fn run_replay_stream(source: &str, path: &Path, builder: &mut ReplayBuilder) -> Result<()> {
    match source {
        "claude" => stream_claude_replay(path, builder),
        "codex" => stream_codex_replay(path, builder),
        "antigravity" => stream_antigravity_replay(path, builder),
        _ => Ok(()),
    }
}

fn stream_claude_replay(path: &Path, builder: &mut ReplayBuilder) -> Result<()> {
    let file = File::open(path)?;
    let reader = BufReader::with_capacity(64 * 1024, file);

    for line in reader.lines().map_while(Result::ok) {
        if builder.is_done() {
            break;
        }
        let Ok(obj) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if obj
            .get("isSidechain")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let ts = obj
            .get("timestamp")
            .and_then(Value::as_str)
            .map(|s| s.to_string());
        match obj.get("type").and_then(Value::as_str) {
            Some("user") => {
                // First pair any tool_result items with pending tool calls in the active group
                if let Some(arr) = obj
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(Value::as_array)
                {
                    for item in arr {
                        if item.get("type").and_then(Value::as_str) == Some("tool_result") {
                            if let Some(tid) = item.get("tool_use_id").and_then(Value::as_str) {
                                builder.attach_tool_output_by_id(tid, || {
                                    extract_tool_result_text(item.get("content"))
                                });
                            }
                        }
                    }
                }
                let text = extract_claude_message_text(obj.get("message"));
                if !text.is_empty() && !is_claude_user_boilerplate(&obj, &text) {
                    builder.push_dialogue("user", ts, text);
                }
            }
            Some("assistant") => {
                if let Some(msg) = obj.get("message") {
                    if let Some(arr) = msg.get("content").and_then(Value::as_array) {
                        for item in arr {
                            match item.get("type").and_then(Value::as_str) {
                                Some("text") => {
                                    if let Some(t) = item.get("text").and_then(Value::as_str) {
                                        if !t.trim().is_empty() {
                                            builder.push_dialogue(
                                                "assistant",
                                                ts.clone(),
                                                t.trim().to_string(),
                                            );
                                        }
                                    }
                                }
                                Some("tool_use") => {
                                    if let Some(name) = item.get("name").and_then(Value::as_str) {
                                        let call_id = item
                                            .get("id")
                                            .and_then(Value::as_str)
                                            .map(|s| s.to_string());
                                        builder.push_tool_call(
                                            call_id,
                                            name.to_string(),
                                            ts.clone(),
                                            || summarize_tool_input(name, item.get("input"), None),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else if let Some(s) = msg.get("content").and_then(Value::as_str) {
                        if !s.trim().is_empty() {
                            builder.push_dialogue("assistant", ts, s.trim().to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn stream_codex_replay(path: &Path, builder: &mut ReplayBuilder) -> Result<()> {
    let reader = open_codex_reader(path)?;
    let mut saw_response_dialogue = false;

    for line in reader.lines().map_while(Result::ok) {
        if builder.is_done() {
            break;
        }
        let Ok(obj) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let ts = obj
            .get("timestamp")
            .and_then(Value::as_str)
            .map(|s| s.to_string());
        let Some(p) = obj.get("payload") else {
            continue;
        };
        match obj.get("type").and_then(Value::as_str) {
            Some("response_item") => {
                let role = p.get("role").and_then(Value::as_str).unwrap_or("");
                let item_type = p.get("type").and_then(Value::as_str).unwrap_or("");
                if role == "user" {
                    let text = extract_codex_text(p);
                    if !text.is_empty() && !is_codex_boilerplate(&text) {
                        saw_response_dialogue = true;
                        builder.push_dialogue("user", ts, text);
                    }
                } else if role == "assistant" {
                    let text = extract_codex_text(p);
                    if !text.is_empty() {
                        saw_response_dialogue = true;
                        builder.push_dialogue("assistant", ts, text);
                    }
                } else if item_type == "function_call" || item_type == "custom_tool_call" {
                    if let Some(name) = p.get("name").and_then(Value::as_str) {
                        let call_id = p
                            .get("call_id")
                            .and_then(Value::as_str)
                            .map(|s| s.to_string());
                        builder.push_tool_call(call_id, name.to_string(), ts, || {
                            let raw = p
                                .get("arguments")
                                .or_else(|| p.get("input"))
                                .and_then(Value::as_str);
                            let val = p.get("arguments").or_else(|| p.get("input"));
                            summarize_tool_input(name, val, raw)
                        });
                    }
                } else if item_type == "function_call_output"
                    || item_type == "custom_tool_call_output"
                {
                    if let Some(cid) = p.get("call_id").and_then(Value::as_str) {
                        builder.attach_tool_output_by_id(cid, || {
                            extract_tool_result_text(p.get("output"))
                        });
                    }
                }
            }
            Some("event_msg") if !saw_response_dialogue => {
                let ev = p.get("type").and_then(Value::as_str).unwrap_or("");
                if ev == "user_message" {
                    if let Some(m) = p.get("message").and_then(Value::as_str) {
                        if !m.trim().is_empty() && !is_codex_boilerplate(m) {
                            builder.push_dialogue("user", ts, m.trim().to_string());
                        }
                    }
                } else if ev == "agent_message" {
                    if let Some(m) = p.get("message").and_then(Value::as_str) {
                        if !m.trim().is_empty() {
                            builder.push_dialogue("assistant", ts, m.trim().to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn stream_antigravity_replay(path: &Path, builder: &mut ReplayBuilder) -> Result<()> {
    let file = File::open(path)?;
    let reader = BufReader::with_capacity(64 * 1024, file);

    for line in reader.lines().map_while(Result::ok) {
        if builder.is_done() {
            break;
        }
        let Ok(obj) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let typ = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let ts = obj
            .get("created_at")
            .and_then(Value::as_str)
            .map(normalize_antigravity_time);
        let content = obj
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();

        match typ {
            "USER_INPUT" => {
                let cleaned = clean_antigravity_user_input(content);
                if !cleaned.is_empty() {
                    builder.push_dialogue("user", ts, cleaned);
                }
            }
            "PLANNER_RESPONSE" => {
                if !content.is_empty() {
                    builder.push_dialogue("assistant", ts.clone(), content.to_string());
                }
                if let Some(arr) = obj.get("tool_calls").and_then(Value::as_array) {
                    for call in arr {
                        if let Some(name) = call.get("name").and_then(Value::as_str) {
                            builder.push_tool_call(None, name.to_string(), ts.clone(), || {
                                let args = call.get("arguments").or_else(|| call.get("args"));
                                summarize_tool_input(name, args, None)
                            });
                        }
                    }
                }
            }
            "GENERIC" => {
                // Antigravity GENERIC steps are tool outputs; never emit them as assistant chat
                // messages, only attach them when the user explicitly opens that tool group.
                if !content.is_empty() {
                    builder.attach_tool_output_sequential(|| truncate_chars(content, 1600));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn read_artifact_markdown(ag_dir: &Path, artifact_path: &Path) -> Result<String> {
    let allowed_root = fs::canonicalize(ag_dir.join("brain"))?;
    let target = fs::canonicalize(artifact_path)?;
    if !target.starts_with(&allowed_root) {
        anyhow::bail!("拒绝访问 Antigravity 产物目录之外的文件");
    }
    let content = fs::read_to_string(&target)?;
    Ok(truncate_chars(&content, 30_000))
}

fn collect_files_with_ext_meta(
    dir: &Path,
    ext: &str,
    max_depth: usize,
    out: &mut Vec<(PathBuf, i64, i64)>,
) {
    walk_ext_meta(dir, ext, 0, max_depth, out);
}

fn walk_ext_meta(
    dir: &Path,
    ext: &str,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<(PathBuf, i64, i64)>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let p = entry.path();
        if ft.is_file() {
            if p.extension().and_then(|e| e.to_str()) == Some(ext) {
                if let Ok(meta) = entry.metadata() {
                    let mtime = meta.modified().ok().map(system_time_ms).unwrap_or(0);
                    out.push((p, mtime, meta.len() as i64));
                }
            }
        } else if ft.is_dir() && depth < max_depth {
            walk_ext_meta(&p, ext, depth + 1, max_depth, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::UpsertProjectInput;

    #[test]
    fn compacts_markdown_links_before_truncating_titles() {
        let raw = "[https://github.com/gameknife/KeepWise/actions](https://github.com/gameknife/KeepWise/actions) keepwise的release发布失败，是什么原因";
        assert_eq!(
            compact_line(raw, TITLE_MAX_CHARS),
            "github.com/gameknife/KeepWise/actions keepwise的release发布失败，是什么原因"
        );
        assert_eq!(compact_line("看 [文档](https://a.b/c) 和 ![图](x.png)", 50), "看 文档 和 图");
        assert_eq!(compact_line("数组 [0] 越界", 50), "数组 [0] 越界");
        assert_eq!(
            compact_line("### 改了什么
- **头部**：面包屑
  - 子项
1. 第一步", 80),
            "改了什么 **头部**：面包屑 子项 1. 第一步"
        );
    }

    #[test]
    fn answer_tracker_prefers_turn_conclusions_over_progress_notes() {
        let mut t = AnswerTracker::default();
        t.text("我先看看代码");
        t.tool();
        t.text("已修好，测试通过");
        t.turn_end();
        t.text("好的，我再检查一下");
        t.tool();
        assert_eq!(t.finish().as_deref(), Some("已修好，测试通过"));

        let mut t = AnswerTracker::default();
        t.text("只有过程话");
        t.tool();
        assert_eq!(t.finish().as_deref(), Some("只有过程话"));
    }

    #[test]
    fn parses_claude_codex_and_antigravity_fixtures() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(tmp.path().join("app")).unwrap();
        let proj = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "KeepFlow".to_string(),
                description: None,
                group_name: Some("知系套件".to_string()),
                lifecycle_status: Some("active".to_string()),
                github_repo: Some("gameknife/KeepFlow".to_string()),
                local_path: Some(r"P:\github\KeepFlow".to_string()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        let matcher = store.build_path_matcher().unwrap();

        // 1. Claude fixture: verify message.id dedup, cache_read / cache_write split, and tool grouping
        let claude_root = tmp.path().join("claude");
        let claude_proj = claude_root.join("projects").join("P--github-KeepFlow");
        fs::create_dir_all(&claude_proj).unwrap();
        let claude_file = claude_proj.join("sess-c1.jsonl");
        fs::write(
            &claude_file,
            concat!(
                r#"{"type":"user","sessionId":"sess-c1","cwd":"P:\\github\\KeepFlow","gitBranch":"main","timestamp":"2026-12-03T01:00:00Z","message":{"role":"user","content":"帮我实现 SQLite FTS5 索引"}}"#,
                "\n",
                // Two JSONL lines sharing message.id "msg_1" -> must NOT double-count tokens!
                r#"{"type":"assistant","sessionId":"sess-c1","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:01:00Z","message":{"id":"msg_1","model":"claude-sonnet-4","usage":{"input_tokens":100,"cache_creation_input_tokens":500,"cache_read_input_tokens":4400,"output_tokens":200},"content":[{"type":"tool_use","id":"tu_1","name":"Read","input":{"file_path":"src-tauri/src/store.rs"}}]}}"#,
                "\n",
                r#"{"type":"user","sessionId":"sess-c1","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:01:05Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu_1","content":"file contents ok"}]}}"#,
                "\n",
                r#"{"type":"assistant","sessionId":"sess-c1","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:02:00Z","message":{"id":"msg_1","model":"claude-sonnet-4","usage":{"input_tokens":100,"cache_creation_input_tokens":500,"cache_read_input_tokens":4400,"output_tokens":200},"content":[{"type":"tool_use","id":"tu_2","name":"Edit","input":{"file_path":"src-tauri/src/store.rs"}}]}}"#,
                "\n",
                r#"{"type":"user","sessionId":"sess-c1","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:02:05Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu_2","content":"edited ok"}]}}"#,
                "\n",
                r#"{"type":"assistant","sessionId":"sess-c1","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:05:00Z","message":{"id":"msg_2","model":"claude-sonnet-4","usage":{"input_tokens":50,"cache_creation_input_tokens":0,"cache_read_input_tokens":4950,"output_tokens":140},"content":[{"type":"text","text":"已完成 FTS5 虚拟表与搜索逻辑"}]}}"#,
                "\n"
            ),
        )
        .unwrap();
        assert_eq!(index_claude_dir(&store, &matcher, &claude_root).unwrap(), 1);

        // 2. Codex fixture: verify cached_input_tokens extraction and on-demand tool loading
        let codex_root = tmp.path().join("codex");
        let codex_day = codex_root.join("sessions").join("2026").join("12").join("03");
        fs::create_dir_all(&codex_day).unwrap();
        fs::write(
            codex_day.join("rollout-x1.jsonl"),
            concat!(
                r#"{"type":"session_meta","timestamp":"2026-12-03T02:00:00Z","payload":{"session_id":"sess-x1","cwd":"P:\\github\\KeepFlow","git":{"branch":"feat/pr","repository_url":"https://github.com/gameknife/KeepFlow.git"}}}"#,
                "\n",
                r#"{"type":"turn_context","timestamp":"2026-12-03T02:00:01Z","payload":{"model":"gpt-5-codex"}}"#,
                "\n",
                r#"{"type":"response_item","timestamp":"2026-12-03T02:00:02Z","payload":{"role":"user","content":[{"type":"input_text","text":"优化 GitHub ETag 缓存"}]}}"#,
                "\n",
                r#"{"type":"response_item","timestamp":"2026-12-03T02:00:05Z","payload":{"type":"custom_tool_call","call_id":"call_1","name":"exec","input":"git status"}}"#,
                "\n",
                r#"{"type":"response_item","timestamp":"2026-12-03T02:00:06Z","payload":{"type":"custom_tool_call_output","call_id":"call_1","output":[{"type":"input_text","text":"On branch feat/pr"}]}}"#,
                "\n",
                r#"{"type":"response_item","timestamp":"2026-12-03T02:01:00Z","payload":{"role":"assistant","content":[{"type":"output_text","text":"已为 GitHub API 增加 ETag 缓存。"}]}}"#,
                "\n",
                r#"{"type":"token_usage_record","timestamp":"2026-12-03T02:02:00Z","payload":{"thread_token_usage":{"input_tokens":10000,"cached_input_tokens":8500,"cache_write_input_tokens":0,"output_tokens":250}}}"#,
                "\n"
            ),
        )
        .unwrap();
        assert_eq!(index_codex_dir(&store, &matcher, &codex_root).unwrap(), 1);

        // 3. Antigravity fixture: verify token/cache extraction, USER_REQUEST stripping, GENERIC hidden from replay
        let ag_root = tmp.path().join("antigravity");
        fs::create_dir_all(
            ag_root
                .join("brain")
                .join("ag-1")
                .join(".system_generated")
                .join("logs"),
        )
        .unwrap();
        fs::write(
            ag_root.join("brain").join("ag-1").join("plan.md"),
            "# KeepFlow Plan",
        )
        .unwrap();
        fs::write(
            ag_root
                .join("brain")
                .join("ag-1")
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl"),
            concat!(
                r#"{"type":"USER_INPUT","created_at":"2026-12-03T03:00:00Z","content":"<USER_REQUEST>\n设计知脉 KeepFlow 界面\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-12-03\n</ADDITIONAL_METADATA>"}"#,
                "\n",
                r#"{"type":"PLANNER_RESPONSE","created_at":"2026-12-03T03:00:10Z","model":"gemini-4-neon-xhigh","input_tokens":2000,"cache_read_tokens":8000,"output_tokens":300,"tool_calls":[{"name":"read_file","args":{"Path":"\"src/App.tsx\""}},{"name":"write_file","args":{"Path":"\"src/App.tsx\""}}]}"#,
                "\n",
                r#"{"type":"GENERIC","created_at":"2026-12-03T03:00:11Z","content":"read_file result content"}"#,
                "\n",
                r#"{"type":"GENERIC","created_at":"2026-12-03T03:00:12Z","content":"write_file ok"}"#,
                "\n",
                r#"{"type":"PLANNER_RESPONSE","created_at":"2026-12-03T03:01:00Z","model":"gemini-4-neon-xhigh","input_tokens":500,"cache_read_tokens":10000,"output_tokens":600,"content":"已输出晨曦暖金界面方案"}"#,
                "\n"
            ),
        )
        .unwrap();
        let ag_db = Connection::open(ag_root.join("conversation_summaries.db")).unwrap();
        ag_db
            .execute_batch(
                "CREATE TABLE conversation_summaries (
                conversation_id text PRIMARY KEY, title text, preview text, step_count integer,
                last_modified_time text, workspace_uris text, parent_conversation_id text, nesting_depth integer
            );",
            )
            .unwrap();
        ag_db
            .execute(
                "INSERT INTO conversation_summaries VALUES('ag-1','知脉架构设计','晨曦暖金方案',5,'2026-12-03T03:05:00Z','[\"file:///P:/github/KeepFlow\"]','',0)",
                [],
            )
            .unwrap();
        drop(ag_db);
        assert_eq!(index_antigravity_dir(&store, &matcher, &ag_root).unwrap(), 1);

        let all = store
            .search_sessions(None, None, Some(&proj.id), 50)
            .unwrap();
        assert_eq!(all.len(), 3);

        // Verify Claude dedup + cache accounting
        let cl = all.iter().find(|s| s.source == "claude").unwrap();
        assert_eq!(cl.token_input, 10_000); // (100+500+4400) + (50+0+4950)
        assert_eq!(cl.token_cache_read, 9_350); // 4400 + 4950
        assert_eq!(cl.token_cache_write, 500);
        assert_eq!(cl.token_output, 340); // 200 + 140
        let cl_msgs = load_session_messages(cl).unwrap();
        assert_eq!(cl_msgs.len(), 3); // user -> tool_group(2) -> assistant
        assert_eq!(cl_msgs[0].role, "user");
        assert_eq!(cl_msgs[1].role, "tool_group");
        assert_eq!(cl_msgs[1].tool_count, 2);
        assert_eq!(cl_msgs[1].tool_group_index, Some(0));
        assert_eq!(cl_msgs[2].role, "assistant");
        let cl_tools = load_session_tool_group(cl, 0).unwrap();
        assert_eq!(cl_tools.len(), 2);
        assert_eq!(cl_tools[0].name, "Read");
        assert_eq!(cl_tools[0].output.as_deref(), Some("file contents ok"));
        assert_eq!(cl_tools[1].name, "Edit");
        assert_eq!(cl_tools[1].output.as_deref(), Some("edited ok"));

        // Verify Codex cache accounting + on-demand tool group
        let cx = all.iter().find(|s| s.source == "codex").unwrap();
        assert_eq!(cx.token_input, 10_000);
        assert_eq!(cx.token_cache_read, 8_500);
        assert_eq!(cx.token_output, 250);
        let cx_msgs = load_session_messages(cx).unwrap();
        assert_eq!(cx_msgs.len(), 3); // user -> tool_group(1) -> assistant
        let cx_tools = load_session_tool_group(cx, 0).unwrap();
        assert_eq!(cx_tools.len(), 1);
        assert_eq!(cx_tools[0].name, "exec");
        assert_eq!(cx_tools[0].output.as_deref(), Some("On branch feat/pr"));

        // Verify Antigravity tokens, model, clean replay (no GENERIC bubbles), and on-demand tool outputs
        let ag = all.iter().find(|s| s.source == "antigravity").unwrap();
        assert_eq!(ag.model.as_deref(), Some("gemini-4-neon-xhigh"));
        assert_eq!(ag.token_input, 20_500); // (2000+8000) + (500+10000)
        assert_eq!(ag.token_cache_read, 18_000); // 8000 + 10000
        assert_eq!(ag.token_output, 900); // 300 + 600
        assert_eq!(ag.modified_files, vec!["src/App.tsx".to_string()]);
        assert_eq!(ag.artifacts.len(), 1);
        let ag_msgs = load_session_messages(ag).unwrap();
        assert_eq!(ag_msgs.len(), 3); // user -> tool_group(2) -> assistant (GENERIC NOT shown!)
        assert_eq!(ag_msgs[0].text, "设计知脉 KeepFlow 界面");
        assert_eq!(ag_msgs[1].role, "tool_group");
        assert_eq!(ag_msgs[1].tool_count, 2);
        assert_eq!(ag_msgs[2].text, "已输出晨曦暖金界面方案");
        let ag_tools = load_session_tool_group(ag, 0).unwrap();
        assert_eq!(ag_tools.len(), 2);
        assert_eq!(ag_tools[0].name, "read_file");
        assert_eq!(ag_tools[0].summary, "src/App.tsx");
        assert_eq!(ag_tools[0].output.as_deref(), Some("read_file result content"));
        assert_eq!(ag_tools[1].name, "write_file");
        assert_eq!(ag_tools[1].output.as_deref(), Some("write_file ok"));
    }

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_proto_varint_field(field: u32, val: u64, out: &mut Vec<u8>) {
        encode_varint(((field as u64) << 3) | 0, out);
        encode_varint(val, out);
    }

    fn encode_proto_bytes_field(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
        encode_varint(((field as u64) << 3) | 2, out);
        encode_varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }

    #[test]
    fn antigravity_falls_back_to_conversation_db_gen_metadata_protobuf() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(tmp.path().join("app")).unwrap();
        let matcher = store.build_path_matcher().unwrap();

        let ag_root = tmp.path().join("antigravity");
        fs::create_dir_all(
            ag_root
                .join("brain")
                .join("ag-old")
                .join(".system_generated")
                .join("logs"),
        )
        .unwrap();
        fs::create_dir_all(ag_root.join("conversations")).unwrap();

        // Transcript without token fields (historical Antigravity format)
        fs::write(
            ag_root
                .join("brain")
                .join("ag-old")
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl"),
            r#"{"type":"USER_INPUT","created_at":"2026-09-30T09:00:00Z","content":"分析性能瓶颈"}"#,
        )
        .unwrap();

        let ag_db = Connection::open(ag_root.join("conversation_summaries.db")).unwrap();
        ag_db
            .execute_batch(
                "CREATE TABLE conversation_summaries (
                conversation_id text PRIMARY KEY, title text, preview text, step_count integer,
                last_modified_time text, workspace_uris text, parent_conversation_id text, nesting_depth integer
            );",
            )
            .unwrap();
        ag_db
            .execute(
                "INSERT INTO conversation_summaries VALUES('ag-old','历史对话','性能分析',2,'2026-09-30T09:10:00Z','[\"file:///P:/github/KeepFlow\"]','',0)",
                [],
            )
            .unwrap();
        drop(ag_db);

        // Build protobuf blob: f1 -> { f4 -> { f2: 1500, f3: 240, f5: 13500 }, f19 -> "gemini-3.7-flash" }
        let mut usage_msg = Vec::new();
        encode_proto_varint_field(2, 1500, &mut usage_msg);
        encode_proto_varint_field(3, 240, &mut usage_msg);
        encode_proto_varint_field(5, 13500, &mut usage_msg);
        let mut inner_msg = Vec::new();
        encode_proto_bytes_field(4, &usage_msg, &mut inner_msg);
        encode_proto_bytes_field(19, b"gemini-3.7-flash", &mut inner_msg);
        let mut root_msg = Vec::new();
        encode_proto_bytes_field(1, &inner_msg, &mut root_msg);

        let conv_db = Connection::open(ag_root.join("conversations").join("ag-old.db")).unwrap();
        conv_db
            .execute_batch("CREATE TABLE gen_metadata (idx integer PRIMARY KEY, data blob, size integer);")
            .unwrap();
        conv_db
            .execute(
                "INSERT INTO gen_metadata VALUES(0, ?1, ?2)",
                rusqlite::params![root_msg, root_msg.len() as i64],
            )
            .unwrap();
        drop(conv_db);

        assert_eq!(index_antigravity_dir(&store, &matcher, &ag_root).unwrap(), 1);
        let list = store
            .search_sessions(None, Some("antigravity"), None, 10)
            .unwrap();
        assert_eq!(list.len(), 1);
        let s = &list[0];
        assert_eq!(s.model.as_deref(), Some("gemini-3.7-flash"));
        assert_eq!(s.token_input, 15_000); // 1500 uncached + 13500 cache_read
        assert_eq!(s.token_cache_read, 13_500);
        assert_eq!(s.token_output, 240);
    }

    #[test]
    fn indexes_and_replays_zstd_compressed_codex_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(tmp.path().join("app")).unwrap();
        let proj = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "KeepFlow".to_string(),
                description: None,
                group_name: None,
                lifecycle_status: Some("active".to_string()),
                github_repo: Some("gameknife/KeepFlow".to_string()),
                local_path: Some(r"P:\github\KeepFlow".to_string()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: Some(false),
            })
            .unwrap();
        let matcher = store.build_path_matcher().unwrap();

        let codex_root = tmp.path().join("codex");
        let sessions_day = codex_root.join("sessions").join("2026").join("11").join("26");
        let archived_dir = codex_root.join("archived_sessions");
        fs::create_dir_all(&sessions_day).unwrap();
        fs::create_dir_all(&archived_dir).unwrap();

        let payload_1 = concat!(
            r#"{"type":"session_meta","timestamp":"2026-11-26T02:00:00Z","payload":{"session_id":"sess-zst-1","cwd":"P:\\github\\KeepFlow","git":{"branch":"main"}}}"#,
            "\n",
            r#"{"type":"turn_context","timestamp":"2026-11-26T02:00:01Z","payload":{"model":"gpt-5.3-codex"}}"#,
            "\n",
            r#"{"type":"response_item","timestamp":"2026-11-26T02:00:02Z","payload":{"role":"user","content":[{"type":"input_text","text":"支持压缩后的 Codex 日志"}]}}"#,
            "\n",
            r#"{"type":"response_item","timestamp":"2026-11-26T02:00:05Z","payload":{"type":"custom_tool_call","call_id":"c1","name":"exec","input":"cargo test"}}"#,
            "\n",
            r#"{"type":"response_item","timestamp":"2026-11-26T02:00:06Z","payload":{"type":"custom_tool_call_output","call_id":"c1","output":"ok"}}"#,
            "\n",
            r#"{"type":"response_item","timestamp":"2026-11-26T02:01:00Z","payload":{"role":"assistant","content":[{"type":"output_text","text":"已支持 .jsonl.zst 解压读取。"}]}}"#,
            "\n",
            r#"{"type":"token_usage_record","timestamp":"2026-11-26T02:02:00Z","payload":{"thread_token_usage":{"input_tokens":12000,"cached_input_tokens":9000,"cache_write_input_tokens":0,"output_tokens":320}}}"#,
            "\n"
        );
        let zst_path_1 = sessions_day.join("rollout-2026-11-26-sess-zst-1.jsonl.zst");
        fs::write(&zst_path_1, zstd::stream::encode_all(payload_1.as_bytes(), 3).unwrap()).unwrap();

        // Archived session without explicit session_id -> fallback id strips .jsonl.zst cleanly
        let payload_2 = concat!(
            r#"{"type":"event_msg","timestamp":"2026-09-17T14:10:10Z","payload":{"type":"user_message","message":"归档会话测试"}}"#,
            "\n",
            r#"{"type":"event_msg","timestamp":"2026-09-17T14:10:20Z","payload":{"type":"agent_message","message":"已处理归档会话"}}"#,
            "\n"
        );
        let zst_path_2 = archived_dir.join("rollout-archived-01.jsonl.zst");
        fs::write(&zst_path_2, zstd::stream::encode_all(payload_2.as_bytes(), 3).unwrap()).unwrap();

        assert_eq!(index_codex_dir(&store, &matcher, &codex_root).unwrap(), 2);
        // Incremental re-scan skips unchanged .jsonl.zst files
        assert_eq!(index_codex_dir(&store, &matcher, &codex_root).unwrap(), 0);

        let list = store
            .search_sessions(None, Some("codex"), None, 20)
            .unwrap();
        assert_eq!(list.len(), 2);

        let s1 = list.iter().find(|s| s.external_id == "sess-zst-1").unwrap();
        assert_eq!(s1.project_id.as_deref(), Some(proj.id.as_str()));
        assert_eq!(s1.token_input, 12_000);
        assert_eq!(s1.token_cache_read, 9_000);
        assert_eq!(s1.token_output, 320);

        let msgs = load_session_messages(s1).unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0].text, "支持压缩后的 Codex 日志");
        assert_eq!(msgs[2].text, "已支持 .jsonl.zst 解压读取。");

        let tools = load_session_tool_group(s1, 0).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "exec");
        assert_eq!(tools[0].output.as_deref(), Some("ok"));

        // Verify fallback from stale .jsonl path to .jsonl.zst when Codex compresses a file
        let mut stale = s1.clone();
        stale.raw_file_path = zst_path_1
            .to_string_lossy()
            .trim_end_matches(".zst")
            .to_string();
        assert_eq!(load_session_messages(&stale).unwrap().len(), 3);

        let s2 = list
            .iter()
            .find(|s| s.external_id == "rollout-archived-01")
            .unwrap();
        assert_eq!(s2.title, "归档会话测试");
        assert_eq!(load_session_messages(s2).unwrap().len(), 2);
    }

    #[test]
    fn fast_skip_large_lines_and_signature_heals_mtime_drift() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open_in_dir(tmp.path().join("app")).unwrap();
        let proj = store
            .upsert_project(UpsertProjectInput {
                id: None,
                name: "KeepFlow".to_string(),
                description: None,
                group_name: None,
                lifecycle_status: Some("active".to_string()),
                github_repo: Some("gameknife/KeepFlow".to_string()),
                local_path: Some(r"P:\github\KeepFlow".to_string()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        let matcher = store.build_path_matcher().unwrap();

        let big_pad = "x".repeat(4096);
        let claude_root = tmp.path().join("claude");
        let claude_proj = claude_root.join("projects").join("P--github-KeepFlow");
        fs::create_dir_all(&claude_proj).unwrap();
        let claude_file = claude_proj.join("sess-fast.jsonl");
        let claude_data = format!(
            concat!(
                r#"{{"type":"user","sessionId":"sess-fast","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:00:00Z","message":{{"role":"user","content":"测试快速过滤"}}}}"#,
                "\n",
                r#"{{"type":"api-request-blob","sessionId":"sess-fast","blob":"{pad}","timestamp":"2026-12-03T01:00:30Z"}}"#,
                "\n",
                r#"{{"parentUuid":"u1","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"t1","type":"tool_result","content":"{pad}"}}]}},"timestamp":"2026-12-03T01:01:00Z"}}"#,
                "\n",
                r#"{{"type":"assistant","sessionId":"sess-fast","cwd":"P:\\github\\KeepFlow","timestamp":"2026-12-03T01:02:00Z","message":{{"id":"m1","model":"claude-sonnet-4","usage":{{"input_tokens":10,"output_tokens":20}},"content":[{{"type":"text","text":"过滤验证完成"}}]}}}}"#,
                "\n",
                r#"{{"parentUuid":"u2","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"t2","type":"tool_result","content":"{pad}"}}]}},"timestamp":"2026-12-03T01:05:00Z"}}"#,
                "\n"
            ),
            pad = big_pad
        );
        fs::write(&claude_file, &claude_data).unwrap();

        let codex_root = tmp.path().join("codex");
        let codex_day = codex_root.join("sessions").join("2026").join("12").join("03");
        fs::create_dir_all(&codex_day).unwrap();
        let codex_file = codex_day.join("rollout-fast.jsonl");
        let codex_data = format!(
            concat!(
                r#"{{"timestamp":"2026-12-03T02:00:00Z","ordinal":0,"type":"session_meta","payload":{{"session_id":"cx-fast","cwd":"P:\\github\\KeepFlow"}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:00:01Z","ordinal":1,"type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"Codex 快速过滤"}}]}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:00:05Z","ordinal":2,"type":"response_item","payload":{{"type":"custom_tool_call_output","call_id":"c1","output":"{pad}"}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:00:06Z","ordinal":3,"type":"event_msg","payload":{{"type":"item_completed","data":"{pad}"}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:00:07Z","ordinal":4,"type":"response_item","payload":{{"type":"reasoning","summary":"{pad}"}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:00:08Z","ordinal":5,"type":"compacted","payload":{{"message":"{pad}"}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:01:00Z","ordinal":6,"type":"response_item","payload":{{"type":"message","role":"assistant","content":[{{"type":"output_text","text":"Codex 结论"}}]}}}}"#,
                "\n",
                r#"{{"timestamp":"2026-12-03T02:03:00Z","ordinal":7,"type":"response_item","payload":{{"type":"custom_tool_call_output","call_id":"c2","output":"{pad}"}}}}"#,
                "\n"
            ),
            pad = big_pad
        );
        fs::write(&codex_file, &codex_data).unwrap();

        assert_eq!(index_claude_dir(&store, &matcher, &claude_root).unwrap(), 1);
        assert_eq!(index_codex_dir(&store, &matcher, &codex_root).unwrap(), 1);

        let all = store.search_sessions(None, None, Some(&proj.id), 20).unwrap();
        let cl = all.iter().find(|s| s.external_id == "sess-fast").unwrap();
        assert_eq!(cl.turn_count, 1);
        assert_eq!(cl.summary, "过滤验证完成");
        assert!(cl.ended_at.contains("01:05:00"));
        assert_eq!(cl.token_input, 10);
        assert_eq!(cl.token_output, 20);

        let cx = all.iter().find(|s| s.external_id == "cx-fast").unwrap();
        assert_eq!(cx.turn_count, 1);
        assert_eq!(cx.summary, "Codex 结论");
        assert!(cx.ended_at.contains("02:03:00"));

        // Simulate pure mtime drift with identical bytes: cursor signature must skip re-parse and heal mtime
        let f = fs::OpenOptions::new().write(true).open(&claude_file).unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(60))
            .unwrap();
        drop(f);
        let new_mt = file_mtime_and_size(&claude_file).unwrap().0;
        assert_eq!(index_claude_dir(&store, &matcher, &claude_root).unwrap(), 0);
        let healed_mt = store
            .get_scan_cursor(&claude_file.to_string_lossy())
            .unwrap()
            .unwrap()
            .0;
        assert_eq!(healed_mt, new_mt);

        // Verify FTS search still finds both sessions
        assert_eq!(
            store.search_sessions(Some("过滤验证完成"), None, None, 10).unwrap().len(),
            1
        );
        assert_eq!(
            store.search_sessions(Some("Codex 结论"), None, None, 10).unwrap().len(),
            1
        );
    }
}
