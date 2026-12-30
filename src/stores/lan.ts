/** @fileoverview LAN peer state, remote tasks and polling for full builds. */
import { defineStore } from 'pinia'
import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { logger } from '@shared/logger'
import type { Aria2Task, TaskStatus } from '@shared/types'

export interface LanDevice {
  id: string
  name: string
  note: string
  arch: string
  address: string
  fingerprint: string
  online: boolean
}

export interface PairResult {
  id: string
  name: string
  fingerprint: string
}

export interface LanPairRequest {
  remainingMs: number
  id: string
  name: string
  fingerprint: string
  arch: string
}

export interface RemoteTask {
  deviceId: string
  deviceName: string
  gid: string
  url: string
  filename: string
  status: string
  totalLength: number
  completedLength: number
  downloadSpeed: number
  online: boolean
  error?: string
  dir?: string
  files?: RemoteTaskFile[]
  seeder?: boolean
  bittorrent?: boolean
  ed2k?: boolean
}

export interface RemoteTaskFile {
  index: string
  path: string
  length: number
  completedLength: number
  selected: boolean
}

export interface RemoteChecksum {
  md5: string
  sha1: string
  sha256: string
  sha512: string
  size: number
}

export interface PeerStatus {
  id: string
  name: string
  online: boolean
  downloadSpeed: number
  activeTasks: number
}

export interface PeerHistoryStats {
  id: string
  online: boolean
  totalBytes: number
  totalTasks: number
  days: Array<{ date: string; bytes: number }>
  extensions: Array<{ extension: string; bytes: number; tasks: number }>
}

export interface DiscoveredDevice {
  name: string
  address: string
  arch: string
  fingerprint?: string
}

export interface LanScanResult {
  address: string
  name: string
  arch: string
  fingerprint: string
}

export interface LanPairingInfo {
  addresses: string[]
  username: string
  password: string
  name: string
  arch: string
  fingerprint: string
}

export type LanDiagnosticCode =
  | 'ok'
  | 'invalid-address'
  | 'permission-denied'
  | 'subnet-mismatch'
  | 'port-unreachable'
  | 'service-unreachable'
  | 'service-not-configured'
  | 'invalid-credentials'
  | 'fingerprint-mismatch'
  | 'rejected'
  | 'timed-out'
  | 'cancelled'

export interface LanProbe {
  address: string
  name: string
  arch: string
  deviceId: string
  fingerprint: string
  localAddress?: string
  diagnostic: LanDiagnosticCode
  detail?: string
}

export type PairJobState = 'pending' | 'paired' | 'rejected' | 'timed_out' | 'failed' | 'cancelled'

export interface PairJobStatus {
  jobId: string
  state: PairJobState
  diagnostic?: LanDiagnosticCode
  detail?: string
  result?: PairResult
  remainingSecs: number
}

const TASK_STATUS_VALUES: readonly string[] = ['active', 'waiting', 'paused', 'error', 'complete', 'removed']

function toTaskStatus(value: string): TaskStatus {
  return TASK_STATUS_VALUES.includes(value) ? (value as TaskStatus) : 'waiting'
}

function remoteName(task: RemoteTask): string {
  if (task.filename) return task.filename
  try {
    return decodeURIComponent(new URL(task.url).pathname.split('/').filter(Boolean).pop() ?? '') || task.url
  } catch {
    return task.url
  }
}

/** Renders a remote task with the same card model as local tasks. */
export function remoteTaskToAria2(task: RemoteTask): Aria2Task {
  const name = remoteName(task)
  const files = task.files?.length
    ? task.files.map((file, index) => ({
        index: file.index || String(index + 1),
        path: file.path,
        length: String(file.length),
        completedLength: String(file.completedLength),
        selected: file.selected ? 'true' : 'false',
        uris: [],
      }))
    : [
        {
          index: '1',
          path: name,
          length: String(task.totalLength),
          completedLength: String(task.completedLength),
          selected: 'true',
          uris: [],
        },
      ]
  return {
    gid: `remote:${task.deviceId}:${task.gid}`,
    status: toTaskStatus(task.status),
    totalLength: String(task.totalLength),
    completedLength: String(task.completedLength),
    uploadLength: '0',
    downloadSpeed: String(task.downloadSpeed),
    uploadSpeed: '0',
    connections: '0',
    dir: task.dir ?? '',
    files,
    remote: {
      deviceId: task.deviceId,
      deviceName: task.deviceName,
      gid: task.gid,
      online: task.online,
      error: task.error,
      seeder: task.seeder,
      bittorrent: task.bittorrent,
      ed2k: task.ed2k,
    },
  }
}

const DISMISSED_REMOTE_TASKS_KEY = 'rayload.lan.dismissedRemoteTasks.v1'

function remoteTaskKey(deviceId: string, gid: string): string {
  return `${deviceId}:${gid}`
}

function readDismissedRemoteTasks(): Set<string> {
  try {
    const raw = window.localStorage.getItem(DISMISSED_REMOTE_TASKS_KEY)
    if (!raw) return new Set()
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return new Set()
    return new Set(parsed.filter((item): item is string => typeof item === 'string' && item.length > 0))
  } catch {
    return new Set()
  }
}

