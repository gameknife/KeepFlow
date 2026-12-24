use crate::models::*;
use crate::store::day_key_from_iso;
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MIN_VALID_YEAR: i32 = 2020;

/// Compute the full ProjectChronicle analytics, daily series, multi-agent swimlane,
/// and auto-curated milestones from raw project commits, top-level AI sessions,
/// and session-commit links.
pub fn build_project_chronicle(
    project: &ProjectRecord,
    all_commits: &[GitCommitRecord],
    all_sessions: &[AiSessionSummary],
    links: &[(String, String)], // (session_id, commit_hash)
    scope_keyword: &str,
    from_date: Option<&str>,
    to_date: Option<&str>,
    draft: Option<ChronicleDraft>,
) -> ProjectChronicle {
    let suggested_scopes = compute_suggested_scopes(all_commits, all_sessions, &project.name);

    let trimmed_scope = scope_keyword.trim();
    let scope_lower = trimmed_scope.to_lowercase();
    let from_d = from_date
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());
    let to_d = to_date
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());

    // Build link indices
    let mut commits_by_session: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut sessions_by_commit: HashMap<&str, Vec<&str>> = HashMap::new();
    for (sid, chash) in links {
        commits_by_session
            .entry(sid.as_str())
            .or_default()
            .push(chash.as_str());
        sessions_by_commit
            .entry(chash.as_str())
            .or_default()
            .push(sid.as_str());
    }

    // Filter commits by scope and date
    let mut commits: Vec<&GitCommitRecord> = all_commits
        .iter()
        .filter(|c| commit_matches_scope(c, &scope_lower))
        .filter(|c| date_in_range(&day_key_from_iso(&c.committed_at), from_d, to_d))
        .collect();
    commits.sort_by(|a, b| a.committed_at.cmp(&b.committed_at));

    // Filter top-level sessions by scope and date
    struct NormalizedSession<'a> {
        session: &'a AiSessionSummary,
        start_dt: DateTime<Utc>,
        end_dt: DateTime<Utc>,
        day_key: String,
    }

    let mut norm_sessions: Vec<NormalizedSession<'_>> = all_sessions
        .iter()
        .filter(|s| s.parent_session_id.is_none())
        .filter(|s| session_matches_scope(s, &scope_lower))
        .filter_map(|s| {
            let (start_dt, end_dt) = sanitize_session_window(&s.started_at, &s.ended_at)?;
            let day_key = start_dt.with_timezone(&Local).format("%Y-%m-%d").to_string();
            if !date_in_range(&day_key, from_d, to_d) {
                return None;
            }
            Some(NormalizedSession {
                session: s,
                start_dt,
                end_dt,
                day_key,
            })
        })
        .collect();
    norm_sessions.sort_by(|a, b| a.start_dt.cmp(&b.start_dt));

    let commit_map: HashMap<&str, &GitCommitRecord> = commits
        .iter()
        .map(|c| (c.hash.as_str(), *c))
        .collect();

    // Determine date span
    let mut all_dates: BTreeSet<String> = BTreeSet::new();
    for c in &commits {
        let dk = day_key_from_iso(&c.committed_at);
        if dk.len() == 10 {
            all_dates.insert(dk);
        }
    }
    for ns in &norm_sessions {
        if ns.day_key.len() == 10 {
            all_dates.insert(ns.day_key.clone());
        }
    }

    let first_date = all_dates.iter().next().cloned().unwrap_or_default();
    let last_date = all_dates.iter().next_back().cloned().unwrap_or_default();

    let first_naive = NaiveDate::parse_from_str(&first_date, "%Y-%m-%d").ok();
    let last_naive = NaiveDate::parse_from_str(&last_date, "%Y-%m-%d").ok();
    let total_span_days = match (first_naive, last_naive) {
        (Some(f), Some(l)) if l >= f => (l - f).num_days() as i32 + 1,
        _ => 0,
    };
    let active_days = all_dates.len() as i32;

    let day_index_of = |dk: &str| -> i32 {
        match (first_naive, NaiveDate::parse_from_str(dk, "%Y-%m-%d").ok()) {
            (Some(f), Some(d)) => ((d - f).num_days() as i32 + 1).max(1),
            _ => 1,
        }
    };

    // Aggregate per-day stats
    #[derive(Default)]
    struct DayAgg {
        commits: i32,
        additions: i32,
        deletions: i32,
        claude: i32,
        codex: i32,
        antigravity: i32,
        turns: i32,
        tokens: i64,
    }

    let mut day_map: BTreeMap<String, DayAgg> = BTreeMap::new();
    let mut total_additions: i64 = 0;
    let mut total_deletions: i64 = 0;
    let mut linked_commit_hashes: BTreeSet<&str> = BTreeSet::new();

    for c in &commits {
        let dk = day_key_from_iso(&c.committed_at);
        let e = day_map.entry(dk).or_default();
        e.commits += 1;
        e.additions += c.additions;
        e.deletions += c.deletions;
        total_additions += c.additions as i64;
        total_deletions += c.deletions as i64;
        if let Some(sids) = sessions_by_commit.get(c.hash.as_str()) {
            if !sids.is_empty() {
                linked_commit_hashes.insert(c.hash.as_str());
            }
        }
    }

    let mut sessions_by_source: HashMap<String, i32> = HashMap::new();
    let mut turns_by_source: HashMap<String, i32> = HashMap::new();
    let mut total_turns: i32 = 0;
    let mut total_token_input: i64 = 0;
    let mut total_token_cache_read: i64 = 0;
    let mut total_token_cache_write: i64 = 0;
    let mut total_token_output: i64 = 0;

    let mut swimlane: Vec<ChronicleSwimlaneBlock> = Vec::with_capacity(norm_sessions.len());
    let mut intervals: Vec<(i64, i64)> = Vec::with_capacity(norm_sessions.len());

    for ns in &norm_sessions {
        let s = ns.session;
        let e = day_map.entry(ns.day_key.clone()).or_default();
        match s.source.as_str() {
            "claude" => e.claude += 1,
            "codex" => e.codex += 1,
            "antigravity" => e.antigravity += 1,
            _ => {}
        }
        let s_tokens = s.token_input + s.token_output;
        e.turns += s.turn_count;
        e.tokens += s_tokens;

        *sessions_by_source.entry(s.source.clone()).or_insert(0) += 1;
        *turns_by_source.entry(s.source.clone()).or_insert(0) += s.turn_count;
        total_turns += s.turn_count;
        total_token_input += s.token_input;
        total_token_cache_read += s.token_cache_read;
        total_token_cache_write += s.token_cache_write;
        total_token_output += s.token_output;

        // Compute linked commits inside the filtered commit set
        let mut linked_c_count = 0i32;
        let mut linked_c_add = 0i32;
        if let Some(hashes) = commits_by_session.get(s.id.as_str()) {
            for h in hashes {
                if let Some(c) = commit_map.get(h) {
                    linked_c_count += 1;
                    linked_c_add += c.additions;
                    linked_commit_hashes.insert(c.hash.as_str());
                }
            }
        }

        let raw_mins = (ns.end_dt - ns.start_dt).num_minutes().max(0);
        let dur_mins = raw_mins.clamp(5, 240) as i32;
        let eff_start = ns.end_dt - Duration::minutes(dur_mins as i64);
        intervals.push((eff_start.timestamp(), ns.end_dt.timestamp()));

        swimlane.push(ChronicleSwimlaneBlock {
            session_id: s.id.clone(),
            source: s.source.clone(),
            title: clean_snippet(&s.title, 72),
            day_key: ns.day_key.clone(),
            day_index: day_index_of(&ns.day_key),
            started_at: ns.start_dt.to_rfc3339(),
            ended_at: ns.end_dt.to_rfc3339(),
            duration_minutes: raw_mins.min(1440) as i32,
            turn_count: s.turn_count,
            linked_commit_count: linked_c_count,
            linked_additions: linked_c_add,
        });
    }

    let peak_concurrency = compute_peak_concurrency(&intervals);

    // Build continuous daily_series (if span <= 400 days; otherwise active days only)
    let mut daily_series: Vec<ChronicleDayPoint> = Vec::new();
    let mut parallel_days = 0i32;
    let mut tri_agent_days = 0i32;
    let mut peak_day: Option<ChroniclePeakDay> = None;
    let mut peak_day_score = -1i64;

    let mut cum_add: i64 = 0;
    let mut cum_net: i64 = 0;

    let dates_to_emit: Vec<String> = match (first_naive, last_naive) {
        (Some(f), Some(l)) if l >= f && (l - f).num_days() <= 400 => {
            let mut v = Vec::with_capacity(((l - f).num_days() + 1) as usize);
            let mut cur = f;
            while cur <= l {
                v.push(cur.format("%Y-%m-%d").to_string());
                cur += Duration::days(1);
            }
            v
        }
        _ => day_map.keys().cloned().collect(),
    };

    for dk in dates_to_emit {
        let agg = day_map.get(&dk);
        let commits_n = agg.map(|a| a.commits).unwrap_or(0);
        let add_n = agg.map(|a| a.additions).unwrap_or(0);
        let del_n = agg.map(|a| a.deletions).unwrap_or(0);
        let cl = agg.map(|a| a.claude).unwrap_or(0);
        let cx = agg.map(|a| a.codex).unwrap_or(0);
        let ag = agg.map(|a| a.antigravity).unwrap_or(0);
        let turns_n = agg.map(|a| a.turns).unwrap_or(0);
        let tokens_n = agg.map(|a| a.tokens).unwrap_or(0);

        let parallel_cnt = (cl > 0) as i32 + (cx > 0) as i32 + (ag > 0) as i32;
        if parallel_cnt >= 2 {
            parallel_days += 1;
        }
        if parallel_cnt >= 3 {
            tri_agent_days += 1;
        }

        cum_add += add_n as i64;
        cum_net += (add_n - del_n) as i64;

        let idx = day_index_of(&dk);
        let day_sessions = cl + cx + ag;
        let score = (commits_n as i64) * 200 + (day_sessions as i64) * 350 + (add_n as i64) / 10;
        if (commits_n > 0 || day_sessions > 0) && score > peak_day_score {
            peak_day_score = score;
            peak_day = Some(ChroniclePeakDay {
                date: dk.clone(),
                day_index: idx,
                commits: commits_n,
                sessions: day_sessions,
                additions: add_n,
            });
        }

        daily_series.push(ChronicleDayPoint {
            day_index: idx,
            date: dk,
            commits: commits_n,
            additions: add_n,
            deletions: del_n,
            cumulative_additions: cum_add,
            cumulative_net_lines: cum_net,
            claude_sessions: cl,
            codex_sessions: cx,
            antigravity_sessions: ag,
            parallel_agent_count: parallel_cnt,
            turns: turns_n,
            tokens: tokens_n,
        });
    }

    // Build story milestones
    let milestones = extract_milestones(
        &commits,
        &norm_sessions
            .iter()
            .map(|ns| (ns.session, ns.start_dt, ns.day_key.as_str()))
            .collect::<Vec<_>>(),
        &commits_by_session,
        &commit_map,
        &day_index_of,
        total_span_days.max(1),
    );

    let total_tokens = total_token_input + total_token_output;

    ProjectChronicle {
        project_id: project.id.clone(),
        project_name: project.name.clone(),
        github_repo: project.github_repo.clone(),
        scope_keyword: trimmed_scope.to_string(),
        suggested_scopes,
        first_date,
        last_date,
        total_span_days,
        active_days,
        total_commits: commits.len() as i32,
        total_additions,
        total_deletions,
        net_lines: total_additions - total_deletions,
        total_sessions: norm_sessions.len() as i32,
        total_turns,
        total_tokens,
        total_token_input,
        total_token_cache_read,
        total_token_cache_write,
        total_token_output,
        sessions_by_source,
        turns_by_source,
        parallel_days,
        tri_agent_days,
        peak_concurrency,
        linked_commit_count: linked_commit_hashes.len() as i32,
        peak_day,
        daily_series,
        swimlane,
        milestones,
        draft,
    }
}

