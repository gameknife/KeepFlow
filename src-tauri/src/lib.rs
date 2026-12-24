mod chronicle;
mod git_scanner;
mod github;
mod models;
mod session_resume;
mod sessions;
mod store;
mod sync;

use github::GithubClient;
use keep_tauri_core::opener::open_external_url;
use keep_tauri_core::portable::resolve_executable_anchor_dir;
use keep_tauri_core::window::{build_suite_main_window, SuiteWindowOptions};
use models::*;
use std::path::Path;
use std::sync::Arc;
use store::Store;
use sync::KeepFlowSyncState;
use tauri::{async_runtime, Emitter, Manager, State};

#[tauri::command]
fn get_dashboard(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
) -> Result<DashboardOverview, String> {
    let auth = gh.auth_status(&store);
    store
        .get_dashboard_overview(auth)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_day_events(store: State<'_, Arc<Store>>, day_key: String) -> Result<Vec<TimelineEvent>, String> {
    store.list_day_events(&day_key).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_projects(store: State<'_, Arc<Store>>) -> Result<Vec<ProjectCardView>, String> {
    store.list_project_cards().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_project_workspace(
    store: State<'_, Arc<Store>>,
    project_id: String,
) -> Result<ProjectWorkspaceDetail, String> {
    store
        .get_project_workspace(&project_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_project(
    store: State<'_, Arc<Store>>,
    input: UpsertProjectInput,
) -> Result<ProjectRecord, String> {
    let (proj, changed) = store
        .upsert_project_with_change(input)
        .map_err(|e| e.to_string())?;
    if changed {
        let _ = store.rebind_sessions_with_projects(false);
    }
    Ok(proj)
}

#[tauri::command]
fn delete_project(store: State<'_, Arc<Store>>, project_id: String) -> Result<(), String> {
    store.delete_project(&project_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn merge_projects(
    store: State<'_, Arc<Store>>,
    project_ids: Vec<String>,
) -> Result<ProjectRecord, String> {
    store.merge_projects(&project_ids).map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan_workspace_and_sessions(
    store: State<'_, Arc<Store>>,
    force_sessions: Option<bool>,
) -> Result<ScanReport, String> {
    let store = Arc::clone(&store);
    let force = force_sessions.unwrap_or(false);
    async_runtime::spawn_blocking(move || {
        let settings = store.get_settings().map_err(|e| e.to_string())?;
        let mut warnings = Vec::new();
        let mut valid_roots = Vec::new();

        for root in &settings.scan_roots {
            let trimmed = root.trim();
            if trimmed.is_empty() {
                continue;
            }
            let p = Path::new(trimmed);
            if !p.exists() {
                warnings.push(format!("扫描目录不存在: {trimmed}"));
                continue;
            }
            valid_roots.push(p.to_path_buf());
        }

        let git_rep = git_scanner::scan_and_register_roots(&store, &valid_roots, true)
            .map_err(|e| e.to_string())?;
        let projects_discovered = git_rep.discovered;
        let projects_updated = git_rep.updated;
        let commits_indexed = git_rep.commits_indexed;
        let mut changed_project_ids = git_rep.changed_git_project_ids;
        warnings.extend(git_rep.warnings);

        let sess_rep = sessions::index_all_ai_sessions_detailed(
            &store,
            &settings,
            force,
            git_rep.projects_changed,
        )
        .map_err(|e| e.to_string())?;
        let sessions_indexed = sess_rep.sessions_indexed;
        changed_project_ids.extend(sess_rep.touched_projects);
        warnings.extend(sess_rep.warnings);

        let links_created = if force {
            store.rebuild_session_commit_links().unwrap_or(0) as i32
        } else {
            store
                .rebuild_session_commit_links_for_projects(Some(&changed_project_ids))
                .unwrap_or(0) as i32
        };

        Ok(ScanReport {
            projects_discovered,
            projects_updated,
            commits_indexed,
            sessions_indexed,
            links_created,
            warnings,
        })
    })
    .await
    .map_err(|e| format!("盘点扫描任务失败: {e}"))?
}

#[tauri::command]
async fn scan_single_root(
    store: State<'_, Arc<Store>>,
    root_path: String,
) -> Result<ScanReport, String> {
    let store = Arc::clone(&store);
    async_runtime::spawn_blocking(move || {
        let p = Path::new(root_path.trim());
        if !p.is_dir() {
            return Err(format!("目录不存在: {root_path}"));
        }
        let mut settings = store.get_settings().map_err(|e| e.to_string())?;
        if !settings
            .scan_roots
            .iter()
            .any(|r| r.eq_ignore_ascii_case(root_path.trim()))
        {
            settings.scan_roots.push(root_path.trim().to_string());
            let _ = store.save_settings(&settings);
        }
        let git_rep = git_scanner::scan_and_register_roots(&store, &[p.to_path_buf()], false)
            .map_err(|e| e.to_string())?;
        let mut warnings = git_rep.warnings;
        let mut changed_project_ids = git_rep.changed_git_project_ids;
        let sess_rep = sessions::index_all_ai_sessions_detailed(
            &store,
            &settings,
            false,
            git_rep.projects_changed,
        )
        .map_err(|e| e.to_string())?;
        changed_project_ids.extend(sess_rep.touched_projects);
        warnings.extend(sess_rep.warnings);
        let links = store
            .rebuild_session_commit_links_for_projects(Some(&changed_project_ids))
            .unwrap_or(0) as i32;
        Ok(ScanReport {
            projects_discovered: git_rep.discovered,
            projects_updated: git_rep.updated,
            commits_indexed: git_rep.commits_indexed,
            sessions_indexed: sess_rep.sessions_indexed,
            links_created: links,
            warnings,
        })
    })
    .await
    .map_err(|e| format!("目录扫描失败: {e}"))?
}

#[tauri::command]
async fn refresh_project_git(
    store: State<'_, Arc<Store>>,
    project_id: String,
) -> Result<ProjectWorkspaceDetail, String> {
    let store = Arc::clone(&store);
    async_runtime::spawn_blocking(move || {
        let list = store.list_projects_with_paths().map_err(|e| e.to_string())?;
        if let Some((_, Some(lp), _)) = list.into_iter().find(|(p, _, _)| p.id == project_id) {
            let commits_saved =
                git_scanner::refresh_single_repo_git(&store, &project_id, Path::new(&lp))
                    .map_err(|e| e.to_string())?;
            if commits_saved > 0 {
                let mut only = std::collections::BTreeSet::new();
                only.insert(project_id.clone());
                let _ = store.rebuild_session_commit_links_for_projects(Some(&only));
            }
        }
        store
            .get_project_workspace(&project_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("刷新 Git 失败: {e}"))?
}

#[tauri::command]
async fn git_pull_project(
    store: State<'_, Arc<Store>>,
    project_id: String,
) -> Result<String, String> {
    let store = Arc::clone(&store);
    async_runtime::spawn_blocking(move || {
        let list = store.list_projects_with_paths().map_err(|e| e.to_string())?;
        let lp = list
            .into_iter()
            .find(|(p, _, _)| p.id == project_id)
            .and_then(|(_, lp, _)| lp)
            .ok_or_else(|| "该项目未绑定本地路径".to_string())?;
        let out = git_scanner::git_pull_ff(Path::new(&lp)).map_err(|e| e.to_string())?;
        let _ = git_scanner::refresh_single_repo_git(&store, &project_id, Path::new(&lp));
        Ok(out)
    })
    .await
    .map_err(|e| format!("git pull 执行失败: {e}"))?
}

#[tauri::command]
fn open_project_editor(store: State<'_, Arc<Store>>, path: String) -> Result<(), String> {
    let settings = store.get_settings().map_err(|e| e.to_string())?;
    git_scanner::open_in_editor(Path::new(&path), &settings.preferred_editor)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_project_folder(path: String) -> Result<(), String> {
    git_scanner::open_in_editor(Path::new(&path), "explorer").map_err(|e| e.to_string())
}

#[tauri::command]
fn open_project_terminal(
    store: State<'_, Arc<Store>>,
    path: String,
    initial_command: Option<String>,
) -> Result<(), String> {
    let settings = store.get_settings().map_err(|e| e.to_string())?;
    git_scanner::open_in_terminal(
        Path::new(&path),
        &settings.preferred_terminal,
        initial_command.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn search_sessions(
    store: State<'_, Arc<Store>>,
    query: Option<String>,
    source: Option<String>,
    project_id: Option<String>,
    limit: Option<i32>,
) -> Result<Vec<AiSessionSummary>, String> {
    store
        .search_sessions(
            query.as_deref(),
            source.as_deref(),
            project_id.as_deref(),
            limit.unwrap_or(100),
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_session_detail(
    app: tauri::AppHandle,
    store: State<'_, Arc<Store>>,
    session_id: String,
) -> Result<AiSessionDetail, String> {
    let store = Arc::clone(&store);
    async_runtime::spawn_blocking(move || {
        let session = store
            .get_session_summary(&session_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "会话不存在".to_string())?;
        let messages = if session.is_local {
            sessions::load_session_messages(&session).unwrap_or_default()
        } else {
            sync::fetch_remote_session_dialogue(&app, &store, &session.id)?
        };
        let child_sessions = store
            .get_child_sessions(&session.external_id)
            .unwrap_or_default();
        let linked_commit_details = store
            .get_linked_commit_details(&session.id)
            .unwrap_or_default();
        let settings = store.get_settings().ok();
        let limit_status = if session.is_local {
            settings
                .as_ref()
                .map(|st| session_resume::check_session_limit(&session, st))
        } else {
            None
        };
        let scheduled_resume = store
            .get_latest_scheduled_resume_for_session(&session.id)
            .unwrap_or(None);
        Ok(AiSessionDetail {
            session,
            messages,
            child_sessions,
            linked_commit_details,
            limit_status,
            scheduled_resume,
        })
    })
    .await
    .map_err(|e| format!("读取会话详情失败: {e}"))?
}

#[tauri::command]
async fn check_session_limit(
    store: State<'_, Arc<Store>>,
    session_id: String,
) -> Result<SessionLimitStatus, String> {
    let store = Arc::clone(&store);
    async_runtime::spawn_blocking(move || {
        let session = store
            .get_session_summary(&session_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "会话不存在".to_string())?;
        let settings = store.get_settings().map_err(|e| e.to_string())?;
        Ok(session_resume::check_session_limit(&session, &settings))
    })
    .await
    .map_err(|e| format!("检查会话限制状态失败: {e}"))?
}

#[tauri::command]
fn schedule_session_resume(
    app: tauri::AppHandle,
    store: State<'_, Arc<Store>>,
    input: ScheduleResumeInput,
) -> Result<ScheduledResumeJob, String> {
    let session = store
        .get_session_summary(&input.session_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "会话不存在".to_string())?;
    if !session.is_local {
        return Err("仅支持对本机会话设置定时继续".to_string());
    }
    let scheduled_dt = chrono::DateTime::parse_from_rfc3339(input.scheduled_at.trim())
        .map_err(|_| "定时时间格式无效，请重新选择".to_string())?
        .with_timezone(&chrono::Utc);
    let target_mode = match input.target_mode.trim() {
        "desktop" => "desktop",
        "cli" => "cli",
        _ => "auto",
    }
    .to_string();
    let prompt = if input.prompt.trim().is_empty() {
        session_resume::DEFAULT_CONTINUE_PROMPT.to_string()
    } else {
        input.prompt.trim().to_string()
    };
    let job = ScheduledResumeJob {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: session.id,
        source: session.source,
        external_id: session.external_id,
        cwd: session.cwd,
        target_mode,
        scheduled_at: scheduled_dt.to_rfc3339(),
        prompt,
        status: "pending".to_string(),
        last_result: None,
        created_at: chrono::Utc::now().to_rfc3339(),
        executed_at: None,
    };
    store
        .upsert_scheduled_resume(&job)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("session-resume-updated", &job);
    Ok(job)
}

#[tauri::command]
fn cancel_session_resume(
    app: tauri::AppHandle,
    store: State<'_, Arc<Store>>,
    job_id: String,
) -> Result<(), String> {
    if let Some(updated) = store
        .cancel_scheduled_resume(&job_id)
        .map_err(|e| e.to_string())?
    {
        let _ = app.emit("session-resume-updated", &updated);
    }
    Ok(())
}

#[tauri::command]
async fn trigger_session_resume_now(
    app: tauri::AppHandle,
    store: State<'_, Arc<Store>>,
    session_id: String,
    target_mode: String,
    prompt: String,
) -> Result<ScheduledResumeJob, String> {
    let store = Arc::clone(&store);
    let app_clone = app.clone();
    async_runtime::spawn_blocking(move || {
        let session = store
            .get_session_summary(&session_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "会话不存在".to_string())?;
        if !session.is_local {
            return Err("仅支持对本机会话执行续接".to_string());
        }
        let now = chrono::Utc::now().to_rfc3339();
        let mode = match target_mode.trim() {
            "desktop" => "desktop",
            "cli" => "cli",
            _ => "auto",
        }
        .to_string();
        let prompt_clean = if prompt.trim().is_empty() {
            session_resume::DEFAULT_CONTINUE_PROMPT.to_string()
        } else {
            prompt.trim().to_string()
        };
        let mut job = ScheduledResumeJob {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session.id,
            source: session.source,
            external_id: session.external_id,
            cwd: session.cwd,
            target_mode: mode,
            scheduled_at: now.clone(),
            prompt: prompt_clean,
            status: "running".to_string(),
            last_result: Some("正在通知续接…".to_string()),
            created_at: now.clone(),
            executed_at: None,
        };
        store
            .upsert_scheduled_resume(&job)
            .map_err(|e| e.to_string())?;
        let _ = app_clone.emit("session-resume-updated", &job);

        let exec_res = session_resume::execute_session_resume(&job);
        let done_at = chrono::Utc::now().to_rfc3339();
        match exec_res {
            Ok(msg) => {
                job.status = "succeeded".to_string();
                job.last_result = Some(msg);
                job.executed_at = Some(done_at.clone());
            }
            Err(e) => {
                job.status = "failed".to_string();
                job.last_result = Some(e.to_string());
                job.executed_at = Some(done_at.clone());
            }
        }
        let _ = store.update_scheduled_resume_status(
            &job.id,
            &job.status,
            job.last_result.as_deref(),
            job.executed_at.as_deref(),
        );
        let _ = app_clone.emit("session-resume-updated", &job);
        Ok(job)
    })
    .await
    .map_err(|e| format!("触发续接失败: {e}"))?
}

#[tauri::command]
fn list_scheduled_resumes(
    store: State<'_, Arc<Store>>,
) -> Result<Vec<ScheduledResumeJob>, String> {
    store.list_scheduled_resumes().map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_session_tool_group(
    store: State<'_, Arc<Store>>,
    session_id: String,
    group_index: i32,
) -> Result<Vec<AiToolCallDetail>, String> {
    if group_index < 0 {
        return Ok(Vec::new());
    }
    let store = Arc::clone(&store);
    async_runtime::spawn_blocking(move || {
        let session = store
            .get_session_summary(&session_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "会话不存在".to_string())?;
        sessions::load_session_tool_group(&session, group_index as usize)
            .map_err(|e| format!("读取工具调用详情失败: {e}"))
    })
    .await
    .map_err(|e| format!("读取工具调用详情失败: {e}"))?
}

#[tauri::command]
fn read_session_artifact(
    store: State<'_, Arc<Store>>,
    artifact_path: String,
) -> Result<String, String> {
    let settings = store.get_settings().map_err(|e| e.to_string())?;
    sessions::read_artifact_markdown(Path::new(&settings.antigravity_dir), Path::new(&artifact_path))
        .map_err(|e| e.to_string())
}

// ── GitHub Commands ──

#[tauri::command]
fn github_auth_status(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
) -> GhAuthStatus {
    gh.auth_status(&store)
}

#[tauri::command]
async fn github_save_token(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    token: String,
) -> Result<GhAuthStatus, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || gh.save_token(&token, &store).map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("保存 Token 失败: {e}"))?
}

#[tauri::command]
fn github_clear_token(gh: State<'_, Arc<GithubClient>>) -> Result<(), String> {
    gh.clear_token().map_err(|e| e.to_string())
}

#[tauri::command]
async fn github_sync_all(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
) -> Result<(i32, Vec<String>), String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || gh.sync_all_projects(&store).map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("同步 GitHub 失败: {e}"))?
}

#[tauri::command]
async fn github_sync_project(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
) -> Result<ProjectWorkspaceDetail, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        let proj = store
            .get_project(&project_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "项目不存在".to_string())?;
        gh.sync_project(&store, &proj).map_err(|e| e.to_string())?;
        store
            .get_project_workspace(&project_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("同步项目 GitHub 数据失败: {e}"))?
}

#[tauri::command]
fn list_github_issues(
    store: State<'_, Arc<Store>>,
    project_id: Option<String>,
    state: Option<String>,
) -> Result<Vec<GhIssueRecord>, String> {
    store
        .list_issues(project_id.as_deref(), state.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_github_prs(
    store: State<'_, Arc<Store>>,
    project_id: Option<String>,
    state: Option<String>,
) -> Result<Vec<GhPrRecord>, String> {
    store
        .list_prs(project_id.as_deref(), state.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_github_releases(store: State<'_, Arc<Store>>) -> Result<Vec<GhReleaseRecord>, String> {
    store.list_releases().map_err(|e| e.to_string())
}

#[tauri::command]
async fn github_create_issue(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    input: CreateIssueInput,
) -> Result<GhIssueRecord, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || gh.create_issue(&store, input).map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("创建 Issue 失败: {e}"))?
}

#[tauri::command]
async fn github_update_issue_state(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
    number: i64,
    state: String,
) -> Result<GhIssueRecord, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        gh.update_issue_state(&store, &project_id, number, &state)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("更新 Issue 状态失败: {e}"))?
}

#[tauri::command]
async fn github_list_issue_comments(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
    number: i64,
) -> Result<Vec<GhComment>, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        gh.list_issue_comments(&store, &project_id, number)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("拉取评论失败: {e}"))?
}

#[tauri::command]
async fn github_post_comment(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
    number: i64,
    body: String,
) -> Result<GhComment, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        gh.post_comment(&store, &project_id, number, &body)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("发表评论失败: {e}"))?
}

#[tauri::command]
async fn github_get_pr_detail(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
    number: i64,
) -> Result<GhPrDetail, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        gh.fetch_pr_detail(&store, &project_id, number)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("获取 PR 详情失败: {e}"))?
}

#[tauri::command]
async fn github_merge_pr(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
    number: i64,
    merge_method: String,
) -> Result<String, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        gh.merge_pr(&store, &project_id, number, &merge_method)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("合并 PR 失败: {e}"))?
}

#[tauri::command]
async fn github_suggest_pr_draft(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    project_id: String,
) -> Result<PrDraftSuggestion, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || {
        gh.suggest_pr_draft(&store, &project_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("生成 PR 草稿失败: {e}"))?
}

#[tauri::command]
async fn github_create_pr(
    store: State<'_, Arc<Store>>,
    gh: State<'_, Arc<GithubClient>>,
    input: CreatePrInput,
) -> Result<GhPrRecord, String> {
    let store = Arc::clone(&store);
    let gh = Arc::clone(&gh);
    async_runtime::spawn_blocking(move || gh.create_pr(&store, input).map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("创建 PR 失败: {e}"))?
}

// ── Notes, Checklist, Review & Settings ──

#[tauri::command]
fn upsert_checklist_item(
    store: State<'_, Arc<Store>>,
    project_id: String,
    item_id: Option<String>,
    text: String,
    done: bool,
) -> Result<ChecklistItem, String> {
    store
        .upsert_checklist_item(&project_id, item_id, text, done)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_checklist_item(store: State<'_, Arc<Store>>, id: String) -> Result<(), String> {
    store.delete_checklist_item(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_dev_notes(
    store: State<'_, Arc<Store>>,
    project_id: Option<String>,
    limit: Option<i32>,
) -> Result<Vec<DevNoteRecord>, String> {
    store
        .list_dev_notes(project_id.as_deref(), limit.unwrap_or(80))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn upsert_dev_note(
    store: State<'_, Arc<Store>>,
    input: UpsertNoteInput,
) -> Result<DevNoteRecord, String> {
    store.upsert_dev_note(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_dev_note(store: State<'_, Arc<Store>>, id: String) -> Result<(), String> {
    store.delete_dev_note(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_review_report(
    store: State<'_, Arc<Store>>,
    range_days: i32,
) -> Result<ReviewReport, String> {
    store
        .build_review_report(range_days)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_project_chronicle(
    store: State<'_, Arc<Store>>,
    project_id: String,
    scope_keyword: Option<String>,
    from_date: Option<String>,
    to_date: Option<String>,
) -> Result<ProjectChronicle, String> {
    store
        .get_project_chronicle(
            &project_id,
            scope_keyword.as_deref(),
            from_date.as_deref(),
            to_date.as_deref(),
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_chronicle_draft(
    store: State<'_, Arc<Store>>,
    input: SaveChronicleDraftInput,
) -> Result<ChronicleDraft, String> {
    store.save_chronicle_draft(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_chronicle_draft(
    store: State<'_, Arc<Store>>,
    project_id: String,
    scope_keyword: String,
) -> Result<(), String> {
    store
        .delete_chronicle_draft(&project_id, &scope_keyword)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_chronicle_image(
    store: State<'_, Arc<Store>>,
    data_url: String,
) -> Result<String, String> {
    use std::fs;
    let (ext, b64) = if let Some(rest) = data_url.strip_prefix("data:image/jpeg;base64,") {
        ("jpg", rest)
    } else if let Some(rest) = data_url.strip_prefix("data:image/jpg;base64,") {
        ("jpg", rest)
    } else if let Some(rest) = data_url.strip_prefix("data:image/webp;base64,") {
        ("webp", rest)
    } else if let Some(rest) = data_url.strip_prefix("data:image/png;base64,") {
        ("png", rest)
    } else {
        ("png", data_url.as_str())
    };
    let bytes = decode_base64(b64).map_err(|e| format!("解码配图失败: {e}"))?;
    if bytes.is_empty() {
        return Err("配图内容为空".into());
    }
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("配图体积超过 16MB 上限".into());
    }
    let dir = store.root_dir().join(".private").join("chronicle_assets");
    fs::create_dir_all(&dir).map_err(|e| format!("创建配图目录失败: {e}"))?;
    let image_id = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    let target = dir.join(&image_id);
    fs::write(&target, bytes).map_err(|e| format!("保存配图失败: {e}"))?;
    Ok(image_id)
}

#[tauri::command]
fn load_chronicle_image(
    store: State<'_, Arc<Store>>,
    image_id: String,
) -> Result<String, String> {
    use std::fs;
    let safe_id = image_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect::<String>();
    if safe_id.is_empty() || safe_id != image_id || safe_id.contains("..") {
        return Err("非法配图标识".into());
    }
    let path = store
        .root_dir()
        .join(".private")
        .join("chronicle_assets")
        .join(&safe_id);
    let bytes = fs::read(&path).map_err(|e| format!("读取配图失败: {e}"))?;
    let mime = if safe_id.ends_with(".jpg") || safe_id.ends_with(".jpeg") {
        "image/jpeg"
    } else if safe_id.ends_with(".webp") {
        "image/webp"
    } else {
        "image/png"
    };
    Ok(format!("data:{mime};base64,{}", encode_base64(&bytes)))
}

#[tauri::command]
fn open_share_folder(store: State<'_, Arc<Store>>) -> Result<(), String> {
    let dir = store.root_dir().join("分享图片");
    let _ = std::fs::create_dir_all(&dir);
    git_scanner::open_in_editor(&dir, "explorer").map_err(|e| e.to_string())
}

#[tauri::command]
fn save_poster_png(
    store: State<'_, Arc<Store>>,
    filename: String,
    base64_png: String,
) -> Result<String, String> {
    use std::fs;
    let safe_name = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect::<String>();
    let final_name = if safe_name.ends_with(".png") {
        safe_name
    } else {
        format!("{safe_name}.png")
    };
    let dir = store.root_dir().join("分享图片");
    fs::create_dir_all(&dir).map_err(|e| format!("创建分享图片目录失败: {e}"))?;
    let pure = base64_png
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(&base64_png);
    let bytes = decode_base64(pure).map_err(|e| format!("解码海报 PNG 失败: {e}"))?;
    let target = dir.join(final_name);
    fs::write(&target, bytes).map_err(|e| format!("保存海报失败: {e}"))?;
    Ok(target.to_string_lossy().to_string())
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return Err("非法 Base64 字符".into()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[tauri::command]
fn get_settings(store: State<'_, Arc<Store>>) -> Result<AppSettings, String> {
    store.get_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_settings(store: State<'_, Arc<Store>>, settings: AppSettings) -> Result<(), String> {
    store.save_settings(&settings).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    open_external_url(&url)
}

#[tauri::command]
fn win_start_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_minimize(window: tauri::WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn win_toggle_maximize(window: tauri::WebviewWindow) -> Result<bool, String> {
    let maximized = window.is_maximized().map_err(|e| e.to_string())?;
    if maximized {
        window.unmaximize().map_err(|e| e.to_string())?;
        Ok(false)
    } else {
        window.maximize().map_err(|e| e.to_string())?;
        Ok(true)
    }
}

#[tauri::command]
fn win_close(window: tauri::WebviewWindow) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            keep_tauri_core::updater::init(app, "gameknife/KeepFlow");
            let root = resolve_executable_anchor_dir()
                .ok_or_else(|| anyhow::anyhow!("executable has no parent directory"))?;

            let store = Arc::new(Store::open(root.clone())?);
            let gh = Arc::new(GithubClient::new(&root)?);

            app.manage(KeepFlowSyncState {
                sync_dir: root.join(".private").join("sync"),
            });
            app.manage(Arc::clone(&store));
            app.manage(gh);

            // Background scheduler for timed session resume notifications (Codex / Claude Code / Antigravity)
            let sched_store = Arc::clone(&store);
            let sched_app = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(5));
                let now_iso = chrono::Utc::now().to_rfc3339();
                let due_jobs = match sched_store.list_due_scheduled_resumes(&now_iso) {
                    Ok(jobs) if !jobs.is_empty() => jobs,
                    _ => continue,
                };
                for job in due_jobs {
                    if let Ok(Some(running)) = sched_store.update_scheduled_resume_status(
                        &job.id,
                        "running",
                        Some("已到设定时间，正在发送继续指令…"),
                        None,
                    ) {
                        let _ = sched_app.emit("session-resume-updated", &running);
                    }
                    let res = session_resume::execute_session_resume(&job);
                    let done_at = chrono::Utc::now().to_rfc3339();
                    let (status, msg) = match res {
                        Ok(m) => ("succeeded", m),
                        Err(e) => ("failed", e.to_string()),
                    };
                    if let Ok(Some(finished)) = sched_store.update_scheduled_resume_status(
                        &job.id,
                        status,
                        Some(&msg),
                        Some(&done_at),
                    ) {
                        let _ = sched_app.emit("session-resume-updated", &finished);
                    }
                }
            });

            build_suite_main_window(
                app,
                SuiteWindowOptions {
                    title: Some("知脉 KeepFlow".to_string()),
                    webview_root: Some(root),
                    extra_init_script: None,
                },
            )?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            keep_tauri_core::updater::keep_update_check,
            keep_tauri_core::updater::keep_update_install,
            keep_tauri_core::updater::keep_update_open_notes,
            get_dashboard,
            list_day_events,
            list_projects,
            get_project_workspace,
            upsert_project,
            delete_project,
            merge_projects,
            scan_workspace_and_sessions,
            scan_single_root,
            refresh_project_git,
            git_pull_project,
            open_project_editor,
            open_project_folder,
            open_project_terminal,
            search_sessions,
            get_session_detail,
            get_session_tool_group,
            read_session_artifact,
            check_session_limit,
            schedule_session_resume,
            cancel_session_resume,
            trigger_session_resume_now,
            list_scheduled_resumes,
            github_auth_status,
            github_save_token,
            github_clear_token,
            github_sync_all,
            github_sync_project,
            list_github_issues,
            list_github_prs,
            list_github_releases,
            github_create_issue,
            github_update_issue_state,
            github_list_issue_comments,
            github_post_comment,
            github_get_pr_detail,
            github_merge_pr,
            github_suggest_pr_draft,
            github_create_pr,
            upsert_checklist_item,
            delete_checklist_item,
            list_dev_notes,
            upsert_dev_note,
            delete_dev_note,
            get_review_report,
            get_project_chronicle,
            save_chronicle_draft,
            delete_chronicle_draft,
            save_chronicle_image,
            load_chronicle_image,
            open_share_folder,
            save_poster_png,
            get_settings,
            save_settings,
            open_external,
            win_start_drag,
            win_minimize,
            win_toggle_maximize,
            win_close,
            sync::sync_setup_create,
            sync::sync_share_code_generate,
            sync::sync_share_code_parse,
            sync::sync_setup_link,
            sync::sync_test_connection,
            sync::sync_status,
            sync::sync_poll_remote_update,
            sync::sync_reconcile,
            sync::sync_resolve_conflict,
            sync::sync_set_auto_policy
        ])
        .run(tauri::generate_context!())
        .expect("KeepFlow startup failed");
}
