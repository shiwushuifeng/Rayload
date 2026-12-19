import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import type { Aria2Task } from '@shared/types'

const invokeMock = vi.fn()

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string) => key,
  }),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}))

vi.mock('@shared/logger', () => ({
  logger: {
    debug: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
  },
}))

vi.mock('naive-ui', async (importOriginal) => {
  const { NEllipsis } = await importOriginal<typeof import('naive-ui')>()
  return {
    NEllipsis,
    NIcon: { template: '<span><slot /></span>' },
    NButton: { template: '<button><slot name="icon" /><slot /></button>' },
    NTooltip: { template: '<span><slot name="trigger" /><slot /></span>' },
  }
})

vi.mock('../TaskItemActions.vue', () => ({
  default: {
    name: 'TaskItemActions',
    props: ['task'],
    template: '<div class="task-item-actions-stub" :data-remote="Boolean(task.remote)" />',
  },
}))

import TaskItem from '../TaskItem.vue'
import TaskCompactItem from '../TaskCompactItem.vue'
import { updateTaskFileStates } from '@/composables/useTaskFileMissing'
import { nextTick } from 'vue'

function createTask(path: string): Aria2Task {
  return {
    gid: 'gid-1',
    status: 'complete',
    totalLength: '100',
    completedLength: '100',
    uploadLength: '0',
    downloadSpeed: '0',
    uploadSpeed: '0',
    connections: '0',
    dir: '/downloads',
    files: [
      {
        index: '1',
        path: '/downloads/ignored.bin',
        length: '10',
        completedLength: '0',
        selected: 'false',
        uris: [],
      },
      {
        index: '2',
        path,
        length: '90',
        completedLength: '90',
        selected: 'true',
        uris: [],
      },
    ],
    bittorrent: { info: { name: 'archive.zip' } },
    numSeeders: '0',
    errorMessage: '',
  }
}

