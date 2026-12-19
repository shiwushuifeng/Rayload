/** @fileoverview Guided LAN connection wizard state machine and diagnostics. */
import { computed, onBeforeUnmount, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useLanStore, type LanDiagnosticCode, type LanScanResult, type PairResult } from '@/stores/lan'
import {
  openAndroidAppSettings,
  readAndroidLocalNetworkPermissionStatus,
  requestAndroidLocalNetworkPermission,
  type AndroidPermissionStatus,
} from '@/composables/useAndroidNative'
import { resolveDeviceColor, setDeviceColor } from '@shared/utils/deviceColors'
import { getErrorMessage } from '@shared/utils/errorMessage'
import { logger } from '@shared/logger'

export type LanWizardStep = 'prepare' | 'method' | 'verify' | 'wait' | 'finish'
export type LanWizardMethod = 'scan' | 'qr' | 'manual'

export interface LanWizardTarget {
  address: string
  name: string
  arch: string
  fingerprint: string
  deviceId?: string
}

export interface LanDiagnosticState {
  code: LanDiagnosticCode
  detail?: string
}

interface HostCredentials {
  username: string
  configured: boolean
  name: string
  port?: number
}

interface PairingQrPayload {
  type?: string
  address?: string
  username?: string
  password?: string
}

export interface UseLanWizardOptions {
  onRequestConfigureHost?: () => void
  onCompleted?: () => void
  onClosed?: () => void
}

const PAIR_WAIT_SECONDS = 90
const POLL_INTERVAL_MS = 1000