fn date_in_range(day_key: &str, from_d: Option<NaiveDate>, to_d: Option<NaiveDate>) -> bool {
    if from_d.is_none() && to_d.is_none() {
        return true;
    }
    let Ok(d) = NaiveDate::parse_from_str(day_key, "%Y-%m-%d") else {
        return false;
    };
    if let Some(f) = from_d {
        if d < f {
            return false;
        }
    }
    if let Some(t) = to_d {
        if d > t {
            return false;
        }
    }
    true
}

fn commit_matches_scope(c: &GitCommitRecord, scope_lower: &str) -> bool {
    if scope_lower.is_empty() {
        return true;
    }
    if c.subject.to_lowercase().contains(scope_lower) {
        return true;
    }
    c.files
        .iter()
        .any(|f| f.to_lowercase().contains(scope_lower))
}

fn session_matches_scope(s: &AiSessionSummary, scope_lower: &str) -> bool {
    if scope_lower.is_empty() {
        return true;
    }
    if s.title.to_lowercase().contains(scope_lower)
        || s.first_prompt.to_lowercase().contains(scope_lower)
        || s.summary.to_lowercase().contains(scope_lower)
    {
        return true;
    }
    if let Some(br) = &s.git_branch {
        if br.to_lowercase().contains(scope_lower) {
            return true;
        }
    }
    s.modified_files
        .iter()
        .any(|f| f.to_lowercase().contains(scope_lower))
}

