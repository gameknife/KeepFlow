---
title: Projects and session sources
description: Choose your code folders, where AI sessions are read from and how GitHub connects, then use scheduled resume and Chronicle.
---

# Projects and session sources

## Local Repository Roots & Git Pulse

Add your development folders (one path per line, such as `D:\code` or `~/workspace`) under **Settings → Workspace & AI Sources**:

- Scans up to two levels deep for Git repositories and maps `origin` remotes to GitHub `owner/repo` slugs automatically;
- Tracks current branch, ahead/behind counts, staged/modified/untracked files, stashes and a 365-day commit heatmap;
- Lets you configure your preferred editor (VS Code / Cursor / File Explorer), terminal (Windows Terminal / PowerShell / CMD) and stale-project reminder threshold.

## Read-Only AI Session Indexing

KeepFlow incrementally indexes local transcripts from three AI coding tools without modifying or locking their files:

| Tool | Default Path | Highlights |
| :--- | :--- | :--- |
| **Claude Code** | `~/.claude/projects/` | Full dialogue playback, token cache hit rate, one-click `claude --resume` |
| **Codex** | `~/.codex/sessions/` | Plain and compressed logs (`.jsonl`, `.jsonl.zst`), session summaries, folded tool groups, one-click `codex resume` |
| **Antigravity** | `~/.gemini/antigravity/` | Lock-free copy of `conversation_summaries.db`, `transcript.jsonl`, subagents and Markdown artifacts |

- **Cross-drive path aliases**: Bind legacy or moved directories under a project so historical sessions stay grouped cleanly.
- **Automatic Session ↔ Commit links**: Soft-links commits made during an AI session window so you can jump between code changes and design discussions.

## GitHub Collaboration Inbox

Paste a Personal Access Token with `repo` (or fine-grained Issues / Pull Requests / Contents Read+Write) permissions under **Settings → GitHub**:

- Uses conditional ETag requests to conserve rate limits and keep PRs, Issues and Releases readable offline;
- Supports PR diff review, CI check badges, Squash / Merge / Rebase, and drafting PR descriptions from local commits and related AI sessions;
- Converts any developer note or idea into a GitHub Issue with one click.

## Usage limits and scheduled resume

When Claude Code, Codex or Antigravity reaches a usage limit, KeepFlow marks the session and reads when the limit is expected to lift.

1. Open the session and look for **已触限 · 定时续接** (Limit reached · Scheduled resume).
2. Choose how to resume (automatic, desktop app or CLI), when, and what to send.
3. Leave KeepFlow running. At the set time it sends the instruction and shows the result in the same place.

Nothing is sent while the computer sleeps or KeepFlow is closed.

## Chronicle

The **演进** (Chronicle) page lays out a project from its first commit to today:

- key moments are picked for you, with the prompts, commits and size of change behind them;
- each one can be kept or dropped, retitled, annotated and illustrated;
- filter by folder or date range to tell the story of one part;
- copy the result as Markdown, or export a long poster, a card or a wide cover.

Original prompts appear in the result. Read them before sharing, or switch off **原始 Prompt 引用** (Prompt quotes) when exporting.
