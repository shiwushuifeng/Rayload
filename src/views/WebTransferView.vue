<script setup lang="ts">
/** @fileoverview Dedicated Web file transfer workbench: host control, local inbox, and peer connect. */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { openUrl } from '@tauri-apps/plugin-opener'
import QRCode from 'qrcode'
import { NButton, NCard, NIcon, NInput, NProgress, NSwitch, NTabPane, NTabs, NTag } from 'naive-ui'
import {
  AddOutline,
  CloudUploadOutline,
  DownloadOutline,
  FolderOpenOutline,
  LinkOutline,
  OpenOutline,
  RefreshOutline,
  ScanOutline,
  ShieldCheckmarkOutline,
  TrashOutline,
} from '@vicons/ionicons5'
import QrScanner from '@/components/lan/QrScanner.vue'
import { parseWebTransferQr, useWebTransferStore, type WebFileView } from '@/stores/webTransfer'
import { useAppMessage } from '@/composables/useAppMessage'
import { getErrorMessage } from '@shared/utils/errorMessage'
import { logger } from '@shared/logger'

const { t } = useI18n()
const web = useWebTransferStore()
const message = useAppMessage()

const selectedAddress = ref('')
const qrDataUrl = ref('')
const nowMs = ref(Date.now())
const activeTab = ref<'local' | 'remote'>('local')
const toggling = ref(false)
const refreshingCode = ref(false)
const revokingSessions = ref(false)
const importing = ref(false)

const remoteAddress = ref('')
const remoteCode = ref('')
const connectingRemote = ref(false)
const transferringRemote = ref(false)
const showScanner = ref(false)

let countdownTimer: number | undefined

const selectedUrlWithCode = computed(() => {
  if (!web.status.enabled || !selectedAddress.value || !web.status.pairingCode) return ''
  return `${selectedAddress.value}#code=${web.status.pairingCode}`
})

const remainingCodeSeconds = computed(() => {
  if (!web.status.enabled || !web.status.expiresAt) return 0
  return Math.max(0, Math.ceil((web.status.expiresAt - nowMs.value) / 1000))
})

const formattedCountdown = computed(() => {
  const total = remainingCodeSeconds.value
  const mins = Math.floor(total / 60)
  const secs = total % 60
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
})

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  let index = 0
  let value = bytes
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024
    index += 1
  }
  return `${value.toFixed(index === 0 ? 0 : 1)} ${units[index]}`
}

async function renderQr(): Promise<void> {
  if (!selectedUrlWithCode.value) {
    qrDataUrl.value = ''
    return
  }
  try {
    qrDataUrl.value = await QRCode.toDataURL(selectedUrlWithCode.value, {
      margin: 1,
      width: 240,
      errorCorrectionLevel: 'M',
      color: { dark: '#241c33', light: '#fffaf0' },
    })
  } catch (error) {
    logger.debug('WebTransfer.qr', error)
    qrDataUrl.value = ''
  }
}

watch(
  () => web.status.addresses,
  (addresses) => {
    if (!addresses.includes(selectedAddress.value)) {
      selectedAddress.value = addresses[0] ?? ''
    }
  },
  { immediate: true },
)

watch(selectedUrlWithCode, () => {
  void renderQr()
})

watch(remainingCodeSeconds, (secs) => {
  if (web.status.enabled && secs === 0 && web.status.expiresAt > 0) {
    void web.refreshStatus()
  }
})

async function handleToggle(enabled: boolean): Promise<void> {
  if (toggling.value) return
  toggling.value = true
  try {
    await web.setEnabled(enabled)
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    toggling.value = false
  }
}

async function handleRefreshCode(): Promise<void> {
  if (refreshingCode.value) return
  refreshingCode.value = true
  try {
    await web.refreshCode()
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    refreshingCode.value = false
  }
}

