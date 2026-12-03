export interface I18nContent {
  meta: {
    appId: 'keeppace' | 'keepwise' | 'keepdesk' | 'keepflow'
    /** used for release asset names, e.g. KeepFlow-windows-x64.exe */
    appName: string
    repoUrl: string
    releasesUrl: string
    /** true once a downloadable build is published on GitHub Releases */
    hasRelease: boolean
  }
  hero: {
    eyebrow: string
    title: string
    tagline: string
    subtitle: string
    primaryCta: string
    secondaryCta: string
    platforms: string[]
    image: string
    imageAlt: string
    mobileImage?: string
    mobileImageAlt?: string
  }
  features: {
    badge: string
    title: string
    desc: string
    items: Array<{
      id: string
      eyebrow: string
      title: string
      desc: string
      points: string[]
      image: string
      alt: string
      /** split: text beside image (alternating sides); wide: text above a full-width image */
      layout: 'split' | 'wide'
      frame: 'window' | 'phone'
      /** optional display cap in CSS px for narrow crops */
      maxWidth?: number
    }>
    moreTitle: string
    more: Array<{ icon: string; title: string; desc: string }>
  }
  privacy: {
    badge: string
    title: string
    desc: string
    items: Array<{ icon: string; title: string; desc: string }>
    linkText: string
    linkHref: string
  }
  getApp: {
    title: string
    desc: string
    downloadWin: string
    downloadWinSub: string
    downloadMac: string
    downloadMacSub: string
    allReleases: string
    guide: string
    guideHref: string
    source: string
    note: string
    noteNoRelease: string
  }
  family: {
    title: string
    desc: string
    currentLabel: string
    visit: string
  }
}

