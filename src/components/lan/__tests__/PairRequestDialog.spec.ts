import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import type { LanPairRequest } from '@/stores/lan'
import PairRequestDialog from '../PairRequestDialog.vue'

const mocks = vi.hoisted(() => ({
  listen: vi.fn(),
  approvePair: vi.fn(),
  pairRequests: vi.fn(),
}))
vi.mock('@tauri-apps/api/event', () => ({ listen: mocks.listen }))
vi.mock('@/stores/lan', () => ({ useLanStore: () => mocks }))
vi.mock('@/composables/useAppMessage', () => ({ useAppMessage: () => ({}) }))
vi.mock('vue-i18n', () => ({ useI18n: () => ({ t: (key: string) => key }) }))
vi.mock('@vicons/ionicons5', () => ({ ShieldCheckmarkOutline: { template: '<i />' } }))
vi.mock('naive-ui', () => ({
  NModal: { template: '<div><slot /></div>' },
  NIcon: { template: '<i />' },
  NButton: { template: '<button><slot /></button>' },
}))

afterEach(() => {
  vi.useRealTimers()
  vi.resetAllMocks()
})

it('preserves each deadline and keeps the next prompt when an earlier decision finishes late', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
  const first: LanPairRequest = { id: 'a', name: 'A', arch: '', fingerprint: 'aa', remainingMs: 1000 }
  let receive!: (event: { payload: LanPairRequest }) => void
  mocks.listen.mockImplementation(async (event, handler) => {
    if (event === 'lan:pair-request') receive = handler
    return vi.fn()
  })
  mocks.pairRequests.mockResolvedValue([first])
  let finish!: () => void
  mocks.approvePair.mockReturnValue(new Promise<void>((resolve) => (finish = resolve)))
  const wrapper = mount(PairRequestDialog)
  await flushPromises()
  expect(wrapper.get('code').text()).toBe('aa')
  await wrapper.findAll('button')[1].trigger('click')
  expect(mocks.approvePair).toHaveBeenCalledWith('a')
  await vi.advanceTimersByTimeAsync(500)
  receive({ payload: first })
  receive({ payload: { ...first, id: 'b', fingerprint: 'bb' } })
  await vi.advanceTimersByTimeAsync(500)
  expect(wrapper.get('code').text()).toBe('bb')
  finish()
  await flushPromises()
  expect(wrapper.get('code').text()).toBe('bb')
  await vi.advanceTimersByTimeAsync(500)
  expect(wrapper.find('code').exists()).toBe(false)
  wrapper.unmount()
})
