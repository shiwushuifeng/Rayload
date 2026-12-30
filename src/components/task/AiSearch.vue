<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { bytesToSize } from '@shared/utils'
import { searchResources } from '@/composables/useAiDownloads'
import type { Resource } from '@shared/utils/aiDownloads'
import AiTestBadge from '@/components/common/AiTestBadge.vue'
const props = defineProps<{ dir: string }>()
const emit = defineEmits<{ download: [item: Resource] }>()
const { t } = useI18n()
const query = ref('')
type Results = Awaited<ReturnType<typeof searchResources>>
const selected = ref<Results['items'][number]>()
const results = ref<Results>()
const busy = ref(false)
const error = ref('')
function clear() {
  results.value = undefined
  selected.value = undefined
  error.value = ''
}
function downloadSelected(item: Resource) {
  emit('download', item)
  clear()
}
async function search() {
  if (busy.value || !query.value.trim()) return
  clear()
  busy.value = true
  try {
    const response = await searchResources(query.value.trim(), props.dir)
    results.value = response
    if (response.exact) selected.value = response.items[0]
    if (response.partial) error.value = t('ai.partial')
    else if (!response.items.length) error.value = t('ai.empty')
  } catch {
    error.value = t('ai.error')
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <details class="ai-panel">
    <summary>{{ t('ai.title') }}<AiTestBadge /></summary>
    <p>{{ t('ai.hint') }}</p>
    <input
      v-model="query"
      :disabled="busy"
      maxlength="500"
      :placeholder="t('ai.example')"
      @input="clear"
      @keydown.enter.prevent="search"
    />
    <button type="button" :disabled="busy || !query.trim()" @click="search">
      {{ busy ? '…' : error ? t('app.retry') : t('ai.search') }}
    </button>
    <p role="status">{{ error }}</p>
    <section v-for="item in selected ? [selected] : results?.items" :key="item.url">
      <strong>{{ item.filename || item.name }}</strong>
      <div>{{ item.version || '—' }} · {{ item.type }} · {{ item.size ? bytesToSize(item.size) : '—' }}</div>
      <details v-if="item.reason || item.description">
        <summary>{{ t('ai.details-toggle') }}</summary>
        <p v-if="item.reason">{{ item.reason }}</p>
        <p v-if="item.description">{{ item.description }}</p>
      </details>
      <div>{{ t('ai.from', { source: item.source }) }}</div>
      <div>
        {{
          item.local
            ? t('ai.local', { name: item.local.name, version: item.local.version || '—' })
            : item.local === null
              ? t('ai.unknown')
              : t('ai.absent')
        }}
      </div>
      <template v-if="selected">
        <button type="button" @click="downloadSelected(item)">
          {{ t('web-transfer.download') }}
        </button>
        <button v-if="results && results.items.length > 1" type="button" @click="selected = undefined">
          {{ t('ai.choose') }} ({{ results.items.length }})
        </button>
        <button type="button" @click="clear">{{ t('app.cancel') }}</button>
      </template>
      <button v-else type="button" @click="selected = item">{{ t('ai.choose') }}</button>
    </section>
  </details>
</template>
<style scoped src="../ai.css"></style>