export function useLanWizard(options: UseLanWizardOptions = {}) {
  const lan = useLanStore()

  const visible = ref(false)
  const step = ref<LanWizardStep>('prepare')
  const method = ref<LanWizardMethod>('scan')
  const localNetworkStatus = ref<AndroidPermissionStatus>('unavailable')
  const hostCredentials = ref<HostCredentials>({ username: '', configured: false, name: '', port: 6767 })
  const diagnostic = ref<LanDiagnosticState | null>(null)

  const scanning = ref(false)
  const scanResults = ref<LanScanResult[]>([])
  const manualAddress = ref('')
  const probing = ref(false)
  const showQrScanner = ref(false)

  const target = ref<LanWizardTarget | null>(null)
  const username = ref('')
  const password = ref('')
  const startingPair = ref(false)

  const jobId = ref('')
  const remainingSecs = ref(PAIR_WAIT_SECONDS)
  const pairResult = ref<PairResult | null>(null)

  const finishName = ref('')
  const finishNote = ref('')
  const finishColor = ref('#2563EB')
  const savingFinish = ref(false)

  const testTaskExpanded = ref(false)
  const testTaskUrl = ref('')
  const sendingTestTask = ref(false)
  const testTaskSent = ref(false)
  const testTaskError = ref('')

  let pollTimer: number | undefined
  let pollingInFlight = false
  let permissionListenerAttached = false

  const combinedCandidates = computed<LanScanResult[]>(() => {
    const seen = new Set<string>()
    const merged: LanScanResult[] = []
    for (const item of scanResults.value) {
      const key = item.fingerprint || item.address
      if (!seen.has(key)) {
        seen.add(key)
        merged.push(item)
      }
    }
    for (const peer of lan.discovered) {
      const key = peer.fingerprint || peer.address
      if (!seen.has(key)) {
        seen.add(key)
        merged.push({
          address: peer.address,
          name: peer.name,
          arch: peer.arch,
          fingerprint: peer.fingerprint ?? '',
        })
      }
    }
    return merged
  })

  function stopPolling(): void {
    if (pollTimer !== undefined) {
      window.clearInterval(pollTimer)
      pollTimer = undefined
    }
    pollingInFlight = false
  }

  function handlePermissionChanged(): void {
    void refreshPrepare()
  }

  function attachPermissionListener(): void {
    if (permissionListenerAttached || typeof window === 'undefined') return
    window.addEventListener('rayload-permission-state-changed', handlePermissionChanged)
    permissionListenerAttached = true
  }

  function detachPermissionListener(): void {
    if (!permissionListenerAttached || typeof window === 'undefined') return
    window.removeEventListener('rayload-permission-state-changed', handlePermissionChanged)
    permissionListenerAttached = false
  }

  async function refreshPrepare(): Promise<void> {
    localNetworkStatus.value = readAndroidLocalNetworkPermissionStatus()
    if (localNetworkStatus.value === 'denied') {
      diagnostic.value = { code: 'permission-denied' }
    } else if (diagnostic.value?.code === 'permission-denied') {
      diagnostic.value = null
    }
    try {
      const creds = await invoke<HostCredentials>('lan_credentials')
      hostCredentials.value = creds
      if (!username.value && creds.username) {
        username.value = creds.username
      }
    } catch (error) {
      logger.debug('LanWizard.credentials', error)
    }
  }

  function open(): void {
    stopPolling()
    step.value = 'prepare'
    method.value = 'scan'
    diagnostic.value = null
    scanResults.value = []
    manualAddress.value = ''
    showQrScanner.value = false
    target.value = null
    username.value = ''
    password.value = ''
    jobId.value = ''
    remainingSecs.value = PAIR_WAIT_SECONDS
    pairResult.value = null
    finishName.value = ''
    finishNote.value = ''
    finishColor.value = '#2563EB'
    testTaskExpanded.value = false
    testTaskUrl.value = ''
    testTaskSent.value = false
    testTaskError.value = ''
    visible.value = true
    attachPermissionListener()
    void refreshPrepare()
  }

  async function close(): Promise<void> {
    stopPolling()
    showQrScanner.value = false
    detachPermissionListener()
    const activeJob = jobId.value
    jobId.value = ''
    if (activeJob && step.value === 'wait') {
      try {
        await lan.cancelPairJob(activeJob)
      } catch (error) {
        logger.debug('LanWizard.cancelOnClose', error)
      }
    }
    visible.value = false
    options.onClosed?.()
  }

  function requestLocalNetworkPermission(): void {
    requestAndroidLocalNetworkPermission()
  }

  function openSystemSettings(): boolean {
    return openAndroidAppSettings()
  }

  function goToHostCredentials(): void {
    void close().then(() => {
      options.onRequestConfigureHost?.()
    })
  }

  function goToMethod(): void {
    if (localNetworkStatus.value === 'denied') {
      diagnostic.value = { code: 'permission-denied' }
      return
    }
    diagnostic.value = null
    step.value = 'method'
    if (method.value === 'scan') {
      void scanNetwork()
    }
  }

  function setMethod(next: LanWizardMethod): void {
    if (method.value === next) return
    method.value = next
    diagnostic.value = null
    if (next !== 'qr') {
      showQrScanner.value = false
    }
    if (next === 'scan' && combinedCandidates.value.length === 0) {
      void scanNetwork()
    }
  }

  async function scanNetwork(): Promise<void> {
    if (scanning.value) return
    scanning.value = true
    diagnostic.value = null
    try {
      scanResults.value = await lan.scan()
    } catch (error) {
      const message = getErrorMessage(error)
      logger.debug('LanWizard.scan', error)
      if (message.toLowerCase().includes('no lan address')) {
        diagnostic.value = { code: 'subnet-mismatch', detail: message }
      } else {
        diagnostic.value = { code: 'service-unreachable', detail: message }
      }
    } finally {
      scanning.value = false
    }
  }

  async function probeAndEnterVerify(addressToProbe: string, fallback?: Partial<LanWizardTarget>): Promise<boolean> {
    if (probing.value) return false
    probing.value = true
    diagnostic.value = null
    try {
      const result = await lan.probe(addressToProbe)
      if (result.diagnostic !== 'ok') {
        diagnostic.value = { code: result.diagnostic, detail: result.detail }
        return false
      }
      target.value = {
        address: result.address || addressToProbe,
        name: result.name || fallback?.name || addressToProbe,
        arch: result.arch || fallback?.arch || '',
        fingerprint: result.fingerprint || fallback?.fingerprint || '',
        deviceId: result.deviceId || fallback?.deviceId,
      }
      if (!username.value && hostCredentials.value.username) {
        username.value = hostCredentials.value.username
      }
      step.value = 'verify'
      return true
    } catch (error) {
      diagnostic.value = { code: 'service-unreachable', detail: getErrorMessage(error) }
      return false
    } finally {
      probing.value = false
    }
  }

  async function selectScanTarget(item: LanScanResult): Promise<void> {
    await probeAndEnterVerify(item.address, item)
  }

  async function submitManualAddress(): Promise<void> {
    const addr = manualAddress.value.trim()
    if (!addr) {
      diagnostic.value = { code: 'invalid-address' }
      return
    }
    await probeAndEnterVerify(addr)
  }

  async function handleQrResult(raw: string): Promise<void> {
    showQrScanner.value = false
    try {
      const payload = JSON.parse(raw) as PairingQrPayload
      if (payload.type !== 'rayload-lan' || !payload.address || !payload.username || !payload.password) {
        diagnostic.value = { code: 'invalid-address' }
        return
      }
      manualAddress.value = payload.address
      username.value = payload.username
      password.value = payload.password
      await probeAndEnterVerify(payload.address)
    } catch (error) {
      logger.warn('LanWizard.qr', error)
      diagnostic.value = { code: 'invalid-address' }
    }
  }

  async function pollJobOnce(): Promise<void> {
    if (!jobId.value || pollingInFlight || step.value !== 'wait') return
    pollingInFlight = true
    try {
      const status = await lan.pairJobStatus(jobId.value)
      if (status.state === 'pending') {
        remainingSecs.value = status.remainingSecs
        return
      }
      stopPolling()
      remainingSecs.value = 0
      if (status.state === 'paired' && status.result) {
        pairResult.value = status.result
        try {
          await lan.confirm(status.result.id)
        } catch (error) {
          logger.debug('LanWizard.confirm', error)
        }
        finishName.value = status.result.name
        finishNote.value = ''
        finishColor.value = resolveDeviceColor(status.result.id, status.result.name) ?? '#2563EB'
        step.value = 'finish'
        return
      }
      if (status.state === 'rejected') {
        diagnostic.value = { code: 'rejected', detail: status.detail }
      } else if (status.state === 'timed_out') {
        diagnostic.value = { code: 'timed-out', detail: status.detail }
      } else if (status.state === 'cancelled') {
        diagnostic.value = { code: 'cancelled', detail: status.detail }
      } else {
        diagnostic.value = {
          code: status.diagnostic ?? 'service-unreachable',
          detail: status.detail,
        }
      }
    } catch (error) {
      stopPolling()
      diagnostic.value = { code: 'service-unreachable', detail: getErrorMessage(error) }
    } finally {
      pollingInFlight = false
    }
  }

  async function startPairing(): Promise<void> {
    if (!target.value || !username.value.trim() || !password.value || startingPair.value) return
    startingPair.value = true
    diagnostic.value = null
    try {
      const verified = await lan.probe(target.value.address, username.value.trim(), password.value)
      if (verified.diagnostic !== 'ok') {
        diagnostic.value = { code: verified.diagnostic, detail: verified.detail }
        return
      }
      if (target.value.fingerprint && verified.fingerprint && target.value.fingerprint !== verified.fingerprint) {
        diagnostic.value = { code: 'fingerprint-mismatch' }
        return
      }
      const expectedFingerprint = verified.fingerprint || target.value.fingerprint || undefined
      const startedId = await lan.startPairJob(
        target.value.address,
        username.value.trim(),
        password.value,
        expectedFingerprint,
      )
      jobId.value = startedId
      remainingSecs.value = PAIR_WAIT_SECONDS
      step.value = 'wait'
      stopPolling()
      pollTimer = window.setInterval(() => {
        if (remainingSecs.value > 0 && !diagnostic.value) {
          remainingSecs.value = Math.max(0, remainingSecs.value - 1)
        }
        void pollJobOnce()
      }, POLL_INTERVAL_MS)
    } catch (error) {
      diagnostic.value = { code: 'service-unreachable', detail: getErrorMessage(error) }
    } finally {
      startingPair.value = false
    }
  }

  async function retryPairing(): Promise<void> {
    diagnostic.value = null
    await startPairing()
  }

  async function cancelWaiting(): Promise<void> {
    stopPolling()
    const activeJob = jobId.value
    jobId.value = ''
    if (activeJob) {
      try {
        await lan.cancelPairJob(activeJob)
      } catch (error) {
        logger.debug('LanWizard.cancelWaiting', error)
      }
    }
    diagnostic.value = null
    step.value = 'verify'
  }

  function goBack(): void {
    diagnostic.value = null
    if (step.value === 'method') {
      step.value = 'prepare'
    } else if (step.value === 'verify') {
      step.value = 'method'
    } else if (step.value === 'wait') {
      void cancelWaiting()
    }
  }

  async function sendTestTask(): Promise<void> {
    const url = testTaskUrl.value.trim()
    if (!pairResult.value || !url || sendingTestTask.value) return
    sendingTestTask.value = true
    testTaskError.value = ''
    try {
      await lan.handoff(pairResult.value.id, url, null)
      testTaskSent.value = true
    } catch (error) {
      testTaskError.value = getErrorMessage(error)
    } finally {
      sendingTestTask.value = false
    }
  }

  async function completeWizard(): Promise<void> {
    if (savingFinish.value) return
    savingFinish.value = true
    try {
      if (pairResult.value) {
        const name = finishName.value.trim() || pairResult.value.name
        const note = finishNote.value.trim()
        setDeviceColor(pairResult.value.id, finishColor.value, name)
        await lan.updateDevice(pairResult.value.id, name, note)
      }
      options.onCompleted?.()
      await close()
    } catch (error) {
      diagnostic.value = { code: 'service-unreachable', detail: getErrorMessage(error) }
    } finally {
      savingFinish.value = false
    }
  }

  onBeforeUnmount(() => {
    stopPolling()
    detachPermissionListener()
  })

  return {
    setQrScannerVisible(value: boolean) {
      showQrScanner.value = value
    },
    toggleTestTask() {
      testTaskExpanded.value = !testTaskExpanded.value
    },
    setManualAddress(value: string) {
      manualAddress.value = value
    },
    setUsername(value: string) {
      username.value = value
    },
    setPassword(value: string) {
      password.value = value
    },
    setFinishName(value: string) {
      finishName.value = value
    },
    setFinishNote(value: string) {
      finishNote.value = value
    },
    setFinishColor(value: string) {
      finishColor.value = value
    },
    setTestTaskUrl(value: string) {
      testTaskUrl.value = value
    },
    visible,
    step,
    method,
    localNetworkStatus,
    hostCredentials,
    diagnostic,
    scanning,
    scanResults,
    combinedCandidates,
    manualAddress,
    probing,
    showQrScanner,
    target,
    username,
    password,
    startingPair,
    jobId,
    remainingSecs,
    pairResult,
    finishName,
    finishNote,
    finishColor,
    savingFinish,
    testTaskExpanded,
    testTaskUrl,
    sendingTestTask,
    testTaskSent,
    testTaskError,
    open,
    close,
    refreshPrepare,
    requestLocalNetworkPermission,
    openSystemSettings,
    goToHostCredentials,
    goToMethod,
    setMethod,
    scanNetwork,
    selectScanTarget,
    submitManualAddress,
    handleQrResult,
    startPairing,
    retryPairing,
    cancelWaiting,
    goBack,
    sendTestTask,
    completeWizard,
  }
}
