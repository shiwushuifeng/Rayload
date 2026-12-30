<script setup lang="ts">
/** @fileoverview Dedicated standalone AI Download workspace with readiness status, drawer settings, quick prompts, recent searches, and Official/Mirror download actions. */
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import {
  NAlert,
  NButton,
  NCard,
  NDrawer,
  NDrawerContent,
  NEmpty,
  NIcon,
  NInput,
  NSelect,
  NSpace,
  NTag,
  NText,
} from 'naive-ui'
import {
  AlertCircleOutline,
  CheckmarkCircleOutline,
  CloudDownloadOutline,
  FlashOutline,
  SearchOutline,
  SettingsOutline,
  SparklesOutline,
  TimeOutline,
  TrashOutline,
} from '@vicons/ionicons5'
import { bytesToSize } from '@shared/utils'
import { getErrorMessage } from '@shared/utils/errorMessage'
import { resolveUserVisibleDownloadDir } from '@shared/utils/userVisibleDirectory'
import { loadSettings, searchResources, trustAiDomain } from '@/composables/useAiDownloads'
import { requiresApiKey, type Resource, type Settings } from '@shared/utils/aiDownloads'
import { usePreferenceStore } from '@/stores/preference'
import { useTaskStore } from '@/stores/task'
import { useWebDavStore } from '@/stores/webdav'
import { useMirrorStore } from '@/stores/mirror'
import { useAppMessage } from '@/composables/useAppMessage'
import { usePlatform } from '@/composables/usePlatform'
import AiSettings from '@/components/preference/AiSettings.vue'
import AiDownloadApprovalModal, { type AiApprovalItem } from '@/components/task/AiDownloadApprovalModal.vue'
import AiSetupWizard from '@/components/task/AiSetupWizard.vue'
import AiTestBadge from '@/components/common/AiTestBadge.vue'

const RECENT_STORAGE_KEY = 'rayload.ai-download.recent.v1'
const MAX_RECENT = 8
const QUICK_EXAMPLES = ['Rayload', 'Ubuntu ISO', 'Python 3'] as const

const { t } = useI18n()
const { isAndroid } = usePlatform()
const router = useRouter()
const preferenceStore = usePreferenceStore()
const taskStore = useTaskStore()
const webdavStore = useWebDavStore()
const mirrorStore = useMirrorStore()
const message = useAppMessage()

type SearchResult = Awaited<ReturnType<typeof searchResources>>

const query = ref('')
const busy = ref(false)
const downloadingUrl = ref<string | null>(null)
const probingMirrorUrl = ref<string | null>(null)
const mirrorAvailableUrls = ref<Record<string, number>>({})
const error = ref('')
const results = ref<SearchResult | null>(null)
const showSettingsDrawer = ref(false)
const showWizardModal = ref(false)
const approvalSource = ref<AiApprovalItem | null>(null)
const approvalMirror = ref<AiApprovalItem | null>(null)
const approvalItem = computed(() => approvalMirror.value ?? approvalSource.value)
const showApprovalModal = ref(false)
const selectedWebDavTargetId = ref('')
const downloadDir = ref('')
const aiSettings = ref<Settings | null>(null)
const recentSearches = ref<string[]>([])

const enabledSourceCount = computed(() => aiSettings.value?.sources.filter((s) => s.enabled).length ?? 0)
const isAiReady = computed(() => {
  const cfg = aiSettings.value
  if (!cfg) return false
  const keyOk = !requiresApiKey(cfg) || Boolean(cfg.saved)
  const hasAnySource =
    enabledSourceCount.value > 0 || cfg.enablePluginSources !== false || cfg.enableWebSearch !== false
  return Boolean(keyOk && cfg.model.trim() && hasAnySource)
})

function needsApproval(item: Resource, mirror = false): boolean {
  const policy = aiSettings.value?.approvalPolicy ?? 'always'
  if (policy === 'off') return false
  if (policy === 'external-only' && !mirror && item.sourceTier === 'basic') return false
  const trusted = aiSettings.value?.trustedDomains ?? []
  try {
    const host = new URL(item.url).hostname.toLowerCase()
    if (trusted.some((d) => d.toLowerCase() === host)) return false
  } catch {
    // Require approval if URL cannot be parsed cleanly.
  }
  return true
}

