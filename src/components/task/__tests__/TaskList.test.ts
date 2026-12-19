import { describe, expect, it, vi, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia, type Pinia } from 'pinia'
import { useTaskStore } from '@/stores/task'
import { usePreferenceStore } from '@/stores/preference'
import type { Aria2Task } from '@shared/types'
import type { SortableEvent, SortableOptions } from 'sortablejs'

const { sortableCreateMock } = vi.hoisted(() => ({
  sortableCreateMock: vi.fn((_element: HTMLElement, _options: SortableOptions) => ({ destroy: vi.fn() })),
}))

vi.mock('sortablejs', () => ({
  default: {
    create: sortableCreateMock,
  },
}))

vi.mock('../TaskItem.vue', () => ({
  default: {
    name: 'TaskItem',
    props: ['task'],
    template: '<div class="full-task-item">{{ task.completedLength }}</div>',
  },
}))

vi.mock('../TaskCompactItem.vue', () => ({
  default: { name: 'TaskCompactItem', props: ['task'], template: '<div class="compact-task-item" />' },
}))

vi.mock('../TaskSwipeRow.vue', () => ({
  default: {
    name: 'TaskSwipeRow',
    props: ['task', 'selectionMode', 'disabled'],
    emits: ['activate', 'long-press', 'swipe-primary', 'swipe-delete'],
    template: '<div class="task-swipe-row"><slot /></div>',
  },
}))

import TaskList from '../TaskList.vue'

function createTask(): Aria2Task {
  return {
    gid: 'gid-1',
    status: 'active',
    totalLength: '100',
    completedLength: '25',
    uploadLength: '0',
    downloadSpeed: '10',
    uploadSpeed: '0',
    connections: '1',
    dir: '/downloads',
    files: [],
    errorMessage: '',
  }
}

function createTaskWithGid(gid: string): Aria2Task {
  return { ...createTask(), gid }
}

