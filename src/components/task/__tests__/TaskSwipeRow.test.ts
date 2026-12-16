import { describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import TaskSwipeRow from '../TaskSwipeRow.vue'
import type { Aria2Task } from '@shared/types'
vi.mock('vue-i18n', () => ({ useI18n: () => ({ t: (key: string) => key }) }))
vi.mock('@/composables/useHaptics', () => ({ triggerHaptic: vi.fn() }))
vi.mock('@/composables/usePlatform', () => ({ usePlatform: () => ({ isAndroid: { value: true } }) }))
vi.mock('@/composables/useReducedMotion', () => ({ useReducedMotion: () => ({ value: true }) }))

describe('interrupted task gestures', () => {
  it.each(['touchcancel', 'touchend'])('only commits a deliberate release (%s)', async (end) => {
    // The swipe row reads only status and remote identity for this gesture.
    const task = {
      gid: 'remote',
      status: 'active',
      remote: { deviceId: 'peer', gid: 'a', online: true, deviceName: 'Laptop' },
    } as Aria2Task
    const row = mount(TaskSwipeRow, { props: { task, selectionMode: false } })
    function touch(type: string, clientX: number) {
      row.element.dispatchEvent(
        Object.assign(new Event(type, { cancelable: true }), { touches: [{ clientX, clientY: 50 }] }),
      )
    }
    touch('touchstart', 120)
    touch('touchmove', 60)
    touch(end, 60)
    expect(row.emitted('swipe-delete')?.length ?? 0).toBe(end === 'touchend' ? 1 : 0)
    row.unmount()
  })
})
