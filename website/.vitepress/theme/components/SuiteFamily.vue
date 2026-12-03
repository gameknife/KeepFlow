<template>
  <section id="family" class="family">
    <div class="container">
      <header class="section-header">
        <h2 class="section-title">{{ t.title }}</h2>
        <p class="section-desc">{{ t.desc }}</p>
      </header>

      <div class="family-grid">
        <a
          v-for="m in members"
          :key="m.id"
          :href="m.id === meta.appId ? undefined : m.siteUrl"
          class="member ks-card"
          :class="{ current: m.id === meta.appId }"
        >
          <img class="member-icon" :src="withBase(`/brand/appicon_${meta.appId}.png`)" v-if="m.id === meta.appId" alt="" />
          <span v-else class="member-dot" :style="{ background: m.color }">{{ isEn ? m.enInitial : m.zhInitial }}</span>
          <div class="member-body">
            <div class="member-name">
              {{ isEn ? m.enTitle : m.zhTitle }}
              <span v-if="m.id === meta.appId" class="current-pill">{{ t.currentLabel }}</span>
            </div>
            <p class="member-desc">{{ isEn ? m.enDesc : m.zhDesc }}</p>
            <span v-if="m.id !== meta.appId" class="member-link">{{ t.visit }} →</span>
          </div>
        </a>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useData, withBase } from 'vitepress'
import { zhCN, enUS } from '../i18n'

const { lang } = useData()
const isEn = computed(() => lang.value === 'en-US')
const t = computed(() => (isEn.value ? enUS.family : zhCN.family))
const meta = computed(() => (isEn.value ? enUS.meta : zhCN.meta))

const members = [
  {
    id: 'keepflow',
    color: '#8a5526',
    zhInitial: '脉',
    enInitial: 'F',
    zhTitle: '知脉 · KeepFlow',
    enTitle: 'KeepFlow',
    zhDesc: '本地代码脉搏、三端 AI 结对会话与 GitHub 协作，收进同一本开发手记。',
    enDesc: 'Local Git pulse, unified AI pair-coding sessions and GitHub collaboration in one journal.',
    siteUrl: 'https://gameknife.github.io/KeepFlow/'
  },
  {
    id: 'keepdesk',
    color: '#4f46e5',
    zhInitial: '序',
    enInitial: 'D',
    zhTitle: '知序 · KeepDesk',
    enTitle: 'KeepDesk',
    zhDesc: '项目、常用网站、行情和订阅，开机一屏全看到。',
    enDesc: 'Projects, bookmarks, markets and feeds — all on one screen.',
    siteUrl: 'https://gameknife.github.io/KeepDesk/'
  },
  {
    id: 'keepwise',
    color: '#0d9488',
    zhInitial: '衡',
    enInitial: 'W',
    zhTitle: '知衡 · KeepWise',
    enTitle: 'KeepWise',
    zhDesc: '看清家底、收益和离财务自由还有多远。',
    enDesc: 'See your net worth, returns and how close you are to financial independence.',
    siteUrl: 'https://gameknife.github.io/KeepWise/'
  },
  {
    id: 'keeppace',
    color: '#4d8d60',
    zhInitial: '律',
    enInitial: 'P',
    zhTitle: '知律 · KeepPace',
    enTitle: 'KeepPace',
    zhDesc: '把手环里的步数、睡眠和跑步轨迹，变成一本安静的健康手记。',
    enDesc: 'Turn your tracker’s steps, sleep and runs into a calm health journal.',
    siteUrl: 'https://gameknife.github.io/KeepPace/'
  }
]
</script>

<style scoped>
.family {
  padding: 48px 24px 96px;
}

.container {
  max-width: 1120px;
  margin: 0 auto;
}

.section-header {
  text-align: center;
  max-width: 640px;
  margin: 0 auto 36px;
}

.section-title {
  font-size: 1.5rem;
  font-weight: 800;
  color: var(--ks-highlight);
  margin: 0 0 10px;
  border: none;
  padding: 0;
}

.section-desc {
  font-size: 0.98rem;
  line-height: 1.75;
  color: var(--vp-c-text-2);
  margin: 0;
}

.family-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 16px;
}

.member {
  display: flex;
  gap: 14px;
  align-items: flex-start;
  padding: 22px;
  text-decoration: none !important;
  color: inherit;
}

.member.current {
  border-color: var(--ks-accent-border);
  cursor: default;
}

.member-icon,
.member-dot {
  flex-shrink: 0;
  width: 44px;
  height: 44px;
  border-radius: 12px;
}

.member-dot {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  font-weight: 700;
  font-size: 1.05rem;
}

.member-name {
  font-size: 1rem;
  font-weight: 700;
  color: var(--vp-c-text-1);
  margin-bottom: 4px;
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.current-pill {
  font-size: 0.7rem;
  font-weight: 600;
  color: var(--ks-accent-strong);
  background: var(--ks-accent-soft);
  border-radius: 999px;
  padding: 2px 8px;
}

.member-desc {
  font-size: 0.88rem;
  line-height: 1.65;
  color: var(--vp-c-text-2);
  margin: 0 0 8px;
}

.member-link {
  font-size: 0.85rem;
  font-weight: 600;
  color: var(--ks-accent-strong);
}

@media (max-width: 760px) {
  .family-grid {
    grid-template-columns: 1fr;
  }
}
</style>
