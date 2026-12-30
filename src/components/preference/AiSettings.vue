<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import {
  NAlert,
  NButton,
  NCard,
  NCheckbox,
  NEmpty,
  NIcon,
  NInput,
  NInputNumber,
  NSelect,
  NSpace,
  NSwitch,
  NTabPane,
  NTabs,
  NTag,
  NText,
} from 'naive-ui'
import {
  AddOutline,
  ArrowDownOutline,
  ArrowUpOutline,
  CheckmarkCircleOutline,
  CloseCircleOutline,
  ExtensionPuzzleOutline,
  FlashOutline,
  RefreshOutline,
  SaveOutline,
  TrashOutline,
} from '@vicons/ionicons5'
import { getErrorMessage } from '@shared/utils/errorMessage'
import {
  fetchAiModels,
  listInstalledPluginSources,
  loadSettings,
  saveSettings,
  testAiConnection,
  testAiSource,
  type AiPluginSourceInfo,
  type AiSourceTestResult,
  type AiTestResult,
} from '@/composables/useAiDownloads'
import {
  basicSourceTemplates,
  providerPresets,
  requiresApiKey,
  type Credentials,
  type Settings,
  type Source,
  type SourceProtocol,
} from '@shared/utils/aiDownloads'
import AiTestBadge from '@/components/common/AiTestBadge.vue'

const props = withDefaults(defineProps<{ embedded?: boolean }>(), { embedded: false })
const emit = defineEmits<{ saved: [] }>()

const { t } = useI18n()
const router = useRouter()

const sourceId = () => Array.from(crypto.getRandomValues(new Uint32Array(4))).join('-')
const config = ref<Settings>()
const status = ref('')
const statusType = ref<'success' | 'error' | 'info'>('info')
const busy = ref(false)
const testing = ref(false)
const testResult = ref<AiTestResult | null>(null)
const fetchingModels = ref(false)
const fetchedModels = ref<string[]>([])
const testingSourceId = ref<string | null>(null)
const sourceTestResults = ref<Record<string, AiSourceTestResult>>({})
const installedPlugins = ref<AiPluginSourceInfo[]>([])

const providerOptions = computed(() =>
  providerPresets.map((p) => ({
    label: p.label,
    value: p.id,
  })),
)

const protocolOptions = computed(() => [
  { label: 'GitHub Releases (owner/repo)', value: 'github-release' },
  { label: 'GitHub Search', value: 'github-search' },
  { label: 'MirrorZ ISO', value: 'mirrorz' },
  { label: 'F-Droid Official', value: 'fdroid' },
  { label: 'HTTPS JSON', value: 'json' },
])

const approvalPolicyOptions = computed(() => [
  { label: t('ai.approval-policy-always'), value: 'always' },
  { label: t('ai.approval-policy-external'), value: 'external-only' },
  { label: t('ai.approval-policy-off'), value: 'off' },
])

const modelOptions = computed(() => fetchedModels.value.map((m) => ({ label: m, value: m })))

const currentPreset = computed(() => providerPresets.find((p) => p.id === config.value?.provider))

const keyRequired = computed(() => (config.value ? requiresApiKey(config.value) : true))

const hasInvalidSource = computed(
  () =>
    config.value?.sources.some(
      (s) =>
        !s.name.trim() ||
        (s.protocol !== 'github-search' && s.protocol !== 'mirrorz' && s.protocol !== 'fdroid' && !s.url.trim()),
    ) ?? false,
)

async function sync(save = false): Promise<void> {
  busy.value = true
  status.value = ''
  try {
    if (save && config.value) {
      await saveSettings(config.value)
    }
    config.value = await loadSettings()
    installedPlugins.value = await listInstalledPluginSources()
    if (save) {
      statusType.value = 'success'
      status.value = t('ai.saved')
      emit('saved')
    }
  } catch (err) {
    statusType.value = 'error'
    status.value = getErrorMessage(err) || t('ai.error')
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  void sync()
})

function clearSecret(entry: Credentials): void {
  entry.secret = ''
  entry.saved = false
}

function changeProvider(providerId: string): void {
  const c = config.value
  if (!c) return
  const preset = providerPresets.find((item) => item.id === providerId)
  if (!preset) return
  c.url = preset.url
  fetchedModels.value = []
  testResult.value = null
}

