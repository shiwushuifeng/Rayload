/** @fileoverview Tests for LinearProgress determinate, active sheen, indeterminate, and completion gleam states. */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import LinearProgress from '../LinearProgress.vue'

describe('LinearProgress', () => {
  it('clamps determinate percentage and applies compositor scaleX transform', async () => {
    const wrapper = mount(LinearProgress, { props: { percentage: -15 } })
    const bar = wrapper.get('[role="progressbar"]')
    const fill = wrapper.get('.linear-progress__fill')

    expect(bar.attributes('aria-valuenow')).toBe('0')
    expect((fill.element as HTMLElement).style.transform).toBe('scaleX(0)')

    await wrapper.setProps({ percentage: 45 })
    expect(bar.attributes('aria-valuenow')).toBe('45')
    expect((fill.element as HTMLElement).style.transform).toBe('scaleX(0.45)')

    await wrapper.setProps({ percentage: 130 })
    expect(bar.attributes('aria-valuenow')).toBe('100')
    expect((fill.element as HTMLElement).style.transform).toBe('scaleX(1)')
  })

  it('toggles active sheen and renders indeterminate dual bars without aria-valuenow', async () => {
    const wrapper = mount(LinearProgress, { props: { percentage: 30, active: true } })
    expect(wrapper.classes()).toContain('linear-progress--active')

    await wrapper.setProps({ indeterminate: true })
    const bar = wrapper.get('[role="progressbar"]')
    expect(wrapper.classes()).toContain('linear-progress--indeterminate')
    expect(wrapper.classes()).not.toContain('linear-progress--active')
    expect(bar.attributes('aria-valuenow')).toBeUndefined()
    expect(wrapper.find('.linear-progress__indeterminate--primary').exists()).toBe(true)
    expect(wrapper.find('.linear-progress__indeterminate--secondary').exists()).toBe(true)
  })

  it('triggers a one-shot completion gleam on reaching 100% and clears after animationend', async () => {
    const wrapper = mount(LinearProgress, { props: { percentage: 80, active: true } })
    expect(wrapper.classes()).not.toContain('linear-progress--celebrate')

    await wrapper.setProps({ percentage: 100, active: false })
    expect(wrapper.classes()).toContain('linear-progress--celebrate')
    const gleam = wrapper.get('.linear-progress__gleam')

    await gleam.trigger('animationend')
    expect(wrapper.classes()).not.toContain('linear-progress--celebrate')
    expect(wrapper.find('.linear-progress__gleam').exists()).toBe(false)
  })
})
