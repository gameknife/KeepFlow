import { fileURLToPath } from 'node:url'
import { defineSuiteSite } from '@keep-suite/site/config'

export default await defineSuiteSite({
  app: 'keepflow',
  root: fileURLToPath(new URL('..', import.meta.url)),
  title: { zh: '知脉 KeepFlow：接上昨天的代码与 AI 会话', en: 'KeepFlow: pick up your code and AI sessions where you left off' },
  description: {
    zh: '把本地 Git 仓库、Claude Code / Codex / Antigravity 会话和 GitHub 协作接成一条时间线。触限后自动续接，还能把项目历程整理成演进手记。',
    en: 'One timeline for local Git repositories, Claude Code, Codex and Antigravity sessions, and GitHub. Resumes after usage limits and turns a project’s history into a story.',
  },
  docs: {
    zh: [
      ['安装与更新', 'getting-started'],
      ['项目与会话来源', 'workspace-and-sources'],
      ['同步与隐私', 'sync-and-privacy'],
      ['技术架构', 'architecture'],
    ],
    en: [
      ['Install and update', 'getting-started'],
      ['Projects and session sources', 'workspace-and-sources'],
      ['Sync and privacy', 'sync-and-privacy'],
      ['Architecture', 'architecture'],
    ],
  },
})
