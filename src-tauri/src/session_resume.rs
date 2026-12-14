use crate::models::{AiSessionSummary, AppSettings, ScheduledResumeJob, SessionLimitStatus};
use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone, Utc};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration as StdDuration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const DEFAULT_CONTINUE_PROMPT: &str = "额度已恢复，请继续之前中断的任务。";

/// Check whether a local AI session is currently stopped by a rate/quota limit,
/// and detect its client kind (desktop vs cli) and reset timestamp if available.
pub fn check_session_limit(
    session: &AiSessionSummary,
    settings: &AppSettings,
) -> SessionLimitStatus {
    let checked_at = Utc::now().to_rfc3339();
    if !session.is_local {
        return SessionLimitStatus {
            is_limited: false,
            had_limit_history: false,
            client_kind: "unknown".to_string(),
            reason: Some("远端同步会话仅支持在原设备检查与续接".to_string()),
            raw_message: None,
            limit_at: None,
            resets_at: None,
            detected_cli_available: false,
            recommended_mode: "auto".to_string(),
            checked_at,
        };
    }

    match session.source.as_str() {
        "codex" => check_codex_limit(session, &checked_at),
        "claude" => check_claude_limit(session, &checked_at),
        "antigravity" => check_antigravity_limit(session, settings, &checked_at),
        _ => SessionLimitStatus {
            is_limited: false,
            had_limit_history: false,
            client_kind: "unknown".to_string(),
            reason: None,
            raw_message: None,
            limit_at: None,
            resets_at: None,
            detected_cli_available: false,
            recommended_mode: "auto".to_string(),
            checked_at,
        },
    }
}

// ============================================================================
// 1. Codex Limit Detection
// ============================================================================

fn open_maybe_zstd_reader(path: &Path) -> Result<Box<dyn BufRead>> {
    let file = File::open(path)?;
    let is_zst = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zst"))
        .unwrap_or(false);
    if is_zst {
        let decoder = zstd::stream::read::Decoder::new(BufReader::with_capacity(64 * 1024, file))?;
        Ok(Box::new(BufReader::with_capacity(64 * 1024, decoder)))
    } else {
        Ok(Box::new(BufReader::with_capacity(64 * 1024, file)))
    }
}

#[derive(Default)]
struct DetectedLimit {
    reason: String,
    raw_message: String,
    limit_at: Option<String>,
    resets_at: Option<String>,
}

