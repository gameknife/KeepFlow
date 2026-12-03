<template>
  <section id="features" class="features">
    <div class="container">
      <header class="section-header">
        <span class="ks-badge">{{ t.badge }}</span>
        <h2 class="section-title">{{ t.title }}</h2>
        <p class="section-desc">{{ t.desc }}</p>
      </header>

      <article
        v-for="(item, idx) in t.items"
        :key="item.id"
        class="feature"
        :class="[`layout-${item.layout}`, { reverse: item.layout === 'split' && idx % 2 === 1 }]"
      >
        <div class="feature-copy">
          <span class="feature-eyebrow">{{ item.eyebrow }}</span>
          <h3 class="feature-title">{{ item.title }}</h3>
          <p class="feature-desc">{{ item.desc }}</p>
          <ul v-if="item.points.length" class="feature-points">
            <li v-for="pt in item.points" :key="pt">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
                <polyline points="20 6 9 17 4 12" />
              </svg>
              <span>{{ pt }}</span>
            </li>
          </ul>
        </div>

        <div class="feature-visual" :class="`frame-${item.frame}`">
          <figure :style="item.maxWidth ? { maxWidth: item.maxWidth + 'px' } : undefined">
            <img :src="withBase(item.image)" :alt="item.alt" loading="lazy" />
          </figure>
        </div>
      </article>

      <div class="more">
        <h3 class="more-title">{{ t.moreTitle }}</h3>
        <div class="more-grid">
          <div v-for="m in t.more" :key="m.title" class="more-card ks-card">
            <span class="more-icon">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" v-html="icons[m.icon] || icons.spark"></svg>
            </span>
            <div>
              <div class="more-card-title">{{ m.title }}</div>
              <p class="more-card-desc">{{ m.desc }}</p>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useData, withBase } from 'vitepress'
import { zhCN, enUS } from '../i18n'
import { icons } from './icons'

const { lang } = useData()
const t = computed(() => (lang.value === 'en-US' ? enUS.features : zhCN.features))
</script>

<style scoped>
.features {
  padding: 96px 24px 72px;
}

.container {
  max-width: 1160px;
  margin: 0 auto;
}

.section-header {
  text-align: center;
  max-width: 720px;
  margin: 0 auto 72px;
}

.section-title {
  font-size: clamp(1.8rem, 3vw, 2.5rem);
  font-weight: 800;
  letter-spacing: -0.02em;
  line-height: 1.25;
  margin: 16px 0 14px;
  color: var(--ks-highlight);
  border: none;
  padding: 0;
}

.section-desc {
  font-size: 1.04rem;
  line-height: 1.8;
  color: var(--vp-c-text-2);
  margin: 0;
}

.feature {
  display: grid;
  gap: 56px;
  align-items: center;
  margin-bottom: 120px;
}

.layout-split {
  grid-template-columns: 0.8fr 1.2fr;
}

.layout-split.reverse {
  grid-template-columns: 1.2fr 0.8fr;
}

.layout-split.reverse .feature-copy {
  order: 2;
}

.layout-wide {
  grid-template-columns: 1fr;
  gap: 36px;
}

.layout-wide .feature-copy {
  text-align: center;
  max-width: 720px;
  margin: 0 auto;
}

.layout-wide .feature-points {
  justify-content: center;
}

.feature-eyebrow {
  display: inline-block;
  font-size: 0.8rem;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ks-accent-strong);
  margin-bottom: 12px;
}

.feature-title {
  font-size: clamp(1.5rem, 2.4vw, 2rem);
  font-weight: 800;
  line-height: 1.3;
  letter-spacing: -0.015em;
  text-wrap: balance;
  color: var(--ks-highlight);
  margin: 0 0 16px;
}

.feature-desc {
  font-size: 1.02rem;
  line-height: 1.85;
  color: var(--vp-c-text-2);
  margin: 0 0 22px;
}

.feature-points {
  list-style: none;
  padding: 0;
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.layout-wide .feature-points {
  flex-direction: row;
  flex-wrap: wrap;
  gap: 10px 28px;
}

.feature-points li {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  font-size: 0.95rem;
  line-height: 1.6;
  color: var(--vp-c-text-1);
}

.feature-points svg {
  flex-shrink: 0;
  width: 16px;
  height: 16px;
  margin-top: 4px;
  color: var(--ks-accent);
}

.feature-visual {
  display: flex;
  justify-content: center;
}

.feature-visual figure {
  margin: 0;
  width: 100%;
}

.feature-visual img {
  display: block;
  width: 100%;
  height: auto;
}

.frame-window figure {
  border-radius: 14px;
  overflow: hidden;
  border: 1px solid var(--vp-c-border);
  background: var(--vp-c-bg-alt);
  box-shadow: 0 26px 60px -30px rgba(43, 36, 27, 0.36);
}

.frame-phone figure {
  width: min(320px, 72%);
  padding: 6px;
  border-radius: 34px;
  background: #121716;
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 30px 60px -24px rgba(0, 0, 0, 0.45);
}

.frame-phone img {
  border-radius: 28px;
  aspect-ratio: 9 / 19;
  object-fit: cover;
  object-position: top center;
}

.more {
  padding-top: 8px;
}

.more-title {
  text-align: center;
  font-size: 1.35rem;
  font-weight: 700;
  color: var(--ks-highlight);
  margin: 0 0 28px;
}

.more-grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 16px;
}

.more-card {
  display: flex;
  gap: 14px;
  align-items: flex-start;
  padding: 20px;
}

.more-icon {
  flex-shrink: 0;
  width: 38px;
  height: 38px;
  border-radius: 10px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--ks-accent-soft);
  color: var(--ks-accent-strong);
}

.more-icon svg {
  width: 19px;
  height: 19px;
}

.more-card-title {
  font-size: 0.98rem;
  font-weight: 700;
  color: var(--vp-c-text-1);
  margin-bottom: 4px;
}

.more-card-desc {
  font-size: 0.88rem;
  line-height: 1.65;
  color: var(--vp-c-text-2);
  margin: 0;
}

@media (max-width: 960px) {
  .layout-split,
  .layout-split.reverse {
    grid-template-columns: 1fr;
    gap: 32px;
  }
  .layout-split.reverse .feature-copy {
    order: 0;
  }
  .feature {
    margin-bottom: 88px;
  }
  .more-grid {
    grid-template-columns: repeat(2, 1fr);
  }
}

@media (max-width: 640px) {
  .features {
    padding: 64px 18px 48px;
  }
  .layout-wide .feature-copy {
    text-align: left;
  }
  .layout-wide .feature-points {
    flex-direction: column;
    justify-content: flex-start;
  }
  .more-grid {
    grid-template-columns: 1fr;
  }
}
</style>
