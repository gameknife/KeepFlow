use crate::models::{GitCommitRecord, GitDirtyFile, GitStatusSnapshot, UpsertProjectInput};
use crate::store::{canonical_utc, normalize_path_key, now_utc_iso, Store};
use anyhow::{anyhow, Result};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const COMMIT_SCAN_SINCE_DAYS: i32 = 365;
pub const COMMIT_SCAN_MAX_COUNT: usize = 600;
const GIT_PROBE_MAX_WORKERS: usize = 6;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git_cmd_with_opts(dir: &Path, no_optional_locks: bool) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0");
    if no_optional_locks {
        cmd.arg("--no-optional-locks");
    }
    cmd.args(["-c", "core.quotepath=false"]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn run_git_text(dir: &Path, args: &[&str]) -> Result<String> {
    let out = git_cmd_with_opts(dir, false).args(args).output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!("git {:?} 失败: {}", args, stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn run_git_text_ro(dir: &Path, args: &[&str]) -> Result<String> {
    let out = git_cmd_with_opts(dir, true).args(args).output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!("git {:?} 失败: {}", args, stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn resolve_git_dirs(repo_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let dot_git = repo_dir.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else if dot_git.is_file() {
        let raw = fs::read_to_string(&dot_git).ok()?;
        let rest = raw.trim().strip_prefix("gitdir:")?.trim();
        let p = Path::new(rest);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            repo_dir.join(p)
        }
    } else {
        return None;
    };
    let commondir_file = git_dir.join("commondir");
    let common_dir = if commondir_file.is_file() {
        let raw = fs::read_to_string(&commondir_file).ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            git_dir.clone()
        } else {
            let p = Path::new(trimmed);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                git_dir.join(p)
            }
        }
    } else {
        git_dir.clone()
    };
    Some((git_dir, common_dir))
}

fn is_valid_git_hash(s: &str) -> bool {
    (40..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn lookup_packed_ref(base_dir: &Path, ref_name: &str) -> Option<String> {
    let packed = fs::read_to_string(base_dir.join("packed-refs")).ok()?;
    for line in packed.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with('^') {
            continue;
        }
        let mut parts = t.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        if name == ref_name && is_valid_git_hash(hash) {
            return Some(hash.to_string());
        }
    }
    None
}

fn lookup_ref_hash(git_dir: &Path, common_dir: &Path, ref_name: &str) -> Option<String> {
    let loose_git = git_dir.join(ref_name);
    if loose_git.is_file() {
        let hash = fs::read_to_string(loose_git).ok()?.trim().to_string();
        if is_valid_git_hash(&hash) {
            return Some(hash);
        }
    }
    if common_dir != git_dir {
        let loose_common = common_dir.join(ref_name);
        if loose_common.is_file() {
            let hash = fs::read_to_string(loose_common).ok()?.trim().to_string();
            if is_valid_git_hash(&hash) {
                return Some(hash);
            }
        }
    }
    lookup_packed_ref(common_dir, ref_name).or_else(|| {
        if common_dir != git_dir {
            lookup_packed_ref(git_dir, ref_name)
        } else {
            None
        }
    })
}

pub fn read_head_hash_fast(repo_dir: &Path) -> Option<String> {
    let (git_dir, common_dir) = resolve_git_dirs(repo_dir)?;
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(ref_name) = trimmed.strip_prefix("ref:") {
        lookup_ref_hash(&git_dir, &common_dir, ref_name.trim())
    } else if is_valid_git_hash(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn parse_origin_url_from_config(content: &str) -> (Option<String>, bool) {
    let mut in_origin = false;
    let mut has_include = false;
    let mut url: Option<String> = None;
    for line in content.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            let header = t[1..t.len() - 1].trim();
            let header_l = header.to_ascii_lowercase();
            if header_l == "include" || header_l.starts_with("includeif ") {
                has_include = true;
            }
            in_origin = header_l.starts_with("remote")
                && header
                    .split_once('"')
                    .and_then(|(_, rest)| rest.split_once('"'))
                    .map(|(name, _)| name == "origin")
                    .unwrap_or(false);
            continue;
        }
        if in_origin {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim().eq_ignore_ascii_case("url") {
                    let clean = v.trim().trim_matches('"').trim();
                    if !clean.is_empty() {
                        url = Some(clean.to_string());
                    }
                }
            }
        }
    }
    (url, has_include)
}

pub fn read_origin_url_fast(repo_dir: &Path) -> Option<String> {
    if let Some((git_dir, common_dir)) = resolve_git_dirs(repo_dir) {
        for cfg_dir in [common_dir, git_dir] {
            let cfg_path = cfg_dir.join("config");
            if let Ok(content) = fs::read_to_string(&cfg_path) {
                let (url, has_include) = parse_origin_url_from_config(&content);
                if let Some(u) = url {
                    return Some(u);
                }
                if !has_include {
                    return None;
                }
                break;
            }
        }
    }
    run_git_text_ro(repo_dir, &["remote", "get-url", "origin"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn count_stash_fast(repo_dir: &Path) -> Option<i32> {
    let (git_dir, common_dir) = resolve_git_dirs(repo_dir)?;
    let has_stash = common_dir.join("refs").join("stash").is_file()
        || (common_dir != git_dir && git_dir.join("refs").join("stash").is_file())
        || lookup_packed_ref(&common_dir, "refs/stash").is_some();
    if !has_stash {
        return Some(0);
    }
    let log_path = common_dir.join("logs").join("refs").join("stash");
    if let Ok(content) = fs::read_to_string(&log_path) {
        return Some(content.lines().filter(|l| !l.trim().is_empty()).count() as i32);
    }
    None
}

/// Normalize GitHub remote URL into `owner/repo`
pub fn parse_github_repo_slug(remote_url: &str) -> Option<String> {
    let raw = remote_url.trim();
    if raw.is_empty() {
        return None;
    }
    let rest = if let Some(r) = raw.strip_prefix("git@github.com:") {
        r
    } else if let Some(idx) = raw.find("github.com/") {
        &raw[idx + "github.com/".len()..]
    } else if let Some(idx) = raw.find("github.com:") {
        &raw[idx + "github.com:".len()..]
    } else {
        return None;
    };
    let clean = rest
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .trim();
    let mut parts = clean.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

pub fn infer_project_group(name: &str, github_repo: Option<&str>) -> String {
    let lower = name.to_lowercase();
    if lower.starts_with("keep") || lower.contains("keep-suite") {
        return "知系套件".to_string();
    }
    if let Some(repo) = github_repo {
        if repo.to_lowercase().contains("keep") {
            return "知系套件".to_string();
        }
    }
    "个人项目".to_string()
}

pub fn discover_git_repos_under(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    walk_repos(root, 0, max_depth, &mut found, &mut seen);
    found
}

fn walk_repos(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    found: &mut Vec<PathBuf>,
    seen: &mut BTreeSet<String>,
) {
    if !dir.is_dir() {
        return;
    }
    if dir.join(".git").exists() {
        let key = dir.to_string_lossy().to_lowercase();
        if seen.insert(key) {
            found.push(dir.to_path_buf());
        }
        return;
    }
    if depth >= max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if matches!(
            name.as_str(),
            ".git" | "node_modules" | "target" | "dist" | "build" | ".private" | ".venv" | "venv"
        ) || name.starts_with('.')
        {
            continue;
        }
        walk_repos(&p, depth + 1, max_depth, found, seen);
    }
}

pub struct RepoProbeTask {
    pub project_id: String,
    pub label: String,
    pub repo_dir: PathBuf,
    pub cached_snap: Option<GitStatusSnapshot>,
    pub cached_cursor: Option<(String, i32, usize)>,
}

pub struct RepoProbeOutput {
    pub project_id: String,
    pub status: GitStatusSnapshot,
    pub commits: Vec<GitCommitRecord>,
    pub cursor: Option<(String, i32, usize)>,
    pub commits_changed: bool,
}

pub struct ScanRootsReport {
    pub discovered: i32,
    pub updated: i32,
    pub commits_indexed: i32,
    pub projects_changed: bool,
    pub changed_git_project_ids: BTreeSet<String>,
    pub warnings: Vec<String>,
}

pub fn scan_and_register_roots(
    store: &Store,
    roots: &[PathBuf],
    include_manual_outside_roots: bool,
) -> Result<ScanRootsReport> {
    let mut discovered_dirs: Vec<PathBuf> = Vec::new();
    let mut seen_norms = BTreeSet::new();
    for root in roots {
        for repo_dir in discover_git_repos_under(root, 2) {
            let norm = normalize_path_key(&repo_dir.to_string_lossy());
            if !norm.is_empty() && seen_norms.insert(norm) {
                discovered_dirs.push(repo_dir);
            }
        }
    }

    let mut discovered = 0i32;
    let mut updated = 0i32;
    let mut commits_total = 0i32;
    let mut projects_changed = false;
    let mut warnings = Vec::new();
    let mut scanned_project_ids = BTreeSet::new();
    let mut scanned_norm_paths = BTreeSet::new();
    let mut changed_git_project_ids = BTreeSet::new();

    let existing_list = store.list_projects_with_paths()?;
    let existing_ids: BTreeSet<String> = existing_list.iter().map(|(p, _, _)| p.id.clone()).collect();

    let mut tasks: Vec<RepoProbeTask> = Vec::new();
    let (snaps_map, cursors_map) = store.load_all_git_scan_caches()?;

    // Read origin URLs directly from .git/config in parallel (only spawns git on includeIf fallback)
    let origin_urls: Vec<Option<String>> = if discovered_dirs.len() > 1 {
        let next = AtomicUsize::new(0);
        let workers = discovered_dirs.len().min(GIT_PROBE_MAX_WORKERS);
        let mut results: Vec<Option<String>> = vec![None; discovered_dirs.len()];
        let slot_mutex = std::sync::Mutex::new(&mut results);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let dirs_ref = &discovered_dirs;
                let next_ref = &next;
                let res_ref = &slot_mutex;
                scope.spawn(move || loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= dirs_ref.len() {
                        break;
                    }
                    let url = read_origin_url_fast(&dirs_ref[idx]);
                    res_ref.lock().unwrap()[idx] = url;
                });
            }
        });
        results
    } else {
        discovered_dirs
            .iter()
            .map(|d| read_origin_url_fast(d))
            .collect()
    };

    let mut queued_project_ids = BTreeSet::new();
    for (repo_dir, remote_url) in discovered_dirs.into_iter().zip(origin_urls) {
        let folder_name = repo_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unnamed".to_string());
        let github_repo = remote_url.as_deref().and_then(parse_github_repo_slug);
        let group_name = infer_project_group(&folder_name, github_repo.as_deref());
        let norm = normalize_path_key(&repo_dir.to_string_lossy());
        scanned_norm_paths.insert(norm);

        match store.upsert_project_with_change(UpsertProjectInput {
            id: None,
            name: folder_name.clone(),
            description: None,
            group_name: Some(group_name),
            lifecycle_status: None,
            github_repo,
            local_path: Some(repo_dir.to_string_lossy().to_string()),
            alias_paths: None,
            progress_mode: None,
            progress_value: None,
            pinned: None,
        }) {
            Ok((proj, did_change)) => {
                if did_change {
                    projects_changed = true;
                }
                if existing_ids.contains(&proj.id) {
                    updated += 1;
                } else {
                    discovered += 1;
                }
                scanned_project_ids.insert(proj.id.clone());
                if queued_project_ids.insert(proj.id.clone()) {
                    tasks.push(RepoProbeTask {
                        cached_snap: snaps_map.get(&proj.id).cloned(),
                        cached_cursor: cursors_map.get(&proj.id).cloned(),
                        project_id: proj.id,
                        label: folder_name,
                        repo_dir,
                    });
                }
            }
            Err(e) => warnings.push(format!("注册 {folder_name} 失败: {e}")),
        }
    }

    if include_manual_outside_roots {
        for (proj, primary, _) in existing_list {
            if scanned_project_ids.contains(&proj.id) {
                continue;
            }
            let Some(lp) = primary else {
                continue;
            };
            let norm = normalize_path_key(&lp);
            if norm.is_empty() || scanned_norm_paths.contains(&norm) {
                continue;
            }
            let p = PathBuf::from(&lp);
            if !p.join(".git").exists() {
                continue;
            }
            scanned_norm_paths.insert(norm);
            scanned_project_ids.insert(proj.id.clone());
            if queued_project_ids.insert(proj.id.clone()) {
                tasks.push(RepoProbeTask {
                    cached_snap: snaps_map.get(&proj.id).cloned(),
                    cached_cursor: cursors_map.get(&proj.id).cloned(),
                    project_id: proj.id,
                    label: proj.name,
                    repo_dir: p,
                });
            }
        }
    }

    let probe_results = probe_repos_parallel(tasks);
    let mut batch: Vec<(GitStatusSnapshot, Vec<GitCommitRecord>, Option<(String, i32, usize)>)> =
        Vec::with_capacity(probe_results.len());
    for res in probe_results {
        match res {
            Ok(out) => {
                if out.commits_changed {
                    changed_git_project_ids.insert(out.project_id.clone());
                }
                batch.push((out.status, out.commits, out.cursor));
            }
            Err((label, err)) => warnings.push(format!("{label}: {err}")),
        }
    }
    if !batch.is_empty() {
        match store.save_git_scan_batch(&batch) {
            Ok(n) => commits_total += n as i32,
            Err(e) => warnings.push(format!("写入 Git 扫描结果失败: {e}")),
        }
    }

    Ok(ScanRootsReport {
        discovered,
        updated,
        commits_indexed: commits_total,
        projects_changed,
        changed_git_project_ids,
        warnings,
    })
}

fn probe_repos_parallel(
    tasks: Vec<RepoProbeTask>,
) -> Vec<std::result::Result<RepoProbeOutput, (String, anyhow::Error)>> {
    if tasks.is_empty() {
        return Vec::new();
    }
    if tasks.len() == 1 {
        let t = &tasks[0];
        return vec![probe_repo_incremental(
            &t.project_id,
            &t.repo_dir,
            t.cached_snap.as_ref(),
            t.cached_cursor.as_ref(),
        )
        .map_err(|e| (t.label.clone(), e))];
    }
    let workers = tasks.len().min(GIT_PROBE_MAX_WORKERS);
    let next = AtomicUsize::new(0);
    let results: std::sync::Mutex<
        HashMap<usize, std::result::Result<RepoProbeOutput, (String, anyhow::Error)>>,
    > = std::sync::Mutex::new(HashMap::with_capacity(tasks.len()));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let tasks_ref = &tasks;
            let next_ref = &next;
            let res_ref = &results;
            scope.spawn(move || loop {
                let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                if idx >= tasks_ref.len() {
                    break;
                }
                let t = &tasks_ref[idx];
                let out = probe_repo_incremental(
                    &t.project_id,
                    &t.repo_dir,
                    t.cached_snap.as_ref(),
                    t.cached_cursor.as_ref(),
                )
                .map_err(|e| (t.label.clone(), e));
                res_ref.lock().unwrap().insert(idx, out);
            });
        }
    });
    let mut map = results.into_inner().unwrap();
    (0..tasks.len())
        .filter_map(|i| map.remove(&i))
        .collect()
}