async function handleTestConnection(): Promise<void> {
  if (!config.value || testing.value) return
  testing.value = true
  testResult.value = null
  try {
    testResult.value = await testAiConnection(config.value)
  } catch (err) {
    testResult.value = {
      ok: false,
      latencyMs: 0,
      message: getErrorMessage(err) || t('ai.error'),
    }
  } finally {
    testing.value = false
  }
}

async function handleFetchModels(): Promise<void> {
  if (!config.value || fetchingModels.value) return
  fetchingModels.value = true
  status.value = ''
  try {
    const models = await fetchAiModels(config.value)
    fetchedModels.value = models
    if (models.length === 0) {
      statusType.value = 'info'
      status.value = t('ai.models-empty')
    } else if (!config.value.model.trim()) {
      config.value.model = models[0]
    }
  } catch (err) {
    statusType.value = 'error'
    status.value = getErrorMessage(err) || t('ai.error')
  } finally {
    fetchingModels.value = false
  }
}

async function handleTestSource(src: Source): Promise<void> {
  if (testingSourceId.value) return
  testingSourceId.value = src.id
  try {
    sourceTestResults.value[src.id] = await testAiSource(src)
  } catch (err) {
    sourceTestResults.value[src.id] = {
      ok: false,
      latencyMs: 0,
      count: 0,
      message: getErrorMessage(err) || t('ai.error'),
    }
  } finally {
    testingSourceId.value = null
  }
}

function addTemplateSource(templateKey: string): void {
  const c = config.value
  const tpl = basicSourceTemplates.find((item) => item.key === templateKey)
  if (!c || !tpl) return
  c.sources.push({
    id: sourceId(),
    name: tpl.name,
    protocol: tpl.protocol,
    enabled: true,
    url: tpl.url,
  })
}

function addBlankSource(protocol: SourceProtocol): void {
  config.value?.sources.push({
    id: sourceId(),
    name: '',
    protocol,
    enabled: true,
    url: protocol === 'mirrorz' ? 'https://mirrors.tuna.tsinghua.edu.cn/static/status/mirrorz.json' : '',
  })
}

function moveSource(i: number, delta: number): void {
  const list = config.value?.sources
  if (!list) return
  list.splice(i + delta, 0, ...list.splice(i, 1))
}

function isPluginSelected(file: string): boolean {
  const list = config.value?.pluginSourceFiles ?? []
  return list.length === 0 || list.includes(file)
}

function togglePluginSource(file: string, checked: boolean): void {
  const c = config.value
  if (!c) return
  const allFiles = installedPlugins.value.map((p) => p.file)
  const current = new Set(c.pluginSourceFiles && c.pluginSourceFiles.length > 0 ? c.pluginSourceFiles : allFiles)
  if (checked) {
    current.add(file)
  } else {
    current.delete(file)
  }
  c.pluginSourceFiles = current.size === allFiles.length ? [] : Array.from(current)
}

function sourceUrlPlaceholder(protocol: SourceProtocol): string {
  switch (protocol) {
    case 'github-release':
      return 'owner/repo (e.g. shiwushuifeng/Rayload)'
    case 'github-search':
      return 'https://api.github.com/search/repositories'
    case 'mirrorz':
      return 'https://mirrors.ustc.edu.cn/static/json/mirrorz.json'
    case 'fdroid':
      return 'https://search.f-droid.org/api/search_apps'
    default:
      return 'https://example.com/catalog.json'
  }
}

function openPluginsPage(): void {
  void router.push({ name: 'plugins' })
}
</script>

