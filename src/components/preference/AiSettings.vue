<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { aiRequest, loadSettings } from '@/composables/useAiDownloads'
import { providerPresets, type Settings, type Credentials } from '@shared/utils/aiDownloads'
import AiTestBadge from '@/components/common/AiTestBadge.vue'
const { t } = useI18n()
const sourceId = () => Array.from(crypto.getRandomValues(new Uint32Array(4))).join('-')
const config = ref<Settings>()
const status = ref('')
const busy = ref(false)
async function sync(save = false) {
  busy.value = true
  status.value = ''
  try {
    if (save) await aiRequest({ op: 'save', config: config.value })
    config.value = await loadSettings()
    if (save) status.value = t('ai.saved')
  } catch {
    status.value = t('ai.error')
  } finally {
    busy.value = false
  }
}
onMounted(() => sync())
function resetKey(entry: Credentials) {
  entry.secret = ''
  entry.saved = false
}
function changeProvider() {
  const c = config.value
  if (!c) return
  const preset = providerPresets.find((item) => item.id === c.provider)
  if (!preset) return
  c.url = preset.url
  c.model = ''
  resetKey(c)
}
function modelHint() {
  return providerPresets.find((item) => item.id === config.value?.provider)?.modelHint ?? ''
}
function addRayload() {
  config.value?.sources.push({
    id: sourceId(),
    name: 'Rayload · GitHub',
    protocol: 'json',
    enabled: true,
    url: 'https://api.github.com/repos/shiwushuifeng/Rayload/releases/latest',
  })
}
function move(i: number, delta: number) {
  const list = config.value?.sources
  if (list) list.splice(i + delta, 0, ...list.splice(i, 1))
}
</script>
<template>
  <details class="ai-panel">
    <summary>{{ t('ai.settings') }}<AiTestBadge /></summary>
    <fieldset v-if="config" :disabled="busy" @input="status = ''">
      <label
        >{{ t('ai.provider')
        }}<select v-model="config.provider" @change="changeProvider">
          <option v-for="provider in providerPresets" :key="provider.id" :value="provider.id">
            {{ provider.label }}
          </option>
        </select></label
      >
      <label>Base URL<input v-model.trim="config.url" type="url" @input="resetKey(config)" /></label>
      <label>{{ t('ai.model') }}<input v-model.trim="config.model" :placeholder="modelHint()" /></label>
      <label
        >API Key<input
          v-model.trim="config.secret"
          type="password"
          autocomplete="new-password"
          :placeholder="config.saved ? '••••••' : ''"
      /></label>
      <button v-if="config.saved" type="button" @click="resetKey(config)">{{ t('app.delete') }} API Key</button>
      <strong>{{ t('ai.sources') }}</strong>
      <button type="button" @click="addRayload">+ Rayload · GitHub</button>
      <section v-for="(s, i) in config.sources" :key="s.id">
        <label><input v-model="s.enabled" type="checkbox" />{{ t('ai.enabled') }} · {{ i + 1 }}</label>
        <label>{{ t('ai.name') }}<input v-model.trim="s.name" /></label>
        <label
          >{{ t('ai.protocol')
          }}<select v-model="s.protocol">
            <option value="json">HTTPS JSON</option>
          </select></label
        >
        <label>URL<input v-model.trim="s.url" type="url" @input="resetKey(s)" /></label>
        <label
          >Bearer ({{ t('ai.optional') }})<input
            v-model.trim="s.secret"
            type="password"
            autocomplete="new-password"
            :placeholder="s.saved ? '••••••' : ''"
        /></label>
        <button v-if="s.saved" type="button" @click="resetKey(s)">{{ t('app.delete') }} Bearer</button>
        <div>
          <button type="button" :disabled="i === 0" @click="move(i, -1)">↑</button
          ><button type="button" :disabled="i === config.sources.length - 1" @click="move(i, 1)">↓</button>
          <button type="button" @click="config.sources.splice(i, 1)">{{ t('app.delete') }}</button>
        </div>
      </section>
      <button
        type="button"
        @click="config.sources.push({ id: sourceId(), name: '', protocol: 'json', url: '', enabled: true })"
      >
        + {{ t('ai.sources') }}
      </button>
      <button type="button" :disabled="config.sources.some((s) => !s.name || !s.url)" @click="sync(true)">
        {{ t('app.save') }} · {{ t('ai.settings') }}
      </button>
    </fieldset>
    <button v-else-if="!busy" type="button" @click="sync()">{{ t('app.retry') }}</button>
    <p role="status">{{ status }}</p>
  </details>
</template>
<style scoped src="../ai.css"></style>