fn parse_valid_utc(iso: &str) -> Option<DateTime<Utc>> {
    let dt = DateTime::parse_from_rfc3339(iso).ok()?.with_timezone(&Utc);
    let min_dt = Utc.with_ymd_and_hms(MIN_VALID_YEAR, 1, 1, 0, 0, 0).single()?;
    if dt < min_dt {
        return None;
    }
    Some(dt)
}

fn sanitize_session_window(started_at: &str, ended_at: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let s = parse_valid_utc(started_at);
    let e = parse_valid_utc(ended_at);
    match (s, e) {
        (Some(st), Some(en)) => {
            if en >= st {
                Some((st, en))
            } else {
                Some((en, st))
            }
        }
        (Some(st), None) => Some((st, st)),
        (None, Some(en)) => Some((en, en)),
        (None, None) => None,
    }
}

fn compute_peak_concurrency(intervals: &[(i64, i64)]) -> i32 {
    if intervals.is_empty() {
        return 0;
    }
    let mut events: Vec<(i64, i32)> = Vec::with_capacity(intervals.len() * 2);
    for &(s, e) in intervals {
        let end = e.max(s + 1);
        events.push((s, 1));
        events.push((end, -1));
    }
    // End events (-1) before start events (+1) at the exact same timestamp
    events.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut cur = 0i32;
    let mut peak = 0i32;
    for (_, delta) in events {
        cur += delta;
        if cur > peak {
            peak = cur;
        }
    }
    peak
}

