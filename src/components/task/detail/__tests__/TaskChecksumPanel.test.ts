import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { nextTick } from 'vue'
import type { Aria2Task } from '@shared/types'

const calculateFileDigestsMock = vi.fn()
const cancelFileDigestsMock = vi.fn()
const lookupKnownDigestMock = vi.fn()
const fetchGitHubAssetDigestMock = vi.fn()
const resolveExistingTaskFileMock = vi.fn()

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string) => key,
  }),
}))

vi.mock('naive-ui', () => ({
  NButton: { template: '<button><slot name="icon" /><slot /></button>' },
  NIcon: { template: '<span><slot /></span>' },
  NInput: { template: '<input />' },
  NSpin: { template: '<span />' },
  NTag: { template: '<span><slot /></span>' },
}))

vi.mock('@shared/logger', () => ({
  logger: {
    debug: vi.fn(),
    warn: vi.fn(),
    error: vi.fn(),
  },
}))

vi.mock('@/composables/useAppMessage', () => ({
  useAppMessage: () => ({
    success: vi.fn(),
    error: vi.fn(),
    warning: vi.fn(),
  }),
}))

vi.mock('@/stores/lan', () => ({
  useLanStore: () => ({
    remoteChecksum: vi.fn(),
  }),
}))

vi.mock('@/stores/preference', () => ({
  usePreferenceStore: () => ({
    config: {
      checksumAlgorithms: ['sha256'],
      checksumOnlineLookup: true,
    },
  }),
}))

vi.mock('@/composables/useTaskFileTarget', () => ({
  resolveExistingTaskFile: (...args: unknown[]) => resolveExistingTaskFileMock(...args),
}))

vi.mock('@/composables/useTaskPaths', () => ({
  requestFileRecheck: vi.fn(),
  resolveTaskFilePath: vi.fn(),
}))

vi.mock('@/api/checksum', () => ({
  calculateFileDigests: (...args: unknown[]) => calculateFileDigestsMock(...args),
  cancelFileDigests: (...args: unknown[]) => cancelFileDigestsMock(...args),
  exportChecksumFile: vi.fn(),
  fetchGitHubAssetDigest: (...args: unknown[]) => fetchGitHubAssetDigestMock(...args),
  lookupKnownDigest: (...args: unknown[]) => lookupKnownDigestMock(...args),
}))

import TaskChecksumPanel from '../TaskChecksumPanel.vue'

function makeTask(overrides: Partial<Aria2Task> = {}): Aria2Task {
  return {
    gid: 'gid-1',
    status: 'active',
    totalLength: '1000',
    completedLength: '400',
    uploadLength: '0',
    downloadSpeed: '100',
    uploadSpeed: '0',
    connections: '1',
    dir: '/downloads',
    files: [
      {
        index: '1',
        path: '/downloads/archive.tar.gz',
        length: '1000',
        completedLength: '400',
        selected: 'true',
        uris: [{ uri: 'https://github.com/example/repo/releases/download/v1/archive.tar.gz', status: 'used' }],
      },
    ],
    ...overrides,
  }
}

describe('TaskChecksumPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    cancelFileDigestsMock.mockResolvedValue(undefined)
    fetchGitHubAssetDigestMock.mockResolvedValue(null)
    resolveExistingTaskFileMock.mockResolvedValue('/downloads/archive.tar.gz')
  })

  it('starts calculating automatically when an open incomplete task finishes', async () => {
    calculateFileDigestsMock.mockResolvedValue({
      path: '/downloads/archive.tar.gz',
      size: 1000,
      mtimeSecs: 0,
      digests: { sha256: 'deadbeef' },
      cached: [],
      elapsedMs: 12,
    })
    lookupKnownDigestMock.mockResolvedValue([])

    const wrapper = mount(TaskChecksumPanel, {
      props: { task: makeTask({ status: 'active', completedLength: '400' }) },
    })
    await flushPromises()
    expect(calculateFileDigestsMock).not.toHaveBeenCalled()

    await wrapper.setProps({
      task: makeTask({ status: 'complete', completedLength: '1000' }),
    })
    await flushPromises()

    expect(calculateFileDigestsMock).toHaveBeenCalledTimes(1)
    expect(wrapper.text()).toContain('deadbeef')
  })

  it('ignores stale online lookup results after switching tasks', async () => {
    let resolveLookup!: (value: Array<{ source: string; fileName: string }>) => void
    lookupKnownDigestMock.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveLookup = resolve
        }),
    )
    calculateFileDigestsMock.mockResolvedValueOnce({
      path: '/downloads/first.iso',
      size: 1000,
      mtimeSecs: 0,
      digests: { sha256: 'aaaa' },
      cached: [],
      elapsedMs: 10,
    })
    resolveExistingTaskFileMock.mockResolvedValueOnce('/downloads/first.iso')

    const wrapper = mount(TaskChecksumPanel, {
      props: { task: makeTask({ gid: 'gid-1', status: 'complete', completedLength: '1000' }) },
    })
    await flushPromises()

    await wrapper.setProps({
      task: makeTask({ gid: 'gid-2', status: 'active', completedLength: '100' }),
    })
    await nextTick()

    resolveLookup([{ source: 'circl', fileName: 'first.iso' }])
    await flushPromises()

    expect(wrapper.text()).not.toContain('first.iso')
  })
})
