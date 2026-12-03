use crate::git_scanner::list_branch_commits_ahead_of;
use crate::models::*;
use crate::store::Store;
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, AUTHORIZATION, ETAG, IF_NONE_MATCH, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const GITHUB_API: &str = "https://api.github.com";
const UA: &str = "KeepFlow/0.1 (KeepSuite)";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredGithubCreds {
    token: String,
    username: Option<String>,
    avatar_url: Option<String>,
    updated_at: String,
}

pub struct GithubClient {
    creds_path: PathBuf,
    http: Client,
}

impl GithubClient {
    pub fn new(root_dir: &Path) -> Result<Self> {
        let creds_path = root_dir.join(".private").join("github").join("token.json");
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .context("初始化 GitHub HTTP 客户端失败")?;
        Ok(Self { creds_path, http })
    }

    fn load_creds(&self) -> Option<StoredGithubCreds> {
        let raw = fs::read_to_string(&self.creds_path).ok()?;
        let creds: StoredGithubCreds = serde_json::from_str(&raw).ok()?;
        if creds.token.trim().is_empty() {
            None
        } else {
            Some(creds)
        }
    }

    pub fn save_token(&self, token: &str, store: &Store) -> Result<GhAuthStatus> {
        let clean = token.trim();
        if clean.is_empty() {
            return Err(anyhow!("GitHub Token 不能为空"));
        }
        let (status, body, rate_rem, rate_lim) =
            self.raw_get_with_token(&format!("{GITHUB_API}/user"), clean, None)?;
        if status == 401 {
            return Err(anyhow!("GitHub Token 无效或已过期（HTTP 401）"));
        }
        if !(200..300).contains(&status) {
            return Err(anyhow!("校验 GitHub Token 失败（HTTP {status}）"));
        }
        let user: Value = serde_json::from_str(&body)?;
        let username = user
            .get("login")
            .and_then(Value::as_str)
            .map(|s| s.to_string());
        let avatar_url = user
            .get("avatar_url")
            .and_then(Value::as_str)
            .map(|s| s.to_string());

        if let Some(parent) = self.creds_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let creds = StoredGithubCreds {
            token: clean.to_string(),
            username: username.clone(),
            avatar_url: avatar_url.clone(),
            updated_at: Utc::now().to_rfc3339(),
        };
        fs::write(&self.creds_path, serde_json::to_string_pretty(&creds)?)?;
        let last_sync = store.get_kv("github_last_sync_at").ok().flatten();

        Ok(GhAuthStatus {
            configured: true,
            username,
            avatar_url,
            rate_remaining: rate_rem,
            rate_limit: rate_lim,
            last_sync_at: last_sync,
        })
    }

    pub fn clear_token(&self) -> Result<()> {
        if self.creds_path.exists() {
            fs::remove_file(&self.creds_path)?;
        }
        Ok(())
    }

    pub fn auth_status(&self, store: &Store) -> GhAuthStatus {
        let last_sync = store.get_kv("github_last_sync_at").ok().flatten();
        match self.load_creds() {
            Some(c) => GhAuthStatus {
                configured: true,
                username: c.username,
                avatar_url: c.avatar_url,
                rate_remaining: store
                    .get_kv("github_rate_remaining")
                    .ok()
                    .flatten()
                    .and_then(|s| s.parse().ok()),
                rate_limit: store
                    .get_kv("github_rate_limit")
                    .ok()
                    .flatten()
                    .and_then(|s| s.parse().ok()),
                last_sync_at: last_sync,
            },
            None => GhAuthStatus {
                configured: false,
                username: None,
                avatar_url: None,
                rate_remaining: None,
                rate_limit: None,
                last_sync_at: last_sync,
            },
        }
    }

    fn require_token(&self) -> Result<String> {
        self.load_creds()
            .map(|c| c.token)
            .ok_or_else(|| anyhow!("请先在设置中配置 GitHub Personal Access Token"))
    }

