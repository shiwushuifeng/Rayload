<script setup lang="ts">
/** @fileoverview Displays WebDAV upload phase, progress, and retry action on a task card. */
import { computed, ref } from 'vue'
import { getActivePinia } from 'pinia'
import { useI18n } from 'vue-i18n'
import { NButton, NIcon } from 'naive-ui'
import { CloudUploadOutline, RefreshOutline, CheckmarkCircleOutline, AlertCircleOutline } from '@vicons/ionicons5'
import { useWebDavStore } from '@/stores/webdav'
import { useAppMessage } from '@/composables/useAppMessage'
import { getErrorMessage } from '@shared/utils/errorMessage'

const props = defineProps<{
  gid: string
  compact?: boolean
}>()

const { t } = useI18n()
const webdavStore = getActivePinia() ? useWebDavStore() : null
let message: ReturnType<typeof useAppMessage> | null = null
try {
  message = useAppMessage()
} catch {
  message = null
}
const retrying = ref(false)

const upload = computed(() => webdavStore?.getUpload(props.gid))

const percent = computed(() => {
  const u = upload.value
  if (!u || u.localSize <= 0) return 0
  return Math.min(100, Math.round((u.uploadedBytes / u.localSize) * 100))
})

const statusText = computed(() => {
  const u = upload.value
  if (!u) return ''
  switch (u.state) {
    case 'downloading':
    case 'staged':
      return t('webdav.status-staged', { target: u.targetName })
    case 'uploading':
      return t('webdav.status-uploading', { target: u.targetName, percent: percent.value })
    case 'verifying':
      return t('webdav.status-verifying', { target: u.targetName })
    case 'completed':
      return t('webdav.status-completed', { target: u.targetName })
    case 'failed':
      return t('webdav.status-failed', { target: u.targetName })
    default:
      return ''
  }
})

async function handleRetry(event: MouseEvent): Promise<void> {
  event.stopPropagation()
  if (retrying.value || !webdavStore) return
  retrying.value = true
  try {
    await webdavStore.retryUpload(props.gid)
  } catch (err) {
    message?.error(getErrorMessage(err))
  } finally {
    retrying.value = false
  }
}
</script>

<template>
  <div
    v-if="upload && statusText"
    class="webdav-status-badge"
    :class="[`webdav-status--${upload.state}`, { 'webdav-status-badge--compact': props.compact }]"
  >
    <NIcon :size="14" class="webdav-status-icon">
      <CheckmarkCircleOutline v-if="upload.state === 'completed'" />
      <AlertCircleOutline v-else-if="upload.state === 'failed'" />
      <CloudUploadOutline v-else />
    </NIcon>
    <span class="webdav-status-text" :title="upload.errorMessage || statusText">
      {{ statusText }}
    </span>
    <NButton
      v-if="upload.state === 'failed'"
      size="tiny"
      secondary
      type="warning"
      class="webdav-retry-btn"
      :loading="retrying"
      @click="handleRetry"
    >
      <template #icon>
        <NIcon :size="13"><RefreshOutline /></NIcon>
      </template>
      {{ t('webdav.retry-upload') }}
    </NButton>
  </div>
</template>

<style scoped>
.webdav-status-badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  line-height: 1.3;
  color: var(--m3-on-surface-variant);
  max-width: 100%;
  min-width: 0;
}

.webdav-status-badge--compact {
  flex: 0 1 auto;
  max-width: 42%;
  overflow: hidden;
}

.webdav-status--uploading,
.webdav-status--verifying {
  color: var(--m3-primary);
}

.webdav-status--completed {
  color: var(--m3-status-success);
}

.webdav-status--failed {
  color: var(--m3-error);
}

.webdav-status-icon {
  flex-shrink: 0;
}

.webdav-status-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.webdav-retry-btn {
  flex-shrink: 0;
  min-height: 28px;
}

@media (pointer: coarse) {
  .webdav-retry-btn {
    min-height: 44px;
    padding: 0 12px;
  }

  .webdav-status-badge--compact .webdav-retry-btn {
    min-height: 32px;
    padding: 0 8px;
  }
}
</style>
