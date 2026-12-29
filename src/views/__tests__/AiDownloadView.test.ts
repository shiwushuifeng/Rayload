import { mount, flushPromises } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import AiDownloadView from '../AiDownloadView.vue'

const mocks = vi.hoisted(() => ({
  settings: { approvalPolicy: 'always', sources: [], model: 'test', saved: true, trustedDomains: ['origin.test'] },
  add: vi.fn(),
  upload: vi.fn(),
  probe: vi.fn(),
  verify: vi.fn(),
  config: { dir: '', defaultWebDavTargetId: '' },
}))
vi.mock('vue-i18n', () => ({ useI18n: () => ({ t: (key: string) => key }) }))
vi.mock('vue-router', () => ({ useRouter: () => ({ push: vi.fn() }) }))
vi.mock('@/stores/task', () => ({ useTaskStore: () => ({ addUri: mocks.add }) }))
vi.mock('@/stores/preference', () => ({ usePreferenceStore: () => ({ config: mocks.config }) }))
vi.mock('@/stores/webdav', () => ({
  useWebDavStore: () => ({ targets: [], loadTargets: async () => [{ id: 'dav' }], addUriToTarget: mocks.upload }),
}))
vi.mock('@/stores/mirror', () => ({
  useMirrorStore: () => ({ matchUrl: async () => [{}], probeAndPickBest: mocks.probe }),
}))
vi.mock('@/composables/useAppMessage', () => ({
  useAppMessage: () => ({ success: vi.fn(), warning: vi.fn(), error: vi.fn() }),
}))
vi.mock('@shared/utils/userVisibleDirectory', () => ({ resolveUserVisibleDownloadDir: async () => ({ path: '' }) }))
vi.mock('@/components/preference/AiSettings.vue', () => ({ default: { template: '<div/>' } }))
vi.mock('@/composables/useAiDownloads', () => ({
  loadSettings: async () => mocks.settings,
  searchResources: async () => ({ items: [{ name: 'test', url: 'https://origin.test/file', sourceTier: 'web' }] }),
  verifyAiCandidate: mocks.verify,
  trustAiDomain: vi.fn(),
}))

const mirror = 'https://mirror.test/file'
async function renderResults() {
  const wrapper = mount(AiDownloadView, {
    global: {
      stubs: {
        Drawer: true,
        AiTestBadge: true,
        Input: true,
        Icon: true,
        Checkbox: true,
        Card: { template: '<section><slot/></section>' },
        Button: { template: '<button><slot/></button>' },
        Modal: { props: ['show'], template: '<div v-if="show"><slot/><slot name="footer"/></div>' },
      },
    },
  })
  await flushPromises()
  await wrapper.get('.ai-chip').trigger('click')
  await flushPromises()
  return wrapper
}

describe('AI download approval', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    mocks.settings.approvalPolicy = 'always'
    mocks.settings.trustedDomains = ['origin.test']
    mocks.config.defaultWebDavTargetId = ''
    mocks.probe.mockResolvedValue({ candidateUrl: mirror })
    mocks.verify.mockResolvedValue({ reachable: true })
  })

  it('does not transfer origin trust to the mirror and queues the reviewed URL only once', async () => {
    const view = await renderResults()
    await view.findAll('.ai-download-btn')[0].trigger('click')
    await flushPromises()
    expect(mocks.verify).toHaveBeenCalledWith(mirror)
    expect(view.get('.approval-url-full').text()).toBe(mirror)
    expect(mocks.add).not.toHaveBeenCalled()
    const approve = view.findAll('.approval-btn')[1]
    await Promise.all([approve.trigger('click'), approve.trigger('click')])
    expect(mocks.probe).toHaveBeenCalledTimes(1)
    expect(mocks.add).toHaveBeenCalledTimes(1)
    expect(mocks.add).toHaveBeenCalledWith(expect.objectContaining({ uris: [mirror] }))
    view.unmount()
  })

  it('cancels a mirror request and rechecks the selected channel for WebDAV', async () => {
    mocks.config.defaultWebDavTargetId = 'dav'
    mocks.settings.trustedDomains = []
    const view = await renderResults()
    const buttons = view.findAll('.ai-download-btn')
    await buttons[0].trigger('click')
    await flushPromises()
    await view.findAll('.approval-btn')[0].trigger('click')
    expect(mocks.upload).not.toHaveBeenCalled()
    await buttons[1].trigger('click')
    await flushPromises()
    expect(view.get('.approval-url-full').text()).toBe('https://origin.test/file')
    await view.findAll('.approval-channel-row button')[1].trigger('click')
    await flushPromises()
    expect(view.get('.approval-url-full').text()).toBe(mirror)
    expect(mocks.upload).not.toHaveBeenCalled()
    await view.findAll('.approval-btn')[1].trigger('click')
    expect(mocks.upload).toHaveBeenCalledWith([mirror], {}, 'dav')
    expect(mocks.add).not.toHaveBeenCalled()
    view.unmount()
  })

  it('ignores a late origin check after switching to an external mirror', async () => {
    mocks.settings.approvalPolicy = 'external-only'
    mocks.settings.trustedDomains = []
    let finishOrigin: () => void = () => {}
    mocks.verify.mockReturnValueOnce(
      new Promise((resolve) => {
        finishOrigin = () => resolve({ finalUrl: 'https://redirect.test/page', isHtmlPage: true })
      }),
    )
    const view = await renderResults()
    await view.findAll('.ai-download-btn')[1].trigger('click')
    expect(view.findAll('.approval-btn')[1].attributes('disabled')).toBeDefined()
    await view.findAll('.approval-channel-row button')[1].trigger('click')
    await flushPromises()
    finishOrigin()
    await flushPromises()
    expect(view.get('.approval-url-full').text()).toBe(mirror)
    expect(mocks.add).not.toHaveBeenCalled()
    await view.findAll('.approval-btn')[1].trigger('click')
    expect(mocks.add).toHaveBeenCalledWith(expect.objectContaining({ uris: [mirror] }))
    view.unmount()
  })

  it('honors disabled approval without silently falling back on a failed probe', async () => {
    mocks.settings.approvalPolicy = 'off'
    mocks.probe.mockResolvedValueOnce(null)
    const view = await renderResults()
    const button = view.findAll('.ai-download-btn')[0]
    await button.trigger('click')
    await flushPromises()
    expect(mocks.add).not.toHaveBeenCalled()
    await button.trigger('click')
    await flushPromises()
    expect(mocks.add).toHaveBeenCalledWith(expect.objectContaining({ uris: [mirror] }))
    expect(mocks.verify).not.toHaveBeenCalled()
    view.unmount()
  })
})
