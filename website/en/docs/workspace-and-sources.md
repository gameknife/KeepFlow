---
title: AI Sessions & GitHub Setup
description: Configure local repository roots, read-only Claude Code / Codex / Antigravity sources, and GitHub PAT integration
---

# AI Sessions & GitHub Setup

## Local Repository Roots & Git Pulse

Add your development folders (one path per line, such as `P:\github` or `~/workspace`) under **Settings → Workspace & AI Sources**:

- Scans up to two levels deep for Git repositories and maps `origin` remotes to GitHub `owner/repo` slugs automatically;
- Tracks current branch, ahead/behind counts, staged/modified/untracked files, stashes and a 365-day commit heatmap;
- Lets you configure your preferred editor (VS Code / Cursor / File Explorer), terminal (Windows Terminal / PowerShell / CMD) and stale-project reminder threshold.

## Read-Only AI Session Indexing

KeepFlow incrementally indexes local transcripts from three AI coding tools without modifying or locking their files:

| Tool | Default Path | Highlights |
| :--- | :--- | :--- |
| **Claude Code** | `~/.claude/projects/` | Full dialogue playback, token cache hit rate, one-click `claude --resume` |
| **Codex** | `~/.codex/sessions/` | Session summaries, folded tool groups, one-click `codex resume` |
| **Antigravity** | `~/.gemini/antigravity/` | Lock-free copy of `conversation_summaries.db`, `transcript.jsonl`, subagents and Markdown artifacts |

- **Cross-drive path aliases**: Bind legacy or moved directories under a project so historical sessions stay grouped cleanly.
- **Automatic Session ↔ Commit links**: Soft-links commits made during an AI session window so you can jump between code changes and design discussions.

## GitHub Collaboration Inbox

Paste a Personal Access Token with `repo` (or fine-grained Issues / Pull Requests / Contents Read+Write) permissions under **Settings → GitHub**:

- Uses conditional ETag requests to conserve rate limits and keep PRs, Issues and Releases readable offline;
- Supports PR diff review, CI check badges, Squash / Merge / Rebase, and drafting PR descriptions from local commits and related AI sessions;
- Converts any developer note or idea into a GitHub Issue with one click.
