<template>
  <section id="privacy" class="privacy">
    <div class="container">
      <header class="section-header">
        <span class="ks-badge">{{ t.badge }}</span>
        <h2 class="section-title">{{ t.title }}</h2>
        <p class="section-desc">{{ t.desc }}</p>
      </header>

      <div class="promise-grid">
        <div v-for="item in t.items" :key="item.title" class="promise ks-card">
          <span class="promise-icon">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" v-html="icons[item.icon] || icons.shield"></svg>
          </span>
          <h3 class="promise-title">{{ item.title }}</h3>
          <p class="promise-desc">{{ item.desc }}</p>
        </div>
      </div>

      <p class="privacy-more">
        <a :href="withBase(t.linkHref)">{{ t.linkText }} →</a>
      </p>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useData, withBase } from 'vitepress'
import { zhCN, enUS } from '../i18n'
import { icons } from './icons'

const { lang } = useData()
const t = computed(() => (lang.value === 'en-US' ? enUS.privacy : zhCN.privacy))
</script>

<style scoped>
.privacy {
  padding: 96px 24px;
  background: linear-gradient(180deg, transparent 0%, var(--vp-c-bg-soft) 18%, var(--vp-c-bg-soft) 82%, transparent 100%);
}

.container {
  max-width: 1120px;
  margin: 0 auto;
}

.section-header {
  text-align: center;
  max-width: 680px;
  margin: 0 auto 48px;
}

.section-title {
  font-size: clamp(1.7rem, 2.8vw, 2.3rem);
  font-weight: 800;
  letter-spacing: -0.02em;
  line-height: 1.3;
  margin: 16px 0 14px;
  color: var(--ks-highlight);
  border: none;
  padding: 0;
}

.section-desc {
  font-size: 1.02rem;
  line-height: 1.8;
  color: var(--vp-c-text-2);
  margin: 0;
}

.promise-grid {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 16px;
}

.promise {
  padding: 24px 22px;
}

.promise-icon {
  width: 42px;
  height: 42px;
  border-radius: 12px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--ks-accent-soft);
  color: var(--ks-accent-strong);
  margin-bottom: 16px;
}

.promise-icon svg {
  width: 21px;
  height: 21px;
}

.promise-title {
  font-size: 1.05rem;
  font-weight: 700;
  color: var(--vp-c-text-1);
  margin: 0 0 8px;
}

.promise-desc {
  font-size: 0.9rem;
  line-height: 1.7;
  color: var(--vp-c-text-2);
  margin: 0;
}

.privacy-more {
  text-align: center;
  margin: 32px 0 0;
  font-size: 0.92rem;
}

.privacy-more a {
  color: var(--ks-accent-strong);
  font-weight: 600;
  text-decoration: none;
}

.privacy-more a:hover {
  text-decoration: underline;
}

@media (max-width: 960px) {
  .promise-grid {
    grid-template-columns: repeat(2, 1fr);
  }
}

@media (max-width: 560px) {
  .promise-grid {
    grid-template-columns: 1fr;
  }
}
</style>