pub fn refresh_single_repo_git(store: &Store, project_id: &str, repo_dir: &Path) -> Result<usize> {
    let (cached_snap, cached_cursor) = store.load_git_scan_caches(project_id)?;
    let out = probe_repo_incremental(
        project_id,
        repo_dir,
        cached_snap.as_ref(),
        cached_cursor.as_ref(),
    )?;
    store.save_git_scan_batch(&[(out.status, out.commits, out.cursor)])
}

pub fn probe_repo_incremental(
    project_id: &str,
    repo_dir: &Path,
    cached_snap: Option<&GitStatusSnapshot>,
    cached_cursor: Option<&(String, i32, usize)>,
) -> Result<RepoProbeOutput> {
    if !repo_dir.join(".git").exists() {
        return Err(anyhow!("路径不是有效的 Git 仓库: {}", repo_dir.display()));
    }
    let head_hash = read_head_hash_fast(repo_dir);
    let mut status = probe_git_status_with_cache(project_id, repo_dir, head_hash.as_deref(), cached_snap)?;

    let cursor_usable = cached_cursor.filter(|(h, since_days, max_count)| {
        *since_days >= COMMIT_SCAN_SINCE_DAYS
            && *max_count >= COMMIT_SCAN_MAX_COUNT
            && is_valid_git_hash(h)
    });

    let (commits, new_cursor, commits_changed) = match (head_hash.as_deref(), cursor_usable) {
        (Some(cur_h), Some((old_h, _, _))) if old_h == cur_h => {
            (Vec::new(), None, false)
        }
        (Some(cur_h), Some((old_h, _, _))) => {
            let range = format!("{old_h}..HEAD");
            match collect_commits_for_range(project_id, repo_dir, &range, COMMIT_SCAN_MAX_COUNT) {
                Ok(delta) => {
                    let changed = !delta.is_empty();
                    (
                        delta,
                        Some((
                            cur_h.to_string(),
                            COMMIT_SCAN_SINCE_DAYS,
                            COMMIT_SCAN_MAX_COUNT,
                        )),
                        changed,
                    )
                }
                Err(_) => {
                    let full = collect_recent_commits(
                        project_id,
                        repo_dir,
                        COMMIT_SCAN_SINCE_DAYS,
                        COMMIT_SCAN_MAX_COUNT,
                    )?;
                    let changed = !full.is_empty();
                    (
                        full,
                        Some((
                            cur_h.to_string(),
                            COMMIT_SCAN_SINCE_DAYS,
                            COMMIT_SCAN_MAX_COUNT,
                        )),
                        changed,
                    )
                }
            }
        }
        _ => {
            let full = collect_recent_commits(
                project_id,
                repo_dir,
                COMMIT_SCAN_SINCE_DAYS,
                COMMIT_SCAN_MAX_COUNT,
            )?;
            let changed = !full.is_empty();
            let cur = head_hash
                .clone()
                .or_else(|| full.first().map(|c| c.hash.clone()))
                .filter(|h| is_valid_git_hash(h))
                .map(|h| (h, COMMIT_SCAN_SINCE_DAYS, COMMIT_SCAN_MAX_COUNT));
            (full, cur, changed)
        }
    };

    if status.last_commit_hash.is_none() {
        let matched_head = commits.first().filter(|c| match head_hash.as_deref() {
            Some(h) => c.hash == h,
            None => true,
        });
        if let Some(c) = matched_head {
            status.last_commit_hash = Some(c.hash.clone());
            status.last_commit_subject = Some(c.subject.clone());
            status.last_commit_at = Some(c.committed_at.clone());
        } else if let Some((h, subj, at)) = read_last_commit_git(repo_dir) {
            status.last_commit_hash = Some(h);
            status.last_commit_subject = Some(subj);
            status.last_commit_at = Some(at);
        }
    }

    let final_cursor = new_cursor.or_else(|| {
        if head_hash.is_none() {
            status
                .last_commit_hash
                .as_ref()
                .filter(|h| is_valid_git_hash(h))
                .map(|h| (h.clone(), COMMIT_SCAN_SINCE_DAYS, COMMIT_SCAN_MAX_COUNT))
        } else {
            None
        }
    });

    Ok(RepoProbeOutput {
        project_id: project_id.to_string(),
        status,
        commits,
        cursor: final_cursor,
        commits_changed,
    })
}