const destinationOptions = computed(() => [
  { label: t('webdav.destination-local'), value: '' },
  ...webdavStore.targets.map((target) => ({
    label: `${target.name} (${target.remoteDir})`,
    value: target.id,
  })),
])

function loadRecent(): void {
  try {
    const parsed = JSON.parse(window.localStorage.getItem(RECENT_STORAGE_KEY) ?? '[]') as unknown
    if (Array.isArray(parsed)) {
      recentSearches.value = parsed
        .filter((x): x is string => typeof x === 'string' && x.trim().length > 0)
        .slice(0, MAX_RECENT)
    }
  } catch {
    recentSearches.value = []
  }
}

function recordRecent(term: string): void {
  const next = [term, ...recentSearches.value.filter((x) => x !== term)].slice(0, MAX_RECENT)
  recentSearches.value = next
  try {
    window.localStorage.setItem(RECENT_STORAGE_KEY, JSON.stringify(next))
  } catch {
    // Ignore storage quota errors.
  }
}

function clearRecent(): void {
  recentSearches.value = []
  try {
    window.localStorage.removeItem(RECENT_STORAGE_KEY)
  } catch {
    // Ignore storage errors.
  }
}

async function refreshAiStatus(): Promise<void> {
  try {
    aiSettings.value = await loadSettings()
  } catch {
    aiSettings.value = null
  }
}

function onDrawerShowChange(visible: boolean): void {
  showSettingsDrawer.value = visible
  if (!visible) {
    void refreshAiStatus()
  }
}

onMounted(async () => {
  loadRecent()
  await refreshAiStatus()
  if (aiSettings.value && !isAiReady.value) {
    showWizardModal.value = true
  }
  try {
    const resolved = await resolveUserVisibleDownloadDir({ configuredDir: preferenceStore.config.dir })
    downloadDir.value = resolved.path
  } catch {
    downloadDir.value = preferenceStore.config.dir || ''
  }
  try {
    const targets = await webdavStore.loadTargets()
    const def = preferenceStore.config.defaultWebDavTargetId || ''
    if (def && targets.some((item) => item.id === def)) {
      selectedWebDavTargetId.value = def
    }
  } catch {
    // WebDAV targets are optional.
  }
})

async function handleSearch(overrideQuery?: string): Promise<void> {
  if (typeof overrideQuery === 'string') {
    query.value = overrideQuery
  }
  const trimmed = query.value.trim()
  if (busy.value || !trimmed) return
  busy.value = true
  error.value = ''
  results.value = null
  mirrorAvailableUrls.value = {}
  recordRecent(trimmed)
  try {
    const response = await searchResources(trimmed, downloadDir.value || preferenceStore.config.dir)
    results.value = response
    const matchCounts: Record<string, number> = {}
    await Promise.all(
      response.items.map(async (item) => {
        try {
          const candidates = await mirrorStore.matchUrl(item.url)
          if (candidates.length > 0) matchCounts[item.url] = candidates.length
        } catch {
          // Ignore mirror match errors.
        }
      }),
    )
    mirrorAvailableUrls.value = matchCounts
    if (response.partial) {
      error.value = t('ai.partial')
    } else if (!response.items.length) {
      error.value = t('ai.empty')
    } else if (response.exact && response.items.length === 1 && needsApproval(response.items[0])) {
      openApproval(response.items[0])
    }
  } catch (err) {
    const msg = getErrorMessage(err)
    error.value = msg === 'setup' ? t('ai.status-unconfigured') : msg || t('ai.error')
  } finally {
    busy.value = false
  }
}

