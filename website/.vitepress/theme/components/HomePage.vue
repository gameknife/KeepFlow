<template>
  <div class="ks-home">
    <HomeHero />
    <FeatureStory />
    <PrivacyPromise />
    <GetApp />
    <SuiteFamily />
  </div>
</template>

<script setup lang="ts">
import HomeHero from './HomeHero.vue'
import FeatureStory from './FeatureStory.vue'
import PrivacyPromise from './PrivacyPromise.vue'
import GetApp from './GetApp.vue'
import SuiteFamily from './SuiteFamily.vue'
</script>

<style scoped>
.ks-home {
  width: 100%;
  min-height: 100vh;
}
</style>
