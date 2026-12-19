/** @fileoverview Pinia store for Web file transfer host management and peer client sessions. */
import { defineStore } from 'pinia'
import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export type WebFileSource = 'task' | 'received'

export interface WebFileView {
  id: string
  name: string
  size: number
  source: WebFileSource
}

export interface WebUploadView {
  id: string
  name: string
  totalSize: number
  receivedBytes: number
}

export interface WebTransferStatus {
  enabled: boolean
  port: number
  addresses: string[]
  pairingCode: string
  expiresAt: number
  activeSessions: number
  receiveDir: string
  activeUploads: WebUploadView[]
}

export interface RemoteWebSession {
  sessionId: string
  baseUrl: string
  files: WebFileView[]
}

export interface RemoteWebProgress {
  sessionId: string
  direction: 'upload' | 'download'
  name: string
  transferred: number
  total: number
  done: boolean
}

/** Parses `http://<ip>:<port>/transfer#code=<code>` QR payloads into base URL + pairing code. */
export function parseWebTransferQr(raw: string): { address: string; code: string } | null {
  const trimmed = raw.trim()
  if (!trimmed) return null
  try {
    const url = new URL(trimmed)
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return null
    const match = url.hash.match(/code=([A-Za-z0-9]+)/i)
    if (!match?.[1]) return null
    return {
      address: `${url.protocol}//${url.host}`,
      code: match[1].toUpperCase(),
    }
  } catch {
    return null
  }
}

export const useWebTransferStore = defineStore('webTransfer', () => {
  const status = ref<WebTransferStatus>({
    enabled: false,
    port: 6767,
    addresses: [],
    pairingCode: '',
    expiresAt: 0,
    activeSessions: 0,
    receiveDir: '',
    activeUploads: [],
  })
  const files = ref<WebFileView[]>([])
  const remoteSession = ref<RemoteWebSession | null>(null)
  const remoteProgress = ref<RemoteWebProgress | null>(null)

  let unlistenUpdated: UnlistenFn | null = null
  let unlistenProgress: UnlistenFn | null = null

  async function refreshStatus(): Promise<WebTransferStatus> {
    const next = await invoke<WebTransferStatus>('web_transfer_status')
    status.value = next
    return next
  }

  async function refreshFiles(): Promise<WebFileView[]> {
    const next = await invoke<WebFileView[]>('web_transfer_list_files')
    files.value = next
    return next
  }

  async function setEnabled(enabled: boolean): Promise<WebTransferStatus> {
    const next = await invoke<WebTransferStatus>('web_transfer_set_enabled', { enabled })
    status.value = next
    if (enabled) {
      await refreshFiles()
    }
    return next
  }

  async function refreshCode(): Promise<WebTransferStatus> {
    const next = await invoke<WebTransferStatus>('web_transfer_refresh_code')
    status.value = next
    return next
  }

  async function revokeSessions(): Promise<WebTransferStatus> {
    const next = await invoke<WebTransferStatus>('web_transfer_revoke_sessions')
    status.value = next
    return next
  }

  async function importFiles(paths: string[]): Promise<WebFileView[]> {
    const imported = await invoke<WebFileView[]>('web_transfer_import_files', { paths })
    await refreshFiles()
    return imported
  }

  async function deleteReceived(id: string): Promise<void> {
    await invoke('web_transfer_delete_received', { id })
    await refreshFiles()
  }

  async function connectRemote(address: string, code: string): Promise<RemoteWebSession> {
    const session = await invoke<RemoteWebSession>('web_transfer_remote_connect', { address, code })
    remoteSession.value = session
    remoteProgress.value = null
    return session
  }

  async function refreshRemoteFiles(): Promise<WebFileView[]> {
    if (!remoteSession.value) return []
    const next = await invoke<WebFileView[]>('web_transfer_remote_files', {
      sessionId: remoteSession.value.sessionId,
    })
    remoteSession.value = { ...remoteSession.value, files: next }
    return next
  }

  async function uploadToRemote(path: string): Promise<void> {
    if (!remoteSession.value) return
    await invoke('web_transfer_remote_upload', {
      sessionId: remoteSession.value.sessionId,
      path,
    })
    await refreshRemoteFiles()
  }

  async function downloadFromRemote(fileId: string, filename?: string): Promise<string> {
    if (!remoteSession.value) return ''
    const savedPath = await invoke<string>('web_transfer_remote_download', {
      sessionId: remoteSession.value.sessionId,
      fileId,
      filename: filename || null,
    })
    await refreshFiles()
    return savedPath
  }

  async function disconnectRemote(): Promise<void> {
    if (!remoteSession.value) return
    const sessionId = remoteSession.value.sessionId
    remoteSession.value = null
    remoteProgress.value = null
    await invoke('web_transfer_remote_disconnect', { sessionId })
  }

  async function startListening(): Promise<void> {
    if (!unlistenUpdated) {
      unlistenUpdated = await listen('web-transfer:updated', () => {
        void refreshStatus()
        void refreshFiles()
      })
    }
    if (!unlistenProgress) {
      unlistenProgress = await listen<RemoteWebProgress>('web-transfer:remote-progress', (event) => {
        remoteProgress.value = event.payload
      })
    }
  }

  function stopListening(): void {
    unlistenUpdated?.()
    unlistenUpdated = null
    unlistenProgress?.()
    unlistenProgress = null
  }

  return {
    status,
    files,
    remoteSession,
    remoteProgress,
    refreshStatus,
    refreshFiles,
    setEnabled,
    refreshCode,
    revokeSessions,
    importFiles,
    deleteReceived,
    connectRemote,
    refreshRemoteFiles,
    uploadToRemote,
    downloadFromRemote,
    disconnectRemote,
    startListening,
    stopListening,
  }
})