describe('TaskItem', () => {
  it.each([TaskItem, TaskCompactItem])('transitions semantic text changes, not progress updates', async (component) => {
    const task = createTask('/downloads/file.bin')
    const wrapper = mount(component, { props: { task } })
    const surface = wrapper.element
    const name = wrapper.findAll('.task-text-transition-content')[0].element
    await wrapper.setProps({ task: { ...task, completedLength: '50' } })
    expect(wrapper.findAll('.task-text-transition-content')[0].element).toBe(name)
    await wrapper.setProps({
      task: { ...task, status: 'active', bittorrent: { state: 'seeding', info: { name: 'renamed.zip' } } },
    })
    expect(wrapper.findAll('.task-text-transition-content')[0].element).not.toBe(name)
    expect(wrapper.element).toBe(surface)
    wrapper.unmount()
  })

  beforeEach(() => {
    vi.clearAllMocks()
    vi.useFakeTimers()
    invokeMock.mockResolvedValue({ 'gid-1': 'available' })
    updateTaskFileStates({})
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it.each([TaskItem, TaskCompactItem])(
    'uses native availability and blocks opening missing content',
    async (component) => {
      const wrapper = mount(component, { props: { task: createTask('/downloads/file.bin') } })
      await vi.advanceTimersByTimeAsync(0)
      expect(invokeMock).toHaveBeenCalledWith('task_file_states', { gids: ['gid-1'] })
      updateTaskFileStates({ 'gid-1': 'missing' })
      await nextTick()
      expect(wrapper.text()).toContain('task.file-missing')
      await wrapper.trigger('dblclick')
      expect(wrapper.emitted('open-file')).toBeUndefined()
      updateTaskFileStates({ 'gid-1': 'available' })
      await nextTick()
      await wrapper.trigger('dblclick')
      expect(wrapper.emitted('open-file')).toHaveLength(1)
      expect(wrapper.find('[data-task-drag-handle]').exists()).toBe(true)
      wrapper.unmount()
    },
  )

  it('shows queued status for waiting tasks', () => {
    const task = {
      ...createTask('/downloads/waiting.bin'),
      status: 'waiting',
      completedLength: '0',
      totalLength: '100',
    } satisfies Aria2Task

    const wrapper = mount(TaskItem, {
      props: {
        task,
      },
    })

    expect(wrapper.text()).toContain('task.status-waiting')
  })

  it('shows progress percentage in full and compact cards', () => {
    const task = {
      ...createTask('/downloads/active.bin'),
      status: 'active',
      completedLength: '25',
      totalLength: '100',
    } satisfies Aria2Task

    const full = mount(TaskItem, { props: { task } })
    const compact = mount(TaskCompactItem, { props: { task } })

    expect(full.find('.progress-left').text()).toContain('25%')
    expect(compact.get('.compact-percent').text()).toBe('25%')
  })

  it.each([TaskItem, TaskCompactItem])('routes remote cards through the shared action toolbar', (component) => {
    const task = {
      ...createTask('/downloads/remote.bin'),
      gid: 'remote:nas:abc',
      remote: { deviceId: 'nas', deviceName: 'NAS', gid: 'abc', online: true },
    } satisfies Aria2Task
    const wrapper = mount(component, { props: { task } })
    expect(wrapper.find('.task-item-actions-stub').attributes('data-remote')).toBe('true')
    expect(wrapper.find('.remote-actions').exists()).toBe(false)
    wrapper.unmount()
  })

  it('keeps the compact row mounted while progress changes', async () => {
    const task = {
      ...createTask('/downloads/active.bin'),
      status: 'active',
      totalLength: '104857600',
      completedLength: '1048576',
      downloadSpeed: '1048576',
      bittorrent: undefined,
    } satisfies Aria2Task
    const wrapper = mount(TaskCompactItem, { props: { task } })
    const surface = wrapper.get('.task-compact-item').element
    const percent = wrapper.get('.compact-percent').element
    // Scoped layout styles must survive the tooltip/ellipsis rendering boundary.
    for (const scope of surface.getAttributeNames().filter((name) => name.startsWith('data-v-'))) {
      expect(wrapper.get('.compact-name').element.hasAttribute(scope)).toBe(true)
    }

    expect(wrapper.get('.compact-percent').text()).toBe('1%')
    expect(wrapper.find('.compact-progress').exists()).toBe(false)

    await wrapper.setProps({
      task: {
        ...task,
        completedLength: '104857600',
        downloadSpeed: '0',
        uploadSpeed: '10485760',
        seeder: 'true',
        bittorrent: { state: 'seeding', info: { name: 'archive.zip' } },
      },
    })
    await vi.advanceTimersByTimeAsync(600)

    expect(wrapper.get('.task-compact-item').element).toBe(surface)
    expect(wrapper.get('.compact-percent').element).toBe(percent)
    expect(wrapper.get('.compact-percent').text()).toBe('100%')
    expect(wrapper.get('.compact-status-text').text()).toContain('task.seeding')
    wrapper.unmount()
  })

  it('shows paused status text', () => {
    const task = {
      ...createTask('/downloads/paused.bin'),
      status: 'paused',
      completedLength: '25',
      totalLength: '100',
    } satisfies Aria2Task

    const wrapper = mount(TaskItem, {
      props: {
        task,
      },
    })

    expect(wrapper.get('.task-status-text').text()).toContain('task.status-paused')
  })

  it('shows the active status text without a separate status slot', () => {
    const task = {
      ...createTask('/downloads/active.bin'),
      status: 'active',
      completedLength: '25',
      totalLength: '100',
    } satisfies Aria2Task

    const wrapper = mount(TaskItem, {
      props: {
        task,
      },
    })

    expect(wrapper.find('.task-status-slot').exists()).toBe(false)
    expect(wrapper.get('.task-status-text').text()).toContain('task.status-active')
  })

  it('shows torrent metadata fetching status once', () => {
    const task = {
      ...createTask(''),
      status: 'active',
      totalLength: '0',
      completedLength: '0',
      files: [],
      bittorrent: { state: 'downloadingMetadata' },
    } satisfies Aria2Task

    const wrapper = mount(TaskItem, {
      props: {
        task,
      },
    })

    expect(wrapper.text().match(/task\.bt-metadata-fetching/g)).toHaveLength(1)
    expect(wrapper.find('.progress-left').classes()).toContain('info-hidden')
  })

  it('shows a queued magnet as queued', () => {
    const task = {
      ...createTask(''),
      status: 'waiting',
      totalLength: '0',
      completedLength: '0',
      files: [],
      bittorrent: { state: 'downloadingMetadata' },
    } satisfies Aria2Task

    const wrapper = mount(TaskItem, { props: { task } })

    expect(wrapper.text()).not.toContain('task.bt-metadata-fetching')
    expect(wrapper.text()).toContain('task.status-waiting')
  })

  it('keeps the full card surface non-interactive', async () => {
    const wrapper = mount(TaskItem, {
      props: {
        task: { ...createTask('/downloads/active.bin'), status: 'active' },
      },
    })

    await wrapper.trigger('pointerdown')
    await wrapper.trigger('click')
    await wrapper.trigger('dblclick')

    expect(wrapper.classes()).not.toContain('pressed')
    expect(wrapper.emitted('pause')).toBeUndefined()
    expect(wrapper.emitted('resume')).toBeUndefined()
    expect(wrapper.emitted('open-file')).toBeUndefined()
  })

  it('opens completed content from the compact card', async () => {
    const wrapper = mount(TaskCompactItem, {
      props: {
        task: createTask('/downloads/complete.bin'),
      },
    })

    await wrapper.trigger('pointerdown')
    await wrapper.trigger('click')
    await wrapper.trigger('dblclick')

    expect(wrapper.classes()).not.toContain('pressed')
    expect(wrapper.emitted('pause')).toBeUndefined()
    expect(wrapper.emitted('resume')).toBeUndefined()
    expect(wrapper.emitted('open-file')).toHaveLength(1)
  })
})