fn read_last_commit_git(repo_dir: &Path) -> Option<(String, String, String)> {
    run_git_text_ro(repo_dir, &["log", "-1", "--format=%H%x1f%aI%x1f%s"])
        .ok()
        .and_then(|line| {
            let parts: Vec<&str> = line.trim().split('\x1f').collect();
            if parts.len() >= 3 {
                Some((
                    parts[0].to_string(),
                    parts[2].to_string(),
                    canonical_utc(parts[1]),
                ))
            } else {
                None
            }
        })
}

fn probe_git_status_with_cache(
    project_id: &str,
    repo_dir: &Path,
    head_hash: Option<&str>,
    cached_snap: Option<&GitStatusSnapshot>,
) -> Result<GitStatusSnapshot> {
    let raw = run_git_text_ro(repo_dir, &["status", "--porcelain=v2", "--branch"])?;
    let mut branch = String::new();
    let mut ahead = 0i32;
    let mut behind = 0i32;
    let mut staged_count = 0i32;
    let mut modified_count = 0i32;
    let mut untracked_count = 0i32;
    let mut dirty_files = Vec::new();

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("# branch.head ") {
            branch = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            for part in rest.split_whitespace() {
                if let Some(a) = part.strip_prefix('+') {
                    ahead = a.parse().unwrap_or(0);
                } else if let Some(b) = part.strip_prefix('-') {
                    behind = b.parse().unwrap_or(0);
                }
            }
        } else if let Some(rest) = line.strip_prefix("? ") {
            untracked_count += 1;
            if dirty_files.len() < 80 {
                dirty_files.push(GitDirtyFile {
                    status: "untracked".to_string(),
                    path: rest.trim().to_string(),
                });
            }
        } else if line.starts_with("1 ") || line.starts_with("2 ") || line.starts_with("u ") {
            let cols: Vec<&str> = line.splitn(9, ' ').collect();
            if cols.len() >= 9 {
                let xy = cols[1].as_bytes();
                let x = xy.first().copied().unwrap_or(b'.');
                let y = xy.get(1).copied().unwrap_or(b'.');
                let staged = x != b'.';
                let unstaged = y != b'.';
                if staged {
                    staged_count += 1;
                }
                if unstaged {
                    modified_count += 1;
                }
                if dirty_files.len() < 80 {
                    let status_label = match (staged, unstaged) {
                        (true, true) => "staged+modified",
                        (true, false) => "staged",
                        _ => "modified",
                    };
                    let path = cols[8].split('\t').next().unwrap_or(cols[8]).trim().to_string();
                    dirty_files.push(GitDirtyFile {
                        status: status_label.to_string(),
                        path,
                    });
                }
            }
        }
    }

    if branch.is_empty() {
        branch = "HEAD".to_string();
    }

    let stash_count = count_stash_fast(repo_dir).unwrap_or_else(|| {
        run_git_text_ro(repo_dir, &["stash", "list"])
            .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count() as i32)
            .unwrap_or(0)
    });

    let (last_commit_hash, last_commit_subject, last_commit_at) = match (head_hash, cached_snap) {
        (Some(cur_h), Some(prev))
            if prev.last_commit_hash.as_deref() == Some(cur_h)
                && prev.last_commit_subject.is_some()
                && prev.last_commit_at.is_some() =>
        {
            (
                prev.last_commit_hash.clone(),
                prev.last_commit_subject.clone(),
                prev.last_commit_at.clone(),
            )
        }
        _ => (None, None, None),
    };

    Ok(GitStatusSnapshot {
        project_id: project_id.to_string(),
        branch,
        ahead,
        behind,
        staged_count,
        modified_count,
        untracked_count,
        stash_count,
        dirty_files,
        last_commit_hash,
        last_commit_subject,
        last_commit_at,
        checked_at: now_utc_iso(),
    })
}