<template>
  <div class="ai-settings-root" :class="{ 'ai-settings-root--embedded': props.embedded }">
    <div v-if="!props.embedded" class="ai-settings-header">
      <span class="ai-settings-title">{{ t('ai.settings') }}</span>
      <AiTestBadge />
    </div>

    <template v-if="config">
      <NCard size="small" :bordered="true" class="ai-settings-card">
        <div class="ai-field-grid">
          <div class="ai-field">
            <label class="ai-field-label">{{ t('ai.provider') }}</label>
            <NSelect
              v-model:value="config.provider"
              :options="providerOptions"
              :disabled="busy"
              @update:value="changeProvider"
            />
          </div>

          <div class="ai-field">
            <label class="ai-field-label">Base URL</label>
            <NInput
              v-model:value="config.url"
              :disabled="busy"
              placeholder="https://api.openai.com/v1"
              @update:value="testResult = null"
            />
          </div>

          <div v-if="config.provider === 'azure'" class="ai-field">
            <label class="ai-field-label">API Version</label>
            <NInput v-model:value="config.apiVersion" :disabled="busy" placeholder="2024-10-21" />
          </div>

          <div class="ai-field">
            <div class="ai-field-label-row">
              <label class="ai-field-label">{{ t('ai.model') }}</label>
              <NButton
                v-if="currentPreset?.supportsModelsEndpoint !== false"
                text
                size="tiny"
                type="primary"
                :loading="fetchingModels"
                :disabled="busy"
                @click="handleFetchModels"
              >
                <template #icon>
                  <NIcon><RefreshOutline /></NIcon>
                </template>
                {{ t('ai.fetch-models') }}
              </NButton>
            </div>
            <NSelect
              v-if="fetchedModels.length > 0"
              v-model:value="config.model"
              :options="modelOptions"
              filterable
              tag
              :disabled="busy"
              :placeholder="currentPreset?.modelHint || ''"
            />
            <NInput
              v-else
              v-model:value="config.model"
              :disabled="busy"
              :placeholder="currentPreset?.modelHint || ''"
            />
          </div>

          <div class="ai-field">
            <div class="ai-field-label-row">
              <label class="ai-field-label">
                API Key
                <NTag v-if="!keyRequired" size="tiny" round :bordered="false">{{ t('ai.optional') }}</NTag>
              </label>
              <NButton
                v-if="config.saved || config.secret"
                text
                size="tiny"
                :disabled="busy"
                @click="clearSecret(config)"
              >
                {{ t('ai.clear-key') }}
              </NButton>
            </div>
            <NInput
              v-model:value="config.secret"
              type="password"
              show-password-on="click"
              :disabled="busy"
              :input-props="{ autocomplete: 'new-password' }"
              :placeholder="config.saved ? '•••••••• (saved)' : keyRequired ? 'sk-...' : t('ai.optional')"
            />
          </div>

          <div class="ai-inline-row">
            <div class="ai-field ai-field--compact">
              <label class="ai-field-label">{{ t('ai.timeout-sec') }}</label>
              <NInputNumber v-model:value="config.timeoutSec" :min="5" :max="120" :disabled="busy" size="small" />
            </div>

            <div class="ai-field" style="flex: 1 1 200px">
              <label class="ai-field-label">{{ t('ai.require-approval') }}</label>
              <NSelect
                v-model:value="config.approvalPolicy"
                :options="approvalPolicyOptions"
                :disabled="busy"
                size="small"
              />
            </div>
          </div>

          <div class="ai-switch-row">
            <div class="ai-switch-copy">
              <span class="ai-field-label">{{ t('ai.enable-web-search') }}</span>
              <NText depth="3" class="ai-switch-hint">{{ t('ai.enable-web-search-hint') }}</NText>
            </div>
            <NSwitch v-model:value="config.enableWebSearch" :disabled="busy" />
          </div>

          <div v-if="config.trustedDomains && config.trustedDomains.length > 0" class="ai-field">
            <label class="ai-field-label">{{ t('ai.trusted-domains') }}</label>
            <NSpace :size="6" wrap>
              <NTag
                v-for="(dom, idx) in config.trustedDomains"
                :key="dom"
                size="small"
                round
                closable
                @close="config.trustedDomains?.splice(idx, 1)"
              >
                {{ dom }}
              </NTag>
            </NSpace>
          </div>

          <div class="ai-test-row">
            <NButton
              secondary
              class="ai-touch-btn"
              :loading="testing"
              :disabled="busy || !config.url.trim()"
              @click="handleTestConnection"
            >
              <template #icon>
                <NIcon><FlashOutline /></NIcon>
              </template>
              {{ t('ai.test-connection') }}
            </NButton>
            <div v-if="testResult" class="ai-test-feedback" :class="testResult.ok ? 'is-ok' : 'is-err'">
              <NIcon :size="15">
                <CheckmarkCircleOutline v-if="testResult.ok" />
                <CloseCircleOutline v-else />
              </NIcon>
              <span>
                {{ testResult.message }}
                <template v-if="testResult.latencyMs > 0"> ({{ testResult.latencyMs }} ms)</template>
              </span>
            </div>
          </div>
        </div>
      </NCard>

      <NCard size="small" :bordered="true" class="ai-settings-card">
        <NTabs type="segment" animated size="small">
          <NTabPane name="basic" :tab="t('ai.sources-basic')">
            <div class="ai-sources-toolbar">
              <NButton size="small" secondary @click="addTemplateSource('rayload')">+ Rayload · GitHub</NButton>
              <NButton size="small" secondary @click="addTemplateSource('mirrorz-ustc')">+ USTC MirrorZ</NButton>
              <NButton size="small" secondary @click="addTemplateSource('mirrorz')">+ TUNA MirrorZ</NButton>
              <NButton size="small" secondary @click="addTemplateSource('fdroid')">+ F-Droid</NButton>
              <NButton size="small" secondary @click="addTemplateSource('github-search')">
                + {{ t('ai.source-github-search') }}
              </NButton>
              <NButton size="small" secondary @click="addBlankSource('github-release')">
                <template #icon><NIcon><AddOutline /></NIcon></template>
                GitHub Repo
              </NButton>
              <NButton size="small" secondary @click="addBlankSource('json')">
                <template #icon><NIcon><AddOutline /></NIcon></template>
                JSON
              </NButton>
            </div>

            <NEmpty v-if="config.sources.length === 0" size="small" :description="t('ai.sources-empty')" />

            <div v-else class="ai-source-list">
              <div v-for="(s, i) in config.sources" :key="s.id" class="ai-source-item">
                <div class="ai-source-head">
                  <NSpace align="center" :size="8">
                    <NSwitch v-model:value="s.enabled" size="small" :disabled="busy" />
                    <NTag size="tiny" round>{{ i + 1 }}</NTag>
                    <NText strong class="ai-source-title">{{ s.name || t('ai.sources') }}</NText>
                  </NSpace>
                  <NSpace :size="4">
                    <NButton size="tiny" quaternary :disabled="i === 0 || busy" @click="moveSource(i, -1)">
                      <template #icon><NIcon><ArrowUpOutline /></NIcon></template>
                    </NButton>
                    <NButton
                      size="tiny"
                      quaternary
                      :disabled="i === config.sources.length - 1 || busy"
                      @click="moveSource(i, 1)"
                    >
                      <template #icon><NIcon><ArrowDownOutline /></NIcon></template>
                    </NButton>
                    <NButton size="tiny" quaternary type="error" :disabled="busy" @click="config.sources.splice(i, 1)">
                      <template #icon><NIcon><TrashOutline /></NIcon></template>
                    </NButton>
                  </NSpace>
                </div>

                <div class="ai-source-fields">
                  <NInput v-model:value="s.name" size="small" :disabled="busy" :placeholder="t('ai.name')" />
                  <NSelect v-model:value="s.protocol" size="small" :options="protocolOptions" :disabled="busy" />
                  <NInput
                    v-model:value="s.url"
                    size="small"
                    :disabled="busy"
                    :placeholder="sourceUrlPlaceholder(s.protocol)"
                  />
                  <div class="ai-source-secret-row">
                    <NInput
                      v-model:value="s.secret"
                      size="small"
                      type="password"
                      show-password-on="click"
                      :disabled="busy"
                      :input-props="{ autocomplete: 'new-password' }"
                      :placeholder="s.saved ? 'Bearer •••• (saved)' : `Bearer (${t('ai.optional')})`"
                    />
                    <NButton v-if="s.saved || s.secret" size="small" quaternary @click="clearSecret(s)">
                      {{ t('ai.clear-key') }}
                    </NButton>
                  </div>
                </div>

                <div class="ai-source-footer">
                  <NButton
                    size="tiny"
                    secondary
                    :loading="testingSourceId === s.id"
                    :disabled="busy"
                    @click="handleTestSource(s)"
                  >
                    {{ t('ai.test-source') }}
                  </NButton>
                  <span
                    v-if="sourceTestResults[s.id]"
                    class="ai-source-test-msg"
                    :class="sourceTestResults[s.id].ok ? 'is-ok' : 'is-err'"
                  >
                    {{ sourceTestResults[s.id].message }}
                    <template v-if="sourceTestResults[s.id].latencyMs > 0">
                      ({{ sourceTestResults[s.id].latencyMs }} ms)
                    </template>
                  </span>
                </div>
              </div>
            </div>
          </NTabPane>

          <NTabPane name="plugins" :tab="t('ai.sources-advanced-plugins')">
            <div class="ai-plugin-section">
              <div class="ai-switch-row">
                <div class="ai-switch-copy">
                  <span class="ai-field-label">{{ t('ai.enable-plugin-sources') }}</span>
                  <NText depth="3" class="ai-switch-hint">{{ t('ai.enable-plugin-sources-hint') }}</NText>
                </div>
                <NSwitch v-model:value="config.enablePluginSources" :disabled="busy" />
              </div>

              <div v-if="installedPlugins.length > 0" class="ai-plugin-list">
                <div v-for="plugin in installedPlugins" :key="plugin.file" class="ai-plugin-row">
                  <NCheckbox
                    :checked="isPluginSelected(plugin.file)"
                    :disabled="busy || config.enablePluginSources === false"
                    @update:checked="(val) => togglePluginSource(plugin.file, val)"
                  >
                    <span class="ai-plugin-name">{{ plugin.name }}</span>
                  </NCheckbox>
                  <NTag size="tiny" round type="info">{{ plugin.runtime }}</NTag>
                </div>
              </div>
              <NEmpty v-else size="small" :description="t('ai.plugin-sources-empty')" />

              <NButton secondary class="ai-touch-btn" @click="openPluginsPage">
                <template #icon>
                  <NIcon><ExtensionPuzzleOutline /></NIcon>
                </template>
                {{ t('ai.manage-plugins') }}
              </NButton>
            </div>
          </NTabPane>
        </NTabs>
      </NCard>

      <div class="ai-save-bar">
        <NButton
          type="primary"
          class="ai-touch-btn ai-save-btn"
          :loading="busy"
          :disabled="hasInvalidSource || !config.url.trim()"
          @click="sync(true)"
        >
          <template #icon>
            <NIcon><SaveOutline /></NIcon>
          </template>
          {{ t('app.save') }} · {{ t('ai.settings') }}
        </NButton>
      </div>
    </template>

    <NButton v-else-if="!busy" secondary class="ai-touch-btn" @click="sync()">
      {{ t('app.retry') }}
    </NButton>

    <NAlert v-if="status" :type="statusType" :show-icon="true">
      {{ status }}
    </NAlert>
  </div>