fn is_generic_scope_token(lower: &str, project_lower: &str) -> bool {
    if lower.len() < 3 || lower == project_lower {
        return true;
    }
    matches!(
        lower,
        "src"
            | "app"
            | "apps"
            | "lib"
            | "libs"
            | "pkg"
            | "packages"
            | "assets"
            | "docs"
            | "doc"
            | "test"
            | "tests"
            | "scripts"
            | "build"
            | "dist"
            | "public"
            | "static"
            | "config"
            | "thirdparty"
            | "third_party"
            | "vendor"
            | "feat"
            | "fix"
            | "chore"
            | "refactor"
            | "style"
            | "perf"
            | "ci"
            | "wip"
            | "merge"
            | "revert"
            | "tweaks"
            | "update"
            | "cleanup"
            | "application"
            | "runtime"
            | "common"
            | "shared"
            | "utils"
            | "tools"
            | "include"
            | "shaders"
            | "shader"
            | "windows"
            | "android"
            | "macos"
            | "linux"
    )
}

fn compute_suggested_scopes(
    commits: &[GitCommitRecord],
    sessions: &[AiSessionSummary],
    project_name: &str,
) -> Vec<ChronicleScopeSuggestion> {
    let proj_lower = project_name.to_lowercase();
    struct Bucket {
        best_case: String,
        best_case_hits: i32,
        case_counts: HashMap<String, i32>,
        commits: i32,
        sessions: i32,
    }

    let mut map: HashMap<String, Bucket> = HashMap::new();

    let mut record = |raw: &str, is_commit: bool| {
        let token = raw.trim();
        let lower = token.to_lowercase();
        if is_generic_scope_token(&lower, &proj_lower) {
            return;
        }
        // Only ASCII identifier-like tokens or clean CJK names
        if token.len() > 32 || token.contains(' ') || token.contains('.') {
            return;
        }
        let b = map.entry(lower).or_insert_with(|| Bucket {
            best_case: token.to_string(),
            best_case_hits: 0,
            case_counts: HashMap::new(),
            commits: 0,
            sessions: 0,
        });
        let c = b.case_counts.entry(token.to_string()).or_insert(0);
        *c += 1;
        // Prefer CamelCase/mixed case when hit counts are close
        let has_upper = token.chars().any(|ch| ch.is_ascii_uppercase());
        let cur_has_upper = b.best_case.chars().any(|ch| ch.is_ascii_uppercase());
        if *c > b.best_case_hits || (has_upper && !cur_has_upper && *c * 3 >= b.best_case_hits) {
            b.best_case = token.to_string();
            b.best_case_hits = *c;
        }
        if is_commit {
            b.commits += 1;
        } else {
            b.sessions += 1;
        }
    };

    for c in commits {
        let mut seen_in_commit: BTreeSet<String> = BTreeSet::new();
        // Extract prefix before ':' or '(' in subject
        if let Some(colon_pos) = c.subject.find(':') {
            let prefix = c.subject[..colon_pos].trim();
            if let Some(lp) = prefix.find('(') {
                if let Some(rp) = prefix.find(')') {
                    if rp > lp + 1 {
                        let inner = prefix[lp + 1..rp].trim();
                        if seen_in_commit.insert(inner.to_lowercase()) {
                            record(inner, true);
                        }
                    }
                }
            } else if !prefix.contains(' ') {
                if seen_in_commit.insert(prefix.to_lowercase()) {
                    record(prefix, true);
                }
            }
        }
        // Extract meaningful directory segments from changed files
        for f in &c.files {
            let norm = f.replace('\\', "/");
            for seg in norm.split('/').take(4) {
                if seg.contains('.') {
                    break;
                }
                let l = seg.to_lowercase();
                if !is_generic_scope_token(&l, &proj_lower) && seen_in_commit.insert(l) {
                    record(seg, true);
                }
            }
        }
    }

    // Count sessions matching already-discovered candidate scopes
    let candidate_keys: Vec<String> = map.keys().cloned().collect();
    for s in sessions {
        if s.parent_session_id.is_some() {
            continue;
        }
        let hay = format!(
            "{} {} {}",
            s.title.to_lowercase(),
            s.first_prompt.to_lowercase(),
            s.modified_files.join(" ").to_lowercase()
        );
        for key in &candidate_keys {
            if hay.contains(key.as_str()) {
                if let Some(b) = map.get_mut(key) {
                    b.sessions += 1;
                }
            }
        }
    }

    let mut out: Vec<ChronicleScopeSuggestion> = map
        .into_values()
        .filter(|b| b.commits >= 3 && (b.commits + b.sessions) >= 4)
        .map(|b| ChronicleScopeSuggestion {
            keyword: b.best_case.clone(),
            label: b.best_case,
            commits: b.commits,
            sessions: b.sessions,
        })
        .collect();

    out.sort_by(|a, b| {
        let sa = a.commits + a.sessions * 2;
        let sb = b.commits + b.sessions * 2;
        sb.cmp(&sa).then_with(|| a.keyword.cmp(&b.keyword))
    });
    out.truncate(6);
    out
}