fn parse_git_log_numstat(project_id: &str, out: &str) -> Vec<GitCommitRecord> {
    let mut commits: Vec<GitCommitRecord> = Vec::new();
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("__KF_COMMIT__\x1f") {
            let parts: Vec<&str> = rest.split('\x1f').collect();
            if parts.len() >= 5 {
                commits.push(GitCommitRecord {
                    project_id: project_id.to_string(),
                    hash: parts[0].to_string(),
                    short_hash: parts[1].to_string(),
                    author: parts[2].to_string(),
                    committed_at: canonical_utc(parts[3]),
                    subject: parts[4].to_string(),
                    additions: 0,
                    deletions: 0,
                    files: Vec::new(),
                });
            }
        } else if !line.trim().is_empty() {
            if let Some(cur) = commits.last_mut() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 3 {
                    cur.additions += parts[0].parse::<i32>().unwrap_or(0);
                    cur.deletions += parts[1].parse::<i32>().unwrap_or(0);
                    if cur.files.len() < 30 {
                        cur.files.push(parts[2].trim().to_string());
                    }
                }
            }
        }
    }
    commits
}

fn collect_commits_for_range(
    project_id: &str,
    repo_dir: &Path,
    range: &str,
    max_count: usize,
) -> Result<Vec<GitCommitRecord>> {
    let max_arg = format!("--max-count={max_count}");
    let out = run_git_text_ro(
        repo_dir,
        &[
            "log",
            range,
            &max_arg,
            "--numstat",
            "--format=__KF_COMMIT__%x1f%H%x1f%h%x1f%an%x1f%aI%x1f%s",
        ],
    )?;
    Ok(parse_git_log_numstat(project_id, &out))
}

