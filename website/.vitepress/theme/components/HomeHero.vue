<template>
  <section class="hero ks-grid-bg">
    <div class="ks-radial-glow glow-left"></div>
    <div class="ks-radial-glow ks-radial-glow-2 glow-right"></div>

    <div class="hero-inner">
      <div class="hero-copy">
        <span class="ks-badge">{{ t.eyebrow }}</span>
        <h1 class="hero-title">
          <span class="hero-title-main">{{ t.title }}</span>
          <span class="hero-title-sub">{{ t.tagline }}</span>
        </h1>
        <p class="hero-subtitle">{{ t.subtitle }}</p>

        <div class="hero-actions">
          <a :href="withBase(prefix + '#download')" class="btn btn-primary">
            <svg class="btn-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
              <polyline points="7 10 12 15 17 10" />
              <line x1="12" y1="15" x2="12" y2="3" />
            </svg>
            {{ t.primaryCta }}
          </a>
          <a :href="withBase(prefix + '#features')" class="btn btn-secondary">{{ t.secondaryCta }}</a>
        </div>

        <ul class="hero-platforms">
          <li v-for="p in t.platforms" :key="p">{{ p }}</li>
        </ul>
      </div>

      <div class="hero-visual" :class="{ 'has-phone': t.mobileImage }">
        <figure class="window-shot">
          <img :src="withBase(t.image)" :alt="t.imageAlt" loading="eager" />
        </figure>
        <figure v-if="t.mobileImage" class="phone-shot">
          <img :src="withBase(t.mobileImage)" :alt="t.mobileImageAlt" loading="eager" />
        </figure>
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
const t = computed(() => (isEn.value ? enUS.hero : zhCN.hero))
const prefix = computed(() => (isEn.value ? '/en/' : '/'))
</script>

<style scoped>
.hero {
  position: relative;
  overflow: hidden;
  padding: 72px 32px 96px;
}

.glow-left { top: 4%; left: -140px; }
.glow-right { bottom: 0; right: -140px; }

.hero-inner {
  position: relative;
  z-index: 1;
  max-width: 1240px;
  margin: 0 auto;
  display: grid;
  grid-template-columns: 0.82fr 1.18fr;
  gap: 56px;
  align-items: center;
}

.hero-copy {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
}

.hero-title {
  margin: 20px 0 20px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  letter-spacing: -0.03em;
}

.hero-title-main {
  font-size: clamp(2.4rem, 4vw, 3.4rem);
  font-weight: 800;
  line-height: 1.12;
  text-wrap: balance;
  color: var(--ks-highlight);
}

.hero-title-sub {
  font-size: clamp(1.3rem, 2vw, 1.75rem);
  font-weight: 700;
  line-height: 1.35;
  text-wrap: balance;
  background: linear-gradient(135deg, var(--ks-accent) 0%, var(--ks-accent-2) 100%);
  -webkit-background-clip: text;
  background-clip: text;
  -webkit-text-fill-color: transparent;
}

.hero-subtitle {
  font-size: 1.06rem;
  line-height: 1.8;
  color: var(--vp-c-text-2);
  margin: 0 0 30px;
  max-width: 500px;
}

.hero-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  margin-bottom: 22px;
}

.btn {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 12px 22px;
  border-radius: 11px;
  font-size: 0.95rem;
  font-weight: 600;
  text-decoration: none !important;
  transition: transform 0.2s ease, filter 0.2s ease, border-color 0.2s ease;
}

.btn-icon { width: 17px; height: 17px; }

.btn-primary {
  background: var(--ks-cta-bg);
  color: var(--ks-cta-text) !important;
  box-shadow: var(--ks-cta-shadow);
}

.btn-primary:hover { filter: brightness(1.06); transform: translateY(-1px); }

.btn-secondary {
  background: var(--vp-c-bg-elv);
  color: var(--vp-c-text-1) !important;
  border: 1px solid var(--vp-c-border);
}

.btn-secondary:hover {
  border-color: var(--ks-accent-border);
  color: var(--ks-accent-strong) !important;
  transform: translateY(-1px);
}

.hero-platforms {
  list-style: none;
  padding: 0;
  margin: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 6px 18px;
  font-size: 0.84rem;
  color: var(--vp-c-text-3);
}

.hero-platforms li::before {
  content: '';
  display: inline-block;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--ks-accent);
  margin-right: 8px;
  vertical-align: middle;
}

.hero-visual {
  position: relative;
}

.hero-visual.has-phone {
  padding-right: 64px;
  padding-bottom: 36px;
}

.window-shot {
  margin: 0;
  border-radius: 14px;
  overflow: hidden;
  border: 1px solid var(--vp-c-border);
  background: var(--vp-c-bg-alt);
  box-shadow: 0 30px 70px -28px rgba(43, 36, 27, 0.34);
}

.window-shot img {
  display: block;
  width: 100%;
  height: auto;
}

.phone-shot {
  position: absolute;
  right: 0;
  bottom: 0;
  width: 27%;
  margin: 0;
  padding: 5px;
  border-radius: 26px;
  background: #121716;
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 24px 50px -16px rgba(0, 0, 0, 0.45);
}

.phone-shot img {
  display: block;
  width: 100%;
  aspect-ratio: 9 / 19;
  object-fit: cover;
  object-position: top center;
  border-radius: 21px;
}

@media (max-width: 1024px) {
  .hero { padding: 48px 20px 72px; }
  .hero-inner { grid-template-columns: 1fr; gap: 44px; }
  .hero-copy { align-items: center; text-align: center; }
  .hero-subtitle { max-width: 600px; }
  .hero-actions, .hero-platforms { justify-content: center; }
}

@media (max-width: 640px) {
  .hero-visual.has-phone { padding-right: 32px; padding-bottom: 24px; }
  .phone-shot { width: 30%; border-radius: 18px; padding: 3px; }
  .phone-shot img { border-radius: 15px; }
}
</style>