</template>

<style scoped>
.ai-settings-root {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ai-settings-header {
  display: flex;
  align-items: center;
  gap: 8px;
}

.ai-settings-title {
  font-size: var(--font-size-base, 15px);
  font-weight: 600;
  color: var(--m3-on-surface);
}

.ai-settings-card {
  border-radius: var(--radius-lg, 14px);
  background: var(--m3-surface-container-low);
  border-color: var(--m3-outline-variant);
}

.ai-field-grid {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ai-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.ai-field--compact {
  width: 120px;
  flex-shrink: 0;
}

.ai-field-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ai-field-label {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--font-size-xs, 12px);
  font-weight: 600;
  color: var(--m3-on-surface-variant);
}

.ai-inline-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
}

.ai-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex: 1 1 200px;
}

.ai-switch-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.ai-switch-hint {
  font-size: 11px;
  line-height: 1.35;
}

.ai-test-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}

.ai-test-feedback,
.ai-source-test-msg {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--font-size-xs, 12px);
  overflow-wrap: anywhere;
}

.is-ok {
  color: var(--m3-success);
}

.is-err {
  color: var(--m3-error);
}

.ai-sources-toolbar {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 10px;
}

.ai-source-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.ai-source-item {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  border-radius: var(--radius-md, 12px);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}

.ai-source-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ai-source-title {
  font-size: var(--font-size-sm, 13px);
}

.ai-source-fields {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ai-source-secret-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.ai-source-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.ai-plugin-section {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ai-plugin-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.ai-plugin-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-sm, 8px);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}

.ai-plugin-name {
  font-size: var(--font-size-sm, 13px);
  color: var(--m3-on-surface);
}

.ai-save-bar {
  display: flex;
  justify-content: flex-end;
}

.ai-save-btn {
  width: 100%;
}

.ai-touch-btn {
  min-height: 44px;
  min-width: 44px;
}
</style>
