/** @fileoverview Tests for TaskDetailActivity default-collapsed piece map and active state gating. */
import { describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { ref } from 'vue'
import type { Aria2Task } from '@shared/types'

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string, params?: Record<string, unknown>) =>
      params?.count !== undefined ? `${key}:${params.count}` : key,
  }),
}))

vi.mock('naive-ui', () => ({
  NIcon: { template: '<span class="n-icon-stub"><slot /></span>' },
}))

vi.mock('@/composables/useColorScheme', () => ({
  useAppColorTokens: () => ref({ surfaceContainer: '#eae4e8', statusSuccess: '#0a6d36', outlineVariant: '#ccc4cf' }),
}))

vi.mock('../../TaskGraphic.vue', () => ({
  default: {
    name: 'TaskGraphic',
    props: ['bitfield', 'active'],
    template: '<div class="task-graphic-stub" :data-bitfield="bitfield" :data-active="String(active)" />',
  },
}))

import TaskDetailActivity from '../TaskDetailActivity.vue'

function makeTask(overrides: Partial<Aria2Task> = {}): Aria2Task {
  return {
    gid: 'gid-1',
    status: 'active',
    totalLength: '1000',
    completedLength: '250',
    uploadLength: '0',
    downloadSpeed: '1024',
    uploadSpeed: '0',
    connections: '4',
    dir: '/downloads',
    files: [],
    bitfield: 'ff00ff00',
    numPieces: '32',
    ...overrides,
  }
}

function mountActivity(task: Aria2Task | null = makeTask()) {
  return mount(TaskDetailActivity, {
    props: {
      task,
      transferSummary: { showUploadMetrics: false, showSeeders: false, ratio: 0 },
    },
  })
}

describe('TaskDetailActivity', () => {
  it('renders base transfer metrics while keeping piece map collapsed by default', () => {
    const wrapper = mountActivity()
    expect(wrapper.text()).toContain('task.task-progress-info')
    expect(wrapper.text()).toContain('task.task-download-speed')
    expect(wrapper.get('.piece-map-toggle').attributes('aria-expanded')).toBe('false')
    expect(wrapper.find('.task-graphic-stub').exists()).toBe(false)
  })

  it('mounts TaskGraphic only when expanded and unmounts when collapsed', async () => {
    const wrapper = mountActivity()
    const toggle = wrapper.get('.piece-map-toggle')

    await toggle.trigger('click')
    expect(toggle.attributes('aria-expanded')).toBe('true')
    const graphic = wrapper.find('.task-graphic-stub')
    expect(graphic.exists()).toBe(true)
    expect(graphic.attributes('data-bitfield')).toBe('ff00ff00')
    expect(graphic.attributes('data-active')).toBe('true')

    await toggle.trigger('click')
    expect(toggle.attributes('aria-expanded')).toBe('false')
    expect(wrapper.find('.task-graphic-stub').exists()).toBe(false)
  })

  it('resets expansion state to collapsed when switching tasks', async () => {
    const wrapper = mountActivity(makeTask({ gid: 'gid-1' }))
    await wrapper.get('.piece-map-toggle').trigger('click')
    expect(wrapper.find('.task-graphic-stub').exists()).toBe(true)

    await wrapper.setProps({ task: makeTask({ gid: 'gid-2' }) })
    expect(wrapper.get('.piece-map-toggle').attributes('aria-expanded')).toBe('false')
    expect(wrapper.find('.task-graphic-stub').exists()).toBe(false)
  })

  it('passes active=false for seeding, paused, completed, and offline remote tasks', async () => {
    const wrapper = mountActivity(makeTask())
    await wrapper.get('.piece-map-toggle').trigger('click')
    expect(wrapper.get('.task-graphic-stub').attributes('data-active')).toBe('true')

    await wrapper.setProps({
      task: makeTask({ seeder: 'true', bittorrent: { info: { name: 'file.iso' } } }),
    })
    expect(wrapper.get('.task-graphic-stub').attributes('data-active')).toBe('false')

    await wrapper.setProps({ task: makeTask({ status: 'paused' }) })
    expect(wrapper.get('.task-graphic-stub').attributes('data-active')).toBe('false')

    await wrapper.setProps({ task: makeTask({ status: 'complete' }) })
    expect(wrapper.get('.task-graphic-stub').attributes('data-active')).toBe('false')

    await wrapper.setProps({
      task: makeTask({
        status: 'active',
        remote: { deviceId: 'nas', deviceName: 'NAS', gid: 'r1', online: false },
      }),
    })
    expect(wrapper.get('.task-graphic-stub').attributes('data-active')).toBe('false')
  })

  it('hides the piece map toggle when bitfield is absent', () => {
    const wrapper = mountActivity(makeTask({ bitfield: '' }))
    expect(wrapper.find('.piece-map-toggle').exists()).toBe(false)
  })
})