async function executeDownload(item: Resource): Promise<void> {
  if (downloadingUrl.value) return
  downloadingUrl.value = item.url
  try {
    const targetUrl = item.url
    const options: Record<string, string> = {}
    if (downloadDir.value) options.dir = downloadDir.value
    if (item.filename) options.out = item.filename

    if (selectedWebDavTargetId.value) {
      await webdavStore.addUriToTarget([targetUrl], options, selectedWebDavTargetId.value)
    } else {
      await taskStore.addUri({ uris: [targetUrl], outs: [], options })
    }
    showApprovalModal.value = false
    message.success(t('ai.download-started', { name: item.name }))
    void router.push({ name: 'task', params: { status: 'progress' } })
  } catch (err) {
    message.error(getErrorMessage(err), { closable: true })
  } finally {
    downloadingUrl.value = null
  }
}

function openApproval(source: AiApprovalItem, mirror: AiApprovalItem | null = null): void {
  approvalSource.value = source
  approvalMirror.value = mirror
  showApprovalModal.value = true
}

async function handleDownload(source: AiApprovalItem, viaMirror = false, switching = false): Promise<void> {
  if (probingMirrorUrl.value || downloadingUrl.value) return
  let target = source
  if (viaMirror) {
    probingMirrorUrl.value = source.url
    try {
      const best = await mirrorStore.probeAndPickBest(source.url)
      if (!best) {
        message.warning(t('mirror.probe-none-healthy'))
        return
      }
      target = { ...source, url: best.candidateUrl }
    } catch (err) {
      message.error(getErrorMessage(err), { closable: true })
      return
    } finally {
      probingMirrorUrl.value = null
    }
  }
  if (switching && !showApprovalModal.value) return
  if (switching || needsApproval(target, viaMirror) || target.isPage) {
    openApproval(source, viaMirror ? target : null)
    return
  }
  await executeDownload(target)
}

function switchChannel(viaMirror: boolean): void {
  if (approvalSource.value && viaMirror !== Boolean(approvalMirror.value)) {
    void handleDownload(approvalSource.value, viaMirror, true)
  }
}

async function handleApprovedDownload(payload: { item: AiApprovalItem; trustDomain: string | null }): Promise<void> {
  if (!showApprovalModal.value || probingMirrorUrl.value || downloadingUrl.value || payload.item !== approvalItem.value)
    return
  if (payload.trustDomain) {
    void trustAiDomain(payload.trustDomain)
      .then(refreshAiStatus)
      .catch(() => {
        // Trust is optional and must not delay or duplicate the approved request.
      })
  }
  await executeDownload(payload.item)
}
</script>