fn check_codex_limit(session: &AiSessionSummary, checked_at: &str) -> SessionLimitStatus {
    let cli_available = find_codex_desktop_binary().is_some() || find_codex_cli_binary().is_some();
    let path = Path::new(&session.raw_file_path);
    let Ok(reader) = open_maybe_zstd_reader(path) else {
        return SessionLimitStatus {
            is_limited: false,
            had_limit_history: false,
            client_kind: "unknown".to_string(),
            reason: Some("未能读取 Codex 会话日志文件".to_string()),
            raw_message: None,
            limit_at: None,
            resets_at: None,
            detected_cli_available: cli_available,
            recommended_mode: "auto".to_string(),
            checked_at: checked_at.to_string(),
        };
    };

    let mut client_kind = "cli".to_string();
    let mut latest_primary_reset: Option<i64> = None;
    let mut latest_primary_pct: f64 = 0.0;
    let mut latest_secondary_reset: Option<i64> = None;
    let mut latest_secondary_pct: f64 = 0.0;
    let mut had_limit_history = false;
    let mut active_limit: Option<DetectedLimit> = None;

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let ts = obj
            .get("timestamp")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let rec_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let Some(payload) = obj.get("payload") else {
            continue;
        };

        match rec_type {
            "session_meta" => {
                let originator = payload
                    .get("originator")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let source = payload.get("source").and_then(Value::as_str).unwrap_or("");
                if originator.to_ascii_lowercase().contains("desktop")
                    || source.eq_ignore_ascii_case("vscode")
                {
                    client_kind = "desktop".to_string();
                } else if !originator.is_empty() {
                    client_kind = "cli".to_string();
                }
            }
            "event_msg" => {
                let ev = payload.get("type").and_then(Value::as_str).unwrap_or("");
                match ev {
                    "token_count" => {
                        if let Some(rl) = payload.get("rate_limits") {
                            if let Some(prim) = rl.get("primary") {
                                if let Some(pct) = prim.get("used_percent").and_then(Value::as_f64) {
                                    latest_primary_pct = pct;
                                }
                                if let Some(r) = prim.get("resets_at").and_then(Value::as_i64) {
                                    latest_primary_reset = Some(r);
                                }
                            }
                            if let Some(sec) = rl.get("secondary") {
                                if let Some(pct) = sec.get("used_percent").and_then(Value::as_f64) {
                                    latest_secondary_pct = pct;
                                }
                                if let Some(r) = sec.get("resets_at").and_then(Value::as_i64) {
                                    latest_secondary_reset = Some(r);
                                }
                            }
                        }
                    }
                    "task_complete" => {
                        if let Some(err) = payload.get("error").filter(|v| !v.is_null()) {
                            let code = err
                                .get("codex_error_info")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let msg = err
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if is_limit_signal(code, &msg) {
                                had_limit_history = true;
                                let reset_epoch = if latest_primary_pct >= 99.0 {
                                    latest_primary_reset.or(latest_secondary_reset)
                                } else if latest_secondary_pct >= 99.0 {
                                    latest_secondary_reset.or(latest_primary_reset)
                                } else {
                                    latest_primary_reset.or(latest_secondary_reset)
                                };
                                let resets_at = reset_epoch
                                    .and_then(epoch_secs_to_rfc3339)
                                    .or_else(|| parse_reset_time_from_text(&msg, ts.as_deref()));
                                let reason = if !code.is_empty() {
                                    format!("Codex 触发额度限制 ({code})")
                                } else {
                                    "Codex 触发额度限制".to_string()
                                };
                                active_limit = Some(DetectedLimit {
                                    reason,
                                    raw_message: msg,
                                    limit_at: ts.clone(),
                                    resets_at,
                                });
                            }
                        } else {
                            // Normal task completion clears prior limit state.
                            active_limit = None;
                        }
                    }
                    "error" => {
                        let code = payload
                            .get("codex_error_info")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let msg = payload
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if is_limit_signal(code, &msg) {
                            had_limit_history = true;
                            let resets_at = latest_primary_reset
                                .or(latest_secondary_reset)
                                .and_then(epoch_secs_to_rfc3339)
                                .or_else(|| parse_reset_time_from_text(&msg, ts.as_deref()));
                            active_limit = Some(DetectedLimit {
                                reason: "Codex 触发额度限制".to_string(),
                                raw_message: msg,
                                limit_at: ts.clone(),
                                resets_at,
                            });
                        }
                    }
                    "user_message" => {
                        active_limit = None;
                    }
                    "item_completed" => {
                        if payload
                            .get("item")
                            .and_then(|i| i.get("type"))
                            .and_then(Value::as_str)
                            == Some("UserMessage")
                        {
                            active_limit = None;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    let recommended_mode = if client_kind == "desktop" {
        "desktop".to_string()
    } else {
        "cli".to_string()
    };

    SessionLimitStatus {
        is_limited: active_limit.is_some(),
        had_limit_history,
        client_kind,
        reason: active_limit.as_ref().map(|l| l.reason.clone()),
        raw_message: active_limit.as_ref().map(|l| l.raw_message.clone()),
        limit_at: active_limit.as_ref().and_then(|l| l.limit_at.clone()),
        resets_at: active_limit.as_ref().and_then(|l| l.resets_at.clone()),
        detected_cli_available: cli_available,
        recommended_mode,
        checked_at: checked_at.to_string(),
    }
}

// ============================================================================
// 2. Claude Code Limit Detection
// ============================================================================

fn check_claude_limit(session: &AiSessionSummary, checked_at: &str) -> SessionLimitStatus {
    let cli_available = find_claude_binary().is_some();
    let path = Path::new(&session.raw_file_path);
    let Ok(file) = File::open(path) else {
        return SessionLimitStatus {
            is_limited: false,
            had_limit_history: false,
            client_kind: "unknown".to_string(),
            reason: Some("未能读取 Claude Code 会话日志文件".to_string()),
            raw_message: None,
            limit_at: None,
            resets_at: None,
            detected_cli_available: cli_available,
            recommended_mode: "auto".to_string(),
            checked_at: checked_at.to_string(),
        };
    };

    let reader = BufReader::with_capacity(64 * 1024, file);
    let mut client_kind = "cli".to_string();
    let mut had_limit_history = false;
    let mut active_limit: Option<DetectedLimit> = None;

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        if let Some(ep) = obj.get("entrypoint").and_then(Value::as_str) {
            if ep.to_ascii_lowercase().contains("desktop") {
                client_kind = "desktop".to_string();
            } else if !ep.is_empty() && client_kind != "desktop" {
                client_kind = "cli".to_string();
            }
        }

        let ts = obj
            .get("timestamp")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let rec_type = obj.get("type").and_then(Value::as_str).unwrap_or("");

        match rec_type {
            "assistant" => {
                let err_code = obj.get("error").and_then(Value::as_str).unwrap_or("");
                let api_status = obj.get("apiErrorStatus").and_then(Value::as_i64).unwrap_or(0);
                let is_api_err = obj
                    .get("isApiErrorMessage")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let quota_rejected = obj
                    .get("quotaLimits")
                    .and_then(|q| q.get("status"))
                    .and_then(Value::as_str)
                    == Some("rejected");
                let text = extract_claude_text(obj.get("message"));
                let model = obj
                    .get("message")
                    .and_then(|m| m.get("model"))
                    .and_then(Value::as_str)
                    .unwrap_or("");

                if err_code == "rate_limit"
                    || api_status == 429
                    || quota_rejected
                    || (is_api_err && is_limit_signal(err_code, &text))
                {
                    had_limit_history = true;
                    let resets_at = obj
                        .get("quotaLimits")
                        .and_then(|q| q.get("resetsAt"))
                        .and_then(Value::as_i64)
                        .and_then(epoch_secs_to_rfc3339)
                        .or_else(|| parse_reset_time_from_text(&text, ts.as_deref()));
                    let rl_type = obj
                        .get("quotaLimits")
                        .and_then(|q| q.get("rateLimitType"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let reason = if !rl_type.is_empty() {
                        format!("Claude Code 触发额度限制 ({rl_type})")
                    } else {
                        "Claude Code 触发额度限制".to_string()
                    };
                    active_limit = Some(DetectedLimit {
                        reason,
                        raw_message: if text.is_empty() {
                            format!("HTTP {api_status} {err_code}").trim().to_string()
                        } else {
                            text
                        },
                        limit_at: ts.clone(),
                        resets_at,
                    });
                } else if model != "<synthetic>" && !is_api_err && (!text.is_empty() || claude_has_tool_use(obj.get("message"))) {
                    active_limit = None;
                }
            }
            "system" => {
                if obj.get("subtype").and_then(Value::as_str) == Some("api_error") {
                    let err_msg = obj
                        .get("error")
                        .and_then(|e| {
                            e.get("message")
                                .or_else(|| e.get("formatted"))
                                .and_then(Value::as_str)
                                .or_else(|| e.as_str())
                        })
                        .unwrap_or("");
                    let status = obj
                        .get("error")
                        .and_then(|e| e.get("status").and_then(Value::as_i64))
                        .unwrap_or(0);
                    if status == 429 || is_limit_signal("", err_msg) {
                        had_limit_history = true;
                        let resets_at = parse_reset_time_from_text(err_msg, ts.as_deref());
                        active_limit = Some(DetectedLimit {
                            reason: "Claude Code API 限流 (429)".to_string(),
                            raw_message: err_msg.to_string(),
                            limit_at: ts.clone(),
                            resets_at,
                        });
                    }
                }
            }
            "user" => {
                let is_meta = obj.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
                if !is_meta {
                    let text = extract_claude_text(obj.get("message"));
                    if !text.is_empty() {
                        active_limit = None;
                    }
                }
            }
            _ => {}
        }
    }

    let recommended_mode = if client_kind == "desktop" {
        "desktop".to_string()
    } else {
        "cli".to_string()
    };

    SessionLimitStatus {
        is_limited: active_limit.is_some(),
        had_limit_history,
        client_kind,
        reason: active_limit.as_ref().map(|l| l.reason.clone()),
        raw_message: active_limit.as_ref().map(|l| l.raw_message.clone()),
        limit_at: active_limit.as_ref().and_then(|l| l.limit_at.clone()),
        resets_at: active_limit.as_ref().and_then(|l| l.resets_at.clone()),
        detected_cli_available: cli_available,
        recommended_mode,
        checked_at: checked_at.to_string(),
    }
}

fn extract_claude_text(msg_opt: Option<&Value>) -> String {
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

fn claude_has_tool_use(msg_opt: Option<&Value>) -> bool {
    msg_opt
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .any(|item| item.get("type").and_then(Value::as_str) == Some("tool_use"))
        })
        .unwrap_or(false)
}

// ============================================================================
// 3. Antigravity Limit Detection
// ============================================================================

fn check_antigravity_limit(
    session: &AiSessionSummary,
    settings: &AppSettings,
    checked_at: &str,
) -> SessionLimitStatus {
    let cli_available = find_agy_binary().is_some();
    let transcript_path = resolve_antigravity_transcript_path(session, settings);
    let client_kind = if is_process_running("Antigravity.exe") {
        "desktop".to_string()
    } else if cli_available {
        "cli".to_string()
    } else {
        "desktop".to_string()
    };

    let Some(path) = transcript_path else {
        return SessionLimitStatus {
            is_limited: false,
            had_limit_history: false,
            client_kind,
            reason: None,
            raw_message: None,
            limit_at: None,
            resets_at: None,
            detected_cli_available: cli_available,
            recommended_mode: "auto".to_string(),
            checked_at: checked_at.to_string(),
        };
    };

    let Ok(file) = File::open(&path) else {
        return SessionLimitStatus {
            is_limited: false,
            had_limit_history: false,
            client_kind,
            reason: None,
            raw_message: None,
            limit_at: None,
            resets_at: None,
            detected_cli_available: cli_available,
            recommended_mode: "auto".to_string(),
            checked_at: checked_at.to_string(),
        };
    };

    let reader = BufReader::with_capacity(64 * 1024, file);
    let mut had_limit_history = false;
    let mut active_limit: Option<DetectedLimit> = None;

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let status = obj.get("status").and_then(Value::as_str).unwrap_or("");
        let step_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let source = obj.get("source").and_then(Value::as_str).unwrap_or("");
        let ts = obj
            .get("created_at")
            .and_then(Value::as_str)
            .map(ToString::to_string);

        if status == "ERROR" {
            let err_text = obj
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if is_limit_signal("", err_text) {
                had_limit_history = true;
                let resets_at = parse_reset_time_from_text(err_text, ts.as_deref());
                let reason = if err_text.to_ascii_lowercase().contains("resource_exhausted")
                    || err_text.contains("429")
                {
                    "Antigravity 触发额度限制 (429 / RESOURCE_EXHAUSTED)".to_string()
                } else {
                    "Antigravity 触发容量/限流限制".to_string()
                };
                active_limit = Some(DetectedLimit {
                    reason,
                    raw_message: err_text.to_string(),
                    limit_at: ts,
                    resets_at,
                });
            }
        } else if (step_type == "PLANNER_RESPONSE" && status == "DONE") || source == "USER" {
            active_limit = None;
        }
    }

    SessionLimitStatus {
        is_limited: active_limit.is_some(),
        had_limit_history,
        client_kind,
        reason: active_limit.as_ref().map(|l| l.reason.clone()),
        raw_message: active_limit.as_ref().map(|l| l.raw_message.clone()),
        limit_at: active_limit.as_ref().and_then(|l| l.limit_at.clone()),
        resets_at: active_limit.as_ref().and_then(|l| l.resets_at.clone()),
        detected_cli_available: cli_available,
        recommended_mode: "auto".to_string(),
        checked_at: checked_at.to_string(),
    }
}

fn resolve_antigravity_transcript_path(
    session: &AiSessionSummary,
    settings: &AppSettings,
) -> Option<PathBuf> {
    let raw = PathBuf::from(&session.raw_file_path);
    if raw.is_file()
        && raw
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("transcript.jsonl"))
            .unwrap_or(false)
    {
        return Some(raw);
    }
    if !settings.antigravity_dir.trim().is_empty() && !session.external_id.trim().is_empty() {
        let candidate = Path::new(&settings.antigravity_dir)
            .join("brain")
            .join(&session.external_id)
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

// ============================================================================
// 4. Execution Engine (Codex / Claude Code / Antigravity — Desktop & CLI)
// ============================================================================

pub fn execute_session_resume(job: &ScheduledResumeJob) -> Result<String> {
    let prompt = if job.prompt.trim().is_empty() {
        DEFAULT_CONTINUE_PROMPT
    } else {
        job.prompt.trim()
    };

    match job.source.as_str() {
        "codex" => execute_codex_resume(job, prompt),
        "claude" => execute_claude_resume(job, prompt),
        "antigravity" => execute_antigravity_resume(job, prompt),
        other => Err(anyhow!("暂不支持来源为 {other} 的自动续接")),
    }
}

fn execute_codex_resume(job: &ScheduledResumeJob, prompt: &str) -> Result<String> {
    let desktop_bin = find_codex_desktop_binary();
    let cli_bin = find_codex_cli_binary();
    let primary_bin = desktop_bin
        .clone()
        .or_else(|| cli_bin.clone())
        .ok_or_else(|| anyhow!("未找到本机 Codex CLI 或 Codex Desktop 可执行文件"))?;

    let desktop_running = is_process_running("codex.exe");
    let prefer_desktop_queue = match job.target_mode.as_str() {
        "desktop" => true,
        "cli" => false,
        _ => desktop_running,
    };

    if prefer_desktop_queue {
        let out = run_codex_queue(&primary_bin, &job.external_id, prompt)?;
        if desktop_running || !out.contains("start a local daemon") {
            return Ok(format!(
                "已通过 Codex Desktop 队列投递继续指令（{}）",
                compact_output(&out)
            ));
        }
        // If user chose "auto" and no desktop daemon is running, fall through to exec resume.
        if job.target_mode == "desktop" {
            return Ok(format!(
                "已写入 Codex 队列，请确认 Codex Desktop 已打开以自动拉起（{}）",
                compact_output(&out)
            ));
        }
    }

    // CLI / non-interactive exec resume
    let exec_bin = if job.target_mode == "cli" {
        cli_bin.or(desktop_bin).unwrap_or(primary_bin.clone())
    } else {
        primary_bin.clone()
    };

    match run_codex_exec_resume(&exec_bin, &job.cwd, &job.external_id, prompt) {
        Ok(msg) => Ok(msg),
        Err(err) => {
            let err_str = err.to_string();
            if err_str.contains("already has an active writer") {
                // Automatic seamless fallback to Desktop queue when Desktop holds the lock
                let out = run_codex_queue(&primary_bin, &job.external_id, prompt)?;
                Ok(format!(
                    "检测到 Codex Desktop 正占用该会话，已自动改用队列投递继续指令（{}）",
                    compact_output(&out)
                ))
            } else {
                Err(err)
            }
        }
    }
}

fn run_codex_queue(bin: &Path, external_id: &str, prompt: &str) -> Result<String> {
    let mut cmd = build_command(bin);
    cmd.args([
        "queue",
        "--thread",
        external_id,
        "--message",
        prompt,
        "--resume",
    ]);
    let out = cmd.output()?;
    let combined = combine_output(&out.stdout, &out.stderr);
    if !out.status.success() {
        return Err(anyhow!("codex queue 失败: {}", compact_output(&combined)));
    }
    Ok(combined)
}

fn run_codex_exec_resume(
    bin: &Path,
    cwd: &str,
    external_id: &str,
    prompt: &str,
) -> Result<String> {
    let mut cmd = build_command(bin);
    apply_cwd(&mut cmd, cwd);
    cmd.args([
        "exec",
        "resume",
        "--dangerously-bypass-approvals-and-sandbox",
        external_id,
        prompt,
    ]);
    spawn_and_verify_started(cmd, "Codex CLI exec resume")
}

fn execute_claude_resume(job: &ScheduledResumeJob, prompt: &str) -> Result<String> {
    let bin = find_claude_binary()
        .ok_or_else(|| anyhow!("未找到本机 Claude Code CLI (`claude`)，请先确认已安装并加入 PATH"))?;

    let mut cmd = build_command(&bin);
    apply_cwd(&mut cmd, &job.cwd);
    cmd.args([
        "-p",
        prompt,
        "--resume",
        &job.external_id,
        "--dangerously-skip-permissions",
    ]);

    let mode_hint = if job.target_mode == "desktop" {
        "Claude Code（Desktop/CLI 共享会话）"
    } else {
        "Claude Code CLI"
    };
    spawn_and_verify_started(cmd, mode_hint)
}

fn execute_antigravity_resume(job: &ScheduledResumeJob, prompt: &str) -> Result<String> {
    let bin = find_agy_binary()
        .ok_or_else(|| anyhow!("未找到本机 Antigravity CLI (`agy`)，请检查 %LOCALAPPDATA%\\agy\\bin\\agy.exe 或 PATH"))?;

    let mut cmd = build_command(&bin);
    apply_cwd(&mut cmd, &job.cwd);
    cmd.args([
        "--conversation",
        &job.external_id,
        "-p",
        prompt,
        "--dangerously-skip-permissions",
        "--print-timeout",
        "30m",
    ]);

    let mode_hint = if job.target_mode == "desktop" {
        "Antigravity（Desktop/CLI 共享会话）"
    } else {
        "Antigravity CLI (agy)"
    };
    spawn_and_verify_started(cmd, mode_hint)
}

/// Spawns a non-interactive resume process and watches it for up to 6 seconds.
/// - If it exits cleanly within 6s, returns its output.
/// - If it exits with an error within 6s, returns the error so callers can react/fallback.
/// - If it stays alive past 6s, it has passed lock/auth checks and is actively working in background.
fn spawn_and_verify_started(mut cmd: Command, label: &str) -> Result<String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| anyhow!("启动 {label} 失败: {e}"))?;

    let deadline = Instant::now() + StdDuration::from_secs(6);
    loop {
        match child.try_wait()? {
            Some(status) => {
                let output = child.wait_with_output()?;
                let combined = combine_output(&output.stdout, &output.stderr);
                if status.success() {
                    let brief = compact_output(&combined);
                    return Ok(if brief.is_empty() {
                        format!("{label} 已完成续接执行")
                    } else {
                        format!("{label} 已完成续接：{brief}")
                    });
                }
                return Err(anyhow!(
                    "{label} 退出失败 ({}): {}",
                    status.code().unwrap_or(-1),
                    compact_output(&combined)
                ));
            }
            None => {
                if Instant::now() >= deadline {
                    let pid = child.id();
                    // Detach child handle in a background waiter thread so pipes don't block or zombie.
                    thread::spawn(move || {
                        let _ = child.wait_with_output();
                    });
                    return Ok(format!(
                        "已成功拉起 {label}（PID {pid}），正在后台继续执行原会话"
                    ));
                }
                thread::sleep(StdDuration::from_millis(250));
            }
        }
    }
}

// ============================================================================
// 5. Binary & Process Discovery Helpers
// ============================================================================

fn build_command(bin: &Path) -> Command {
    let ext = bin
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    #[cfg(windows)]
    let mut cmd = if ext == "cmd" || ext == "bat" {
        let mut c = Command::new("cmd");
        c.args(["/C", &bin.to_string_lossy()]);
        c
    } else if ext == "ps1" {
        let mut c = Command::new("powershell");
        c.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &bin.to_string_lossy(),
        ]);
        c
    } else {
        Command::new(bin)
    };

    #[cfg(not(windows))]
    let cmd = {
        let _ = ext;
        Command::new(bin)
    };

    #[cfg(windows)]
    {
        let _ = ext;
        cmd.creation_flags(CREATE_NO_WINDOW);
        // Ensure sibling executables (e.g., node.exe next to fnm's codex.cmd / claude.cmd) are on PATH
        // even when KeepFlow.exe is launched directly from Explorer without shell profile hooks.
        if let Some(parent) = bin.parent() {
            let existing = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![parent.to_path_buf()];
            paths.extend(std::env::split_paths(&existing));
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }
    }
    cmd
}

fn apply_cwd(cmd: &mut Command, raw_cwd: &str) {
    let cleaned = raw_cwd.trim().strip_prefix(r"\\?\").unwrap_or(raw_cwd.trim());
    if !cleaned.is_empty() {
        let p = Path::new(cleaned);
        if p.is_dir() {
            cmd.current_dir(p);
        }
    }
}

fn find_codex_desktop_binary() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // 1. Query HKCU AppModel package registry (works without admin; C:\Program Files\WindowsApps
        //    cannot be listed by non-elevated GUI apps via fs::read_dir).
        if let Some(bin) = find_windowsapp_package_binary("OpenAI.Codex_", &["app", "resources", "codex.exe"]) {
            return Some(bin);
        }

        // 2. Fallback: direct directory enumeration when permitted.
        let apps_dir = Path::new(r"C:\Program Files\WindowsApps");
        let entries = fs::read_dir(apps_dir).ok()?;
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("OpenAI.Codex_") {
                    let bin = e.path().join("app").join("resources").join("codex.exe");
                    if bin.is_file() {
                        return Some(bin);
                    }
                }
                None
            })
            .collect();
        candidates.sort();
        candidates.pop()
    }
    #[cfg(not(windows))]
    {
        for candidate in [
            "/Applications/Codex.app/Contents/Resources/codex",
            "/Applications/Codex.app/Contents/MacOS/codex",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

#[cfg(windows)]
fn find_windowsapp_package_binary(prefix: &str, rel_parts: &[&str]) -> Option<PathBuf> {
    const PACKAGES_KEY: &str =
        r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let mut query = Command::new("reg.exe");
    query.args(["query", PACKAGES_KEY, "/f", prefix, "/k"]);
    query.creation_flags(CREATE_NO_WINDOW);
    let out = query.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut keys: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("HKEY_CURRENT_USER\\"))
        .filter(|l| {
            l.rsplit('\\')
                .next()
                .map(|leaf| leaf.starts_with(prefix))
                .unwrap_or(false)
        })
        .map(ToString::to_string)
        .collect();
    keys.sort();
    for key in keys.into_iter().rev() {
        let mut root_cmd = Command::new("reg.exe");
        root_cmd.args(["query", &key, "/v", "PackageRootFolder"]);
        root_cmd.creation_flags(CREATE_NO_WINDOW);
        let Ok(root_out) = root_cmd.output() else {
            continue;
        };
        if !root_out.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&root_out.stdout);
        for line in text.lines() {
            if let Some((_, val)) = line.split_once("REG_SZ") {
                let root = PathBuf::from(val.trim());
                let mut candidate = root;
                for part in rel_parts {
                    candidate = candidate.join(part);
                }
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn find_codex_cli_binary() -> Option<PathBuf> {
    find_binary_in_path("codex").or_else(|| find_node_manager_binary("codex"))
}

fn find_claude_binary() -> Option<PathBuf> {
    if let Some(p) = find_binary_in_path("claude") {
        return Some(p);
    }
    if let Some(p) = find_node_manager_binary("claude") {
        return Some(p);
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            for rel in [
                r"Programs\claude\claude.exe",
                r"AnthropicClaude\claude.exe",
            ] {
                let p = Path::new(&local).join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Discover npm/node-managed CLIs (fnm, npm global, volta, ~/.local/bin) even when
/// KeepFlow.exe is launched from Explorer without interactive shell PATH hooks.
fn find_node_manager_binary(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let exts = ["exe", "cmd", "bat", "ps1"];
        let check_dir = |dir: &Path| -> Option<PathBuf> {
            for ext in exts {
                let p = dir.join(format!("{name}.{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
            None
        };

        // 1. fnm node-versions (prefer latest version directory)
        let mut fnm_roots = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            fnm_roots.push(PathBuf::from(&appdata).join("fnm").join("node-versions"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            fnm_roots.push(PathBuf::from(&local).join("fnm").join("node-versions"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            fnm_roots.push(PathBuf::from(&profile).join(".fnm").join("node-versions"));
        }
        for root in fnm_roots {
            if let Ok(entries) = fs::read_dir(&root) {
                let mut versions: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                versions.sort();
                for ver_dir in versions.into_iter().rev() {
                    let inst = ver_dir.join("installation");
                    if let Some(found) = check_dir(&inst) {
                        return Some(found);
                    }
                    if let Some(found) = check_dir(&ver_dir) {
                        return Some(found);
                    }
                }
            }
        }

        // 2. Standard global npm / volta / ~/.local/bin
        let mut extra_dirs = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            extra_dirs.push(PathBuf::from(&appdata).join("npm"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            extra_dirs.push(PathBuf::from(&local).join("Volta").join("bin"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            extra_dirs.push(PathBuf::from(&profile).join(".volta").join("bin"));
            extra_dirs.push(PathBuf::from(&profile).join(".local").join("bin"));
        }
        for dir in extra_dirs {
            if let Some(found) = check_dir(&dir) {
                return Some(found);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let mut dirs = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            dirs.push(h.join(".local").join("bin"));
            dirs.push(h.join(".volta").join("bin"));
            dirs.push(h.join(".npm-global").join("bin"));
            let fnm_dir = h.join(".local").join("share").join("fnm").join("node-versions");
            if let Ok(entries) = fs::read_dir(&fnm_dir) {
                let mut versions: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                versions.sort();
                for ver in versions.into_iter().rev() {
                    dirs.push(ver.join("installation").join("bin"));
                }
            }
        }
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        for dir in dirs {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

fn find_agy_binary() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let p = Path::new(&local).join("agy").join("bin").join("agy.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    find_binary_in_path("agy")
}

fn find_binary_in_path(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("where.exe");
        c.arg(name);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("which");
        c.arg(name);
        c
    };

    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let paths: Vec<PathBuf> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect();

    // On Windows, prefer .exe > .cmd > .bat > .ps1
    for ext in ["exe", "cmd", "bat", "ps1"] {
        if let Some(p) = paths.iter().find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case(ext))
                .unwrap_or(false)
        }) {
            return Some(p.clone());
        }
    }
    paths.into_iter().next()
}

fn is_process_running(exe_name: &str) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("IMAGENAME eq {exe_name}"), "/NH"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            return s.contains(&exe_name.to_ascii_lowercase());
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = exe_name;
        false
    }
}

// ============================================================================
// 6. Text & Time Parsing Utilities
// ============================================================================

fn is_limit_signal(code: &str, message: &str) -> bool {
    let c = code.to_ascii_lowercase();
    if c.contains("usage_limit") || c.contains("rate_limit") || c.contains("quota") {
        return true;
    }
    let m = message.to_ascii_lowercase();
    [
        "usage limit",
        "rate limit",
        "rate_limit",
        "session limit",
        "hit your limit",
        "resource_exhausted",
        "resourceexhausted",
        "quota exceeded",
        "quota will reset",
        "exhausted your capacity",
        "no capacity available",
        "http 429",
        "code 429",
        "overloaded",
    ]
    .iter()
    .any(|kw| m.contains(kw))
}

fn epoch_secs_to_rfc3339(secs: i64) -> Option<String> {
    if secs <= 0 {
        return None;
    }
    Utc.timestamp_opt(secs, 0).single().map(|dt| dt.to_rfc3339())
}

/// Parse reset time from error messages like:
/// - "Your quota will reset after 1h32m55s."
/// - "try again at 5:27 PM"
/// - "resets 6pm (Asia/Singapore)"
pub fn parse_reset_time_from_text(text: &str, reference_iso: Option<&str>) -> Option<String> {
    let ref_dt: DateTime<Utc> = reference_iso
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);

    let lower = text.to_ascii_lowercase();

    // 1. Relative duration: "reset after 1h32m55s" / "in 45m" / "after 12m30s"
    for marker in ["reset after ", "resets in ", "try again in "] {
        if let Some(idx) = lower.find(marker) {
            let tail = &lower[idx + marker.len()..];
            if let Some(secs) = parse_compact_duration_secs(tail) {
                return Some((ref_dt + Duration::seconds(secs)).to_rfc3339());
            }
        }
    }

    // 2. Clock time in local timezone: "try again at 5:27 pm" / "resets 6pm" / "resets at 17:30"
    for marker in ["try again at ", "resets at ", "resets "] {
        if let Some(idx) = lower.find(marker) {
            let tail = lower[idx + marker.len()..].trim_start();
            if let Some(naive_time) = parse_clock_time(tail) {
                let local_ref = ref_dt.with_timezone(&Local);
                let mut target_date = local_ref.date_naive();
                let candidate_naive = target_date.and_time(naive_time);
                if candidate_naive <= local_ref.naive_local() {
                    target_date = target_date + Duration::days(1);
                }
                if let Some(local_dt) = Local
                    .from_local_datetime(&target_date.and_time(naive_time))
                    .earliest()
                {
                    return Some(local_dt.with_timezone(&Utc).to_rfc3339());
                }
            }
        }
    }

    None
}

fn parse_compact_duration_secs(s: &str) -> Option<i64> {
    let mut total: i64 = 0;
    let mut num: i64 = 0;
    let mut has_num = false;
    let mut matched_any = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            num = num.saturating_mul(10).saturating_add((ch as u8 - b'0') as i64);
            has_num = true;
        } else if has_num && matches!(ch, 'h' | 'm' | 's') {
            match ch {
                'h' => total += num * 3600,
                'm' => total += num * 60,
                's' => total += num,
                _ => {}
            }
            num = 0;
            has_num = false;
            matched_any = true;
        } else if ch == ' ' && !matched_any {
            continue;
        } else {
            break;
        }
    }
    if matched_any && total > 0 {
        Some(total)
    } else {
        None
    }
}

fn parse_clock_time(s: &str) -> Option<NaiveTime> {
    let token: String = s
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == ' ')
        .collect();
    let compact = token.trim();
    // Try patterns like "5:27 pm", "5:27pm", "6pm", "6 pm", "17:30"
    let mut minute: u32 = 0;
    let mut chars = compact.chars().peekable();
    let mut h_digits = String::new();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            h_digits.push(c);
            chars.next();
        } else {
            break;
        }
    }
    if h_digits.is_empty() {
        return None;
    }
    let mut hour: u32 = h_digits.parse().ok()?;
    if chars.peek() == Some(&':') {
        chars.next();
        let mut m_digits = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() {
                m_digits.push(c);
                chars.next();
            } else {
                break;
            }
        }
        if !m_digits.is_empty() {
            minute = m_digits.parse().ok()?;
        }
    }
    let rest: String = chars.collect::<String>().trim().to_string();
    if rest.starts_with("pm") {
        if hour < 12 {
            hour += 12;
        }
    } else if rest.starts_with("am") {
        if hour == 12 {
            hour = 0;
        }
    }
    NaiveTime::from_hms_opt(hour, minute, 0)
}

fn combine_output(stdout: &[u8], stderr: &[u8]) -> String {
    let a = String::from_utf8_lossy(stdout).trim().to_string();
    let b = String::from_utf8_lossy(stderr).trim().to_string();
    match (a.is_empty(), b.is_empty()) {
        (true, true) => String::new(),
        (false, true) => a,
        (true, false) => b,
        (false, false) => format!("{a}\n{b}"),
    }
}

fn compact_output(raw: &str) -> String {
    let single = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if single.chars().count() <= 220 {
        single
    } else {
        let mut out: String = single.chars().take(220).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_relative_reset_duration() {
        let res = parse_reset_time_from_text(
            "You have exhausted your capacity on this model. Your quota will reset after 1h32m55s.",
            Some("2026-12-13T10:00:00Z"),
        )
        .unwrap();
        assert_eq!(res, "2026-12-13T11:32:55+00:00");
    }

    #[test]
    fn parses_clock_times() {
        assert_eq!(
            parse_clock_time("5:27 pm."),
            NaiveTime::from_hms_opt(17, 27, 0)
        );
        assert_eq!(
            parse_clock_time("6pm (asia/singapore)"),
            NaiveTime::from_hms_opt(18, 0, 0)
        );
        assert_eq!(
            parse_clock_time("17:30"),
            NaiveTime::from_hms_opt(17, 30, 0)
        );
    }

    #[test]
    fn detects_codex_and_claude_limit_signals() {
        assert!(is_limit_signal("usage_limit_exceeded", ""));
        assert!(is_limit_signal(
            "",
            "You've hit your session limit · resets 6pm (Asia/Singapore)"
        ));
        assert!(is_limit_signal(
            "",
            "RESOURCE_EXHAUSTED (code 429): You have exhausted your capacity"
        ));
        assert!(!is_limit_signal("", "Normal assistant reply"));
    }

    fn dummy_session(source: &str, raw_path: &Path) -> AiSessionSummary {
        AiSessionSummary {
            id: format!("{source}:test-id"),
            source: source.to_string(),
            external_id: "test-id".to_string(),
            project_id: None,
            project_name: None,
            parent_session_id: None,
            child_count: 0,
            title: "Test".to_string(),
            summary: String::new(),
            first_prompt: String::new(),
            cwd: String::new(),
            git_branch: None,
            model: None,
            turn_count: 1,
            token_input: 0,
            token_cache_read: 0,
            token_cache_write: 0,
            token_output: 0,
            modified_files: Vec::new(),
            artifacts: Vec::new(),
            started_at: "2026-12-12T00:00:00Z".to_string(),
            ended_at: "2026-12-12T00:00:00Z".to_string(),
            raw_file_path: raw_path.to_string_lossy().to_string(),
            linked_commits: Vec::new(),
            resume_command: None,
            origin_machine_id: String::new(),
            origin_machine_name: String::new(),
            is_local: true,
            has_cloud_dialogue: false,
        }
    }

    #[test]
    fn detects_active_and_recovered_codex_limit_from_jsonl() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("codex.jsonl");
        let content = concat!(
            r#"{"timestamp":"2026-12-12T05:39:51Z","type":"session_meta","payload":{"originator":"Codex Desktop","source":"vscode"}}"#, "\n",
            r#"{"timestamp":"2026-12-12T06:25:04Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":100.0,"resets_at":1797067666}}}}"#, "\n",
            r#"{"timestamp":"2026-12-12T06:25:04Z","type":"event_msg","payload":{"type":"task_complete","error":{"message":"You've hit your usage limit. Try again at 5:27 PM.","codex_error_info":"usage_limit_exceeded"}}}"#, "\n"
        );
        fs::write(&file, content).unwrap();
        let s = dummy_session("codex", &file);
        let st = check_codex_limit(&s, "2026-12-12T06:30:00Z");
        assert!(st.is_limited);
        assert!(st.had_limit_history);
        assert_eq!(st.client_kind, "desktop");
        assert_eq!(st.recommended_mode, "desktop");
        assert!(st.resets_at.is_some());

        // Append a resumed user message -> should no longer be actively limited
        let recovered = format!(
            "{}{}\n",
            content,
            r#"{"timestamp":"2026-12-12T09:30:52Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage"}}}"#
        );
        fs::write(&file, recovered).unwrap();
        let st2 = check_codex_limit(&s, "2026-12-12T09:31:00Z");
        assert!(!st2.is_limited);
        assert!(st2.had_limit_history);
    }

    #[test]
    fn detects_claude_code_rate_limit_and_reset_epoch() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("claude.jsonl");
        let content = concat!(
            r#"{"type":"assistant","timestamp":"2026-08-28T09:23:58Z","entrypoint":"claude-desktop","error":"rate_limit","isApiErrorMessage":true,"apiErrorStatus":429,"quotaLimits":{"status":"rejected","resetsAt":1787911200,"rateLimitType":"five_hour"},"message":{"model":"<synthetic>","content":[{"type":"text","text":"You've hit your session limit · resets 6pm (Asia/Singapore)"}]}}"#, "\n"
        );
        fs::write(&file, content).unwrap();
        let s = dummy_session("claude", &file);
        let st = check_claude_limit(&s, "2026-08-28T09:25:00Z");
        assert!(st.is_limited);
        assert_eq!(st.client_kind, "desktop");
        assert!(st.resets_at.as_deref().unwrap().starts_with("2026-08-28T10:00:00"));
    }

    #[test]
    fn detects_antigravity_quota_error_and_relative_reset() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("transcript.jsonl");
        let content = concat!(
            r#"{"step_index":6,"source":"MODEL","type":"PLANNER_RESPONSE","status":"ERROR","error":"transport error (ResourceExhausted, HTTP 429): You have exhausted your capacity on this model. Your quota will reset after 1h30m0s.","created_at":"2026-12-13T10:00:00Z"}"#, "\n"
        );
        fs::write(&file, content).unwrap();
        let s = dummy_session("antigravity", &file);
        let settings = AppSettings {
            scan_roots: Vec::new(),
            claude_dir: String::new(),
            codex_dir: String::new(),
            antigravity_dir: String::new(),
            preferred_editor: "code".to_string(),
            preferred_terminal: "wt".to_string(),
            stale_days_threshold: 14,
            device_name: "test".to_string(),
            sync_ai_sessions: false,
        };
        let st = check_antigravity_limit(&s, &settings, "2026-12-13T10:05:00Z");
        assert!(st.is_limited);
        assert_eq!(st.resets_at.as_deref(), Some("2026-12-13T11:30:00+00:00"));
    }
}
