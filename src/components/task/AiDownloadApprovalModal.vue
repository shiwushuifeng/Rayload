<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { NAlert, NButton, NCheckbox, NIcon, NModal, NSelect, NSpace, NSpin, NTag, NText } from 'naive-ui'
import {
  CheckmarkCircleOutline,
  CloudDownloadOutline,
  FlashOutline,
  GlobeOutline,
  LockClosedOutline,
  OpenOutline,
  ShieldCheckmarkOutline,
  WarningOutline,
} from '@vicons/ionicons5'
import { openUrl } from '@tauri-apps/plugin-opener'
import { bytesToSize } from '@shared/utils'
import type { Resource } from '@shared/utils/aiDownloads'
import { verifyAiCandidate, type AiCandidateVerification } from '@/composables/useAiDownloads'

export interface AiApprovalItem extends Resource {
  local: { name: string; version?: string; packageName?: string; size?: number } | null | undefined
}

const props = defineProps<{
  show: boolean
  item: AiApprovalItem | null
  destinationOptions: Array<{ label: string; value: string }>
  selectedDestination: string
  useMirror: boolean
  mirrorCount: number
  busy: boolean
  probingMirror: boolean
}>()

const emit = defineEmits<{
  'update:show': [value: boolean]
  'update:selectedDestination': [value: string]
  'switch-channel': [viaMirror: boolean]
  approve: [payload: { item: AiApprovalItem; trustDomain: string | null }]
}>()

const { t } = useI18n()
const trustHost = ref(false)
const verifying = ref(false)
const verification = ref<AiCandidateVerification | null>(null)

watch(
  () => [props.show, props.item?.url] as const,
  async ([visible, url], _, onCleanup) => {
    let current = true
    onCleanup(() => {
      current = false
    })
    verifying.value = false
    trustHost.value = false
    verification.value = null
    if (!visible || !url) return
    verifying.value = true
    try {
      const result = await verifyAiCandidate(url)
      if (current) verification.value = result
    } catch {
      if (current) verification.value = null
    } finally {
      if (current) verifying.value = false
    }
  },
  { immediate: true },
)

const displayHost = computed(() => {
  if (verification.value?.finalHost) return verification.value.finalHost
  if (!props.item) return ''
  try {
    return new URL(props.item.url).host
  } catch {
    return props.item.url
  }
})

const isHttps = computed(() => {
  if (verification.value) return verification.value.isHttps
  return props.item?.url.startsWith('https://') ?? false
})

const effectiveSize = computed(() => verification.value?.contentLength || props.item?.size || 0)
const isHtmlPage = computed(() => Boolean(verification.value?.isHtmlPage || props.item?.isPage))

function tierLabel(tier?: Resource['sourceTier']): string {
  if (tier === 'plugin') return t('ai.tier-plugin')
  if (tier === 'web') return t('ai.tier-web')
  return t('ai.tier-basic')
}

function tierTagType(tier?: Resource['sourceTier']): 'warning' | 'info' | 'success' {
  if (tier === 'plugin') return 'warning'
  if (tier === 'web') return 'info'
  return 'success'
}

function handleClose(): void {
  if (!props.busy && !props.probingMirror) {
    emit('update:show', false)
  }
}

function handleApprove(): void {
  if (!props.item || props.busy || props.probingMirror || verifying.value || isHtmlPage.value) return
  emit('approve', {
    item: props.item,
    trustDomain: trustHost.value && displayHost.value ? displayHost.value : null,
  })
}

async function handleOpenInBrowser(): Promise<void> {
  if (!props.item) return
  const target = verification.value?.finalUrl || props.item.url
  await openUrl(target)
  emit('update:show', false)
}
</script>