describe('TaskList', () => {
  let pinia: Pinia

  beforeEach(() => {
    vi.clearAllMocks()
    pinia = createPinia()
    setActivePinia(pinia)
    useTaskStore().currentList = 'progress'
  })

  it('renders new progress during dragging and while order persistence fails', async () => {
    const store = useTaskStore()
    store.taskList = [createTask()]
    let rejectSave!: (error: Error) => void
    vi.spyOn(store, 'saveVisibleTaskOrder').mockImplementationOnce(
      () =>
        new Promise((_, reject) => {
          rejectSave = reject
        }),
    )
    const wrapper = mount(TaskList, { global: { plugins: [pinia] } })
    await wrapper.vm.$nextTick()
    await vi.dynamicImportSettled()
    const options = sortableCreateMock.mock.calls[sortableCreateMock.mock.calls.length - 1][1]
    options.onStart?.({} as SortableEvent)
    store.taskList = [{ ...createTask(), completedLength: '75' }]
    await wrapper.vm.$nextTick()
    expect(wrapper.find('.full-task-item').text()).toBe('75')
    const ending = options.onEnd?.({} as SortableEvent)
    store.taskList = [{ ...createTask(), completedLength: '90' }]
    await wrapper.vm.$nextTick()
    expect(wrapper.find('.full-task-item').text()).toBe('90')
    rejectSave(new Error('Order persistence failed'))
    await ending
    store.taskList = [{ ...createTask(), completedLength: '100' }]
    await wrapper.vm.$nextTick()
    expect(wrapper.find('.full-task-item').text()).toBe('100')
    wrapper.unmount()
  })

  it('renders full task cards by default', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    taskStore.taskList = [createTask()]
    await wrapper.vm.$nextTick()

    expect(wrapper.find('.full-task-item').exists()).toBe(true)
    expect(wrapper.find('.compact-task-item').exists()).toBe(false)
  })

  it('renders compact task cards when taskCardMode is compact', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    const preferenceStore = usePreferenceStore()
    preferenceStore.updatePreference({ taskCardMode: 'compact' })
    taskStore.taskList = [createTask()]

    await wrapper.vm.$nextTick()

    expect(wrapper.find('.compact-task-item').exists()).toBe(true)
    expect(wrapper.find('.full-task-item').exists()).toBe(false)
  })

  it('reuses the card through download, seeding, pause, and completion', async () => {
    const store = useTaskStore()
    store.currentList = 'all'
    store.taskList = [createTask()]
    const wrapper = mount(TaskList, { global: { plugins: [pinia] } })
    const card = wrapper.find('.full-task-item').element
    for (const update of [
      { status: 'active', bittorrent: { state: 'seeding' } },
      { status: 'paused', bittorrent: { state: 'seeding' } },
      { status: 'active', bittorrent: { state: 'seeding' } },
      { status: 'complete' },
    ] satisfies Partial<Aria2Task>[]) {
      store.taskList = [{ ...createTask(), ...update }]
      await wrapper.vm.$nextTick()
      expect(wrapper.find('.full-task-item').element).toBe(card)
    }
    wrapper.unmount()
  })

  it('renders an initial window of the infinite task list', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    taskStore.setTaskPageSize(2)
    taskStore.taskList = ['a', 'b', 'c', 'd', 'e'].map(createTaskWithGid)

    await wrapper.vm.$nextTick()

    expect(wrapper.findAll('.full-task-item')).toHaveLength(2)
    expect(wrapper.find('.task-list-sentinel').exists()).toBe(true)
  })

  it('keeps remote cards visible when local pagination changes', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
      props: {
        remoteTasks: [
          {
            ...createTaskWithGid('remote:nas:abc'),
            remote: { deviceId: 'nas', deviceName: 'NAS', gid: 'abc', online: true },
          },
        ],
      },
    })
    const taskStore = useTaskStore()
    taskStore.setTaskPageSize(2)
    const stat = { downloadSpeed: 0, uploadSpeed: 0, numActive: 3, numWaiting: 0, numStopped: 0, numStoppedTotal: 0 }
    taskStore.applyFull({ sequence: 1, stat, tasks: ['a', 'b', 'c'].map(createTaskWithGid) })
    await wrapper.vm.$nextTick()

    expect(wrapper.findAll('.full-task-item')).toHaveLength(3)

    taskStore.applyDelta({ sequence: 2, stat, upserts: [], removed: ['b', 'c'] })
    await wrapper.vm.$nextTick()
    expect(wrapper.findAll('.full-task-item')).toHaveLength(2)
    wrapper.unmount()
  })

  it('restores local cards after a transient empty snapshot', async () => {
    const wrapper = mount(TaskList, {
      global: { plugins: [pinia] },
      props: {
        remoteTasks: [
          {
            ...createTaskWithGid('remote:nas:abc'),
            remote: { deviceId: 'nas', deviceName: 'NAS', gid: 'abc', online: true },
          },
        ],
      },
    })
    const taskStore = useTaskStore()
    taskStore.setTaskPageSize(2)
    taskStore.taskList = ['a', 'b', 'c'].map(createTaskWithGid)
    await wrapper.vm.$nextTick()

    taskStore.taskList = []
    await wrapper.vm.$nextTick()
    expect(wrapper.findAll('.full-task-item')).toHaveLength(1)

    taskStore.taskList = ['a', 'b', 'c'].map(createTaskWithGid)
    await wrapper.vm.$nextTick()
    expect(wrapper.findAll('.full-task-item')).toHaveLength(3)
    wrapper.unmount()
  })

  it('saves visible drag order through the store', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    const saveSpy = vi.spyOn(taskStore, 'saveVisibleTaskOrder').mockResolvedValue(undefined)
    taskStore.setTaskPageSize(2)
    taskStore.taskList = ['a', 'b', 'c', 'd'].map(createTaskWithGid)
    await wrapper.vm.$nextTick()
    await wrapper.vm.$nextTick()
    await vi.dynamicImportSettled()

    const sortableOptions = sortableCreateMock.mock.calls[sortableCreateMock.mock.calls.length - 1]?.[1]
    expect(sortableOptions?.handle).toBeUndefined()
    expect(sortableOptions?.delay).toBe(450)
    expect(sortableOptions?.delayOnTouchOnly).toBe(true)
    sortableOptions?.onStart?.({} as SortableEvent)
    await sortableOptions?.onEnd?.({} as SortableEvent)

    expect(saveSpy).toHaveBeenCalledWith(['a', 'b'])
  })

  it('marks a single removed card for collapse with its current height', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    taskStore.taskList = ['a', 'b', 'c'].map(createTaskWithGid)
    taskStore.taskPagination.progress.total = 3
    await wrapper.vm.$nextTick()

    const removed = wrapper.findAll('.task-list-item')[1].element as HTMLElement
    Object.defineProperty(removed, 'offsetHeight', { configurable: true, value: 48 })

    await wrapper.findComponent({ name: 'TransitionGroup' }).vm.$emit('before-leave', removed)

    expect(removed.classList.contains('task-list-item--collapsing')).toBe(true)
    expect(removed.style.getPropertyValue('--task-list-card-leave-height')).toBe('48px')
  })

  it('does not mark leaving cards for collapse during page swaps', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    taskStore.taskList = ['a', 'b', 'c'].map(createTaskWithGid)
    taskStore.taskPagination.progress.total = 3
    await wrapper.vm.$nextTick()

    await wrapper.findComponent({ name: 'Transition' }).vm.$emit('before-leave')
    const leaving = wrapper.findAll('.task-list-item')[1].element as HTMLElement

    await wrapper.findComponent({ name: 'TransitionGroup' }).vm.$emit('before-leave', leaving)

    expect(leaving.classList.contains('task-list-item--collapsing')).toBe(false)
    expect(leaving.style.getPropertyValue('--task-list-card-leave-height')).toBe('')
  })

  it('keeps the virtual window during drag and saves the full ID order', async () => {
    const wrapper = mount(TaskList, { global: { plugins: [pinia] } })
    const store = useTaskStore()
    const save = vi.spyOn(store, 'saveVisibleTaskOrder').mockResolvedValue(undefined)
    const ids = Array.from({ length: 150 }, (_, i) => String(i))
    store.setTaskPageSize(2)
    store.taskList = ids.map(createTaskWithGid)
    await wrapper.vm.$nextTick()
    await vi.dynamicImportSettled()
    const options = sortableCreateMock.mock.calls[sortableCreateMock.mock.calls.length - 1][1]
    const inner = wrapper.get('.task-list-inner').element
    const scroller = inner.parentElement!
    scroller.scrollTop = 108 * 132
    vi.spyOn(inner, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, -scroller.scrollTop, 360, 150 * 132))
    scroller.dispatchEvent(new Event('scroll'))
    await vi.waitFor(() => expect(inner.getAttribute('style')).toContain('13200px'))
    const count = wrapper.findAll('.full-task-item').length
    options.onStart?.({} as SortableEvent)
    await wrapper.vm.$nextTick()
    expect(wrapper.findAll('.full-task-item')).toHaveLength(count)
    options.onUpdate?.({ oldIndex: 5, newIndex: 6 } as SortableEvent)
    await options.onEnd?.({} as SortableEvent)
    ids.splice(105, 2, '106', '105')
    expect(save).toHaveBeenCalledWith(ids)
    wrapper.unmount()
  })

  it('virtualizes large lists instead of mounting every task card', async () => {
    const wrapper = mount(TaskList, {
      global: {
        plugins: [pinia],
      },
    })
    const taskStore = useTaskStore()
    taskStore.taskList = Array.from({ length: 150 }, (_, index) => createTaskWithGid(`gid-${index}`))
    await wrapper.vm.$nextTick()

    const renderedCount = wrapper.findAll('.full-task-item').length
    expect(renderedCount).toBeGreaterThan(0)
    expect(renderedCount).toBeLessThan(40)
    expect(wrapper.find('.task-list-sentinel').exists()).toBe(false)
    const innerStyle = wrapper.find('.task-list-inner').attributes('style') ?? ''
    expect(innerStyle).toContain('padding-bottom')
    wrapper.unmount()
  })
})