    fn raw_get_with_token(
        &self,
        url: &str,
        token: &str,
        etag: Option<&str>,
    ) -> Result<(u16, String, Option<i64>, Option<i64>)> {
        let mut req = self
            .http
            .get(url)
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if !token.is_empty() {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        if let Some(et) = etag {
            req = req.header(IF_NONE_MATCH, et);
        }
        let resp = req.send().context("请求 GitHub API 失败")?;
        let status = resp.status().as_u16();
        let rate_rem = resp
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok());
        let rate_lim = resp
            .headers()
            .get("x-ratelimit-limit")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok());
        let body = resp.text().unwrap_or_default();
        Ok((status, body, rate_rem, rate_lim))
    }

    fn cached_get_json(&self, store: &Store, url: &str) -> Result<Option<Value>> {
        let token = self.load_creds().map(|c| c.token).unwrap_or_default();
        let etag = store.get_etag(url).ok().flatten();
        let mut req = self
            .http
            .get(url)
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if !token.is_empty() {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        if let Some(ref et) = etag {
            req = req.header(IF_NONE_MATCH, et.as_str());
        }
        let resp = req.send().context("请求 GitHub API 失败")?;
        let status = resp.status().as_u16();
        if let Some(rem) = resp
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
        {
            let _ = store.set_kv("github_rate_remaining", rem);
        }
        if let Some(lim) = resp
            .headers()
            .get("x-ratelimit-limit")
            .and_then(|v| v.to_str().ok())
        {
            let _ = store.set_kv("github_rate_limit", lim);
        }
        if status == 304 {
            return Ok(None); // Not modified
        }
        if status == 404 {
            return Err(anyhow!("仓库不存在或当前 Token 无权限访问（404）"));
        }
        if status == 403 {
            return Err(anyhow!("GitHub API 限流或权限不足（403）"));
        }
        if !(200..300).contains(&status) {
            return Err(anyhow!("GitHub API 返回状态码 {status}"));
        }
        if let Some(new_etag) = resp.headers().get(ETAG).and_then(|v| v.to_str().ok()) {
            let _ = store.set_etag(url, new_etag);
        }
        let val: Value = resp.json().context("解析 GitHub JSON 响应失败")?;
        Ok(Some(val))
    }

    pub fn sync_project(&self, store: &Store, project: &ProjectRecord) -> Result<()> {
        let Some(ref repo) = project.github_repo else {
            return Ok(());
        };
        let repo = repo.trim();
        if repo.is_empty() {
            return Ok(());
        }

        // 1. Repo metadata
        let repo_url = format!("{GITHUB_API}/repos/{repo}");
        if let Some(meta) = self.cached_get_json(store, &repo_url)? {
            let desc = meta.get("description").and_then(Value::as_str);
            let default_branch = meta.get("default_branch").and_then(Value::as_str);
            let is_private = meta.get("private").and_then(Value::as_bool).unwrap_or(false);
            let stars = meta
                .get("stargazers_count")
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32;
            store.update_project_github_meta(&project.id, desc, default_branch, is_private, stars)?;
        }

        // 2. Issues (state=all, recent 50, excluding PRs)
        let issues_url =
            format!("{GITHUB_API}/repos/{repo}/issues?state=all&per_page=50&sort=updated");
        if let Some(val) = self.cached_get_json(store, &issues_url)? {
            let mut issues = Vec::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    if item.get("pull_request").is_some() {
                        continue;
                    }
                    issues.push(parse_issue_json(&project.id, &project.name, repo, item));
                }
            }
            store.replace_project_issues(&project.id, &issues)?;
        }

        // 3. Pull requests (state=all, recent 30)
        let prs_url =
            format!("{GITHUB_API}/repos/{repo}/pulls?state=all&per_page=30&sort=updated&direction=desc");
        if let Some(val) = self.cached_get_json(store, &prs_url)? {
            let mut prs = Vec::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    let mut pr = parse_pr_json(&project.id, &project.name, repo, item);
                    if pr.state == "open" && !pr.head_sha.is_empty() {
                        if let Ok((ci_status, checks)) =
                            self.fetch_check_runs(repo, &pr.head_sha)
                        {
                            pr.ci_status = ci_status;
                            pr.checks = checks;
                        }
                    }
                    prs.push(pr);
                }
            }
            store.replace_project_prs(&project.id, &prs)?;
        }

        // 4. Milestones
        let ms_url = format!("{GITHUB_API}/repos/{repo}/milestones?state=all&per_page=20");
        if let Ok(Some(val)) = self.cached_get_json(store, &ms_url) {
            let mut milestones = Vec::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    milestones.push(GhMilestoneRecord {
                        project_id: project.id.clone(),
                        number: item.get("number").and_then(Value::as_i64).unwrap_or(0),
                        title: item
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        state: item
                            .get("state")
                            .and_then(Value::as_str)
                            .unwrap_or("open")
                            .to_string(),
                        open_issues: item
                            .get("open_issues")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32,
                        closed_issues: item
                            .get("closed_issues")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32,
                        due_on: item
                            .get("due_on")
                            .and_then(Value::as_str)
                            .map(|s| s.to_string()),
                    });
                }
            }
            store.replace_project_milestones(&project.id, &milestones)?;
        }

        // 5. Releases
        let rel_url = format!("{GITHUB_API}/repos/{repo}/releases?per_page=10");
        if let Ok(Some(val)) = self.cached_get_json(store, &rel_url) {
            let mut releases = Vec::new();
            if let Some(arr) = val.as_array() {
                for item in arr {
                    let tag = item
                        .get("tag_name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if tag.is_empty() {
                        continue;
                    }
                    releases.push(GhReleaseRecord {
                        project_id: project.id.clone(),
                        project_name: project.name.clone(),
                        repo: repo.to_string(),
                        tag_name: tag.clone(),
                        name: item
                            .get("name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&tag)
                            .to_string(),
                        published_at: item
                            .get("published_at")
                            .or_else(|| item.get("created_at"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        html_url: item
                            .get("html_url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
            store.replace_project_releases(&project.id, &releases)?;
        }

        Ok(())
    }

    pub fn sync_all_projects(&self, store: &Store) -> Result<(i32, Vec<String>)> {
        let list = store.list_projects_with_paths()?;
        let mut synced = 0i32;
        let mut warnings = Vec::new();
        for (proj, _, _) in list {
            if proj.github_repo.is_none() || proj.lifecycle_status == "archived" {
                continue;
            }
            match self.sync_project(store, &proj) {
                Ok(()) => synced += 1,
                Err(e) => warnings.push(format!("{}: {e}", proj.name)),
            }
        }
        let _ = store.set_kv("github_last_sync_at", &Utc::now().to_rfc3339());
        Ok((synced, warnings))
    }

    fn fetch_check_runs(&self, repo: &str, sha: &str) -> Result<(String, Vec<GhCheckRun>)> {
        let token = self.load_creds().map(|c| c.token).unwrap_or_default();
        let url = format!("{GITHUB_API}/repos/{repo}/commits/{sha}/check-runs?per_page=30");
        let (status, body, _, _) = self.raw_get_with_token(&url, &token, None)?;
        if !(200..300).contains(&status) {
            return Ok(("unknown".to_string(), Vec::new()));
        }
        let val: Value = serde_json::from_str(&body)?;
        let mut checks = Vec::new();
        let mut any_fail = false;
        let mut any_pending = false;
        let mut any_success = false;
        if let Some(arr) = val.get("check_runs").and_then(Value::as_array) {
            for item in arr {
                let st = item
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("queued")
                    .to_string();
                let conc = item
                    .get("conclusion")
                    .and_then(Value::as_str)
                    .map(|s| s.to_string());
                if st != "completed" {
                    any_pending = true;
                } else {
                    match conc.as_deref() {
                        Some("failure" | "timed_out" | "cancelled" | "action_required") => {
                            any_fail = true;
                        }
                        Some("success") => any_success = true,
                        _ => {}
                    }
                }
                checks.push(GhCheckRun {
                    name: item
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("check")
                        .to_string(),
                    status: st,
                    conclusion: conc,
                    html_url: item
                        .get("html_url")
                        .and_then(Value::as_str)
                        .map(|s| s.to_string()),
                });
            }
        }
        let agg = if any_fail {
            "failure"
        } else if any_pending {
            "pending"
        } else if any_success {
            "success"
        } else if checks.is_empty() {
            "unknown"
        } else {
            "neutral"
        };
        Ok((agg.to_string(), checks))
    }

    pub fn create_issue(&self, store: &Store, input: CreateIssueInput) -> Result<GhIssueRecord> {
        let token = self.require_token()?;
        let proj = store
            .get_project(&input.project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;

        let mut payload = json!({
            "title": input.title.trim(),
            "body": input.body,
        });
        if !input.labels.is_empty() {
            payload["labels"] = json!(input.labels);
        }
        if let Some(ms) = input.milestone_number {
            payload["milestone"] = json!(ms);
        }

        let resp = self
            .http
            .post(format!("{GITHUB_API}/repos/{repo}/issues"))
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&payload)
            .send()
            .context("发起 Issue 请求失败")?;

        if !resp.status().is_success() {
            let st = resp.status().as_u16();
            let err_txt = resp.text().unwrap_or_default();
            return Err(anyhow!("创建 Issue 失败（HTTP {st}）: {err_txt}"));
        }
        let val: Value = resp.json()?;
        let issue = parse_issue_json(&proj.id, &proj.name, repo, &val);
        store.upsert_single_issue(&issue)?;
        if let Some(ref note_id) = input.source_note_id {
            let _ = store.link_note_to_issue(note_id, &issue.html_url);
        }
        Ok(issue)
    }

    pub fn update_issue_state(
        &self,
        store: &Store,
        project_id: &str,
        number: i64,
        state: &str,
    ) -> Result<GhIssueRecord> {
        let token = self.require_token()?;
        let proj = store
            .get_project(project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;

        let resp = self
            .http
            .patch(format!("{GITHUB_API}/repos/{repo}/issues/{number}"))
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&json!({ "state": state }))
            .send()
            .context("更新 Issue 状态失败")?;

        if !resp.status().is_success() {
            let st = resp.status().as_u16();
            return Err(anyhow!("更新 Issue 状态失败（HTTP {st}）"));
        }
        let val: Value = resp.json()?;
        let issue = parse_issue_json(&proj.id, &proj.name, repo, &val);
        store.upsert_single_issue(&issue)?;
        Ok(issue)
    }

    pub fn post_comment(
        &self,
        store: &Store,
        project_id: &str,
        number: i64,
        body: &str,
    ) -> Result<GhComment> {
        let token = self.require_token()?;
        let proj = store
            .get_project(project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;

        let resp = self
            .http
            .post(format!("{GITHUB_API}/repos/{repo}/issues/{number}/comments"))
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&json!({ "body": body }))
            .send()
            .context("发表评论失败")?;

        if !resp.status().is_success() {
            let st = resp.status().as_u16();
            return Err(anyhow!("发表评论失败（HTTP {st}）"));
        }
        let val: Value = resp.json()?;
        Ok(parse_comment_json(&val))
    }

    pub fn fetch_pr_detail(
        &self,
        store: &Store,
        project_id: &str,
        number: i64,
    ) -> Result<GhPrDetail> {
        let proj = store
            .get_project(project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;
        let token = self.load_creds().map(|c| c.token).unwrap_or_default();

        let (st, body, _, _) =
            self.raw_get_with_token(&format!("{GITHUB_API}/repos/{repo}/pulls/{number}"), &token, None)?;
        if !(200..300).contains(&st) {
            return Err(anyhow!("读取 PR #{number} 详情失败（HTTP {st}）"));
        }
        let pr_val: Value = serde_json::from_str(&body)?;
        let mut pr = parse_pr_json(&proj.id, &proj.name, repo, &pr_val);
        if !pr.head_sha.is_empty() {
            if let Ok((ci, checks)) = self.fetch_check_runs(repo, &pr.head_sha) {
                pr.ci_status = ci;
                pr.checks = checks;
            }
        }

        // Changed files
        let mut files = Vec::new();
        if let Ok((200..=299, fbody, _, _)) = self.raw_get_with_token(
            &format!("{GITHUB_API}/repos/{repo}/pulls/{number}/files?per_page=50"),
            &token,
            None,
        ) {
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&fbody) {
                for item in arr {
                    files.push(GhPrFileDiff {
                        filename: item
                            .get("filename")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        status: item
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("modified")
                            .to_string(),
                        additions: item
                            .get("additions")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32,
                        deletions: item
                            .get("deletions")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32,
                        patch: item
                            .get("patch")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
        }

        // Comments
        let mut comments = Vec::new();
        if let Ok((200..=299, cbody, _, _)) = self.raw_get_with_token(
            &format!("{GITHUB_API}/repos/{repo}/issues/{number}/comments?per_page=40"),
            &token,
            None,
        ) {
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&cbody) {
                for item in arr {
                    comments.push(parse_comment_json(&item));
                }
            }
        }

        Ok(GhPrDetail {
            pr,
            files,
            comments,
        })
    }

    pub fn merge_pr(
        &self,
        store: &Store,
        project_id: &str,
        number: i64,
        merge_method: &str,
    ) -> Result<String> {
        let token = self.require_token()?;
        let proj = store
            .get_project(project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;
        let method = match merge_method {
            "rebase" => "rebase",
            "merge" => "merge",
            _ => "squash",
        };
        let resp = self
            .http
            .put(format!("{GITHUB_API}/repos/{repo}/pulls/{number}/merge"))
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&json!({ "merge_method": method }))
            .send()
            .context("合并 PR 请求失败")?;

        let status = resp.status().as_u16();
        let txt = resp.text().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(anyhow!("合并 PR 失败（HTTP {status}）: {txt}"));
        }
        let _ = self.sync_project(store, &proj);
        Ok(format!("PR #{number} 已通过 {method} 成功合并"))
    }

    pub fn create_pr(&self, store: &Store, input: CreatePrInput) -> Result<GhPrRecord> {
        let token = self.require_token()?;
        let proj = store
            .get_project(&input.project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;

        let resp = self
            .http
            .post(format!("{GITHUB_API}/repos/{repo}/pulls"))
            .header(USER_AGENT, UA)
            .header(ACCEPT, "application/vnd.github+json")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&json!({
                "title": input.title.trim(),
                "body": input.body,
                "head": input.head_branch.trim(),
                "base": input.base_branch.trim(),
                "draft": input.draft,
            }))
            .send()
            .context("发起 PR 请求失败")?;

        if !resp.status().is_success() {
            let st = resp.status().as_u16();
            let err_txt = resp.text().unwrap_or_default();
            return Err(anyhow!("发起 PR 失败（HTTP {st}）: {err_txt}"));
        }
        let val: Value = resp.json()?;
        let pr = parse_pr_json(&proj.id, &proj.name, repo, &val);
        let _ = self.sync_project(store, &proj);
        Ok(pr)
    }

    pub fn suggest_pr_draft(&self, store: &Store, project_id: &str) -> Result<PrDraftSuggestion> {
        let ws = store.get_project_workspace(project_id)?;
        let base_branch = ws
            .card
            .project
            .default_branch
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let head_branch = ws
            .card
            .git
            .as_ref()
            .map(|g| g.branch.clone())
            .unwrap_or_else(|| "feat/update".to_string());

        let commits = if let Some(ref lp) = ws.card.primary_path {
            list_branch_commits_ahead_of(Path::new(lp), &base_branch).unwrap_or_default()
        } else {
            ws.recent_commits
                .iter()
                .take(8)
                .map(|c| (c.short_hash.clone(), c.subject.clone()))
                .collect()
        };

        let title = commits
            .first()
            .map(|(_, subj)| subj.clone())
            .unwrap_or_else(|| format!("Update from {head_branch}"));

        let mut body = String::from("## 变更摘要\n\n");
        if commits.is_empty() {
            body.push_str("- 请补充本次 PR 的主要改动\n");
        } else {
            for (short, subj) in commits.iter().take(15) {
                body.push_str(&format!("- `{short}` {subj}\n"));
            }
        }

        let recent_ai: Vec<&AiSessionSummary> = ws.sessions.iter().take(3).collect();
        if !recent_ai.is_empty() {
            body.push_str("\n## 关联 AI 协作脉络\n\n");
            for s in &recent_ai {
                body.push_str(&format!("- **[{}]** {}", s.source, s.title));
                if !s.summary.is_empty() {
                    body.push_str(&format!(" — {}", s.summary));
                }
                body.push('\n');
            }
        }

        Ok(PrDraftSuggestion {
            head_branch,
            base_branch,
            title,
            body,
            commit_count: commits.len() as i32,
            session_count: recent_ai.len() as i32,
        })
    }

    pub fn list_issue_comments(
        &self,
        store: &Store,
        project_id: &str,
        number: i64,
    ) -> Result<Vec<GhComment>> {
        let proj = store
            .get_project(project_id)?
            .ok_or_else(|| anyhow!("项目不存在"))?;
        let repo = proj
            .github_repo
            .as_deref()
            .ok_or_else(|| anyhow!("该项目未绑定 GitHub 仓库"))?;
        let token = self.load_creds().map(|c| c.token).unwrap_or_default();
        let (st, body, _, _) = self.raw_get_with_token(
            &format!("{GITHUB_API}/repos/{repo}/issues/{number}/comments?per_page=40"),
            &token,
            None,
        )?;
        if !(200..300).contains(&st) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&body) {
            for item in arr {
                out.push(parse_comment_json(&item));
            }
        }
        Ok(out)
    }
}

fn parse_issue_json(project_id: &str, project_name: &str, repo: &str, item: &Value) -> GhIssueRecord {
    let labels = item
        .get("labels")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|l| {
                    let name = l.get("name").and_then(Value::as_str)?;
                    let color = l
                        .get("color")
                        .and_then(Value::as_str)
                        .unwrap_or("8a5526");
                    Some(GhLabel {
                        name: name.to_string(),
                        color: color.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    GhIssueRecord {
        project_id: project_id.to_string(),
        project_name: project_name.to_string(),
        repo: repo.to_string(),
        number: item.get("number").and_then(Value::as_i64).unwrap_or(0),
        title: item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        body: item
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        state: item
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("open")
            .to_string(),
        author: item
            .get("user")
            .and_then(|u| u.get("login"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        labels,
        milestone: item
            .get("milestone")
            .and_then(|m| m.get("title"))
            .and_then(Value::as_str)
            .map(|s| s.to_string()),
        comments_count: item
            .get("comments")
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32,
        html_url: item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        created_at: item
            .get("created_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        updated_at: item
            .get("updated_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        closed_at: item
            .get("closed_at")
            .and_then(Value::as_str)
            .map(|s| s.to_string()),
    }
}

fn parse_pr_json(project_id: &str, project_name: &str, repo: &str, item: &Value) -> GhPrRecord {
    let merged_at = item
        .get("merged_at")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    let raw_state = item
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("open");
    let state = if merged_at.is_some() {
        "merged".to_string()
    } else {
        raw_state.to_string()
    };

    GhPrRecord {
        project_id: project_id.to_string(),
        project_name: project_name.to_string(),
        repo: repo.to_string(),
        number: item.get("number").and_then(Value::as_i64).unwrap_or(0),
        title: item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        body: item
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        state,
        draft: item.get("draft").and_then(Value::as_bool).unwrap_or(false),
        author: item
            .get("user")
            .and_then(|u| u.get("login"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        head_branch: item
            .get("head")
            .and_then(|h| h.get("ref"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        base_branch: item
            .get("base")
            .and_then(|b| b.get("ref"))
            .and_then(Value::as_str)
            .unwrap_or("main")
            .to_string(),
        head_sha: item
            .get("head")
            .and_then(|h| h.get("sha"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        additions: item
            .get("additions")
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32,
        deletions: item
            .get("deletions")
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32,
        changed_files: item
            .get("changed_files")
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32,
        mergeable_state: item
            .get("mergeable_state")
            .and_then(Value::as_str)
            .map(|s| s.to_string()),
        ci_status: "unknown".to_string(),
        checks: Vec::new(),
        html_url: item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        created_at: item
            .get("created_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        updated_at: item
            .get("updated_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        merged_at,
    }
}

fn parse_comment_json(item: &Value) -> GhComment {
    GhComment {
        id: item.get("id").and_then(Value::as_i64).unwrap_or(0),
        author: item
            .get("user")
            .and_then(|u| u.get("login"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        body: item
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        created_at: item
            .get("created_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        html_url: item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}