<template>
  <NModal
    :show="props.show"
    preset="card"
    :title="t('ai.approval-title')"
    :closable="!props.busy && !props.probingMirror"
    :mask-closable="!props.busy && !props.probingMirror"
    style="width: min(540px, calc(100vw - 24px)); max-height: calc(100dvh - 32px); display: flex; flex-direction: column"
    :content-style="{ overflowY: 'auto', minHeight: '0' }"
    @update:show="(v) => emit('update:show', v)"
  >
    <div v-if="props.item" class="approval-body">
      <div class="approval-hero">
        <div class="approval-name">{{ props.item.filename || props.item.name }}</div>
        <NSpace :size="6" wrap>
          <NTag v-if="props.item.version" size="small" round type="info">{{ props.item.version }}</NTag>
          <NTag size="small" round>{{ props.item.type }}</NTag>
          <NTag v-if="effectiveSize" size="small" round>{{ bytesToSize(effectiveSize) }}</NTag>
          <NTag size="small" round :type="tierTagType(props.item.sourceTier)">
            {{ tierLabel(props.item.sourceTier) }} · {{ props.item.source }}
          </NTag>
        </NSpace>
      </div>

      <details v-if="props.item.reason || props.item.description" class="approval-details">
        <summary class="approval-details-summary">{{ t('ai.details-toggle') }}</summary>
        <p v-if="props.item.reason" class="approval-reason">{{ props.item.reason }}</p>
        <p v-if="props.item.description" class="approval-desc">{{ props.item.description }}</p>
      </details>

      <div class="approval-url-box">
        <div class="approval-url-head">
          <NIcon :size="15" :class="isHttps ? 'is-safe' : 'is-warn'">
            <LockClosedOutline v-if="isHttps" />
            <WarningOutline v-else />
          </NIcon>
          <span class="approval-url-host">{{ displayHost }}</span>
          <NTag size="tiny" round :type="isHttps ? 'success' : 'warning'">
            {{ isHttps ? 'HTTPS' : 'HTTP' }}
          </NTag>
          <NSpin v-if="verifying" :size="12" />
          <NTag
            v-else-if="verification"
            size="tiny"
            round
            :type="verification.reachable ? (isHtmlPage ? 'info' : 'success') : 'error'"
          >
            {{
              verification.reachable
                ? isHtmlPage
                  ? t('ai.verify-html-page')
                  : `${t('ai.verify-ok')} (${verification.latencyMs} ms)`
                : `${t('ai.verify-unreachable')} (${verification.status || 'ERR'})`
            }}
          </NTag>
        </div>
        <code class="approval-url-full">{{ verification?.finalUrl || props.item.url }}</code>
      </div>

      <NAlert v-if="verification && !verification.reachable" type="error" :show-icon="true">
        {{ t('ai.verify-unreachable-hint') }}
      </NAlert>
      <NAlert v-else-if="isHtmlPage" type="info" :show-icon="true">
        {{ t('ai.verify-html-hint') }}
      </NAlert>
      <NAlert v-else-if="verification?.isExecutable" type="warning" :show-icon="true">
        {{ t('ai.verify-executable-warn') }}
      </NAlert>

      <NAlert v-if="props.item.local" type="info" :show-icon="true">
        {{ t('ai.local', { name: props.item.local.name, version: props.item.local.version || '—' }) }}
      </NAlert>
      <div v-else class="approval-local-line">
        <NIcon :size="14"><CheckmarkCircleOutline /></NIcon>
        <NText depth="3">{{ props.item.local === null ? t('ai.unknown') : t('ai.absent') }}</NText>
      </div>

      <div v-if="!isHtmlPage && props.destinationOptions.length > 1" class="approval-field">
        <label class="approval-label">{{ t('webdav.destination-label') }}</label>
        <NSelect
          :value="props.selectedDestination"
          :options="props.destinationOptions"
          size="small"
          @update:value="(v) => emit('update:selectedDestination', v)"
        />
      </div>

      <div v-if="(!isHtmlPage || useMirror) && props.mirrorCount > 0" class="approval-channel-row">
        <NButton
          size="small"
          :type="!useMirror ? 'primary' : 'default'"
          :secondary="useMirror"
          :disabled="props.busy || props.probingMirror"
          @click="emit('switch-channel', false)"
        >
          <template #icon
            ><NIcon><GlobeOutline /></NIcon
          ></template>
          {{ t('ai.channel-official') }}
        </NButton>
        <NButton
          size="small"
          :type="useMirror ? 'info' : 'default'"
          :secondary="!useMirror"
          :disabled="props.busy || props.probingMirror"
          @click="emit('switch-channel', true)"
        >
          <template #icon
            ><NIcon><FlashOutline /></NIcon
          ></template>
          {{ t('mirror.download-via-mirror') }} ({{ props.mirrorCount }})
        </NButton>
      </div>

      <NCheckbox v-if="displayHost && !isHtmlPage" v-model:checked="trustHost">
        {{ t('ai.trust-domain-checkbox', { host: displayHost }) }}
      </NCheckbox>
    </div>

    <template #footer>
      <div class="approval-footer">
        <NButton class="approval-btn" :disabled="props.busy || props.probingMirror" @click="handleClose">
          {{ t('app.cancel') }}
        </NButton>
        <NButton v-if="isHtmlPage" type="info" class="approval-btn" @click="handleOpenInBrowser">
          <template #icon
            ><NIcon><OpenOutline /></NIcon
          ></template>
          {{ t('ai.open-in-browser') }}
        </NButton>
        <NButton
          v-else
          type="primary"
          class="approval-btn"
          :disabled="verifying"
          :loading="props.busy || props.probingMirror"
          @click="handleApprove"
        >
          <template #icon>
            <NIcon>
              <ShieldCheckmarkOutline v-if="!props.busy" />
              <CloudDownloadOutline v-else />
            </NIcon>
          </template>
          {{ t('ai.approve-download') }}
        </NButton>
      </div>
    </template>
  </NModal>
</template>

<style scoped>
.approval-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.approval-hero {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.approval-name {
  font-size: var(--font-size-lg, 16px);
  font-weight: 700;
  color: var(--m3-on-surface);
  overflow-wrap: anywhere;
}

.approval-details {
  border-radius: var(--radius-sm, 8px);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
  padding: 6px 10px;
}

.approval-details-summary {
  cursor: pointer;
  font-size: var(--font-size-xs, 12px);
  font-weight: 600;
  color: var(--m3-primary);
  user-select: none;
}

.approval-reason {
  margin: 6px 0 0;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.approval-desc {
  margin: 4px 0 0;
  font-size: var(--font-size-xs, 12px);
  color: var(--m3-on-surface-variant);
  line-height: 1.45;
  overflow-wrap: anywhere;
  max-height: 140px;
  overflow-y: auto;
}

.approval-url-box {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px;
  border-radius: var(--radius-md, 10px);
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
}

.approval-url-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  font-size: var(--font-size-xs, 12px);
  font-weight: 600;
}

.approval-url-host {
  color: var(--m3-on-surface);
  overflow-wrap: anywhere;
}

.approval-url-full {
  font-size: 11px;
  color: var(--m3-on-surface-variant);
  word-break: break-all;
  line-height: 1.4;
}

.is-safe {
  color: var(--m3-success);
}

.is-warn {
  color: var(--m3-warning);
}

.approval-local-line {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--font-size-xs, 12px);
}

.approval-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.approval-label {
  font-size: var(--font-size-xs, 12px);
  font-weight: 600;
  color: var(--m3-on-surface-variant);
}

.approval-channel-row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.approval-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.approval-btn {
  min-height: 44px;
  min-width: 88px;
}
</style>