async function handleRevokeSessions(): Promise<void> {
  if (revokingSessions.value) return
  revokingSessions.value = true
  try {
    await web.revokeSessions()
    message.success(t('web-transfer.sessions-revoked'))
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    revokingSessions.value = false
  }
}

async function openInBrowser(): Promise<void> {
  if (!selectedUrlWithCode.value) return
  try {
    await openUrl(selectedUrlWithCode.value)
  } catch (error) {
    message.error(getErrorMessage(error))
  }
}

async function openReceiveDir(): Promise<void> {
  if (!web.status.receiveDir) return
  try {
    await invoke('show_item_in_dir', { path: web.status.receiveDir })
  } catch (error) {
    message.error(getErrorMessage(error))
  }
}

async function pickAndImportFiles(): Promise<void> {
  if (importing.value) return
  importing.value = true
  try {
    const selected = await openDialog({ multiple: true, directory: false })
    const paths = Array.isArray(selected) ? selected : selected ? [selected] : []
    if (paths.length === 0) return
    await web.importFiles(paths)
    message.success(t('web-transfer.imported-count', { count: paths.length }))
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    importing.value = false
  }
}

async function removeReceivedFile(file: WebFileView): Promise<void> {
  try {
    await web.deleteReceived(file.id)
  } catch (error) {
    message.error(getErrorMessage(error))
  }
}

async function connectToPeer(): Promise<void> {
  if (connectingRemote.value || !remoteAddress.value.trim() || !remoteCode.value.trim()) return
  connectingRemote.value = true
  try {
    await web.connectRemote(remoteAddress.value.trim(), remoteCode.value.trim())
    message.success(t('web-transfer.remote-connected'))
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    connectingRemote.value = false
  }
}

function handleQrScanned(raw: string): void {
  showScanner.value = false
  const parsed = parseWebTransferQr(raw)
  if (!parsed) {
    message.error(t('web-transfer.qr-invalid'))
    return
  }
  remoteAddress.value = parsed.address
  remoteCode.value = parsed.code
  activeTab.value = 'remote'
  void connectToPeer()
}

async function pickAndUploadToRemote(): Promise<void> {
  if (transferringRemote.value || !web.remoteSession) return
  transferringRemote.value = true
  try {
    const selected = await openDialog({ multiple: true, directory: false })
    const paths = Array.isArray(selected) ? selected : selected ? [selected] : []
    for (const filePath of paths) {
      await web.uploadToRemote(filePath)
    }
    if (paths.length > 0) {
      message.success(t('web-transfer.remote-upload-done'))
    }
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    transferringRemote.value = false
  }
}

async function downloadRemoteFile(file: WebFileView): Promise<void> {
  if (transferringRemote.value || !web.remoteSession) return
  transferringRemote.value = true
  try {
    const saved = await web.downloadFromRemote(file.id, file.name)
    if (saved) {
      message.success(t('web-transfer.remote-download-done', { name: file.name }))
    }
  } catch (error) {
    message.error(getErrorMessage(error))
  } finally {
    transferringRemote.value = false
  }
}

onMounted(() => {
  void web.refreshStatus()
  void web.refreshFiles()
  void web.startListening()
  countdownTimer = window.setInterval(() => {
    nowMs.value = Date.now()
  }, 1000)
})

onBeforeUnmount(() => {
  if (countdownTimer !== undefined) {
    window.clearInterval(countdownTimer)
    countdownTimer = undefined
  }
  web.stopListening()
})
</script>

