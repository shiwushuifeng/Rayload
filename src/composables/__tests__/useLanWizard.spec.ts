import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { defineComponent } from 'vue'
import type { LanDiagnosticCode, LanProbe, PairJobStatus } from '@/stores/lan'

const mockInvoke = vi.hoisted(() => vi.fn())
const mockReadPermission = vi.hoisted(() => vi.fn(() => 'granted'))
const mockRequestPermission = vi.hoisted(() => vi.fn())
const mockOpenSettings = vi.hoisted(() => vi.fn(() => true))
const mockSetDeviceColor = vi.hoisted(() => vi.fn())

const mockLanStore = vi.hoisted(() => ({
  discovered: [] as Array<{ name: string; address: string; arch: string; fingerprint?: string }>,
  scan: vi.fn(),
  probe: vi.fn(),
  startPairJob: vi.fn(),
  pairJobStatus: vi.fn(),
  cancelPairJob: vi.fn(),
  confirm: vi.fn(),
  updateDevice: vi.fn(),
  handoff: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({ invoke: mockInvoke }))
vi.mock('@/stores/lan', () => ({ useLanStore: () => mockLanStore }))
vi.mock('@/composables/useAndroidNative', () => ({
  readAndroidLocalNetworkPermissionStatus: mockReadPermission,
  requestAndroidLocalNetworkPermission: mockRequestPermission,
  openAndroidAppSettings: mockOpenSettings,
  getRayloadNativeBridge: () => ({ openAppSettings: mockOpenSettings }),
}))
vi.mock('@shared/utils/deviceColors', () => ({
  resolveDeviceColor: () => '#2563EB',
  setDeviceColor: mockSetDeviceColor,
}))
vi.mock('vue-i18n', () => ({
  useI18n: () => ({ t: (key: string) => key }),
}))
vi.mock('@vicons/ionicons5', () => {
  const icon = { template: '<i />' }
  return {
    AlertCircleOutline: icon,
    KeyOutline: icon,
    RefreshOutline: icon,
    SettingsOutline: icon,
    ShieldOutline: icon,
    TimeOutline: icon,
    WifiOutline: icon,
  }
})
vi.mock('naive-ui', () => ({
  NButton: {
    props: ['size', 'type'],
    emits: ['click'],
    template: '<button @click="$emit(\'click\')"><slot /></button>',
  },
  NIcon: { template: '<span><slot /></span>' },
}))

import { useLanWizard } from '../useLanWizard'
import LanWizardDiagnostic from '@/components/lan/LanWizardDiagnostic.vue'

function mountWizard(options = {}) {
  let api!: ReturnType<typeof useLanWizard>
  const wrapper = mount(
    defineComponent({
      setup() {
        api = useLanWizard(options)
        return () => null
      },
    }),
  )
  return { api, wrapper }
}

function okProbe(overrides: Partial<LanProbe> = {}): LanProbe {
  return {
    address: 'http://192.168.1.25:6767',
    name: 'Tablet B',
    arch: 'aarch64',
    deviceId: 'fp-tablet-b',
    fingerprint: 'aa:bb:cc:dd',
    diagnostic: 'ok',
    ...overrides,
  }
}

describe('useLanWizard', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    mockInvoke.mockReset()
    mockReadPermission.mockReset().mockReturnValue('granted')
    mockRequestPermission.mockReset()
    mockOpenSettings.mockReset().mockReturnValue(true)
    mockSetDeviceColor.mockReset()
    mockLanStore.discovered = []
    mockLanStore.scan.mockReset().mockResolvedValue([])
    mockLanStore.probe.mockReset().mockResolvedValue(okProbe())
    mockLanStore.startPairJob.mockReset().mockResolvedValue('job-1')
    mockLanStore.pairJobStatus.mockReset()
    mockLanStore.cancelPairJob.mockReset().mockResolvedValue(undefined)
    mockLanStore.confirm.mockReset().mockResolvedValue(undefined)
    mockLanStore.updateDevice.mockReset().mockResolvedValue(undefined)
    mockLanStore.handoff.mockReset().mockResolvedValue({ gid: 'g1' })
    mockInvoke.mockResolvedValue({ username: 'admin', configured: true, name: 'Desk A' })
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('completes the 5-step flow from prepare through finish', async () => {
    const onCompleted = vi.fn()
    const { api, wrapper } = mountWizard({ onCompleted })

    api.open()
    await vi.waitFor(() => expect(api.hostCredentials.value.configured).toBe(true))
    expect(api.step.value).toBe('prepare')

    mockLanStore.scan.mockResolvedValue([
      { address: 'http://192.168.1.25:6767', name: 'Tablet B', arch: 'aarch64', fingerprint: 'aa:bb:cc:dd' },
    ])
    api.goToMethod()
    expect(api.step.value).toBe('method')
    expect(api.method.value).toBe('scan')
    await vi.waitFor(() => expect(api.combinedCandidates.value).toHaveLength(1))

    await api.selectScanTarget(api.combinedCandidates.value[0])
    expect(api.step.value).toBe('verify')
    expect(api.target.value?.fingerprint).toBe('aa:bb:cc:dd')

    api.password.value = 'secret'
    await api.startPairing()
    expect(api.step.value).toBe('wait')
    expect(api.remainingSecs.value).toBe(90)

    const pairedStatus: PairJobStatus = {
      jobId: 'job-1',
      state: 'paired',
      diagnostic: 'ok',
      remainingSecs: 0,
      result: { id: 'peer-1', name: 'Tablet B', fingerprint: 'aa:bb:cc:dd' },
    }
    mockLanStore.pairJobStatus.mockResolvedValue(pairedStatus)
    await vi.advanceTimersByTimeAsync(1000)

    expect(api.step.value).toBe('finish')
    expect(mockLanStore.confirm).toHaveBeenCalledWith('peer-1')

    api.finishNote.value = 'Living room'
    await api.completeWizard()
    expect(mockSetDeviceColor).toHaveBeenCalledWith('peer-1', '#2563EB', 'Tablet B')
    expect(mockLanStore.updateDevice).toHaveBeenCalledWith('peer-1', 'Tablet B', 'Living room')
    expect(onCompleted).toHaveBeenCalledOnce()
    expect(api.visible.value).toBe(false)
    wrapper.unmount()
  })

  it('switches methods mutually exclusively and parses QR payloads', async () => {
    const { api, wrapper } = mountWizard()
    api.open()
    api.goToMethod()

    api.setMethod('qr')
    expect(api.method.value).toBe('qr')
    api.setMethod('manual')
    expect(api.method.value).toBe('manual')
    expect(api.showQrScanner.value).toBe(false)

    await api.handleQrResult(
      JSON.stringify({
        type: 'rayload-lan',
        address: 'http://192.168.1.25:6767',
        username: 'qr-user',
        password: 'qr-password',
      }),
    )
    expect(api.step.value).toBe('verify')
    expect(api.username.value).toBe('qr-user')
    expect(api.password.value).toBe('qr-password')
    wrapper.unmount()
  })

  it('counts down, exposes timed-out diagnostic, and retries in place without losing credentials', async () => {
    const { api, wrapper } = mountWizard()
    api.open()
    api.goToMethod()
    api.manualAddress.value = '192.168.1.25'
    await api.submitManualAddress()

    api.username.value = 'admin'
    api.password.value = 'secret'
    await api.startPairing()
    expect(api.step.value).toBe('wait')

    mockLanStore.pairJobStatus.mockResolvedValue({
      jobId: 'job-1',
      state: 'pending',
      remainingSecs: 89,
    } satisfies PairJobStatus)
    await vi.advanceTimersByTimeAsync(1000)
    expect(api.remainingSecs.value).toBe(89)

    mockLanStore.pairJobStatus.mockResolvedValue({
      jobId: 'job-1',
      state: 'timed_out',
      diagnostic: 'timed-out',
      remainingSecs: 0,
    } satisfies PairJobStatus)
    await vi.advanceTimersByTimeAsync(1000)
    expect(api.diagnostic.value?.code).toBe('timed-out')

    mockLanStore.startPairJob.mockResolvedValue('job-2')
    await api.retryPairing()
    expect(api.diagnostic.value).toBeNull()
    expect(api.jobId.value).toBe('job-2')
    expect(api.username.value).toBe('admin')
    expect(api.password.value).toBe('secret')
    wrapper.unmount()
  })

  it('cancels the active pairing job when closed mid-wait', async () => {
    const { api, wrapper } = mountWizard()
    api.open()
    api.goToMethod()
    api.manualAddress.value = '192.168.1.25'
    await api.submitManualAddress()
    api.username.value = 'admin'
    api.password.value = 'secret'
    await api.startPairing()

    await api.close()
    expect(mockLanStore.cancelPairJob).toHaveBeenCalledWith('job-1')
    expect(api.visible.value).toBe(false)
    wrapper.unmount()
  })

  async function preparePairing() {
    const wizard = mountWizard()
    const { api } = wizard
    api.open()
    api.goToMethod()
    api.manualAddress.value = '192.168.1.25'
    await api.submitManualAddress()
    api.username.value = 'admin'
    api.password.value = 'secret'
    return wizard
  }

  it('cancels a job whose id arrives after the wizard has reopened', async () => {
    const { api, wrapper } = await preparePairing()
    let resolveJob!: (id: string) => void
    mockLanStore.startPairJob.mockReturnValueOnce(new Promise<string>((resolve) => (resolveJob = resolve)))
    const starting = api.startPairing()
    await Promise.resolve()
    await api.close()
    api.open()
    resolveJob('late')
    await starting
    expect(mockLanStore.cancelPairJob).toHaveBeenCalledWith('late')
    expect(api.step.value).toBe('prepare')
    expect(api.jobId.value).toBe('')
    wrapper.unmount()
  })

  it('ignores late approvals after cancellation and cancels the next job on unmount', async () => {
    const { api, wrapper } = await preparePairing()
    let resolvePoll!: (status: PairJobStatus) => void
    mockLanStore.pairJobStatus.mockReturnValueOnce(new Promise<PairJobStatus>((resolve) => (resolvePoll = resolve)))
    await api.startPairing()
    await vi.advanceTimersByTimeAsync(1000)
    await api.cancelWaiting()
    mockLanStore.startPairJob.mockResolvedValueOnce('job-2')
    await api.startPairing()
    resolvePoll({
      jobId: 'job-1',
      state: 'paired',
      remainingSecs: 0,
      result: { id: 'old', name: 'Tablet', fingerprint: 'aa' },
    })
    await vi.advanceTimersByTimeAsync(0)
    expect(mockLanStore.confirm).not.toHaveBeenCalled()
    expect(api.step.value).toBe('wait')
    wrapper.unmount()
    expect(mockLanStore.cancelPairJob).toHaveBeenLastCalledWith('job-2')
  })

  it('does not show success if local confirmation fails', async () => {
    const { api, wrapper } = await preparePairing()
    mockLanStore.pairJobStatus.mockResolvedValueOnce({
      jobId: 'job-1',
      state: 'paired',
      remainingSecs: 0,
      result: { id: 'peer', name: 'Tablet', fingerprint: 'aa' },
    })
    mockLanStore.confirm.mockRejectedValueOnce(new Error('device not found'))
    await api.startPairing()
    await vi.advanceTimersByTimeAsync(1000)
    expect(api.step.value).toBe('wait')
    expect(api.diagnostic.value?.detail).toBe('device not found')
    wrapper.unmount()
  })

  it('rejects a different host before filling credentials from a QR code', async () => {
    const { api, wrapper } = mountWizard()
    api.open()
    api.goToMethod()
    api.setMethod('qr')
    await api.handleQrResult(
      JSON.stringify({
        type: 'rayload-lan',
        address: 'http://192.168.1.25:6767',
        username: 'qr-user',
        password: 'qr-password',
        fingerprint: 'changed',
      }),
    )
    expect(api.diagnostic.value?.code).toBe('fingerprint-mismatch')
    expect(api.password.value).toBe('')
    expect(api.step.value).toBe('method')
    expect(mockLanStore.startPairJob).not.toHaveBeenCalled()
    wrapper.unmount()
  })

  it('blocks pairing when probe detects a changed fingerprint', async () => {
    const { api, wrapper } = mountWizard()
    api.open()
    api.goToMethod()
    api.manualAddress.value = '192.168.1.25'
    await api.submitManualAddress()

    mockLanStore.probe.mockResolvedValueOnce(okProbe({ fingerprint: 'ff:ee:dd:cc' }))
    api.username.value = 'admin'
    api.password.value = 'secret'
    await api.startPairing()

    expect(api.diagnostic.value?.code).toBe('fingerprint-mismatch')
    expect(api.step.value).toBe('verify')
    expect(mockLanStore.startPairJob).not.toHaveBeenCalled()
    wrapper.unmount()
  })

  it('diagnoses permission denied, offline scan, and unconfigured target credentials', async () => {
    mockReadPermission.mockReturnValue('denied')
    const { api, wrapper } = mountWizard()
    api.open()
    await vi.waitFor(() => expect(api.localNetworkStatus.value).toBe('denied'))
    expect(api.diagnostic.value?.code).toBe('permission-denied')
    api.goToMethod()
    expect(api.step.value).toBe('prepare')

    mockReadPermission.mockReturnValue('granted')
    await api.refreshPrepare()
    mockLanStore.scan.mockRejectedValueOnce(new Error('No LAN address detected'))
    api.goToMethod()
    await vi.waitFor(() => expect(api.diagnostic.value?.code).toBe('subnet-mismatch'))

    mockLanStore.probe.mockResolvedValueOnce(okProbe())
    api.manualAddress.value = '192.168.1.25'
    await api.submitManualAddress()
    expect(api.step.value).toBe('verify')

    mockLanStore.probe.mockResolvedValueOnce(okProbe({ diagnostic: 'service-not-configured' }))
    api.username.value = 'admin'
    api.password.value = 'secret'
    await api.startPairing()
    expect(api.diagnostic.value?.code).toBe('service-not-configured')
    wrapper.unmount()
  })

  it.each<LanDiagnosticCode>([
    'ok',
    'invalid-address',
    'permission-denied',
    'subnet-mismatch',
    'port-unreachable',
    'service-unreachable',
    'service-not-configured',
    'invalid-credentials',
    'fingerprint-mismatch',
    'rejected',
    'timed-out',
    'cancelled',
  ])('renders diagnostic title and advice for %s', (code) => {
    const wrapper = mount(LanWizardDiagnostic, {
      props: { code, showSettings: true },
    })
    expect(wrapper.text()).toContain(`lan-diagnostic.${code}-title`)
    expect(wrapper.text()).toContain(`lan-diagnostic.${code}-advice`)
    wrapper.unmount()
  })
})