<template>
  <div class="ai-download-view">
    <div class="ai-download-container">
      <header class="ai-download-header">
        <div class="ai-download-title-group">
          <div class="ai-download-title-row">
            <NIcon :size="22" class="ai-download-icon"><SparklesOutline /></NIcon>
            <h2>{{ t('ai.title') }}</h2>
            <AiTestBadge />
          </div>
          <NText depth="3" class="ai-download-subtitle">{{ t('ai.hint') }}</NText>
        </div>

        <div class="ai-header-actions">
          <button
            type="button"
            class="ai-status-pill"
            :class="isAiReady ? 'ai-status-pill--ready' : 'ai-status-pill--warn'"
            @click="showSettingsDrawer = true"
          >
            <NIcon :size="15">
              <CheckmarkCircleOutline v-if="isAiReady" />
              <AlertCircleOutline v-else />
            </NIcon>
            <span>
              {{
                isAiReady
                  ? t('ai.status-ready', { model: aiSettings?.model, count: enabledSourceCount })
                  : t('ai.status-unconfigured')
              }}
            </span>
          </button>
          <NButton secondary type="primary" class="ai-touch-btn" @click="showWizardModal = true">
            <template #icon>
              <NIcon><SparklesOutline /></NIcon>
            </template>
            {{ t('ai.wizard-open') }}
          </NButton>
          <NButton secondary class="ai-touch-btn" @click="showSettingsDrawer = true">
            <template #icon>
              <NIcon><SettingsOutline /></NIcon>
            </template>
            {{ t('ai.settings') }}
          </NButton>
        </div>
      </header>

      <NCard class="ai-search-card" :bordered="true" size="medium">
        <div class="ai-search-bar">
          <NInput
            v-model:value="query"
            class="ai-search-input"
            :disabled="busy"
            maxlength="500"
            clearable
            :placeholder="t('ai.example')"
            @keydown.enter.prevent="handleSearch()"
          />
          <NButton
            type="primary"
            class="ai-touch-btn ai-search-btn"
            :loading="busy"
            :disabled="!query.trim()"
            @click="handleSearch()"
          >
            <template #icon>
              <NIcon><SearchOutline /></NIcon>
            </template>
            {{ t('ai.search') }}
          </NButton>
        </div>

        <div class="ai-quick-row">
          <span class="ai-quick-label">{{ t('ai.quick-examples') }}</span>
          <div class="ai-chip-group">
            <button
              v-for="sample in QUICK_EXAMPLES"
              :key="sample"
              type="button"
              class="ai-chip"
              :disabled="busy"
              @click="handleSearch(sample)"
            >
              {{ sample }}
            </button>
          </div>
        </div>

        <div v-if="webdavStore.hasTargets" class="ai-destination-row">
          <span class="ai-destination-label">{{ t('webdav.destination-label') }}</span>
          <NSelect
            v-model:value="selectedWebDavTargetId"
            :options="destinationOptions"
            size="small"
            class="ai-destination-select"
          />
        </div>
      </NCard>

      <NAlert v-if="error" type="warning" class="ai-alert" :show-icon="true">
        {{ error }}
      </NAlert>

      <details v-if="results?.thinking" class="ai-thinking-details">
        <summary class="ai-thinking-summary">{{ t('ai.thinking-toggle') }}</summary>
        <pre class="ai-thinking-body">{{ results.thinking }}</pre>
      </details>

      <div v-if="results && results.items.length > 0" class="ai-results-list">
        <NCard v-for="item in results.items" :key="item.url" class="ai-result-card" :bordered="true" size="small">
          <div class="ai-result-main">
            <div class="ai-result-info">
              <div class="ai-result-name">{{ item.filename || item.name }}</div>
              <NSpace :size="6" wrap class="ai-result-tags">
                <NTag v-if="item.version" size="small" round type="info">{{ item.version }}</NTag>
                <NTag size="small" round>{{ item.type }}</NTag>
                <NTag v-if="item.size" size="small" round>{{ bytesToSize(item.size) }}</NTag>
                <NTag
                  size="small"
                  round
                  :type="item.sourceTier === 'plugin' ? 'warning' : item.sourceTier === 'web' ? 'info' : 'default'"
                  :bordered="false"
                >
                  {{
                    item.sourceTier === 'plugin'
                      ? t('ai.tier-plugin')
                      : item.sourceTier === 'web'
                        ? t('ai.tier-web')
                        : t('ai.tier-basic')
                  }}
                  · {{ t('ai.from', { source: item.source }) }}
                </NTag>
              </NSpace>
              <details v-if="item.reason || item.description" class="ai-item-details">
                <summary class="ai-item-details-summary">{{ t('ai.details-toggle') }}</summary>
                <p v-if="item.reason" class="ai-result-reason">{{ item.reason }}</p>
                <p v-if="item.description" class="ai-result-desc">{{ item.description }}</p>
              </details>
              <div class="ai-result-local">
                <NIcon v-if="item.local" :size="14" class="ai-local-icon"><CheckmarkCircleOutline /></NIcon>
                <span>
                  {{
                    item.local
                      ? t('ai.local', { name: item.local.name, version: item.local.version || '—' })
                      : item.local === null
                        ? t('ai.unknown')
                        : t('ai.absent')
                  }}
                </span>
              </div>
            </div>
            <div class="ai-result-actions">
              <NButton
                v-if="mirrorAvailableUrls[item.url]"
                secondary
                type="info"
                class="ai-touch-btn ai-download-btn"
                :loading="probingMirrorUrl === item.url"
                :disabled="Boolean(downloadingUrl || (probingMirrorUrl && probingMirrorUrl !== item.url))"
                @click="handleDownload(item, true)"
              >
                <template #icon>
                  <NIcon><FlashOutline /></NIcon>
                </template>
                {{ t('mirror.download-via-mirror') }}
              </NButton>
              <NButton
                type="primary"
                class="ai-touch-btn ai-download-btn"
                :loading="downloadingUrl === item.url"
                :disabled="Boolean((downloadingUrl && downloadingUrl !== item.url) || probingMirrorUrl)"
                @click="handleDownload(item)"
              >
                <template #icon>
                  <NIcon><CloudDownloadOutline /></NIcon>
                </template>
                {{ t('web-transfer.download') }}
              </NButton>
            </div>
          </div>
        </NCard>
      </div>

      <NEmpty v-else-if="!busy && !error && results === null" class="ai-empty" :description="t('ai.example')" />

      <div v-if="recentSearches.length > 0" class="ai-recent-section">
        <div class="ai-recent-head">
          <span class="ai-recent-title">
            <NIcon :size="14"><TimeOutline /></NIcon>
            {{ t('ai.recent-searches') }}
          </span>
          <NButton text size="tiny" @click="clearRecent">
            <template #icon>
              <NIcon><TrashOutline /></NIcon>
            </template>
            {{ t('ai.clear-recent') }}
          </NButton>
        </div>
        <div class="ai-chip-group">
          <button
            v-for="term in recentSearches"
            :key="term"
            type="button"
            class="ai-chip"
            :disabled="busy"
            @click="handleSearch(term)"
          >
            {{ term }}
          </button>
        </div>
      </div>
    </div>

    <NDrawer
      :show="showSettingsDrawer"
      :width="'min(500px, 94vw)'"
      placement="right"
      :style="isAndroid ? undefined : { top: '34px', height: 'calc(100% - 34px)' }"
      @update:show="onDrawerShowChange"
    >
      <NDrawerContent :title="t('ai.settings')" closable>
        <AiSettings :embedded="true" @saved="refreshAiStatus" />
      </NDrawerContent>
    </NDrawer>

    <AiSetupWizard v-model:show="showWizardModal" @completed="refreshAiStatus" />

    <AiDownloadApprovalModal
      v-model:show="showApprovalModal"
      :item="approvalItem"
      :destination-options="destinationOptions"
      :selected-destination="selectedWebDavTargetId"
      :use-mirror="Boolean(approvalMirror)"
      :mirror-count="approvalSource ? mirrorAvailableUrls[approvalSource.url] || 0 : 0"
      :busy="Boolean(downloadingUrl)"
      :probing-mirror="Boolean(probingMirrorUrl)"
      @switch-channel="switchChannel"
      @update:selected-destination="(v) => (selectedWebDavTargetId = v)"
      @approve="handleApprovedDownload"
    />
  </div>