pub fn collect_recent_commits(
    project_id: &str,
    repo_dir: &Path,
    since_days: i32,
    max_count: usize,
) -> Result<Vec<GitCommitRecord>> {
    let since_arg = format!("--since={since_days}.days");
    let max_arg = format!("--max-count={max_count}");
    let out = match run_git_text_ro(
        repo_dir,
        &[
            "log",
            &since_arg,
            &max_arg,
            "--numstat",
            "--format=__KF_COMMIT__%x1f%H%x1f%h%x1f%an%x1f%aI%x1f%s",
        ],
    ) {
        Ok(s) => s,
        Err(_) => return Ok(Vec::new()), // Empty repo without commits yet
    };
    Ok(parse_git_log_numstat(project_id, &out))
}

pub fn list_branch_commits_ahead_of(
    repo_dir: &Path,
    base_branch: &str,
) -> Result<Vec<(String, String)>> {
    let range = format!("{base_branch}..HEAD");
    let text = run_git_text(repo_dir, &["log", &range, "--format=%h%x1f%s", "--max-count=40"])
        .or_else(|_| {
            run_git_text(repo_dir, &["log", "-10", "--format=%h%x1f%s"])
        })?;
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() >= 2 {
            out.push((parts[0].to_string(), parts[1].to_string()));
        }
    }
    Ok(out)
}