<template>
  <div class="web-transfer-view">
    <header class="web-transfer-header">
      <h2>{{ t('web-transfer.title') }}</h2>
      <p>{{ t('web-transfer.description') }}</p>
    </header>

    <NCard class="wt-card" :bordered="false">
      <div class="wt-switch-row">
        <div>
          <h3>{{ t('web-transfer.service-title') }}</h3>
          <p class="wt-hint">{{ t('web-transfer.security-warning') }}</p>
        </div>
        <NSwitch
          :value="web.status.enabled"
          :loading="toggling"
          :aria-label="t('web-transfer.service-title')"
          @update:value="handleToggle"
        />
      </div>

      <template v-if="web.status.enabled">
        <div class="wt-host-grid">
          <div v-if="qrDataUrl" class="wt-qr-box">
            <img :src="qrDataUrl" alt="Web transfer QR code" width="168" height="168" />
          </div>
          <div class="wt-host-details">
            <div class="wt-code-row">
              <div>
                <span class="wt-label">{{ t('web-transfer.pairing-code') }}</span>
                <code class="wt-pairing-code">{{ web.status.pairingCode }}</code>
              </div>
              <NTag size="small" :bordered="false">
                {{ t('web-transfer.code-expires', { time: formattedCountdown }) }}
              </NTag>
              <NButton size="small" :loading="refreshingCode" @click="handleRefreshCode">
                <template #icon
                  ><NIcon><RefreshOutline /></NIcon
                ></template>
                {{ t('web-transfer.refresh-code') }}
              </NButton>
            </div>

            <div class="wt-addresses">
              <button
                v-for="addr in web.status.addresses"
                :key="addr"
                type="button"
                class="wt-address-chip"
                :class="{ active: addr === selectedAddress }"
                @click="selectedAddress = addr"
              >
                <span>{{ addr.includes('[') ? 'IPv6' : 'IPv4' }}</span>
                <code>{{ addr }}</code>
              </button>
            </div>

            <div class="wt-actions-row">
              <NButton size="small" type="primary" :disabled="!selectedUrlWithCode" @click="openInBrowser">
                <template #icon
                  ><NIcon><OpenOutline /></NIcon
                ></template>
                {{ t('web-transfer.open-browser') }}
              </NButton>
              <NButton size="small" :disabled="!web.status.receiveDir" @click="openReceiveDir">
                <template #icon
                  ><NIcon><FolderOpenOutline /></NIcon
                ></template>
                {{ t('web-transfer.open-folder') }}
              </NButton>
              <NButton
                size="small"
                :loading="revokingSessions"
                :disabled="web.status.activeSessions === 0"
                @click="handleRevokeSessions"
              >
                {{ t('web-transfer.revoke-sessions', { count: web.status.activeSessions }) }}
              </NButton>
            </div>
            <p class="wt-receive-path">
              <span>{{ t('web-transfer.receive-dir') }}:</span>
              <code>{{ web.status.receiveDir }}</code>
            </p>
          </div>
        </div>
      </template>
    </NCard>

    <NCard class="wt-card" :bordered="false">
      <NTabs v-model:value="activeTab" type="line">
        <NTabPane name="local" :tab="t('web-transfer.tab-local')">
          <div class="wt-pane">
            <div v-if="web.status.activeUploads.length > 0" class="wt-uploads">
              <h4>{{ t('web-transfer.incoming-uploads') }}</h4>
              <div v-for="item in web.status.activeUploads" :key="item.id" class="wt-upload-row">
                <div class="wt-upload-head">
                  <strong>{{ item.name }}</strong>
                  <span>{{ formatBytes(item.receivedBytes) }} / {{ formatBytes(item.totalSize) }}</span>
                </div>
                <NProgress
                  type="line"
                  :percentage="item.totalSize > 0 ? Math.round((item.receivedBytes / item.totalSize) * 100) : 100"
                  :show-indicator="false"
                />
              </div>
            </div>

            <div class="wt-toolbar">
              <h4>{{ t('web-transfer.shared-files') }}</h4>
              <div class="wt-actions-row">
                <NButton size="small" type="primary" :loading="importing" @click="pickAndImportFiles">
                  <template #icon
                    ><NIcon><AddOutline /></NIcon
                  ></template>
                  {{ t('web-transfer.add-files') }}
                </NButton>
                <NButton size="small" @click="web.refreshFiles()">
                  <template #icon
                    ><NIcon><RefreshOutline /></NIcon
                  ></template>
                </NButton>
              </div>
            </div>

            <p v-if="web.files.length === 0" class="wt-empty">{{ t('web-transfer.files-empty') }}</p>
            <div v-else class="wt-file-list">
              <div v-for="file in web.files" :key="file.id" class="wt-file-row">
                <div class="wt-file-meta">
                  <strong>{{ file.name }}</strong>
                  <div class="wt-file-sub">
                    <span>{{ formatBytes(file.size) }}</span>
                    <NTag size="tiny" :bordered="false">
                      {{ file.source === 'task' ? t('web-transfer.source-task') : t('web-transfer.source-received') }}
                    </NTag>
                  </div>
                </div>
                <NButton
                  v-if="file.source === 'received'"
                  size="small"
                  quaternary
                  :aria-label="t('app.delete')"
                  @click="removeReceivedFile(file)"
                >
                  <template #icon
                    ><NIcon><TrashOutline /></NIcon
                  ></template>
                </NButton>
              </div>
            </div>
          </div>
        </NTabPane>

        <NTabPane name="remote" :tab="t('web-transfer.tab-remote')">
          <div class="wt-pane">
            <template v-if="!web.remoteSession">
              <p class="wt-hint">{{ t('web-transfer.remote-hint') }}</p>
              <div class="wt-remote-form">
                <NInput v-model:value="remoteAddress" :placeholder="t('web-transfer.remote-address')" />
                <NInput v-model:value="remoteCode" :maxlength="8" :placeholder="t('web-transfer.pairing-code')" />
                <NButton
                  type="primary"
                  :loading="connectingRemote"
                  :disabled="!remoteAddress.trim() || !remoteCode.trim()"
                  @click="connectToPeer"
                >
                  <template #icon
                    ><NIcon><LinkOutline /></NIcon
                  ></template>
                  {{ t('web-transfer.remote-connect') }}
                </NButton>
                <NButton @click="showScanner = true">
                  <template #icon
                    ><NIcon><ScanOutline /></NIcon
                  ></template>
                  {{ t('web-transfer.scan-qr') }}
                </NButton>
              </div>
            </template>

            <template v-else>
              <div class="wt-toolbar">
                <div class="wt-connected-badge">
                  <NIcon :size="18"><ShieldCheckmarkOutline /></NIcon>
                  <code>{{ web.remoteSession.baseUrl }}</code>
                </div>
                <div class="wt-actions-row">
                  <NButton size="small" type="primary" :loading="transferringRemote" @click="pickAndUploadToRemote">
                    <template #icon
                      ><NIcon><CloudUploadOutline /></NIcon
                    ></template>
                    {{ t('web-transfer.remote-send-files') }}
                  </NButton>
                  <NButton size="small" @click="web.refreshRemoteFiles()">
                    <template #icon
                      ><NIcon><RefreshOutline /></NIcon
                    ></template>
                  </NButton>
                  <NButton size="small" @click="web.disconnectRemote()">
                    {{ t('web-transfer.remote-disconnect') }}
                  </NButton>
                </div>
              </div>

              <div v-if="web.remoteProgress && !web.remoteProgress.done" class="wt-upload-row">
                <div class="wt-upload-head">
                  <strong>{{ web.remoteProgress.name }}</strong>
                  <span>
                    {{ formatBytes(web.remoteProgress.transferred) }} /
                    {{ formatBytes(web.remoteProgress.total) }}
                  </span>
                </div>
                <NProgress
                  type="line"
                  :percentage="
                    web.remoteProgress.total > 0
                      ? Math.round((web.remoteProgress.transferred / web.remoteProgress.total) * 100)
                      : 0
                  "
                  :show-indicator="false"
                />
              </div>

              <p v-if="web.remoteSession.files.length === 0" class="wt-empty">
                {{ t('web-transfer.files-empty') }}
              </p>
              <div v-else class="wt-file-list">
                <div v-for="file in web.remoteSession.files" :key="file.id" class="wt-file-row">
                  <div class="wt-file-meta">
                    <strong>{{ file.name }}</strong>
                    <div class="wt-file-sub">
                      <span>{{ formatBytes(file.size) }}</span>
                      <NTag size="tiny" :bordered="false">
                        {{ file.source === 'task' ? t('web-transfer.source-task') : t('web-transfer.source-received') }}
                      </NTag>
                    </div>
                  </div>
                  <NButton size="small" :disabled="transferringRemote" @click="downloadRemoteFile(file)">
                    <template #icon
                      ><NIcon><DownloadOutline /></NIcon
                    ></template>
                    {{ t('web-transfer.download') }}
                  </NButton>
                </div>
              </div>
            </template>
          </div>
        </NTabPane>
      </NTabs>
    </NCard>

    <QrScanner :show="showScanner" @close="showScanner = false" @result="handleQrScanned" />
  </div>
