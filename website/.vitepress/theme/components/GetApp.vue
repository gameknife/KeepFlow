<template>
  <section id="download" class="get-app">
    <div class="container">
      <div class="cta-card ks-card">
        <img class="cta-icon" :src="withBase(`/brand/appicon_${meta.appId}.png`)" alt="" />
        <h2 class="cta-title">{{ t.title }}</h2>
        <p class="cta-desc">{{ t.desc }}</p>

        <div v-if="meta.hasRelease" class="cta-actions">
          <a :href="winUrl" class="btn btn-primary btn-download">
            <svg class="os-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d="M3 5.1 10.4 4v7.2H3zM11.3 3.9 21 2.5v8.7h-9.7zM3 12.1h7.4v7.2L3 18.2zM11.3 12.1H21v8.7l-9.7-1.4z" />
            </svg>
            <span>
              <span class="btn-label">{{ t.downloadWin }}</span>
              <span class="btn-sub">{{ t.downloadWinSub }}</span>
            </span>
          </a>
          <a :href="macUrl" class="btn btn-primary btn-download">
            <svg class="os-icon" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d="M16.37 12.6c-.02-2.2 1.8-3.26 1.88-3.31-1.03-1.5-2.62-1.7-3.18-1.73-1.35-.14-2.64.8-3.33.8-.69 0-1.74-.78-2.87-.76-1.47.02-2.83.86-3.59 2.18-1.53 2.66-.39 6.6 1.1 8.76.73 1.06 1.6 2.24 2.73 2.2 1.1-.05 1.51-.71 2.84-.71 1.32 0 1.7.71 2.86.69 1.18-.02 1.93-1.07 2.65-2.13.84-1.23 1.18-2.42 1.2-2.48-.03-.01-2.3-.88-2.32-3.5zM14.2 6.13c.6-.73 1.01-1.75.9-2.76-.87.04-1.92.58-2.54 1.31-.56.64-1.05 1.67-.92 2.66.97.08 1.96-.49 2.56-1.21z" />
            </svg>
            <span>
              <span class="btn-label">{{ t.downloadMac }}</span>
              <span class="btn-sub">{{ t.downloadMacSub }}</span>
            </span>
          </a>
        </div>

        <div class="cta-links">
          <a v-if="meta.hasRelease" :href="meta.releasesUrl" target="_blank" rel="noreferrer">{{ t.allReleases }}</a>
          <a :href="withBase(t.guideHref)" :class="{ 'btn btn-primary': !meta.hasRelease }">{{ t.guide }}</a>
          <a :href="meta.repoUrl" target="_blank" rel="noreferrer">{{ t.source }}</a>
        </div>

        <p class="cta-note">{{ meta.hasRelease ? t.note : t.noteNoRelease }}</p>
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
const t = computed(() => (isEn.value ? enUS.getApp : zhCN.getApp))
const meta = computed(() => (isEn.value ? enUS.meta : zhCN.meta))
const latest = computed(() => `${meta.value.repoUrl}/releases/latest/download/${meta.value.appName}`)
const winUrl = computed(() => `${latest.value}-windows-x64.exe`)
const macUrl = computed(() => `${latest.value}-macos-universal.dmg`)
</script>

<style scoped>
.get-app {
  padding: 72px 24px;
}

.container {
  max-width: 880px;
  margin: 0 auto;
}

.cta-card {
  text-align: center;
  padding: 56px 40px 44px;
  background:
    radial-gradient(circle at 50% 0%, var(--ks-radial-color) 0%, transparent 60%),
    var(--ks-card-bg);
}

.cta-icon {
  width: 76px;
  height: 76px;
  border-radius: 18px;
  box-shadow: 0 14px 30px -12px rgba(43, 36, 27, 0.35);
  margin: 0 auto 22px;
  display: block;
}

.cta-title {
  font-size: clamp(1.7rem, 2.8vw, 2.2rem);
  font-weight: 800;
  letter-spacing: -0.02em;
  color: var(--ks-highlight);
  margin: 0 0 12px;
  border: none;
  padding: 0;
}

.cta-desc {
  font-size: 1.02rem;
  line-height: 1.8;
  color: var(--vp-c-text-2);
  max-width: 560px;
  margin: 0 auto 28px;
}

.cta-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 12px;
  margin-bottom: 24px;
}

.btn {
  display: inline-flex;
  align-items: center;
  padding: 12px 22px;
  border-radius: 11px;
  font-size: 0.95rem;
  font-weight: 600;
  text-decoration: none !important;
  transition: transform 0.2s ease, filter 0.2s ease, border-color 0.2s ease;
}

.btn-primary {
  background: var(--ks-cta-bg);
  color: var(--ks-cta-text) !important;
  box-shadow: var(--ks-cta-shadow);
}

.btn-primary:hover {
  filter: brightness(1.06);
  transform: translateY(-1px);
}

.btn-download {
  gap: 12px;
  padding: 12px 22px 12px 18px;
  text-align: left;
  min-width: 210px;
}

.os-icon {
  width: 22px;
  height: 22px;
  flex-shrink: 0;
}

.btn-label {
  display: block;
  font-size: 0.98rem;
  line-height: 1.25;
}

.btn-sub {
  display: block;
  font-size: 0.74rem;
  font-weight: 500;
  opacity: 0.82;
}

.cta-links {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  align-items: center;
  gap: 8px 24px;
  font-size: 0.9rem;
}

.cta-links a:not(.btn) {
  color: var(--ks-accent-strong);
  font-weight: 600;
  text-decoration: none;
}

.cta-links a:not(.btn):hover {
  text-decoration: underline;
}

.cta-note {
  font-size: 0.84rem;
  color: var(--vp-c-text-3);
  margin: 12px 0 0;
}
</style>
