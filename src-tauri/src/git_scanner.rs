use crate::models::{GitCommitRecord, GitDirtyFile, GitStatusSnapshot, UpsertProjectInput};
use crate::store::{canonical_utc, now_utc_iso, Store};
use anyhow::{anyhow, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git_cmd(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["-c", "core.quotepath=false"]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn run_git_text(dir: &Path, args: &[&str]) -> Result<String> {
    let out = git_cmd(dir).args(args).output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!("git {:?} 失败: {}", args, stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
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

pub fn scan_and_register_root(store: &Store, root_path: &Path) -> Result<(i32, i32, i32, Vec<String>)> {
    let repos = discover_git_repos_under(root_path, 2);
    let mut discovered = 0i32;
    let mut updated = 0i32;
    let mut commits_total = 0i32;
    let mut warnings = Vec::new();

    let existing_ids: BTreeSet<String> = store
        .list_projects_with_paths()?
        .into_iter()
        .map(|(p, _, _)| p.id)
        .collect();

    for repo_dir in repos {
        let folder_name = repo_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unnamed".to_string());
        let remote_url = run_git_text(&repo_dir, &["remote", "get-url", "origin"]).ok();
        let github_repo = remote_url
            .as_deref()
            .and_then(parse_github_repo_slug);
        let group_name = infer_project_group(&folder_name, github_repo.as_deref());

        match store.upsert_project(UpsertProjectInput {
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
            Ok(proj) => {
                if existing_ids.contains(&proj.id) {
                    updated += 1;
                } else {
                    discovered += 1;
                }
                match refresh_single_repo_git(store, &proj.id, &repo_dir) {
                    Ok(c) => commits_total += c as i32,
                    Err(e) => warnings.push(format!("{folder_name}: {e}")),
                }
            }
            Err(e) => warnings.push(format!("注册 {folder_name} 失败: {e}")),
        }
    }

    Ok((discovered, updated, commits_total, warnings))
}

pub fn refresh_single_repo_git(store: &Store, project_id: &str, repo_dir: &Path) -> Result<usize> {
    if !repo_dir.join(".git").exists() {
        return Err(anyhow!("路径不是有效的 Git 仓库: {}", repo_dir.display()));
    }
    let status = probe_git_status(project_id, repo_dir)?;
    store.save_git_status(&status)?;

    let commits = collect_recent_commits(project_id, repo_dir, 365, 220)?;
    let n = store.save_git_commits(&commits)?;
    Ok(n)
}

pub fn probe_git_status(project_id: &str, repo_dir: &Path) -> Result<GitStatusSnapshot> {
    let raw = run_git_text(repo_dir, &["status", "--porcelain=v2", "--branch"])?;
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

    let stash_count = run_git_text(repo_dir, &["stash", "list"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count() as i32)
        .unwrap_or(0);

    let (last_commit_hash, last_commit_subject, last_commit_at) = run_git_text(
        repo_dir,
        &["log", "-1", "--format=%H%x1f%aI%x1f%s"],
    )
    .ok()
    .and_then(|line| {
        let parts: Vec<&str> = line.trim().split('\x1f').collect();
        if parts.len() >= 3 {
            Some((
                Some(parts[0].to_string()),
                Some(parts[2].to_string()),
                Some(canonical_utc(parts[1])),
            ))
        } else {
            None
        }
    })
    .unwrap_or((None, None, None));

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

pub fn collect_recent_commits(
    project_id: &str,
    repo_dir: &Path,
    since_days: i32,
    max_count: usize,
) -> Result<Vec<GitCommitRecord>> {
    let since_arg = format!("--since={since_days}.days");
    let max_arg = format!("--max-count={max_count}");
    let out = match run_git_text(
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
    Ok(commits)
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
}
