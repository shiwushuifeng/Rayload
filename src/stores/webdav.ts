/** @fileoverview Pinia store for WebDAV download targets and upload lifecycle state. */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import type { Aria2EngineOptions } from '@shared/types'

export type WebDavUploadState =
  | 'staged'
  | 'downloading'
  | 'uploading'
  | 'verifying'
  | 'completed'
  | 'failed'
  | 'cancelled'

export interface WebDavTargetSummary {
  id: string
  name: string
  baseUrl: string
  remoteDir: string
  username: string
  hasPassword: boolean
  verifyTls: boolean
  createdAt: string
  updatedAt: string
}

export interface WebDavTargetInput {
  id?: string | null
  name: string
  baseUrl: string
  remoteDir: string
  username: string
  /** Omit or pass null to preserve existing secret on update; pass empty string to clear it. */
  password?: string | null
  verifyTls: boolean
}

export interface WebDavTestResult {
  ok: boolean
  statusCode: number
  remoteDirExists: boolean
  plainHttpWarning: boolean
  message: string
}

export interface TaskWebDavUpload {
  gid: string
  targetId: string
  targetName: string
  remoteDir: string
  remoteFilename?: string | null
  stagingPath: string
  localSize: number
  uploadedBytes: number
  state: WebDavUploadState
  errorCode?: string | null
  errorMessage?: string | null
  updatedAt: string
}

export interface WebDavUriValidation {
  valid: boolean
  reason?: 'empty' | 'multi-uri' | 'multi-file-unsupported' | 'invalid-uri'
  uri?: string
}

/**
 * Validates that raw AddTask URI input is a single HTTP/HTTPS/FTP file download.
 * Mirrors the Rust `validate_webdav_uris` guard so the UI rejects multi-file/BT
 * tasks before submission.
 */
export function validateWebDavUriInput(raw: string): WebDavUriValidation {
  const lines = raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith('#'))

  if (lines.length === 0) {
    return { valid: false, reason: 'empty' }
  }
  if (lines.length > 1) {
    return { valid: false, reason: 'multi-uri' }
  }
  const single = lines[0]
  const lower = single.toLowerCase()
  if (lower.startsWith('magnet:') || lower.startsWith('ed2k:') || lower.startsWith('thunder:')) {
    return { valid: false, reason: 'multi-file-unsupported' }
  }
  let parsed: URL
  try {
    parsed = new URL(single)
  } catch {
    return { valid: false, reason: 'invalid-uri' }
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:' && parsed.protocol !== 'ftp:') {
    return { valid: false, reason: 'multi-file-unsupported' }
  }
  const pathLower = parsed.pathname.toLowerCase()
  if (pathLower.endsWith('.torrent') || pathLower.endsWith('.metalink') || pathLower.endsWith('.meta4')) {
    return { valid: false, reason: 'multi-file-unsupported' }
  }
  return { valid: true, uri: single }
}

export const useWebDavStore = defineStore('webdav', () => {
  const targets = ref<WebDavTargetSummary[]>([])
  const uploadsByGid = ref<Record<string, TaskWebDavUpload>>({})
  const loadingTargets = ref(false)

  const hasTargets = computed(() => targets.value.length > 0)

  async function loadTargets(): Promise<WebDavTargetSummary[]> {
    loadingTargets.value = true
    try {
      const list = await invoke<WebDavTargetSummary[]>('webdav_list_targets')
      targets.value = list
      return list
    } finally {
      loadingTargets.value = false
    }
  }

  async function saveTarget(input: WebDavTargetInput): Promise<WebDavTargetSummary> {
    const saved = await invoke<WebDavTargetSummary>('webdav_save_target', { input })
    const idx = targets.value.findIndex((item) => item.id === saved.id)
    if (idx >= 0) {
      targets.value.splice(idx, 1, saved)
    } else {
      targets.value.push(saved)
    }
    return saved
  }

  async function deleteTarget(id: string): Promise<boolean> {
    const deleted = await invoke<boolean>('webdav_delete_target', { id })
    if (deleted) {
      targets.value = targets.value.filter((item) => item.id !== id)
    }
    return deleted
  }

  async function testTarget(input: WebDavTargetInput): Promise<WebDavTestResult> {
    return invoke<WebDavTestResult>('webdav_test_target', { input })
  }

  async function loadUploads(): Promise<TaskWebDavUpload[]> {
    const list = await invoke<TaskWebDavUpload[]>('webdav_list_uploads')
    const next: Record<string, TaskWebDavUpload> = {}
    for (const item of list) {
      next[item.gid] = item
    }
    uploadsByGid.value = next
    return list
  }

  function applyUploadUpdate(payload: Partial<TaskWebDavUpload> & { gid: string }): void {
    if (!payload.gid) return
    if (payload.state === 'cancelled') {
      const next = { ...uploadsByGid.value }
      delete next[payload.gid]
      uploadsByGid.value = next
      return
    }
    const existing = uploadsByGid.value[payload.gid]
    uploadsByGid.value = {
      ...uploadsByGid.value,
      [payload.gid]: {
        ...(existing ?? {
          gid: payload.gid,
          targetId: '',
          targetName: '',
          remoteDir: '/',
          stagingPath: '',
          localSize: 0,
          uploadedBytes: 0,
          state: 'downloading',
          updatedAt: new Date().toISOString(),
        }),
        ...payload,
      },
    }
  }

  async function retryUpload(gid: string): Promise<void> {
    await invoke<void>('webdav_retry_upload', { gid })
  }

  async function cancelUpload(gid: string): Promise<void> {
    await invoke<void>('webdav_cancel_upload', { gid })
    applyUploadUpdate({ gid, state: 'cancelled' })
  }

  async function addUriToTarget(
    uris: string[],
    options: Aria2EngineOptions,
    targetId: string,
    requestId?: string,
  ): Promise<string> {
    return invoke<string>('webdav_add_uri', {
      uris,
      options,
      targetId,
      requestId: requestId ?? null,
    })
  }

  function getUpload(gid: string): TaskWebDavUpload | undefined {
    return uploadsByGid.value[gid]
  }

  return {
    targets,
    uploadsByGid,
    loadingTargets,
    hasTargets,
    loadTargets,
    saveTarget,
    deleteTarget,
    testTarget,
    loadUploads,
    applyUploadUpdate,
    retryUpload,
    cancelUpload,
    addUriToTarget,
    getUpload,
  }
})