export const zhCN: I18nContent = {
  meta: {
    appId: 'keepflow',
    appName: 'KeepFlow',
    repoUrl: 'https://github.com/gameknife/KeepFlow',
    releasesUrl: 'https://github.com/gameknife/KeepFlow/releases',
    hasRelease: true
  },
  hero: {
    eyebrow: '知脉 · KeepFlow',
    title: '通代码之脉，续思维之流。',
    tagline: '隔了一夜或换台电脑，十秒找回上次写到哪',
    subtitle:
      '手头同时推进五六个仓库，Claude Code、Codex 和 Antigravity 各自留下一堆对话，第二天总得翻半天终端和 Git 记录——KeepFlow 把本地代码脉搏、三端 AI 结对会话与 GitHub 协作收进同一本开发手记，坐下就能接上心流。',
    primaryCta: '获取 KeepFlow',
    secondaryCta: '看看它能做什么',
    platforms: ['Windows', 'macOS', 'Linux'],
    image: '/screenshots/keepflow-desktop-light.webp',
    imageAlt: 'KeepFlow 今日概览：继续上次的工作、近 7 日提交与三端 AI 会话统计、待处理与最近脉络'
  },
  features: {
    badge: '主要功能',
    title: '让代码和对话重新连成一条线',
    desc: '不必改变你写代码的方式。KeepFlow 在后台安静读取本地 Git 状态与 AI 会话日志，把零散的现场理顺成随时可续接的脉络。',
    items: [
      {
        id: 'projects',
        eyebrow: '项目工作区与续接',
        title: '每个仓库停在哪一步，一打开就能接着写',
        desc: '自动扫描本地代码目录并匹配 GitHub 仓库。点进任意项目，顶部就是「上次停在哪」上下文续接卡——当前分支、未提交文件、最近提交和上一场 AI 对话的结论一目了然，还能一键在终端续接或复制简报给 AI。',
        points: [
          '实时感知分支、未提交改动、领先/落后提交与 Stash',
          '「上次停在哪」一键在终端续接或复制项目简报给 AI',
          '一键打开终端、IDE、目录或执行 git pull，待办与手记贴在侧栏'
        ],
        image: '/screenshots/feature-projects.webp',
        alt: 'KeepFlow 项目工作区：上次停在哪续接卡、Git 与 AI 融合时间轴、右侧工作区状态与待办',
        layout: 'split',
        frame: 'window'
      },
      {
        id: 'sessions',
        eyebrow: '三端 AI 会话聚合',
        title: 'Claude Code、Codex、Antigravity，一处秒搜与回放',
        desc: '严格只读增量索引三端本地会话日志，内置 SQLite FTS5 全文检索。按 Ctrl+K 搜一句话、一个文件名或一条报错，马上定位到原对话、涉及文件和关联的 Git Commit，直接回放或一键执行 claude --resume / codex resume。',
        points: [
          '同时聚合 Claude Code、Codex 与 Antigravity（含子代理与产物预览）',
          '内置 SQLite FTS5 秒级全文检索，跨盘符路径别名也能准确归属项目',
          '展示缓存命中率与净 Token 消耗，自动软关联会话期间产生的 Git Commit'
        ],
        image: '/screenshots/feature-sessions.webp',
        alt: 'KeepFlow 三端 AI 会话页：左侧全文搜索列表与右侧对话回放、Token 缓存条及关联提交',
        layout: 'split',
        frame: 'window'
      },
      {
        id: 'collab',
        eyebrow: 'GitHub 协作收件箱',
        title: '跨仓库的 PR、Issue 与 CI，不必切十个标签页',
        desc: '基于 ETag 条件缓存的离线友好同步，把名下所有绑定仓库的 Pull Requests、Issues 和 Releases 收拢到一个清爽的收件箱里。查看 Diff 与 CI Checks、一键 Merge，还能根据本地分支提交和关联 AI 会话自动草拟 PR 描述。',
        points: [
          '跨仓库集中处理 PR、Issue 与近期 Release，支持离线缓存',
          '内置 PR Diff 审阅、CI 检查状态与一键 Squash / Merge / Rebase',
          '基于本地提交与关联 AI 会话自动生成 PR 草稿，或把想法一键转 Issue'
        ],
        image: '/screenshots/feature-collab.webp',
        alt: 'KeepFlow GitHub 协作收件箱：跨仓库 Pull Requests 列表、CI 状态徽章与增删行数',
        layout: 'split',
        frame: 'window'
      },
      {
        id: 'review',
        eyebrow: '研发盘点与手记海报',
        title: '把一整年的代码与人机协作，沉淀成一本开发手记',
        desc: '双轨年度研发热力图支持按综合、Git 提交、AI 会话与协作交付自由切换，点击任意一天回看当日脉络。随手记下架构决策（ADR）与灵感，周末一键复制 Markdown 周报，或导出一张 1080 × 1440 纸本手记海报。',
        points: [
          '双轨年度热力图与项目投入分布，点击日期下钻当日全部事件',
          '研发手记与灵感库支持一键升格为 GitHub Issue',
          '一键复制 Markdown 盘点周报，或导出纸本浅色 / 暖夜深色 PNG 海报'
        ],
        image: '/screenshots/feature-review.webp',
        alt: 'KeepFlow 研发盘点与手记页：阶段统计、年度研发热力图、项目投入分布与研发手记',
        layout: 'split',
        frame: 'window'
      }
    ],
    moreTitle: '还有这些',
    more: [
      { icon: 'eye', title: '严格只读不干扰', desc: '通过无锁副本读取 AI 日志与数据库，绝不修改或锁死 Claude / Codex / Antigravity 原文件。' },
      { icon: 'device', title: '多台电脑加密同步', desc: '通过腾讯云 COS 同步项目清单、手记与人/AI 对话正文，换机也能秒搜历史思路。' },
      { icon: 'download', title: '内置签名自动更新', desc: '启动自动检测新版本并校验 minisign 签名，一键原位替换并保留所有本地数据。' },
      { icon: 'eyeOff', title: '一键隐私脱敏', desc: '录屏、写博客或分享海报时，一键把私有仓库名、路径与敏感标题遮起来。' },
      { icon: 'palette', title: '晨曦暖金与多色板', desc: '默认燕麦纸白配赭石暖金，也支持在玉瓷浅色 / 暖夜深色与四套知系色板间切换。' },
      { icon: 'zap', title: '免安装单文件原生', desc: 'Rust + Tauri 2 构建，Windows 单文件双击即用，macOS 通用包原生支持 Apple 芯片与 Intel。' }
    ]
  },
  privacy: {
    badge: '隐私',
    title: '你的代码脉络和对话，永远只属于你自己',
    desc: 'KeepFlow 是纯粹的本地优先桌面应用：所有索引存在本机 SQLite，直连 GitHub 与你自己的对象存储，中间没有我们的服务器。',
    items: [
      { icon: 'folder', title: '本机 SQLite 存储', desc: '项目索引、FTS5 全文检索库与手记全部留在同目录 .private/app/keepflow.sqlite。' },
      { icon: 'shield', title: '凭据严格不离机', desc: 'GitHub Token 单独保存在 .private/github/token.json，绝不纳入任何云同步。' },
      { icon: 'lock', title: '端到端加密同步', desc: '多机同步仅上传压缩并经 XChaCha20-Poly1305 加密的对话正文与状态，不同步工具原始日志。' },
      { icon: 'git', title: '代码完全公开', desc: '完整源码托管在 GitHub，读了哪些文件、发了哪些请求，任何人都可以审查。' }
    ],
    linkText: '了解本地隐私与 COS 加密同步的技术细节',
    linkHref: '/docs/sync-and-privacy'
  },
  getApp: {
    title: '把散落的代码与 AI 对话，接回顺手的心流',
    desc: 'Windows 版是一个免安装单文件，放进任意文件夹双击就能用；macOS 版同时支持 Apple 芯片与 Intel 芯片。内置自动更新，后续升级点一下就好。',
    downloadWin: '下载 Windows 版',
    downloadWinSub: 'Windows 10 / 11 · 单文件免安装',
    downloadMac: '下载 macOS 版',
    downloadMacSub: 'macOS 11+ · Apple 芯片与 Intel',
    allReleases: '全部版本与更新说明',
    guide: '安装与更新指南',
    guideHref: '/docs/getting-started',
    source: '在 GitHub 上查看',
    note: '免费、开源。macOS 版首次打开时，请在「访达」里右键点按应用并选择「打开」。',
    noteNoRelease: '安装包正在准备中，目前可以按安装指南从源码构建。免费、开源。'
  },
  family: {
    title: '知系 · Keep Suite',
    desc: 'KeepFlow 是知系的一员。四款应用共享同一套纸本美学与加密同步基因，各管一件事，数据都只留在你自己手里。',
    currentLabel: '当前',
    visit: '去看看'
  }
}