</template>

<style scoped>
.ai-download-view {
  height: 100%;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  overscroll-behavior: contain;
  -webkit-overflow-scrolling: touch;
  padding: 16px var(--content-gutter, 16px) calc(24px + env(safe-area-inset-bottom, 0px));
}

.ai-download-container {
  display: flex;
  flex-direction: column;
  gap: 14px;
  width: 100%;
  max-width: 860px;
  margin: 0 auto;
  min-width: 0;
}

.ai-download-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px 14px;
}

.ai-download-title-group {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  flex: 1 1 220px;
}

.ai-download-title-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.ai-download-title-row h2 {
  margin: 0;
  font-size: var(--font-size-xl, 18px);
  font-weight: 700;
  color: var(--m3-on-surface);
}

.ai-download-icon {
  color: var(--m3-primary);
}

.ai-download-subtitle {
  font-size: var(--font-size-sm, 13px);
  line-height: 1.45;
}

.ai-header-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.ai-status-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-height: 36px;
  max-width: 100%;
  padding: 4px 12px;
  border-radius: var(--radius-full, 999px);
  border: 1px solid var(--m3-outline-variant);
  font-size: var(--font-size-xs, 12px);
  font-weight: 500;
  cursor: pointer;
}

.ai-status-pill--ready {
  color: var(--m3-on-success-container, var(--m3-success));
  background: color-mix(in srgb, var(--m3-success) 12%, var(--m3-surface-container-low));
  border-color: color-mix(in srgb, var(--m3-success) 40%, var(--m3-outline-variant));
}