fn is_trivial_utility_session(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    if t.is_empty() {
        return true;
    }
    let trivial_phrases = [
        "提交当前仓库的修改",
        "提交代码",
        "git pull",
        "git push",
        "处理冲突",
        "解决冲突",
        "继续执行",
        "continue",
        "commit",
    ];
    t.chars().count() <= 42 && trivial_phrases.iter().any(|p| t.contains(p))
}

fn infer_phase_tag(text: &str, day_index: i32, total_span_days: i32) -> String {
    let l = text.to_lowercase();
    if l.contains("mvp")
        || l.contains("架构")
        || l.contains("方案")
        || l.contains("plan")
        || l.contains("design")
        || l.contains("规划")
        || l.contains("立项")
    {
        return "架构起盘".to_string();
    }
    if l.contains("渲染")
        || l.contains("render")
        || l.contains("shader")
        || l.contains("dlss")
        || l.contains("gi")
        || l.contains("voxel")
        || l.contains("shadow")
        || l.contains("光照")
        || l.contains("软光追")
        || l.contains("softmodern")
        || l.contains("长镜头")
        || l.contains("long take")
        || l.contains("camera")
    {
        return "渲染与镜头".to_string();
    }
    if l.contains("gameplay")
        || l.contains("玩法")
        || l.contains("驾驶")
        || l.contains("手感")
        || l.contains("车辆")
        || l.contains("物理")
        || l.contains("任务")
        || l.contains("货物")
        || l.contains("半挂")
        || l.contains("关卡")
        || l.contains("牵引")
        || l.contains("truck")
        || l.contains("vehicle")
    {
        return "核心玩法".to_string();
    }
    if l.contains("植被")
        || l.contains("地形")
        || l.contains("下雪")
        || l.contains("snow")
        || l.contains("冰")
        || l.contains("纹理")
        || l.contains("美术")
        || l.contains("场景")
        || l.contains("scad")
        || l.contains("视觉")
        || l.contains("界面")
        || l.contains("ui")
        || l.contains("车轮")
    {
        return "视觉与场景".to_string();
    }
    if l.contains("音频")
        || l.contains("配音")
        || l.contains("audio")
        || l.contains("教学")
        || l.contains("引导")
        || l.contains("氛围")
    {
        return "沉浸体验".to_string();
    }
    if l.contains("性能")
        || l.contains("优化")
        || l.contains("perf")
        || l.contains("fix")
        || l.contains("修复")
        || l.contains("bug")
        || l.contains("排查")
    {
        return "性能与打磨".to_string();
    }
    if l.contains("打包")
        || l.contains("release")
        || l.contains("zip")
        || l.contains("发布")
        || l.contains("交付")
    {
        return "打包交付".to_string();
    }
    if day_index <= 1 {
        "架构起盘".to_string()
    } else if day_index * 100 >= total_span_days * 85 {
        "冲刺打磨".to_string()
    } else {
        "核心构建".to_string()
    }
}

