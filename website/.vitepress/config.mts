import { defineConfig } from 'vitepress'

const base = process.env.GITHUB_PAGES ? '/KeepFlow/' : '/'

export default defineConfig({
  base,
  title: '知脉 · KeepFlow',
  description: '通代码之脉，续思维之流。把本地仓库、三端 AI 结对会话与 GitHub 协作收进同一本开发手记。',
  srcExclude: ['README.md'],
  ignoreDeadLinks: true,
  head: [
    ['link', { rel: 'icon', type: 'image/png', href: `${base}brand/appicon_keepflow.png` }],
    ['meta', { name: 'theme-color', content: '#8a5526' }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:title', content: '知脉 · KeepFlow — 换台电脑或隔了一夜，十秒找回上次写到哪' }],
    ['meta', { property: 'og:description', content: '面向 AI 结对开发时代的本地优先研发中枢：聚合本地 Git 仓库、Claude Code / Codex / Antigravity 会话与 GitHub 协作。' }],
    ['meta', { property: 'og:image', content: 'https://gameknife.github.io/KeepFlow/screenshots/keepflow-desktop-light.png' }],
  ],

  locales: {
    root: {
      label: '简体中文',
      lang: 'zh-CN',
      themeConfig: {
        nav: [
          { text: '功能', link: '/#features' },
          { text: '隐私', link: '/#privacy' },
          { text: '下载', link: '/#download' },
          {
            text: '文档',
            items: [
              { text: '文档总览', link: '/docs/' },
              { text: '安装、更新与构建指南', link: '/docs/getting-started' },
              { text: '三端 AI 会话与 GitHub 配置', link: '/docs/workspace-and-sources' },
              { text: '本地优先与 COS 加密同步', link: '/docs/sync-and-privacy' },
              { text: '架构设计与套件集成', link: '/docs/architecture' }
            ]
          }
        ],
        sidebar: {
          '/docs/': [
            {
              text: '入门与使用',
              items: [
                { text: '文档总览', link: '/docs/' },
                { text: '安装、更新与构建指南', link: '/docs/getting-started' },
                { text: '三端 AI 会话与 GitHub 配置', link: '/docs/workspace-and-sources' }
              ]
            },
            {
              text: '同步与架构',
              items: [
                { text: '本地优先与 COS 加密同步', link: '/docs/sync-and-privacy' },
                { text: '架构设计与套件集成', link: '/docs/architecture' }
              ]
            }
          ]
        },
        footer: {
          message: '知脉 KeepFlow · 知系 Keep Suite',
          copyright: 'Copyright © 2026 gameknife / KeepFlow'
        }
      }
    },
    en: {
      label: 'English',
      lang: 'en-US',
      link: '/en/',
      themeConfig: {
        nav: [
          { text: 'Features', link: '/en/#features' },
          { text: 'Privacy', link: '/en/#privacy' },
          { text: 'Download', link: '/en/#download' },
          {
            text: 'Docs',
            items: [
              { text: 'Docs Overview', link: '/en/docs/' },
              { text: 'Install, Updates & Build', link: '/en/docs/getting-started' },
              { text: 'AI Sessions & GitHub Setup', link: '/en/docs/workspace-and-sources' },
              { text: 'Privacy & Encrypted COS Sync', link: '/en/docs/sync-and-privacy' },
              { text: 'Architecture & Suite Kit', link: '/en/docs/architecture' }
            ]
          }
        ],
        sidebar: {
          '/en/docs/': [
            {
              text: 'Getting Started',
              items: [
                { text: 'Overview', link: '/en/docs/' },
                { text: 'Install, Updates & Build', link: '/en/docs/getting-started' },
                { text: 'AI Sessions & GitHub Setup', link: '/en/docs/workspace-and-sources' }
              ]
            },
            {
              text: 'Sync & Architecture',
              items: [
                { text: 'Privacy & Encrypted COS Sync', link: '/en/docs/sync-and-privacy' },
                { text: 'Architecture & Suite Kit', link: '/en/docs/architecture' }
              ]
            }
          ]
        },
        footer: {
          message: 'KeepFlow · Part of the Keep Suite',
          copyright: 'Copyright © 2026 gameknife / KeepFlow'
        }
      }
    }
  },

  themeConfig: {
    logo: {
      light: '/brand/icon_keepflow_light.png',
      dark: '/brand/icon_keepflow_dark.png',
      alt: 'KeepFlow Logo'
    },
    socialLinks: [
      { icon: 'github', link: 'https://github.com/gameknife/KeepFlow' }
    ]
  }
})