function writeDismissedRemoteTasks(keys: Set<string>): void {
  try {
    window.localStorage.setItem(DISMISSED_REMOTE_TASKS_KEY, JSON.stringify([...keys]))
  } catch {
    // Best-effort persistence when storage is unavailable.
  }
}

export const useLanStore = defineStore('lan', () => {
  const devices = ref<LanDevice[]>([])
  const discovered = ref<DiscoveredDevice[]>([])
  const remoteTasks = ref<RemoteTask[]>([])
  const dismissedRemoteTasks = readDismissedRemoteTasks()
  const statuses = ref<PeerStatus[]>([])
  const historyStats = ref<PeerHistoryStats[]>([])
  let taskTimer: number | undefined
  let statusTimer: number | undefined
  let historyTimer: number | undefined
  let statusPending = false
  let historyPending = false
  let discoverPending = false
  let remotePending = false
  let remoteRequestId = 0
  let remoteRefreshAgain = false
  /** Bumped by user mutations, so older snapshots cannot undo them. */
  let remoteMutationVersion = 0

  async function refreshDevices(): Promise<void> {
    try {
      devices.value = await invoke<LanDevice[]>('lan_devices')
    } catch (error) {
      logger.debug('Lan.refreshDevices', error)
    }
  }

  async function refreshRemoteTasks(): Promise<void> {
    if (remotePending) {
      remoteRefreshAgain = true
      return
    }
    remotePending = true
    const requestId = ++remoteRequestId
    const mutationVersion = remoteMutationVersion
    try {
      const tasks = await invoke<RemoteTask[]>('lan_remote_tasks')
      if (requestId === remoteRequestId && mutationVersion === remoteMutationVersion) {
        const visible = tasks.filter((task) => !dismissedRemoteTasks.has(remoteTaskKey(task.deviceId, task.gid)))
        remoteTasks.value = visible
        // Keep cached device online flags aligned with live remote task reachability
        // so reconnecting a peer recovers controls without leaving the task page.
        if (tasks.length > 0 && devices.value.length > 0) {
          const liveOnlineByDevice = new Map<string, boolean>()
          for (const task of tasks) {
            const prev = liveOnlineByDevice.get(task.deviceId) ?? false
            liveOnlineByDevice.set(task.deviceId, prev || task.online)
          }
          let changed = false
          const nextDevices = devices.value.map((device) => {
            const liveOnline = liveOnlineByDevice.get(device.id)
            if (liveOnline === undefined || liveOnline === device.online) return device
            changed = true
            return { ...device, online: liveOnline }
          })
          if (changed) devices.value = nextDevices
        }
      }
    } catch (error) {
      logger.debug('Lan.refreshRemoteTasks', error)
    } finally {
      remotePending = false
      if (remoteRefreshAgain) {
        remoteRefreshAgain = false
        void refreshRemoteTasks()
      }
    }
  }

  async function refreshStatuses(): Promise<void> {
    if (statusPending) return
    statusPending = true
    try {
      statuses.value = await invoke<PeerStatus[]>('lan_device_statuses')
    } catch (error) {
      logger.debug('Lan.refreshStatuses', error)
    } finally {
      statusPending = false
    }
  }

  async function refreshHistoryStats(): Promise<void> {
    if (historyPending) return
    historyPending = true
    try {
      const previous = new Map(historyStats.value.map((item) => [item.id, item]))
      const result = await invoke<PeerHistoryStats[]>('lan_device_history_stats')
      historyStats.value = result.map((item) => (item.online ? item : (previous.get(item.id) ?? item)))
    } catch (error) {
      logger.debug('Lan.refreshHistoryStats', error)
    } finally {
      historyPending = false
    }
  }

  async function refreshDiscovered(): Promise<void> {
    if (discoverPending) return
    discoverPending = true
    try {
      discovered.value = await invoke<DiscoveredDevice[]>('lan_discovered')
    } catch (error) {
      logger.debug('Lan.refreshDiscovered', error)
    } finally {
      discoverPending = false
    }
  }

  function startTaskPolling(): void {
    if (taskTimer !== undefined) return
    void Promise.all([refreshDevices(), refreshRemoteTasks()])
    taskTimer = window.setInterval(() => {
      void refreshRemoteTasks()
    }, 2500)
  }

  function stopTaskPolling(): void {
    if (taskTimer !== undefined) window.clearInterval(taskTimer)
    taskTimer = undefined
  }

  function startStatusPolling(): void {
    if (statusTimer !== undefined) return
    void refreshDevices()
    void refreshStatuses()
    void refreshHistoryStats()
    void refreshDiscovered()
    statusTimer = window.setInterval(() => {
      void refreshStatuses()
      void refreshDiscovered()
    }, 3000)
    historyTimer = window.setInterval(() => {
      void refreshHistoryStats()
    }, 30000)
  }

  function stopStatusPolling(): void {
    if (statusTimer !== undefined) window.clearInterval(statusTimer)
    if (historyTimer !== undefined) window.clearInterval(historyTimer)
    statusTimer = undefined
    historyTimer = undefined
  }

  function pair(address: string, username: string, password: string): Promise<PairResult> {
    return invoke('lan_pair', { address, username, password })
  }

  function pairDiscovered(address: string): Promise<PairResult> {
    return invoke('lan_pair_discovered', { address })
  }

  function probe(address: string, username?: string, password?: string): Promise<LanProbe> {
    return invoke<LanProbe>('lan_probe', {
      address,
      username: username || null,
      password: password || null,
    })
  }

  function startPairJob(
    address: string,
    username: string,
    password: string,
    expectedFingerprint?: string,
  ): Promise<string> {
    return invoke<string>('lan_pair_start', {
      address,
      username,
      password,
      expectedFingerprint: expectedFingerprint || null,
    })
  }

  function pairJobStatus(jobId: string): Promise<PairJobStatus> {
    return invoke<PairJobStatus>('lan_pair_status', { jobId })
  }

  function cancelPairJob(jobId: string): Promise<void> {
    return invoke('lan_pair_cancel', { jobId })
  }

  function pairRequests(): Promise<LanPairRequest[]> {
    return invoke<LanPairRequest[]>('lan_pair_requests')
  }

  function approvePair(id: string): Promise<void> {
    return invoke('lan_pair_approve', { id })
  }

  function rejectPair(id: string): Promise<void> {
    return invoke('lan_pair_reject', { id })
  }

  async function confirm(id: string): Promise<void> {
    await invoke('lan_confirm_device', { id })
    await refreshDevices()
  }

  async function forget(id: string): Promise<void> {
    remoteMutationVersion += 1
    const prefix = `${id}:`
    let changed = false
    for (const key of [...dismissedRemoteTasks]) {
      if (key.startsWith(prefix)) {
        dismissedRemoteTasks.delete(key)
        changed = true
      }
    }
    if (changed) writeDismissedRemoteTasks(dismissedRemoteTasks)
    await invoke('lan_forget_device', { id })
    await Promise.all([refreshDevices(), refreshRemoteTasks(), refreshHistoryStats()])
  }

  async function updateDevice(id: string, name: string, note: string): Promise<void> {
    await invoke('lan_rename_device', { id, name })
    await invoke('lan_set_device_note', { id, note })
    await refreshDevices()
  }

  function pairingInfo(): Promise<LanPairingInfo> {
    return invoke<LanPairingInfo>('lan_pairing_info')
  }

  function scan(): Promise<LanScanResult[]> {
    return invoke<LanScanResult[]>('lan_scan')
  }

  async function handoff(deviceId: string, url: string, filename: string | null): Promise<RemoteTask> {
    const task = await invoke<RemoteTask>('lan_handoff', { deviceId, url, filename })
    if (dismissedRemoteTasks.delete(remoteTaskKey(task.deviceId, task.gid))) {
      writeDismissedRemoteTasks(dismissedRemoteTasks)
    }
    remoteMutationVersion += 1
    remoteTasks.value = [
      ...remoteTasks.value.filter((item) => item.deviceId !== task.deviceId || item.gid !== task.gid),
      task,
    ]
    void refreshRemoteTasks()
    return task
  }

  /** Drops one remote task from the local list without contacting the peer. */
  function dismissRemoteTask(deviceId: string, gid: string): void {
    dismissedRemoteTasks.add(remoteTaskKey(deviceId, gid))
    writeDismissedRemoteTasks(dismissedRemoteTasks)
    remoteMutationVersion += 1
    remoteTasks.value = remoteTasks.value.filter((item) => item.deviceId !== deviceId || item.gid !== gid)
  }

  async function remoteAction(
    id: string,
    gid: string,
    action: 'pause' | 'unpause' | 'remove' | 'stop-seeding',
  ): Promise<void> {
    remoteMutationVersion += 1
    await invoke('lan_remote_action', { deviceId: id, gid, action })
    await refreshRemoteTasks()
  }

  function remoteFetch(deviceId: string, gid: string): Promise<string> {
    return invoke<string>('lan_remote_fetch', { deviceId, gid })
  }

  function remoteChecksum(deviceId: string, gid: string): Promise<RemoteChecksum> {
    return invoke<RemoteChecksum>('lan_remote_checksum', { deviceId, gid })
  }

  return {
    devices,
    discovered,
    remoteTasks,
    dismissRemoteTask,
    statuses,
    historyStats,
    refreshDevices,
    refreshRemoteTasks,
    refreshStatuses,
    refreshHistoryStats,
    refreshDiscovered,
    startTaskPolling,
    stopTaskPolling,
    startStatusPolling,
    stopStatusPolling,
    pair,
    pairDiscovered,
    probe,
    startPairJob,
    pairJobStatus,
    cancelPairJob,
    pairRequests,
    approvePair,
    rejectPair,
    confirm,
    forget,
    updateDevice,
    pairingInfo,
    scan,
    handoff,
    remoteAction,
    remoteFetch,
    remoteChecksum,
  }
})