fn clean_snippet(raw: &str, max_chars: usize) -> String {
    let mut s = raw
        .replace('\r', " ")
        .replace('\n', " ")
        .replace("**", "")
        .replace('`', "");
    // Collapse whitespace
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let cut: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

fn extract_milestones(
    commits: &[&GitCommitRecord],
    norm_sessions: &[(&AiSessionSummary, DateTime<Utc>, &str)],
    commits_by_session: &HashMap<&str, Vec<&str>>,
    commit_map: &HashMap<&str, &GitCommitRecord>,
    day_index_of: &dyn Fn(&str) -> i32,
    total_span_days: i32,
) -> Vec<ChronicleMilestone> {
    let mut candidates: Vec<ChronicleMilestone> = Vec::new();
    let mut covered_commit_hashes: BTreeSet<&str> = BTreeSet::new();

    // 1. Session-led milestones (each substantial AI session + its causally linked commits)
    for &(s, start_dt, dk) in norm_sessions {
        let mut linked: Vec<&GitCommitRecord> = Vec::new();
        if let Some(hashes) = commits_by_session.get(s.id.as_str()) {
            for h in hashes {
                if let Some(c) = commit_map.get(h) {
                    linked.push(*c);
                }
            }
        }
        linked.sort_by(|a, b| b.additions.cmp(&a.additions));

        let linked_add: i32 = linked.iter().map(|c| c.additions).sum();
        let linked_del: i32 = linked.iter().map(|c| c.deletions).sum();

        // Skip trivial utility sessions unless they produced major linked commits
        if is_trivial_utility_session(&s.title) && linked_add < 300 {
            continue;
        }
        // Keep sessions that either produced commits, or have substantive multi-turn work
        if linked.is_empty() && s.turn_count < 2 && s.title.chars().count() < 8 {
            continue;
        }

        for c in &linked {
            covered_commit_hashes.insert(c.hash.as_str());
        }

        let day_idx = day_index_of(dk);
        let raw_prompt = if !s.first_prompt.trim().is_empty() {
            &s.first_prompt
        } else {
            &s.title
        };
        let title = clean_snippet(&s.title, 64);
        let prompt_excerpt = clean_snippet(raw_prompt, 180);
        let commit_subjects: Vec<String> = linked
            .iter()
            .take(3)
            .map(|c| clean_snippet(&c.subject, 86))
            .collect();

        let phase_input = format!("{} {} {}", title, prompt_excerpt, commit_subjects.join(" "));
        let phase_tag = infer_phase_tag(&phase_input, day_idx, total_span_days);

        let impact = (linked_add as i64)
            + (linked_del as i64) / 3
            + (linked.len() as i64) * 500
            + (s.turn_count as i64) * 260
            + if day_idx == 1 { 2500 } else { 0 };

        candidates.push(ChronicleMilestone {
            id: format!("s:{}", s.id),
            day_index: day_idx,
            date: dk.to_string(),
            timestamp: start_dt.to_rfc3339(),
            kind: "session".to_string(),
            phase_tag,
            title,
            prompt_excerpt,
            sources: vec![s.source.clone()],
            turn_count: s.turn_count,
            tokens: s.token_input + s.token_output,
            commit_count: linked.len() as i32,
            additions: linked_add,
            deletions: linked_del,
            commit_subjects,
            session_ids: vec![s.id.clone()],
            impact_score: impact,
            auto_selected: false,
        });
    }

    // 2. Uncovered commit clusters grouped by day (so big commit days with unlinked commits are represented!)
    let mut uncovered_by_day: BTreeMap<String, Vec<&GitCommitRecord>> = BTreeMap::new();
    for c in commits {
        if !covered_commit_hashes.contains(c.hash.as_str()) {
            let dk = day_key_from_iso(&c.committed_at);
            uncovered_by_day.entry(dk).or_default().push(*c);
        }
    }

    for (dk, mut day_commits) in uncovered_by_day {
        let total_add: i32 = day_commits.iter().map(|c| c.additions).sum();
        let total_del: i32 = day_commits.iter().map(|c| c.deletions).sum();
        if day_commits.len() < 2 && total_add < 200 {
            continue;
        }
        day_commits.sort_by(|a, b| b.additions.cmp(&a.additions));
        let lead = day_commits[0];
        let day_idx = day_index_of(&dk);
        let commit_subjects: Vec<String> = day_commits
            .iter()
            .take(3)
            .map(|c| clean_snippet(&c.subject, 86))
            .collect();
        let title = clean_snippet(&lead.subject, 68);
        let phase_tag = infer_phase_tag(&commit_subjects.join(" "), day_idx, total_span_days);
        let impact = (total_add as i64)
            + (total_del as i64) / 3
            + (day_commits.len() as i64) * 420
            + if day_idx == 1 { 2000 } else { 0 };

        candidates.push(ChronicleMilestone {
            id: format!("d:{dk}"),
            day_index: day_idx,
            date: dk,
            timestamp: lead.committed_at.clone(),
            kind: "day_cluster".to_string(),
            phase_tag,
            title,
            prompt_excerpt: String::new(),
            sources: vec!["git".to_string()],
            turn_count: 0,
            tokens: 0,
            commit_count: day_commits.len() as i32,
            additions: total_add,
            deletions: total_del,
            commit_subjects,
            session_ids: Vec::new(),
            impact_score: impact,
            auto_selected: false,
        });
    }

    // Sort chronologically (Day 1 -> Latest)
    candidates.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));

    // Limit total candidate list to top 48 by impact (preserving chronological order) if huge
    if candidates.len() > 48 {
        let mut ranked_idx: Vec<usize> = (0..candidates.len()).collect();
        ranked_idx.sort_by(|&a, &b| candidates[b].impact_score.cmp(&candidates[a].impact_score));
        let keep: BTreeSet<usize> = ranked_idx.into_iter().take(48).collect();
        candidates = candidates
            .into_iter()
            .enumerate()
            .filter(|(i, _)| keep.contains(i))
            .map(|(_, m)| m)
            .collect();
    }

    // Auto-select a balanced narrative arc of up to 8 milestones spanning Day 1 -> Latest
    auto_select_arc(&mut candidates, 8);

    candidates
}

