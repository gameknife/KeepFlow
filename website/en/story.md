---
title: My story
description: Why the author of KeepFlow built it, and how using it shaped what it is today.
pageClass: ks-reading
sidebar: false
aside: false
prev: false
next: false
---

# Writing code is easy. Picking it up again is hard.

I keep several repositories going at once: KeepWise, KeepPace, KeepDesk and the kit they share. While working on them I switch between Claude Code, Codex and Antigravity, whichever suits the task.

The code does get written faster. But after a night away I have to start by asking: how far did I get? Which conversation settled that decision? Did I leave a file half changed? Every tool keeps its own history, and none of them knows what the others said.

The first version of KeepFlow was written on 3 December 2026. It scans local repositories, reads session logs from all three tools and matches sessions to commits by time. I work on more than one computer, so encrypted sync was there from the start.

<Shot name="today" alt="KeepFlow Today, with work to resume at the top" />

## The first screen answers one question

The earliest project page looked like a data sheet: branch, commits, files, everything. But when I open it, I just want to get going.

So the top is now a short paragraph. It says what you last did and in which tool, how many commits came of it, what is still uncommitted and what is left to do. One button goes back to the terminal. Another copies that context for a different assistant.

<Shot name="project" alt="The “where you left off” card" />

## Every update began with me being stuck

On 5 December Codex switched to compressed session logs, and history stopped loading. That was fixed the same day.

Usage limits are more common. Halfway through a task, the tool tells you to wait a few hours. You can’t do much while waiting, and if you forget, more time is lost. In the 14 December release KeepFlow learned to recognise those notices, read the reset time and send “continue” for me.

<Shot name="resume" alt="A scheduled resume after a usage limit" />

## In the end I wanted to keep the journey too

By the end of the year these apps had all grown into something different. The reasoning behind each step still existed, but it was scattered across all those sessions and commits.

Chronicle was made for that. It starts at the first commit, lays out the key moments by day and sets the original prompts beside them. I pick what I want to tell, change a few titles, add screenshots and export one long picture. The three stories on these websites were written by following the commit history, too.

<Shot name="chronicle" alt="Chronicle milestones" />

## Where it is now

KeepFlow is written with KeepFlow. I keep using it, so what the next version brings mostly depends on where I get stuck next.

If you write code with AI and often forget where you stopped yesterday, please take it. Tell me what you need on [GitHub](https://github.com/gameknife/KeepFlow/issues).