.ai-status-pill--warn {
  color: var(--m3-on-warning-container, var(--m3-warning));
  background: color-mix(in srgb, var(--m3-warning) 12%, var(--m3-surface-container-low));
  border-color: color-mix(in srgb, var(--m3-warning) 45%, var(--m3-outline-variant));
}

.ai-search-card,
.ai-result-card {
  border-radius: var(--radius-lg, 14px);
  background: var(--m3-surface-container-low);
  border-color: var(--m3-outline-variant);
}

.ai-search-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: stretch;
}

.ai-search-input {
  flex: 1 1 220px;
  min-width: 0;
}

.ai-search-btn {
  flex: 0 0 auto;
}

.ai-quick-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
}

.ai-quick-label {
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
}

.ai-chip-group {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.ai-chip {
  display: inline-flex;
  align-items: center;
  min-height: 32px;
  padding: 4px 12px;
  border-radius: var(--radius-full, 999px);
  border: 1px solid var(--m3-outline-variant);
  background: var(--m3-surface-container);
  color: var(--m3-on-surface);
  font-size: var(--font-size-xs, 12px);
  cursor: pointer;
  transition: background-color 0.15s ease;
}

.ai-chip:hover {
  background: var(--m3-surface-container-high);
}

.ai-destination-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid color-mix(in srgb, var(--m3-outline-variant) 55%, transparent);
}

.ai-destination-label {
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
}

.ai-destination-select {
  flex: 1 1 200px;
  max-width: 340px;
}

.ai-touch-btn {
  min-height: 44px;
  min-width: 44px;
}

.ai-results-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.ai-result-main {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.ai-result-info {
  display: flex;
  flex-direction: column;
  gap: 6px;
  flex: 1 1 240px;
  min-width: 0;
}

.ai-result-name {
  font-size: var(--font-size-base, 15px);
  font-weight: 600;
  color: var(--m3-on-surface);
  overflow-wrap: anywhere;
}

.ai-thinking-details {
  border-radius: var(--radius-md, 12px);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
  padding: 8px 12px;
}

.ai-thinking-summary,
.ai-item-details-summary {
  cursor: pointer;
  font-size: var(--font-size-xs, 12px);
  font-weight: 600;
  color: var(--m3-primary);
  user-select: none;
}

.ai-thinking-body {
  margin: 8px 0 0;
  padding: 8px 10px;
  border-radius: var(--radius-sm, 8px);
  background: var(--m3-surface-container);
  color: var(--m3-on-surface-variant);
  font-family: inherit;
  font-size: var(--font-size-xs, 12px);
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  max-height: 220px;
  overflow-y: auto;
}

.ai-item-details {
  margin-top: 2px;
}

.ai-result-reason {
  margin: 6px 0 0;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.ai-result-desc {
  margin: 4px 0 0;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
  line-height: 1.45;
  overflow-wrap: anywhere;
  max-height: 120px;
  overflow-y: auto;
}

.ai-result-local {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
}

.ai-local-icon {
  color: var(--m3-success);
}

.ai-result-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  flex-shrink: 0;
}

.ai-download-btn {
  flex-shrink: 0;
}

.ai-recent-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-md, 12px);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
}

.ai-recent-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ai-recent-title {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--font-size-xs, 12px);
  font-weight: 600;
  color: var(--m3-on-surface-variant);
}

.ai-empty {
  padding: 36px 12px;
}

@media (max-width: 560px) {
  .ai-search-btn,
  .ai-download-btn {
    width: 100%;
  }

  .ai-result-actions {
    width: 100%;
  }

  .ai-destination-select {
    max-width: 100%;
  }
}
</style>