</template>

<style scoped>
.web-transfer-view {
  box-sizing: border-box;
  display: grid;
  align-content: start;
  gap: 14px;
  width: 100%;
  height: 100%;
  max-width: 860px;
  margin-inline: auto;
  padding: 18px var(--content-gutter) 40px;
  overflow-y: auto;
  overscroll-behavior: contain;
  -webkit-overflow-scrolling: touch;
}
.web-transfer-header h2 {
  margin: 0 0 4px;
  font-size: 20px;
}
.web-transfer-header p,
.wt-hint,
.wt-empty {
  margin: 0;
  color: var(--m3-on-surface-variant);
  font-size: var(--font-size-sm);
}
.wt-card {
  background: var(--m3-surface-container);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-lg);
}
.wt-card h3,
.wt-card h4 {
  margin: 0 0 4px;
  font-size: 15px;
}
.wt-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
.wt-host-grid {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 16px;
  margin-top: 14px;
  align-items: start;
}
.wt-qr-box {
  padding: 8px;
  background: var(--m3-qr-surface, #fffaf0);
  border-radius: var(--radius-md);
}
.wt-qr-box img {
  display: block;
  border-radius: var(--radius-sm);
}
.wt-host-details {
  display: grid;
  gap: 10px;
  min-width: 0;
}
.wt-code-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}
.wt-label {
  display: block;
  font-size: 11px;
  color: var(--m3-on-surface-variant);
}
.wt-pairing-code {
  font-size: 20px;
  font-weight: 700;
  letter-spacing: 0.16em;
}
.wt-addresses {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.wt-address-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-height: 36px;
  padding: 4px 10px;
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
  border-radius: var(--radius-full);
  cursor: pointer;
}
.wt-address-chip.active {
  border-color: var(--m3-primary);
  color: var(--m3-primary);
}
.wt-actions-row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
}
.wt-receive-path {
  margin: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.wt-receive-path code {
  overflow-wrap: anywhere;
  color: var(--m3-on-surface);
}
.wt-pane {
  display: grid;
  gap: 12px;
  padding-top: 6px;
}
.wt-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.wt-uploads,
.wt-file-list {
  display: grid;
  gap: 8px;
}
.wt-upload-row,
.wt-file-row {
  display: grid;
  gap: 6px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--m3-surface-container-low);
  border: 1px solid var(--m3-outline-variant);
}
.wt-file-row {
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 10px;
}
.wt-upload-head {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 4px 8px;
  min-width: 0;
  overflow-wrap: anywhere;
  font-size: 13px;
}
.wt-file-meta {
  min-width: 0;
  display: grid;
  gap: 4px;
}
.wt-file-meta strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
}
.wt-file-sub {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 8px;
  font-size: 12px;
  color: var(--m3-on-surface-variant);
}
.wt-remote-form {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.wt-remote-form :deep(.n-input) {
  flex: 1 1 180px;
}
.wt-connected-badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--m3-primary);
}
@media (max-width: 600px) {
  .wt-host-grid {
    grid-template-columns: 1fr;
    justify-items: center;
  }
}
</style>
