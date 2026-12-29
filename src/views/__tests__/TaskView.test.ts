import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { reactive } from 'vue'

const changeCurrentListMock = vi.fn()
const fetchListMock = vi.fn()
const hideTaskDetailMock = vi.fn()
const isEngineReadyMock = vi.fn(() => true)

const taskStore = reactive({
  taskList: [],
  isCurrentListEmpty: false,
  changeCurrentList: (...args: unknown[]) => changeCurrentListMock(...args),
  fetchList: (...args: unknown[]) => fetchListMock(...args),
  taskDetailVisible: false,
  currentTaskItem: null,
  currentTaskFiles: [],
  hideTaskDetail: () => hideTaskDetailMock(),
})

const appStore = {
  interval: 1000,
}

const preferenceStore = reactive({ config: { showLogoWhenEmpty: true } })

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string) => key,
  }),
}))

vi.mock('naive-ui', () => ({
  NButton: { template: '<button><slot /></button>' },
  NCheckbox: { template: '<input type="checkbox" />' },
  NIcon: { template: '<i><slot /></i>' },
  useDialog: () => ({}),
}))

vi.mock('@/stores/task', () => ({
  useTaskStore: () => taskStore,
}))

vi.mock('@/stores/app', () => ({
  useAppStore: () => appStore,
}))

vi.mock('@/stores/preference', () => ({
  usePreferenceStore: () => preferenceStore,
}))

const remoteTasks = reactive<Array<{ gid: string; status: string }>>([])
vi.mock('@/stores/lan', () => ({
  remoteTaskToAria2: (task: unknown) => task,
  useLanStore: () => ({
    remoteTasks,
    devices: [],
    startTaskPolling: vi.fn(),
    stopTaskPolling: vi.fn(),
    remoteAction: vi.fn(),
  }),
}))

vi.mock('@/composables/useTaskActions', () => ({
  useTaskActions: () => ({
    handlePauseTask: vi.fn(),
    handleResumeTask: vi.fn(),
    handleRetryTask: vi.fn(),
    handleRedownloadTask: vi.fn(),
    handleDeleteTask: vi.fn(),
    handleDeleteRecord: vi.fn(),
    handleCopyLink: vi.fn(),
    handleShowInfo: vi.fn(),
    handleShowInFolder: vi.fn(),
    handleOpenFile: vi.fn(),
    handleShareFile: vi.fn(),
    handleFinishSharing: vi.fn(),
    handleSelectFiles: vi.fn(),
  }),
}))

vi.mock('@/composables/useAppMessage', () => ({
  useAppMessage: () => ({
    success: vi.fn(),
    error: vi.fn(),
    warning: vi.fn(),
    info: vi.fn(),
  }),
}))

vi.mock('@/api/aria2', () => ({
  isEngineReady: () => isEngineReadyMock(),
}))

vi.mock('@/components/task/HomeStatsBar.vue', () => ({
  default: { template: '<div class="home-stats-stub" />' },
}))

vi.mock('@/components/task/TaskList.vue', () => ({
  default: { template: '<div class="task-list-stub" />' },
}))

vi.mock('@/components/task/TaskTable.vue', () => ({
  default: { template: '<div class="task-table-stub" />' },
}))

vi.mock('@/components/task/TaskDetail.vue', () => ({
  default: { template: '<div class="task-detail-stub" />' },
}))

vi.mock('@/components/task/RemoteTaskDetail.vue', () => ({
  default: { template: '<div class="remote-task-detail-stub" />' },
}))

import TaskView from '../TaskView.vue'

function deferredPromise() {
  let resolve!: () => void
  const promise = new Promise<void>((res) => {
    resolve = res
  })
  return { promise, resolve }
}

describe('TaskView', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.useFakeTimers()
    appStore.interval = 1000
    isEngineReadyMock.mockReturnValue(true)
    taskStore.isCurrentListEmpty = false
    remoteTasks.length = 0
    preferenceStore.config.showLogoWhenEmpty = true
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('does not restart polling if changeCurrentList resolves after unmount', async () => {
    const pendingChange = deferredPromise()
    changeCurrentListMock.mockReturnValueOnce(pendingChange.promise)
    fetchListMock.mockResolvedValue(undefined)

    const wrapper = mount(TaskView, {
      props: { status: 'progress' },
    })

    expect(changeCurrentListMock).toHaveBeenCalledWith('progress')

    wrapper.unmount()
    pendingChange.resolve()
    await flushPromises()

    await vi.advanceTimersByTimeAsync(1500)

    expect(fetchListMock).not.toHaveBeenCalled()
  })

  it('keeps the list visible when only a paired device has active tasks', async () => {
    taskStore.isCurrentListEmpty = true
    remoteTasks.push({ gid: 'remote-1', status: 'active' })
    const wrapper = mount(TaskView, { props: { status: 'progress' } })
    expect(wrapper.find('.empty-brand').exists()).toBe(false)
    remoteTasks.length = 0
    await flushPromises()
    expect(wrapper.find('.empty-brand').exists()).toBe(true)
    wrapper.unmount()
  })

  it('shows the mark on mount before engine startup finishes', () => {
    isEngineReadyMock.mockReturnValue(false)
    taskStore.isCurrentListEmpty = true
    const wrapper = mount(TaskView)
    expect(wrapper.find('.empty-brand').exists()).toBe(true)
    wrapper.unmount()
  })

  it('shows the empty-state hint for an empty list and hides the logo when disabled', async () => {
    const wrapper = mount(TaskView)
    expect(wrapper.find('.empty-brand').exists()).toBe(false)
    taskStore.isCurrentListEmpty = true
    await flushPromises()
    expect(wrapper.find('.empty-brand').exists()).toBe(true)
    expect(wrapper.find('.empty-brand-mark').exists()).toBe(true)
    expect(wrapper.find('.empty-brand-hint').exists()).toBe(true)
    preferenceStore.config.showLogoWhenEmpty = false
    await flushPromises()
    expect(wrapper.find('.empty-brand').exists()).toBe(true)
    expect(wrapper.find('.empty-brand-mark').exists()).toBe(false)
    expect(wrapper.find('.empty-brand-hint').exists()).toBe(true)
    preferenceStore.config.showLogoWhenEmpty = true
    taskStore.isCurrentListEmpty = false
    await flushPromises()
    expect(wrapper.find('.empty-brand').exists()).toBe(false)
    wrapper.unmount()
  })
})