fn auto_select_arc(milestones: &mut [ChronicleMilestone], target: usize) {
    if milestones.is_empty() {
        return;
    }
    if milestones.len() <= target {
        for m in milestones.iter_mut() {
            m.auto_selected = true;
        }
        return;
    }

    // Group indices by date and pick the best candidate per day first
    let mut best_per_day: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, m) in milestones.iter().enumerate() {
        best_per_day
            .entry(m.date.as_str())
            .and_modify(|cur| {
                if milestones[i].impact_score > milestones[*cur].impact_score {
                    *cur = i;
                }
            })
            .or_insert(i);
    }

    let day_winners: Vec<usize> = best_per_day.into_values().collect();
    let mut selected: BTreeSet<usize> = BTreeSet::new();

    if day_winners.len() <= target {
        for idx in day_winners {
            selected.insert(idx);
        }
        // Fill remaining slots with next highest-impact milestones overall
        let mut rest: Vec<usize> = (0..milestones.len())
            .filter(|i| !selected.contains(i))
            .collect();
        rest.sort_by(|&a, &b| milestones[b].impact_score.cmp(&milestones[a].impact_score));
        for idx in rest.into_iter().take(target.saturating_sub(selected.len())) {
            selected.insert(idx);
        }
    } else {
        // Always anchor the first active day and the latest active day
        selected.insert(day_winners[0]);
        selected.insert(*day_winners.last().unwrap());

        // Divide middle day winners into (target - 2) buckets and pick the strongest in each bucket
        let middle = &day_winners[1..day_winners.len() - 1];
        let buckets = target.saturating_sub(2);
        if buckets > 0 && !middle.is_empty() {
            for b in 0..buckets {
                let start = b * middle.len() / buckets;
                let end = ((b + 1) * middle.len() / buckets).max(start + 1).min(middle.len());
                if let Some(&best_idx) = middle[start..end]
                    .iter()
                    .max_by_key(|&&i| milestones[i].impact_score)
                {
                    selected.insert(best_idx);
                }
            }
        }
    }

    for idx in selected {
        milestones[idx].auto_selected = true;
    }
}