export const enUS: I18nContent = {
  meta: {
    appId: 'keepflow',
    appName: 'KeepFlow',
    repoUrl: 'https://github.com/gameknife/KeepFlow',
    releasesUrl: 'https://github.com/gameknife/KeepFlow/releases',
    hasRelease: true
  },
  hero: {
    eyebrow: 'KeepFlow',
    title: 'Follow the code, keep the flow.',
    tagline: 'Pick up where you and your AI left off, in ten seconds',
    subtitle:
      'Juggling half a dozen repos with chats scattered across Claude Code, Codex and Antigravity makes coming back the next morning a chore. KeepFlow brings your local Git pulse, AI pair-coding sessions and GitHub inbox into one calm native journal.',
    primaryCta: 'Get KeepFlow',
    secondaryCta: 'See what it does',
    platforms: ['Windows', 'macOS', 'Linux'],
    image: '/screenshots/keepflow-desktop-light.webp',
    imageAlt: 'KeepFlow Today overview with resume cards, 7-day commit and AI session metrics, attention items and recent timeline'
  },
  features: {
    badge: 'Features',
    title: 'Reconnect your code and conversations into one thread',
    desc: 'No need to change how you code. KeepFlow quietly reads your local Git repos and AI session logs in the background, turning scattered context into an instant handoff.',
    items: [
      {
        id: 'projects',
        eyebrow: 'Project Workspace & Resume',
        title: 'Know where every repo stopped, and jump right back in',
        desc: 'Scan your local workspace folders and match GitHub repositories automatically. Open any project to see a “Where You Left Off” card summarizing branch state, dirty files, latest commit and AI conclusions — plus one-click terminal resume or AI briefing copy.',
        points: [
          'Live branch, uncommitted files, ahead/behind counts and stashes',
          '“Where You Left Off” card with one-click terminal resume or briefing copy',
          'Launch terminal, IDE, folder or git pull alongside project checklists and notes'
        ],
        image: '/screenshots/feature-projects.webp',
        alt: 'KeepFlow project workspace with Where You Left Off card, unified Git and AI timeline, and workspace sidebar',
        layout: 'split',
        frame: 'window'
      },
      {
        id: 'sessions',
        eyebrow: 'Unified AI Sessions',
        title: 'Claude Code, Codex and Antigravity, searchable in milliseconds',
        desc: 'Read-only incremental indexing across all three local AI tools powered by SQLite FTS5. Press Ctrl+K to search any phrase, file or error, inspect full transcripts, token cache efficiency and linked Git commits, or run claude --resume / codex resume in place.',
        points: [
          'Aggregates Claude Code, Codex and Antigravity (with subagents and artifact previews)',
          'Instant SQLite FTS5 full-text search with cross-drive path alias matching',
          'Token cache-hit bar and automatic soft links between sessions and Git commits'
        ],
        image: '/screenshots/feature-sessions.webp',
        alt: 'KeepFlow unified AI sessions view with search filters, transcript playback, token cache bar and linked commits',
        layout: 'split',
        frame: 'window'
      },
      {
        id: 'collab',
        eyebrow: 'GitHub Inbox',
        title: 'PRs, issues and CI across all your repos, without ten browser tabs',
        desc: 'Offline-friendly ETag sync pulls open Pull Requests, Issues and Releases from every linked repository into one clean inbox. Inspect diffs and CI checks, merge in one click, or draft a PR description automatically from your local commits and AI sessions.',
        points: [
          'Cross-repo inbox for Pull Requests, Issues and Releases with ETag caching',
          'Built-in PR diff viewer, CI check status and Squash / Merge / Rebase',
          'Auto-draft PR descriptions from branch commits and related AI sessions'
        ],
        image: '/screenshots/feature-collab.webp',
        alt: 'KeepFlow GitHub inbox listing open Pull Requests with CI status badges and diff stats',
        layout: 'split',
        frame: 'window'
      },
      {
        id: 'review',
        eyebrow: 'Review, Heatmap & Journal Posters',
        title: 'Turn a year of coding and AI pairing into a calm dev journal',
        desc: 'Explore a dual-track annual heatmap across combined activity, Git commits, AI sessions and closed items — click any day to drill into its timeline. Capture ADRs and ideas, export a Markdown weekly summary, or render a 1080 × 1440 paper-style poster.',
        points: [
          'Annual dual-track heatmap and project effort breakdown with daily drill-down',
          'Developer notes & idea log with one-click promotion to GitHub Issues',
          'Copy Markdown reports or export light/dark 1080 × 1440 PNG journal posters'
        ],
        image: '/screenshots/feature-review.webp',
        alt: 'KeepFlow review dashboard with annual heatmap, project effort bars and developer notes',
        layout: 'split',
        frame: 'window'
      }
    ],
    moreTitle: 'And also',
    more: [
      { icon: 'eye', title: 'Strictly read-only', desc: 'Reads AI transcripts and databases via lock-free copies, never mutating or locking source files.' },
      { icon: 'device', title: 'Encrypted multi-machine sync', desc: 'Sync projects, notes and human/AI dialogue bodies via Tencent COS so history follows you across machines.' },
      { icon: 'download', title: 'Signed built-in updates', desc: 'Checks GitHub Releases on launch, verifies minisign signatures and swaps binaries in place.' },
      { icon: 'eyeOff', title: 'One-click privacy mask', desc: 'Mask private repository names, paths and titles instantly before sharing your screen or exporting posters.' },
      { icon: 'palette', title: 'Warm paper & dark night', desc: 'Defaults to Warm Ochre Gold on oat paper, with light/dark themes and all four Keep Suite palettes.' },
      { icon: 'zap', title: 'Portable native app', desc: 'Built with Rust and Tauri 2 — single portable .exe on Windows and universal .dmg on macOS.' }
    ]
  },
  privacy: {
    badge: 'Privacy',
    title: 'Your code pulse and AI chats stay in your hands',
    desc: 'KeepFlow is strictly local-first. Your index lives in a local SQLite database, talking directly to GitHub and your own bucket with no middleman servers.',
    items: [
      { icon: 'folder', title: 'Local SQLite store', desc: 'All indexes, FTS5 search data and notes stay beside the app in .private/app/keepflow.sqlite.' },
      { icon: 'shield', title: 'Credentials never leave', desc: 'Your GitHub token stays strictly in .private/github/token.json and is never synced to the cloud.' },
      { icon: 'lock', title: 'Encrypted before sync', desc: 'Only compressed dialogue text and metadata are XChaCha20-Poly1305 encrypted before upload — raw tool logs stay local.' },
      { icon: 'git', title: 'Fully open source', desc: 'Every line of Rust and TypeScript is on GitHub so you can audit every file read and network call.' }
    ],
    linkText: 'Technical details on privacy and encrypted COS sync',
    linkHref: '/en/docs/sync-and-privacy'
  },
  getApp: {
    title: 'Keep every repo and AI thread within arm’s reach',
    desc: 'On Windows it is a single portable file that runs from any folder. The Mac version runs natively on both Apple silicon and Intel, with signed in-place auto-updates built right in.',
    downloadWin: 'Download for Windows',
    downloadWinSub: 'Windows 10 / 11 · portable .exe',
    downloadMac: 'Download for macOS',
    downloadMacSub: 'macOS 11+ · Apple silicon & Intel',
    allReleases: 'All releases & notes',
    guide: 'Installation guide',
    guideHref: '/en/docs/getting-started',
    source: 'View on GitHub',
    note: 'Free and open source. On first launch on macOS, right-click the app in Finder and choose Open.',
    noteNoRelease: 'Installers are on the way. For now, follow the installation guide to build from source. Free and open source.'
  },
  family: {
    title: 'The Keep Suite',
    desc: 'KeepFlow is part of the Keep Suite: four apps sharing one paper-toned craft and encrypted sync core, each focused on one part of life, all keeping your data yours.',
    currentLabel: 'You are here',
    visit: 'Take a look'
  }
}