pub fn git_pull_ff(repo_dir: &Path) -> Result<String> {
    run_git_text(repo_dir, &["pull", "--ff-only"])
}

pub fn open_in_editor(path: &Path, editor: &str) -> Result<()> {
    match editor {
        "explorer" => {
            open::that(path)?;
            Ok(())
        }
        "cursor" => {
            #[cfg(windows)]
            {
                let mut cmd = Command::new("cmd");
                cmd.args(["/C", "cursor", &path.to_string_lossy()]);
                cmd.creation_flags(CREATE_NO_WINDOW);
                cmd.spawn()?;
                Ok(())
            }
            #[cfg(not(windows))]
            {
                Command::new("cursor").arg(path).spawn()?;
                Ok(())
            }
        }
        _ => {
            #[cfg(windows)]
            {
                let mut cmd = Command::new("cmd");
                cmd.args(["/C", "code", &path.to_string_lossy()]);
                cmd.creation_flags(CREATE_NO_WINDOW);
                cmd.spawn()?;
                Ok(())
            }
            #[cfg(not(windows))]
            {
                Command::new("code").arg(path).spawn()?;
                Ok(())
            }
        }
    }
}

pub fn open_in_terminal(path: &Path, terminal: &str, initial_cmd: Option<&str>) -> Result<()> {
    #[cfg(windows)]
    {
        let dir_str = path.to_string_lossy().to_string();
        match terminal {
            "pwsh" => {
                let mut args = vec!["-NoExit".to_string(), "-Command".to_string()];
                if let Some(c) = initial_cmd {
                    args.push(format!("Set-Location -LiteralPath '{}'; {}", dir_str.replace('\'', "''"), c));
                } else {
                    args.push(format!("Set-Location -LiteralPath '{}'", dir_str.replace('\'', "''")));
                }
                Command::new("powershell").args(args).spawn()?;
            }
            "cmd" => {
                let mut args = vec!["/K".to_string()];
                if let Some(c) = initial_cmd {
                    args.push(format!("cd /d \"{}\" && {}", dir_str, c));
                } else {
                    args.push(format!("cd /d \"{}\"", dir_str));
                }
                Command::new("cmd").args(args).spawn()?;
            }
            _ => {
                let mut cmd = Command::new("wt");
                cmd.args(["-d", &dir_str]);
                if let Some(c) = initial_cmd {
                    cmd.args(["powershell", "-NoExit", "-Command", c]);
                }
                if cmd.spawn().is_err() {
                    let mut fallback = Command::new("powershell");
                    let body = if let Some(c) = initial_cmd {
                        format!("Set-Location -LiteralPath '{}'; {}", dir_str.replace('\'', "''"), c)
                    } else {
                        format!("Set-Location -LiteralPath '{}'", dir_str.replace('\'', "''"))
                    };
                    fallback.args(["-NoExit", "-Command", &body]).spawn()?;
                }
            }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (terminal, initial_cmd);
        open::that(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_remote_urls() {
        assert_eq!(
            parse_github_repo_slug("https://github.com/gameknife/KeepPace.git"),
            Some("gameknife/KeepPace".to_string())
        );
        assert_eq!(
            parse_github_repo_slug("git@github.com:gameknife/KeepDesk.git"),
            Some("gameknife/KeepDesk".to_string())
        );
        assert_eq!(
            parse_github_repo_slug("https://github.com/gameknife/KeepWise/"),
            Some("gameknife/KeepWise".to_string())
        );
        assert_eq!(parse_github_repo_slug("https://gitlab.com/a/b.git"), None);
    }

    #[test]
    fn reads_git_metadata_directly_and_scans_incrementally() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("demo");
        fs::create_dir_all(&repo).unwrap();
        run_git_text(&repo, &["init"]).unwrap();
        run_git_text(&repo, &["config", "user.email", "dev@example.com"]).unwrap();
        run_git_text(&repo, &["config", "user.name", "Dev"]).unwrap();
        run_git_text(
            &repo,
            &["remote", "add", "origin", "https://github.com/acme/demo.git"],
        )
        .unwrap();

        fs::write(repo.join("a.txt"), "hello\n").unwrap();
        run_git_text(&repo, &["add", "a.txt"]).unwrap();
        run_git_text(&repo, &["commit", "-m", "init commit"]).unwrap();

        assert_eq!(
            read_origin_url_fast(&repo).as_deref(),
            Some("https://github.com/acme/demo.git")
        );
        assert_eq!(count_stash_fast(&repo), Some(0));
        let h1 = read_head_hash_fast(&repo).unwrap();

        let store = Store::open_in_dir(tmp.path().join("app")).unwrap();
        let (proj, changed1) = store
            .upsert_project_with_change(UpsertProjectInput {
                id: None,
                name: "demo".into(),
                description: None,
                group_name: Some("个人项目".into()),
                lifecycle_status: None,
                github_repo: Some("acme/demo".into()),
                local_path: Some(repo.to_string_lossy().to_string()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        assert!(changed1);

        // Re-upserting identical project metadata must NOT churn updated_at or report change
        let (_, changed2) = store
            .upsert_project_with_change(UpsertProjectInput {
                id: None,
                name: "demo".into(),
                description: None,
                group_name: Some("个人项目".into()),
                lifecycle_status: None,
                github_repo: Some("acme/demo".into()),
                local_path: Some(repo.to_string_lossy().to_string()),
                alias_paths: None,
                progress_mode: None,
                progress_value: None,
                pinned: None,
            })
            .unwrap();
        assert!(!changed2);

        // 1st scan: collects initial commit and stores cursor
        let out1 = probe_repo_incremental(&proj.id, &repo, None, None).unwrap();
        assert_eq!(out1.commits.len(), 1);
        assert_eq!(out1.status.last_commit_hash.as_deref(), Some(h1.as_str()));
        assert_eq!(out1.status.last_commit_subject.as_deref(), Some("init commit"));
        store
            .save_git_scan_batch(&[(out1.status.clone(), out1.commits, out1.cursor)])
            .unwrap();

        // 2nd scan with unchanged HEAD: skips git log completely (0 commits returned)
        let (snap2, cur2) = store.load_git_scan_caches(&proj.id).unwrap();
        let out2 =
            probe_repo_incremental(&proj.id, &repo, snap2.as_ref(), cur2.as_ref()).unwrap();
        assert!(out2.commits.is_empty());
        assert!(!out2.commits_changed);
        assert_eq!(out2.status.last_commit_hash.as_deref(), Some(h1.as_str()));
        assert_eq!(out2.status.last_commit_subject.as_deref(), Some("init commit"));

        // Add 2nd commit: incremental range fetches ONLY the 1 new commit
        fs::write(repo.join("b.txt"), "world\n").unwrap();
        run_git_text(&repo, &["add", "b.txt"]).unwrap();
        run_git_text(&repo, &["commit", "-m", "second commit"]).unwrap();
        let h2 = read_head_hash_fast(&repo).unwrap();
        assert_ne!(h1, h2);

        let out3 =
            probe_repo_incremental(&proj.id, &repo, snap2.as_ref(), cur2.as_ref()).unwrap();
        assert_eq!(out3.commits.len(), 1);
        assert_eq!(out3.commits[0].subject, "second commit");
        assert_eq!(out3.status.last_commit_hash.as_deref(), Some(h2.as_str()));
        assert_eq!(
            out3.status.last_commit_subject.as_deref(),
            Some("second commit")
        );
        store
            .save_git_scan_batch(&[(out3.status, out3.commits, out3.cursor)])
            .unwrap();

        // Deduplicated root scan does not double-count commits or re-scan duplicate project paths
        let rep = scan_and_register_roots(&store, &[tmp.path().to_path_buf()], true).unwrap();
        assert_eq!(rep.commits_indexed, 0);
        assert!(!rep.projects_changed);
    }
}
