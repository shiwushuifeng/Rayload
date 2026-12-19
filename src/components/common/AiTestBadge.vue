<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<template>
  <span class="ai-test-badge">{{ t('ai.test') }}</span>
</template>

<style scoped>
.ai-test-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 18px;
  margin-left: 6px;
  padding: 0 7px;
  border: 1px solid var(--m3-error);
  border-radius: 999px;
  background: color-mix(in srgb, var(--m3-error) 8%, transparent);
  color: var(--m3-error);
  font-size: 11px;
  font-weight: 600;
  line-height: 16px;
  letter-spacing: 0.02em;
  vertical-align: middle;
  white-space: nowrap;
}
</style>
